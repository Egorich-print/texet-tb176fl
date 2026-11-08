#!/usr/bin/env python3
"""Verify what the loader actually stages into the EBC window (0x6BE00000).

Why
---
The factory kernel parses the E-Ink waveform out of the RAM window the loader
stages for it (`E-190`, `E-202`), and the container was recovered from the NAND
side (`E-209`).  The open question was what the window holds **at run time**:
`E-194` read the loader's `WAV_ADDR` handler as two 512-byte reads, which
cannot be the whole 38 676-byte container — yet the live boot prints **no**
`=========lut error==========`, so the kernel's CRC over the container must
pass, so the window must hold a complete container.

This script settles it by comparison: it reads the window out of the loader's
own SDRAM (`rkflashtool m <addr> 512`, the only size the tool accepts) and
compares every block against the container recovered from the NAND.

Read-only by construction: the verbs are `v` and `m` only.  Nothing is
written to the device and no flash command is used.

Usage
-----
    scripts/loader-window-verify.py [--container PATH] [--base 0x6be00000]
                                    [--offsets 0,0x200,...] [--wait 60]
                                    [--out research/device/rkflashtool/live-YYYYMMDD]
"""

from __future__ import annotations

import argparse
import hashlib
import json
import struct
import subprocess
import sys
import time
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent

RKFLASHTOOL = "rkflashtool"
DEFAULT_OFFSETS = "0,0x200,0x400,0x2000,0x8000,0x9000,0x9600,0x9800"


def run(argv: list[str], timeout: float) -> dict:
    started = time.time()
    try:
        proc = subprocess.run(argv, capture_output=True, timeout=timeout)
    except subprocess.TimeoutExpired:
        return {"argv": argv, "rc": "timeout", "seconds": round(time.time() - started, 1)}
    except OSError as exc:
        return {"argv": argv, "rc": "error", "error": str(exc)}
    out = proc.stdout
    return {
        "argv": argv,
        "rc": proc.returncode,
        "seconds": round(time.time() - started, 2),
        "bytes": len(out),
        "sha256": hashlib.sha256(out).hexdigest(),
        "stderr": proc.stderr.decode("latin-1", "replace").strip().splitlines()[-2:],
        "_data": out,
    }


def wait_for_loader(seconds: float) -> bool:
    deadline = time.time() + seconds
    while time.time() < deadline:
        probe = run([RKFLASHTOOL, "v"], 25.0)
        if probe.get("rc") == 0:
            return True
        time.sleep(2.0)
    return False


def main(argv: list[str]) -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--container", type=Path,
                    default=REPO / "research/eink/artifacts/waveform-tb176fl-board.rkf",
                    help="the container recovered from the NAND (E-209)")
    ap.add_argument("--base", type=lambda v: int(v, 0), default=0x6BE00000)
    ap.add_argument("--offsets", default=DEFAULT_OFFSETS,
                    help="comma-separated offsets inside the window to compare")
    ap.add_argument("--copy-offset", type=lambda v: int(v, 0), default=0x40000,
                    help="where the second copy of the block sits in the window")
    ap.add_argument("--idb", type=Path, default=None,
                    help="the ID block's data stream (spare stripped) to compare "
                         "the bytes past the container against")
    ap.add_argument("--wait", type=float, default=60.0)
    ap.add_argument("--out", type=Path, default=None)
    args = ap.parse_args(argv)

    blob = args.container.read_bytes()
    size = struct.unpack_from("<I", blob, 0)[0]
    out_dir = args.out or (REPO / "research/device/rkflashtool" /
                            ("live-" + time.strftime("%Y%m%d")))
    out_dir.mkdir(parents=True, exist_ok=True)

    if not wait_for_loader(args.wait):
        print("the device did not answer as a Rockchip loader", file=sys.stderr)
        return 1

    report: dict = {
        "at": time.strftime("%Y-%m-%dT%H:%M:%S%z"),
        "base": hex(args.base),
        "container": {
            "path": str(args.container.relative_to(REPO)) if args.container.is_relative_to(REPO)
                    else str(args.container),
            "bytes": len(blob),
            "size_field": size,
            "sha256": hashlib.sha256(blob).hexdigest(),
        },
        "reads": [],
    }

    idb = args.idb.read_bytes() if args.idb and args.idb.exists() else None

    def match_at(data: bytes, source: bytes, off: int) -> tuple[bool, int]:
        """Does `data` equal `source[off:off+len(data)]`? (and how much was there)"""
        if off < 0 or off >= len(source):
            return False, 0
        n = min(512, len(source) - off)
        return data[:n] == source[off:off + n], n

    all_match = True
    for text in args.offsets.split(","):
        text = text.strip()
        if not text:
            continue
        off = int(text, 0)
        addr = args.base + off
        entry = run([RKFLASHTOOL, "m", hex(addr), "512"], 40.0)
        data = entry.pop("_data", b"")
        # the window holds the block twice: at +0 and at +copy-offset
        at0, n0 = match_at(data, blob, off)
        at_copy, n_copy = match_at(data, blob, off - args.copy_offset)
        # the ID block's own bytes live at the same offset *inside the copy*,
        # so the second copy's window offset maps back by the copy offset
        at_idb, n_idb = (match_at(data, idb, off) if idb else (False, 0))
        if idb and not at_idb:
            at_idb, n_idb = match_at(data, idb, off - args.copy_offset)
        explained = at0 or at_copy or at_idb
        all_match &= explained
        entry.update({"offset": hex(off), "addr": hex(addr),
                      "matches_container_at_0": at0, "compared_at_0": n0,
                      "matches_container_at_copy": at_copy, "compared_at_copy": n_copy,
                      "matches_idb_block": at_idb, "compared_at_idb": n_idb,
                      "explained": explained,
                      "non_ff_bytes": sum(1 for b in data if b != 0xFF)})
        report["reads"].append(entry)
        print(json.dumps(entry), flush=True)

    report["all_blocks_match"] = all_match
    report["copy_offset"] = hex(args.copy_offset)
    report_path = out_dir / "ebc-window-verify.json"
    report_path.write_text(json.dumps(report, indent=2, ensure_ascii=False) + "\n")
    print(f"\n=== every compared block matches the container: {all_match}")
    print(f"=== report: {report_path}")
    return 0 if all_match else 1


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
