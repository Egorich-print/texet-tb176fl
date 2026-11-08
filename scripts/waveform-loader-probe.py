#!/usr/bin/env python3
"""Probe the seven candidate offsets for the E-Ink waveform container.

Why this exists
---------------
The kernel parses the E-Ink LUT container out of RAM at `0x6BE00000` and the
loader seeds that window with 1 KiB read from NAND at `block_id × unit`
(`E-190`, `E-194`). The container's **header** therefore sits at NAND offset
`0x7FE × unit` — but `unit` is a runtime value in the loader's NAND
descriptor, so the absolute offset is not known statically.

A rule-exact scan of **every** flash artefact the project holds (214 MB, eleven
files) found **no container at all**, and **two** of the nine candidate `unit`
values are already ruled out because the regions are erased NAND on disk
(`E-199`). The remaining seven candidates all sit in regions that have never
been read.

**This script reads them** — seven 512-byte probes plus the loader/IDB area —
and applies the kernel's own rule to each. It is the cheapest possible way to
settle the question: 3.5 KiB of traffic for the probes, 4 MiB for the loader
area.

The rule (confirmed at the instruction level, `E-191`):
  * `u32` size field at **+0**, and it must be **≤ 0x40000**;
  * the vendor tag **`Einks`** or **`OED`** at **+0x1C**;
  * a CRC-32 at **+size** — the *vendor* variant, MSB-first, poly
    **`0x04C10DB7`**, init 0, no final inversion;
  * the header checksum `100·b[13] + 10·b[15] + b[17] == 5429`, over the
    **decimal** indices 13/15/17 (= hex `0x0D`/`0x0F`/`0x11`).

The validator is the repository's own (`tools/kernel-recover/validate_lut_blob.py`),
so the verdict comes from the same code the project ships.

Usage
-----
    scripts/waveform-loader-probe.py [--wait 120] [--out research/device/rkflashtool]

Safety
------
Read-only by construction. The only `rkflashtool` verbs used are **`r`** and
**`v`** — `w`, `j`, `P`, `e`, `M`, `B`, `b` stay forbidden, and the ID block is
never touched. Nothing is written to the device's flash.
"""

from __future__ import annotations

import argparse
import json
import os
import struct
import subprocess
import sys
import time
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(REPO / "tools" / "kernel-recover"))
from validate_lut_blob import validate as validate_lut  # noqa: E402

RKFLASHTOOL = "rkflashtool"

# The candidate offsets: (name, sector, byte offset in the NAND).
# block_id 0x7FE times each candidate `unit`.
#
# `unit` has been resolved (E-203): it is the **FTL block stride in
# 512-byte sectors**, and it is **4096 sectors = 2 MiB (0x200000 bytes)**.
# Three independent routes agree — the loader's own OTP scan window
# (`OtpBlk 7fe/7ff` ⇒ 2048 FTL blocks), the capacity arithmetic, and the
# kernel's live `totalLogicBlkRaw 1902 × 2 MiB = 3804 MiB` matching the MTD
# span exactly. The two reads therefore land at **0xFFC00000** and
# **0xFFE00000** — the last 4 MiB of the 4 GiB chip, a region no dump has
# ever covered.
#
# The other seven candidates are kept because they cost 512 bytes each and
# because `unit` is a *derived* value: if the live read contradicts it, the
# fallbacks are already on disk.
CANDIDATES = [
    ("u2m", 0x7FE000, 0xFFC00000),    # <- the resolved one: FTL block 0x7FE
    ("u2m-b", 0x7FF000, 0xFFE00000),  # <- FTL block 0x7FF (the second read)
    ("u1m", 0x3FF000, 0x7FE00000),
    ("u256k", 0xFFC00, 0x1FF80000),
    ("u64k", 0x3FF00, 0x07FE0000),
    ("u16k", 0xFFC0, 0x01FF8000),
    ("u8k", 0x7FE0, 0x00FFC000),      # ruled out: kernel, erased
    ("u4k", 0x3FF0, 0x007FE000),      # ruled out: misc, erased
    ("u2k", 0x1FF8, 0x003FF000),
    ("u512", 0x7FE, 0x000FFC00),
]

# The chip tail: from the resolved first read to the end of the 4 GiB chip.
# 0x7FE000 + 8448 sectors = 0x810000 sectors = the end of the chip.
CHIP_TAIL_SECTOR = 0x7FE000
CHIP_TAIL_SECTORS = 8448             # 4 MiB

# The loader/IDB area: never read before, and it holds the Rockchip
# IDB/SysData pair plus the parameter block.
LOADER_AREA_SECTOR = 0
LOADER_AREA_SECTORS = 8192          # 4 MiB


