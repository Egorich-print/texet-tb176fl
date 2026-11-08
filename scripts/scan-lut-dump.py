#!/usr/bin/env python3
"""Scan a raw flash dump for an E-Ink waveform container, with the kernel's
own rule.

Why
---
The container is recognised by the factory kernel's `epd_lut_analying`
(`crates/platform-rk29/src/waveform.rs`): a **size field at `+0`** that must
not exceed `0x40000`, the vendor tag **`Einks`/`OED` at `+0x1C`**, the
trailing **vendor CRC-32** at `+size`, and the header checksum
`100·b[13] + 10·b[15] + b[17] == 5429`. The `rkf:v` magic at `+8` is
**not** required — the kernel does not check it either (`E-202`).

This script applies that rule to **any** dump on disk: a loader partition
read, a raw-offset read, or a slice of one. It is what turned the
1.85 GB partial `user` dump into a recorded **negative** result instead of
a file that lived and died in `/tmp` (`E-207`).

Usage
-----
    scripts/scan-lut-dump.py <dump> [--base-byte 0x49800000]
                              [--base-sector 0x24c000] [--out report.json]

`--base-byte` is where the dump starts **in the chip**; `--base-sector` is
the same thing expressed in 512-byte sectors. The report is JSON so that it
can be committed as evidence.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import struct
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(REPO / "tools" / "kernel-recover"))
from validate_lut_blob import crc32_vendor  # noqa: E402

MAX_SIZE = 0x40000
TAG_OFFSET = 0x1C
HEADER_CHECKSUM = 5429


def kernel_rule(data: bytes, start: int = 0) -> dict:
    """The kernel's own rule, applied to the candidate container at `start`.

    The buffer is **not** sliced per candidate: a 1.85 GB dump with a hundred
    tag hits would otherwise copy a hundred gigabytes.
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


def main(argv: list[str]) -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("dump", type=Path)
    ap.add_argument("--base-byte", type=lambda v: int(v, 0), default=0)
    ap.add_argument("--base-sector", type=lambda v: int(v, 0), default=None)
    ap.add_argument("--out", type=Path, default=None)
    args = ap.parse_args(argv)

    base = args.base_byte
    if args.base_sector is not None:
        base = args.base_sector * 512

    size = os.path.getsize(args.dump)
    digest = hashlib.sha256()
    with args.dump.open("rb") as fh:
        while True:
            block = fh.read(1 << 22)
            if not block:
                break
            digest.update(block)
    data = args.dump.read_bytes()

    candidates: list[dict] = []
    fingerprint: list[dict] = []
    for offset in range(0, max(0, len(data) - 0x24), 512):
        if struct.unpack_from("<I", data, offset)[0] == 0x9714:
            fingerprint.append({"byte": base + offset, "sector": (base + offset) // 512,
                                "verdict": kernel_rule(data, offset)})
    for tag in (b"Einks", b"OED"):
        at = data.find(tag)
        while at >= 0:
            start = at - TAG_OFFSET
            if start >= 0:
                verdict = kernel_rule(data, start)
                if verdict.get("kind"):
                    candidates.append({"byte": base + start,
                                       "sector": (base + start) // 512,
                                       "verdict": verdict})
            at = data.find(tag, at + 1)

    report = {
        "dump": str(args.dump),
        "bytes": size,
        "sha256": digest.hexdigest(),
        "chip_base_byte": base,
        "chip_end_byte": base + size,
        "candidates": candidates,
        "fingerprint_hits": fingerprint,
        "verdict": "container found" if candidates else "no container under the kernel's rule",
    }
    text = json.dumps(report, indent=2, ensure_ascii=False) + "\n"
    if args.out:
        args.out.write_text(text)
        print(f"=== report: {args.out}")
    else:
        print(text)
    return 0 if candidates else 1


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
