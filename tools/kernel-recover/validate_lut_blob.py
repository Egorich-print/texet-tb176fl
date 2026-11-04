#!/usr/bin/env python3
"""Validate a vendor E-Ink waveform blob against the kernel's own rules.

Everything here is derived from the factory kernel's disassembly (see
`research/eink/VENDOR-LUT-CODEC.md` for the citations):

* `epd_lut_analying` @ `0xC05A0E30`
  * `ldr r3, [r6]`      -> `size` = u32 at blob+0
  * `cmp r3, #0x40000`  -> the blob may not exceed 256 KiB
  * `ldr r5, [r0, r3]`  -> the stored CRC-32 sits at blob+size
  * `bl crc_32`         -> computed over blob[0:size]
  * `cmp r5, r0`        -> stored must equal computed
  * `ldrb r2, [r6,#0x1c]` -> the magic lives at blob+0x1C: `Einks` or `OED`
* `crc_32` @ `0xC05A0648`
  * table-driven, MSB-first, polynomial `0x04C10DB7` (pool @ `0xC05A06DC`; the
    pool bytes are `b7 0d c1 04` - read them as a little-endian u32),
    **init 0** (`mov r0, #0`), **no final XOR** (`pop {...,pc}`).

Note that the decimal checksum (`100·A + 10·B + (C − 0x14D0) == 0x65`) is
*not* part of this: it lives in `epd_lut_from_spi_init` only. The CRC-32
above, however, is checked on **both** paths - including the NAND one this
board uses.

Usage:
    tools/kernel-recover/validate_lut_blob.py <blob> [<blob> ...]
    tools/kernel-recover/validate_lut_blob.py --scan <file>   # hunt inside
"""
from __future__ import annotations

import struct
import sys

POLY = 0x04C10DB7
MAX_SIZE = 0x40000
MAGIC_FILE = b"rkf:v"          # at blob+8
MAGIC_EINKS = b"Einks"        # at blob+0x1C
MAGIC_OED = b"OED"            # at blob+0x1C


def _table() -> list[int]:
    table = []
    for i in range(256):
        v = i << 24
        for _ in range(8):
            if v & 0x80000000:
                v = ((v << 1) ^ POLY) & 0xFFFFFFFF
            else:
                v = (v << 1) & 0xFFFFFFFF
        table.append(v)
    return table


_TABLE = _table()


def crc32_vendor(data: bytes) -> int:
    """The kernel's crc_32(): MSB-first, poly 0x04C10DB7, init 0, no final XOR."""
    crc = 0
    for byte in data:
        crc = (_TABLE[(byte ^ (crc >> 24)) & 0xFF] ^ (crc << 8)) & 0xFFFFFFFF
    return crc


def validate(blob: bytes) -> dict:
    """Check one blob; returns a verdict dict (never raises)."""
    out: dict = {"length": len(blob), "ok": False, "why": ""}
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
    if blob[8:13] != MAGIC_FILE:
        out["why"] = f"no 'rkf:v' at +8 (found {out['magic_at_8']!r})"
        return out
    magic = blob[0x1C:]
    if magic[:5] != MAGIC_EINKS and magic[:3] != MAGIC_OED:
        out["why"] = f"no 'Einks'/'OED' at +0x1C (found {out['magic_at_1c']!r})"
        return out
    out["kind"] = "Einks" if magic[:5] == MAGIC_EINKS else "OED"
    if len(blob) < size + 4:
        out["why"] = (f"blob is shorter than size+4 ({size + 4} bytes needed, "
                      f"{len(blob)} present)")
        return out
    stored = struct.unpack_from("<I", blob, size)[0]
    computed = crc32_vendor(blob[:size])
    out["crc_stored"] = f"{stored:#010x}"
    out["crc_computed"] = f"{computed:#010x}"
    if stored != computed:
        out["why"] = "the trailing CRC-32 does not match"
        return out
    out["ok"] = True
    out["why"] = "size, magic and the trailing CRC-32 all agree with the kernel"
    return out


def scan(data: bytes) -> list[tuple[int, dict]]:
    """Find every 'rkf:v' in `data` and validate the blob that starts 8 before it."""
    hits = []
    start = 0
    while True:
        idx = data.find(MAGIC_FILE, start)
        if idx < 0:
            break
        start = idx + 1
        base = max(0, idx - 8)
        verdict = validate(data[base:base + MAX_SIZE + 8])
        verdict["offset"] = base
        hits.append((base, verdict))
    return hits


def main(argv: list[str]) -> int:
    if not argv:
        print(__doc__)
        return 2
    if argv[0] == "--scan":
        data = open(argv[1], "rb").read()
        hits = scan(data)
        if not hits:
            print(f"{argv[1]}: no 'rkf:v' found")
            return 1
        for off, verdict in hits:
            status = "OK " if verdict["ok"] else "BAD"
            print(f"{status} {argv[1]}+{off:#x}  {verdict['why']}")
            if verdict["ok"]:
                print(f"     size={verdict['size_field']:#x} kind={verdict['kind']} "
                      f"crc={verdict['crc_stored']}")
        return 0 if any(v["ok"] for _, v in hits) else 1
    for path in argv:
        verdict = validate(open(path, "rb").read())
        status = "OK " if verdict["ok"] else "BAD"
        print(f"{status} {path}  {verdict['why']}")
        if verdict["ok"]:
            print(f"     size={verdict['size_field']:#x} kind={verdict['kind']} "
                  f"crc={verdict['crc_stored']}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