def run_read(sector: int, count: int) -> bytes:
    """One `rkflashtool r` — a read, and nothing else."""
    cmd = [RKFLASHTOOL, "r", str(sector), str(count)]
    proc = subprocess.run(cmd, capture_output=True, timeout=180)
    if proc.returncode != 0:
        raise RuntimeError(
            f"{' '.join(cmd)} failed rc={proc.returncode}: "
            f"{proc.stderr.decode('latin-1', 'replace')[:200]}"
        )
    return proc.stdout


def describe(blob: bytes) -> dict:
    """The kernel's rule, applied to one blob."""
    verdict = validate_lut(blob)
    out: dict = {
        "length": len(blob),
        "size_field": verdict.get("size_field"),
        "magic_at_1c": verdict.get("magic_at_1c"),
        "magic_at_8": verdict.get("magic_at_8"),
        "ok": verdict.get("ok"),
        "why": verdict.get("why"),
    }
    if len(blob) >= 4:
        out["first_u32_hex"] = f"0x{struct.unpack_from('<I', blob, 0)[0]:08x}"
    # The checksum uses the DECIMAL indices 13/15/17.
    if len(blob) >= 18:
        out["header_checksum"] = (
            100 * blob[13] + 10 * blob[15] + blob[17]
        )
    # A tag anywhere in the blob — the loader's `wav =` print is the first u32,
    # so the tag may sit further in.
    for tag in (b"Einks", b"OED"):
        at = blob.find(tag)
        if at >= 0:
            out.setdefault("tags", {})[tag.decode()] = at
    return out


def main(argv: list[str]) -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--wait", type=float, default=120.0,
                    help="seconds to wait for the device to enumerate")
    ap.add_argument("--out", type=Path,
                    default=REPO / "research" / "device" / "rkflashtool")
    ap.add_argument("--skip-loader-area", action="store_true")
    args = ap.parse_args(argv)

    # Wait for the loader to enumerate.
    deadline = time.time() + args.wait
    ready = False
    while time.time() < deadline:
        try:
            version = subprocess.run([RKFLASHTOOL, "v"], capture_output=True, timeout=20)
            if version.returncode == 0:
                ready = True
                break
        except (OSError, subprocess.SubprocessError):
            pass
        time.sleep(2.0)
    if not ready:
        print("the device did not enumerate as a Rockchip loader", file=sys.stderr)
        return 1

    args.out.mkdir(parents=True, exist_ok=True)
    report: dict = {"at": time.strftime("%Y-%m-%dT%H:%M:%S%z"), "probes": []}

    for name, sector, byte_offset in CANDIDATES:
        entry: dict = {"name": name, "sector": sector, "byte_offset": byte_offset}
        try:
            blob = run_read(sector, 1)
        except (RuntimeError, subprocess.SubprocessError) as exc:
            entry["error"] = str(exc)
            report["probes"].append(entry)
            print(json.dumps(entry), flush=True)
            continue
        path = args.out / f"probe-{name}.bin"
        path.write_bytes(blob)
        entry.update(describe(blob))
        entry["file"] = str(path.relative_to(REPO))
        report["probes"].append(entry)
        print(json.dumps(entry), flush=True)

    if not args.skip_loader_area:
        entry = {"name": "chip-tail", "sector": CHIP_TAIL_SECTOR,
                 "sectors": CHIP_TAIL_SECTORS}
        try:
            blob = run_read(CHIP_TAIL_SECTOR, CHIP_TAIL_SECTORS)
            path = args.out / "probe-chip-tail.bin"
            path.write_bytes(blob)
            entry.update(describe(blob))
            entry["file"] = str(path.relative_to(REPO))
            # The tail is big; look for the tag anywhere in it.
            for tag in (b"Einks", b"OED"):
                at = blob.find(tag)
                if at >= 0:
                    entry.setdefault("tags", {})[tag.decode()] = at
            # The loader prints the first u32 of FTL block 0x7FE as
            # `wav = %x` prints HEX: "9714" is 0x9714 = 38 676 bytes.
            first = struct.unpack_from("<I", blob, 0)[0] if len(blob) >= 4 else None
            entry["first_u32"] = first
            entry["matches_live_wav_value"] = first == 0x9714
        except (RuntimeError, subprocess.SubprocessError) as exc:
            entry["error"] = str(exc)
        report["chip_tail"] = entry
        print(json.dumps(entry), flush=True)

    hits = [p for p in report["probes"] if p.get("ok")]
    report["hits"] = [p["name"] for p in hits]
    out_path = args.out / "waveform-probe-report.json"
    out_path.write_text(json.dumps(report, indent=2, ensure_ascii=False) + "\n")
    print(f"\n=== {len(hits)} container hit(s): {report['hits']}")
    print(f"=== report: {out_path.relative_to(REPO)}")
    return 0 if hits else 1


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
