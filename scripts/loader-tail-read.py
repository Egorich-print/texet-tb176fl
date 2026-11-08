#!/usr/bin/env python3
"""Read the chip's last 4 MiB through the loader and look for the E-Ink
waveform container.

Why
---
The waveform container is not in any MTD partition: it lives in the NAND's
OTP/SysData block pair `0x7FE`/`0x7FF`, which the FTL keeps **outside** the
partition map (`E-203`). The loader is the only thing that can see it, and
the loader's own copy of it is the 512-byte header it prints as
`wav = 9714` — the **first u32 of the bytes it read** (`E-194`).

**The raw-offset read does not work with this loader** (`E-206`):
`rkflashtool r <offset> <nsectors>` returns no flash content for any offset
tried, while `r <partition-name>` returns the partition correctly. So the
tail has to be reached **through a partition that covers it**, and the only
candidate is `user` — the MTD line ends it with `-@0x0024c000`, "the rest of
the device".

This script therefore:

1. waits for the Rockchip loader to enumerate;
2. reads the `user` partition **once**, to a file, with a timeout far larger
   than the transfer needs — **an interrupted loader read wedges the loader**
   (`E-206`), and the only recovery is a power cycle of the book;
3. reports **where the partition ends**, because that is the answer to
   "does the loader's map reach the OTP pair?";
4. applies **the kernel's own rule** (`epd_lut_analying`) to the tail — the
   size field at `+0`, the vendor tag `Einks`/`OED` at `+0x1C`, the
   vendor CRC-32 at `+size`, and the header checksum — **without** requiring
   the `rkf:v` magic, because the kernel does not require it either
   (`E-202`/`research/device/LIVE-CONSOLE-FACTS.md` §6.4);
5. and looks for the **fingerprint**: a 512-byte-aligned word `0x000025F2`
   (the value the loader prints) with the tag 28 bytes further on.

Usage
-----
    scripts/loader-tail-read.py [--wait 120] [--partition user]
                                 [--out research/device/rkflashtool]

Safety
------
Read-only by construction. The only `rkflashtool` verbs used are **`v`** and
**`r`** — `w`, `j`, `P`, `e`, `M`, `B`, `b` stay forbidden, and the ID block
is never touched. Nothing is written to the device's flash.
"""

from __future__ import annotations

import argparse
import json
import struct
import subprocess
import sys
import time
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(REPO / "tools" / "kernel-recover"))
from validate_lut_blob import crc32_vendor  # noqa: E402

RKFLASHTOOL = "rkflashtool"

# The kernel's limits (epd_lut_analying): the size field must not exceed
# 0x40000, and the tag sits at +0x1C.
MAX_SIZE = 0x40000
TAG_OFFSET = 0x1C
HEADER_CHECKSUM = 5429

# The MTD line ends `user` with "-@0x0024c000" — the rest of the device.
USER_START_SECTOR = 0x24C000
# FTL block 0x7FE at a 2 MiB stride = byte 0xFFC00000 = sector 0x7FE000.
OTP_FIRST_SECTOR = 0x7FE000
OTP_SECOND_SECTOR = 0x7FF000
# The chip is 4 GiB = 8 388 608 sectors.
CHIP_SECTORS = 0x800000
# The tail worth keeping: from 256 sectors before the first OTP block to the
# end of the chip.
TAIL_FROM_SECTOR = OTP_FIRST_SECTOR - 0x100
TAIL_SECTORS = CHIP_SECTORS - TAIL_FROM_SECTOR
# The value the loader prints as `wav = 9714` — 0x25F2.
WAV_WORD = 0x25F2


def wait_for_loader(seconds: float) -> bool:
    """The loader's own answer is the readiness signal."""
    deadline = time.time() + seconds
    while time.time() < deadline:
        try:
            probe = subprocess.run([RKFLASHTOOL, "v"], capture_output=True, timeout=20)
            if probe.returncode == 0:
                return True
        except (OSError, subprocess.SubprocessError):
            pass
        time.sleep(2.0)
    return False


def read_partition(name: str, path: Path, timeout: float) -> int:
    """One `rkflashtool r <name>` — a read, and nothing else."""
    with path.open("wb") as out:
        proc = subprocess.run(
            [RKFLASHTOOL, "r", name],
            stdout=out,
            stderr=subprocess.PIPE,
            timeout=timeout,
        )
    if proc.returncode != 0:
        raise RuntimeError(
            f"rkflashtool r {name} failed rc={proc.returncode}: "
            f"{proc.stderr.decode('latin-1', 'replace')[-200:]}"
        )
    return path.stat().st_size


def kernel_rule(blob: bytes) -> dict:
    """The kernel's own rule, applied to one candidate container.

    `epd_lut_analying` checks the size field, the tag and the trailing
    CRC-32 — it does **not** check the `rkf:v` magic (only the SPI loader
    does), so neither does this.
    """
    out: dict = {"ok": False, "why": ""}
    if len(blob) < 0x24:
        out["why"] = "too short"
        return out
    size = struct.unpack_from("<I", blob, 0)[0]
    out["size_field"] = size
    out["magic_at_8"] = blob[8:13].decode("ascii", "replace")
    out["magic_at_1c"] = blob[0x1C:0x24].decode("ascii", "replace")
    if size > MAX_SIZE:
        out["why"] = f"size field {size:#x} exceeds the kernel limit {MAX_SIZE:#x}"
        return out
    if size < 0x24:
        out["why"] = f"size field {size:#x} is smaller than the header"
        return out
    tag = blob[TAG_OFFSET:]
    if tag[:5] != b"Einks" and tag[:3] != b"OED":
        out["why"] = f"no 'Einks'/'OED' at +{TAG_OFFSET:#x}"
        return out
    out["kind"] = "Einks" if tag[:5] == b"Einks" else "OED"
    checksum = 100 * blob[13] + 10 * blob[15] + blob[17]
    out["header_checksum"] = checksum
    out["header_checksum_ok"] = checksum == HEADER_CHECKSUM
    if len(blob) < size + 4:
        out["why"] = f"blob is shorter than size+4 ({size + 4} needed)"
        return out
    stored = struct.unpack_from("<I", blob, size)[0]
    computed = crc32_vendor(blob[:size])
    out["crc_stored"] = f"{stored:#010x}"
    out["crc_computed"] = f"{computed:#010x}"
    out["crc_ok"] = stored == computed
    out["ok"] = out["crc_ok"]
    out["why"] = ("size, tag and the trailing CRC-32 all agree with the kernel"
                  if out["ok"] else "the trailing CRC-32 does not match")
    return out


