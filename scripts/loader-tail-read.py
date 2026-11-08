#!/usr/bin/env python3
"""Read the chip's tail through the loader's RAW read path and look for the
E-Ink waveform container.

Why
---
The waveform container is not in any MTD partition: it lives in the NAND's
OTP/SysData block pair `0x7FE`/`0x7FF` (`E-203`), the last two FTL blocks of
the 4 GiB chip — byte `0xFFC00000` and `0xFFE00000`, sector `0x7FE000` and
`0x7FF000`.

**What the first attempt got wrong, and why this script is different.**

* The **partition** read (`rkflashtool r user`) is a bad way in: the loader
  stalls in the middle of a long transfer (measured: 1 848 819 712 bytes,
  then the device stops sending and the host waits forever in
  `do_sync_bulk_transfer`). The tool always starts at the partition's first
  sector, so there is no way to resume.
* The **raw-offset** read (`rkflashtool r <offset> <nsectors>`) **does work**
  — proved by content, not by the tool's exit code: a raw read at sector
  `0x2000` returns exactly the `misc` partition's bytes (zeros) and a raw
  read at `0x4000` returns exactly the `kernel` partition's bytes (the
  `0,1,2,3,…` counter pattern the kernel partition really starts with).
  It is the **long** transfer that dies, not the offset path.
* ⇒ the tail is read **in chunks**, each chunk a separate `r` invocation,
  so no single transfer is long enough to stall the loader.

**The rule** applied to the tail is the **kernel's own** (`epd_lut_analying`):
the size field at `+0` (≤ `0x40000`), the vendor tag `Einks`/`OED` at
`+0x1C`, the trailing vendor CRC-32 at `+size`, and the header checksum
`100·b[13] + 10·b[15] + b[17] == 5429`. The `rkf:v` magic is **not**
required — the kernel does not check it either (`E-202`).

The **fingerprint** is checked too: the loader prints `wav = 9714` — the
**first u32 of the bytes it read** from block `0x7FE` (`E-194`). The print
is `%x`, so that is the **hexadecimal** word `0x00009714` = **38 676 bytes**,
not the decimal 9714. So a 512-byte-aligned word `0x00009714` at the block
start is the expected signature of the container's header.

Usage
-----
    scripts/loader-tail-read.py [--wait 120] [--first-sector 0x7F8000]
                                 [--sectors 0x8000] [--chunk-sectors 512]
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

MAX_SIZE = 0x40000
TAG_OFFSET = 0x1C
HEADER_CHECKSUM = 5429

# The chip is 4 GiB = 8 388 608 sectors of 512 bytes.
CHIP_SECTORS = 0x800000
# FTL block 0x7FE at the resolved 2 MiB stride = sector 0x7FE000 (E-203).
OTP_FIRST_SECTOR = 0x7FE000
OTP_SECOND_SECTOR = 0x7FF000
# The value the loader prints as `wav = 9714` — hex, so 0x9714 = 38 676 bytes.
WAV_WORD = 0x9714


def wait_for_loader(seconds: float) -> bool:
    """The loader's own answer is the readiness signal."""
    deadline = time.time() + seconds
    while time.time() < deadline:
        try:
            probe = subprocess.run([RKFLASHTOOL, "v"], capture_output=True, timeout=25)
            if probe.returncode == 0 and b"chip version" in probe.stdout:
                return True
        except (OSError, subprocess.SubprocessError):
            pass
        time.sleep(2.0)
    return False


def read_raw(sector: int, sectors: int) -> bytes:
    """One `rkflashtool r <offset> <nsectors>` — a read, and nothing else."""
    proc = subprocess.run(
        [RKFLASHTOOL, "r", str(sector), str(sectors)],
        capture_output=True,
        timeout=180,
    )
    if proc.returncode != 0:
        raise RuntimeError(
            f"rkflashtool r {sector} {sectors} failed rc={proc.returncode}: "
            f"{proc.stderr.decode('latin-1', 'replace')[-200:]}"
        )
    return proc.stdout


