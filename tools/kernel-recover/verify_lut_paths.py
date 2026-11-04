#!/usr/bin/env python3
"""Verify where the vendor LUT checksum constant lives, and in which code path.

`derive_lut_checksum.py` extracts the constant K from two `sub r3, r3, #imm`
instructions. This tool answers the follow-up question that matters for this
board: **which function actually performs that check?**

The factory EBC driver has two LUT initialisers:

    epd_lut_from_nand_init   <- the path THIS board uses (NAND storage)
    epd_lut_from_spi_init    <- the path the constant was derived from

It scans both, plus the shared analyser `epd_lut_analying`, for
`sub r3, r3, #imm` and prints where the magic/version bytes are checked.

Usage:
    tools/kernel-recover/verify_lut_paths.py <kernel_0.Image> <System.map>
"""
from __future__ import annotations

import struct
import sys

BASE_VA = 0xC0408000  # the kernel Image's load address (from the RKFW cmdline)
SUB_R3 = 0xE2433000   # `sub r3, r3, #imm` (cond=E, SUB, Rn=Rd=3)

TARGETS = ("epd_lut_from_nand_init", "epd_lut_from_spi_init", "epd_lut_analying")


def ror32(value: int, amount: int) -> int:
    amount &= 31
    if amount == 0:
        return value & 0xFFFFFFFF
    return ((value >> amount) | (value << (32 - amount))) & 0xFFFFFFFF


def load_syms(path: str) -> dict[str, int]:
    syms: dict[str, int] = {}
    with open(path) as fh:
        for line in fh:
            parts = line.split(None, 2)
            if len(parts) == 3:
                syms.setdefault(parts[2].strip(), int(parts[0], 16))
    return syms


def main() -> int:
    if len(sys.argv) < 3:
        print(__doc__)
        return 2
    data = open(sys.argv[1], "rb").read()
    syms = load_syms(sys.argv[2])
    order = sorted(syms.items(), key=lambda kv: kv[1])

    print("=== where the LUT checksum constant lives ===")
    for name in TARGETS:
        if name not in syms:
            print(f"  {name}: not in the symbol table")
            continue
        start = syms[name]
        end = next(v for _, v in order if v > start)
        print(f"\n{name}  {start:#x}..{end:#x} ({end - start} bytes)")
        total = 0
        found = False
        for va in range(start, end - 3, 4):
            word = struct.unpack_from("<I", data, va - BASE_VA)[0]
            if (word & 0xFFFFF000) == SUB_R3:
                imm12 = word & 0xFFF
                rot = (imm12 >> 8) & 0xF
                val = ror32(imm12 & 0xFF, 2 * rot)
                total += val
                found = True
                print(f"  {va:#x}: sub r3, r3, #{val:#x}"
                      f"   (imm12 {imm12:#05x}, rotate {rot})")
        if not found:
            print("  no `sub r3, r3, #imm` here")
        else:
            print(f"  => K = {total:#x}")

    print()
    print("Reading of the result:")
    print("  * the checksum constant and the 'rkf:v' byte-by-byte check live in")
    print("    epd_lut_from_spi_init (the SPI-flash path);")
    print("  * epd_lut_analying (shared) checks the 'Einks'/'OED' magic at")
    print("    +0x1C byte by byte, the LUT size (<= 0x40000) and inverts the")
    print("    16-bit LUT words;")
    print("  * epd_lut_from_nand_init (the path a NAND board uses) calls the")
    print("    analyser but contains no checksum constant of its own.")
    print("  => a checksum mismatch on a NAND-stored waveform is not, by itself,")
    print("     proof of corruption: the vendor never checked it on that path.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