def scan_tail(tail: bytes, tail_sector: int) -> dict:
    """Every candidate in the tail: the kernel's rule and the fingerprint."""
    found: list[dict] = []
    fingerprint: list[dict] = []
    for offset in range(0, len(tail) - 0x24, 512):
        blob = tail[offset:]
        word = struct.unpack_from("<I", blob, 0)[0]
        if word == WAV_WORD:
            entry = {
                "sector": tail_sector + offset // 512,
                "byte_offset": 0xFFC00000 - 0x100 * 512 + offset,
                "verdict": kernel_rule(blob),
            }
            fingerprint.append(entry)
            if entry["verdict"]["ok"] or entry["verdict"]["kind" if "kind" in entry["verdict"] else "why"]:
                found.append(entry)
        # The tag on its own is worth a look even without the size field.
        if blob[TAG_OFFSET:TAG_OFFSET + 5] == b"Einks" or blob[TAG_OFFSET:TAG_OFFSET + 3] == b"OED":
            entry = {
                "sector": tail_sector + offset // 512,
                "byte_offset": 0xFFC00000 - 0x100 * 512 + offset,
                "verdict": kernel_rule(blob),
            }
            if entry not in found:
                found.append(entry)
    for tag in (b"Einks", b"OED"):
        at = tail.find(tag)
        if at >= 0:
            found.append({"tag_anywhere": tag.decode(), "offset_in_tail": at,
                          "sector": tail_sector + at // 512})
    return {"candidates": found, "fingerprint_hits": fingerprint}


def main(argv: list[str]) -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--wait", type=float, default=120.0,
                    help="seconds to wait for the loader to enumerate")
    ap.add_argument("--partition", default="user",
                    help="the partition to read (the loader's map, not MTD)")
    ap.add_argument("--timeout", type=float, default=3600.0,
                    help="seconds allowed for the read — never interrupt it")
    ap.add_argument("--out", type=Path,
                    default=REPO / "research" / "device" / "rkflashtool")
    ap.add_argument("--keep", type=Path, default=None,
                    help="where to keep the raw partition dump (default: a temp file)")
    args = ap.parse_args(argv)

    if not wait_for_loader(args.wait):
        print("the device did not enumerate as a Rockchip loader", file=sys.stderr)
        return 1

    args.out.mkdir(parents=True, exist_ok=True)
    keep = args.keep or (args.out / f"partition-{args.partition}-raw.bin")
    print(f"reading the loader's '{args.partition}' partition -> {keep} ...",
          flush=True)
    started = time.time()
    try:
        size = read_partition(args.partition, keep, args.timeout)
    except (RuntimeError, subprocess.SubprocessError) as exc:
        print(f"the read failed: {exc}", file=sys.stderr)
        return 1
    elapsed = time.time() - started

    report: dict = {
        "at": time.strftime("%Y-%m-%dT%H:%M:%S%z"),
        "partition": args.partition,
        "bytes": size,
        "seconds": round(elapsed, 1),
        "megabytes_per_second": round(size / max(elapsed, 1e-9) / 1e6, 2),
    }
    end_sector = USER_START_SECTOR + size // 512
    report["partition_start_sector"] = USER_START_SECTOR
    report["partition_end_sector"] = end_sector
    report["partition_end_byte"] = end_sector * 512
    report["covers_otp_pair"] = end_sector > OTP_SECOND_SECTOR
    report["covers_first_otp_block"] = end_sector > OTP_FIRST_SECTOR
    report["chip_sectors"] = CHIP_SECTORS
    report["reaches_chip_end"] = end_sector >= CHIP_SECTORS

    # The tail: the last 4.125 MiB of the chip, as far as the dump reaches.
    with keep.open("rb") as fh:
        fh.seek(max(0, size - TAIL_SECTORS * 512))
        tail = fh.read(TAIL_SECTORS * 512)
    tail_sector = max(USER_START_SECTOR, end_sector - len(tail) // 512)
    report["tail_bytes"] = len(tail)
    report["tail_first_sector"] = tail_sector
    report["scan"] = scan_tail(tail, tail_sector)

    out_path = args.out / "loader-tail-report.json"
    out_path.write_text(json.dumps(report, indent=2, ensure_ascii=False) + "\n")
    print(json.dumps({k: v for k, v in report.items() if k != "scan"},
                     indent=2, ensure_ascii=False))
    print(f"\n=== candidates: {len(report['scan']['candidates'])}")
    print(f"=== fingerprint hits: {len(report['scan']['fingerprint_hits'])}")
    print(f"=== report: {out_path.relative_to(REPO)}")
    return 0 if report["scan"]["candidates"] else 1


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