def kernel_rule(data: bytes, start: int = 0) -> dict:
    """The kernel's own rule, applied to the candidate container at `start`.

    The buffer is **not** sliced per candidate — a multi-megabyte buffer with
    many tag hits would otherwise copy the whole thing over and over.
    """
    out: dict = {"ok": False, "why": ""}
    if len(data) - start < 0x24:
        out["why"] = "too short"
        return out
    size = struct.unpack_from("<I", data, start)[0]
    out["size_field"] = size
    out["magic_at_8"] = data[start + 8:start + 13].decode("ascii", "replace")
    out["magic_at_1c"] = data[start + TAG_OFFSET:start + TAG_OFFSET + 8].decode("ascii", "replace")
    if size > MAX_SIZE:
        out["why"] = f"size field {size:#x} exceeds the kernel limit {MAX_SIZE:#x}"
        return out
    if size < 0x24:
        out["why"] = f"size field {size:#x} is smaller than the header"
        return out
    tag = data[start + TAG_OFFSET:start + TAG_OFFSET + 5]
    if tag[:5] != b"Einks" and tag[:3] != b"OED":
        out["why"] = f"no 'Einks'/'OED' at +{TAG_OFFSET:#x}"
        return out
    out["kind"] = "Einks" if tag[:5] == b"Einks" else "OED"
    checksum = 100 * data[start + 13] + 10 * data[start + 15] + data[start + 17]
    out["header_checksum"] = checksum
    out["header_checksum_ok"] = checksum == HEADER_CHECKSUM
    if len(data) - start < size + 4:
        out["why"] = f"blob is shorter than size+4 ({size + 4} needed)"
        return out
    stored = struct.unpack_from("<I", data, start + size)[0]
    computed = crc32_vendor(data[start:start + size])
    out["crc_stored"] = f"{stored:#010x}"
    out["crc_computed"] = f"{computed:#010x}"
    out["crc_ok"] = stored == computed
    out["ok"] = out["crc_ok"]
    out["why"] = ("size, tag and the trailing CRC-32 all agree with the kernel"
                  if out["ok"] else "the trailing CRC-32 does not match")
    return out


def scan(buf: bytes, first_sector: int) -> dict:
    """The kernel's rule and the fingerprint, at every 512-byte boundary."""
    candidates: list[dict] = []
    fingerprint: list[dict] = []
    for offset in range(0, max(0, len(buf) - 0x24), 512):
        if struct.unpack_from("<I", buf, offset)[0] == WAV_WORD:
            entry = {"sector": first_sector + offset // 512,
                     "verdict": kernel_rule(buf, offset)}
            fingerprint.append(entry)
            if entry["verdict"].get("kind") or entry["verdict"]["ok"]:
                candidates.append(entry)
    for tag in (b"Einks", b"OED"):
        at = buf.find(tag)
        while at >= 0:
            start = at - TAG_OFFSET
            if start >= 0:
                verdict = kernel_rule(buf, start)
                if verdict.get("kind"):
                    candidates.append({"sector": first_sector + start // 512,
                                       "verdict": verdict})
            at = buf.find(tag, at + 1)
    return {"candidates": candidates, "fingerprint_hits": fingerprint}


def main(argv: list[str]) -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--wait", type=float, default=120.0,
                    help="seconds to wait for the loader to enumerate")
    ap.add_argument("--first-sector", type=lambda v: int(v, 0), default=0x7F8000,
                    help="first sector to read (default: the last 8 MiB)")
    ap.add_argument("--sectors", type=lambda v: int(v, 0), default=0x8000,
                    help="how many sectors to read (default: 0x8000 = 8 MiB)")
    ap.add_argument("--chunk-sectors", type=lambda v: int(v, 0), default=512,
                    help="sectors per rkflashtool invocation (default: 512 = 256 KiB)")
    ap.add_argument("--out", type=Path,
                    default=REPO / "research" / "device" / "rkflashtool")
    args = ap.parse_args(argv)

    if not wait_for_loader(args.wait):
        print("the device did not enumerate as a Rockchip loader", file=sys.stderr)
        return 1

    args.out.mkdir(parents=True, exist_ok=True)
    report: dict = {
        "at": time.strftime("%Y-%m-%dT%H:%M:%S%z"),
        "first_sector": args.first_sector,
        "sectors": args.sectors,
        "chunk_sectors": args.chunk_sectors,
        "chunks": [],
    }
    buf = bytearray()
    sector = args.first_sector
    end = args.first_sector + args.sectors
    while sector < end:
        count = min(args.chunk_sectors, end - sector)
        started = time.time()
        try:
            blob = read_raw(sector, count)
        except (RuntimeError, subprocess.SubprocessError) as exc:
            report["chunks"].append({"sector": sector, "count": count,
                                     "error": str(exc)})
            print(json.dumps(report["chunks"][-1]), flush=True)
            sector += count
            continue
        report["chunks"].append({
            "sector": sector, "count": count, "bytes": len(blob),
            "seconds": round(time.time() - started, 2),
        })
        print(json.dumps(report["chunks"][-1]), flush=True)
        buf.extend(blob)
        sector += count
        if len(blob) < count * 512:
            report.setdefault("short_reads", []).append(sector - count)

    report["bytes_read"] = len(buf)
    report["scan"] = scan(bytes(buf), args.first_sector)
    report["otp_first_sector"] = OTP_FIRST_SECTOR
    report["otp_second_sector"] = OTP_SECOND_SECTOR

    out_path = args.out / "loader-tail-report.json"
    out_path.write_text(json.dumps(report, indent=2, ensure_ascii=False) + "\n")
    print(json.dumps({k: v for k, v in report.items() if k not in ("chunks", "scan")},
                     indent=2, ensure_ascii=False))
    print(f"\n=== candidates: {len(report['scan']['candidates'])}")
    print(f"=== fingerprint hits: {len(report['scan']['fingerprint_hits'])}")
    print(f"=== report: {out_path.relative_to(REPO)}")
    return 0 if report["scan"]["candidates"] else 1


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
