#!/usr/bin/env python3
"""Re-derive the vendor LUT header checksum constant from the raw kernel bytes.

The `rkf:v...` version header carries a decimal checksum. The factory EBC
driver computes it as::

    100*A + 10*B + (checksum_byte - K) == 0x65        ('e')

where ``K`` is a constant baked into two ``sub`` instructions in
``epd_lut_from_spi_init``. This tool extracts ``K`` *from the instruction
encodings* — it does not trust a disassembler's rendering of the immediate and
does not trust any value quoted in prose.

Usage:
    derive_lut_checksum.py <kernel_0.Image> [System.map]

The kernel Image is produced by ``recover_kernel.py``.
"""

from __future__ import annotations

import struct
import sys

BASE_VA = 0xC0408000  # the kernel Image's load address (from the RKFW cmdline)

# Virtual addresses of the two `sub r3, r3, #imm` instructions, from the
# disassembly of `epd_lut_from_spi_init`.
SUB_SITES = (0xC05A110C, 0xC05A1114)


def ror32(value: int, amount: int) -> int:
    amount &= 31
    if amount == 0:
        return value & 0xFFFFFFFF
    return ((value >> amount) | (value << (32 - amount))) & 0xFFFFFFFF


def decode_arm_sub_immediate(word: int) -> tuple[int, str]:
    """Decode an A32 ``SUB (immediate)`` and return (value, explanation).

    A32 data-processing (immediate) encoding::

        cond 001 0001 S Rn Rd opc imm12 rotate_imm

    with ``opc = 0b01`` for SUB. The 12-bit immediate field is
    ``rotate_imm:imm8`` and the value is ``imm8 ROR (2 * rotate_imm)`` when
    the rotation form applies.
    """
    # A32 data-processing (immediate):
    #   cond 00 1 opcode(4) S Rn(4) Rd(4) imm12
    # with opcode 0b0010 = SUB (S=0) and 0b0011 = SUBS (S=1).
    cond = (word >> 28) & 0xF
    if cond != 0xE:
        raise ValueError(f"expected an unconditional instruction, got cond={cond:#x}")
    if ((word >> 26) & 0x3) != 0 or ((word >> 25) & 0x1) != 1:
        raise ValueError(f"not a data-processing (immediate) encoding: {word:#010x}")
    opcode = (word >> 21) & 0xF
    if opcode not in (0b0010, 0b0011):
        raise ValueError(f"not SUB/SUBS (opcode={opcode:#06b}): {word:#010x}")
    rn = (word >> 16) & 0xF
    rd = (word >> 12) & 0xF
    if (rn, rd) != (3, 3):
        raise ValueError(f"expected `sub r3, r3, #imm`, got rn={rn} rd={rd}")

    imm12 = word & 0xFFF
    rotate_imm = (imm12 >> 8) & 0xF
    imm8 = imm12 & 0xFF
    value = ror32(imm8, 2 * rotate_imm)
    text = (
        f"word {word:#010x}: opcode={'SUBS' if opcode == 0b0011 else 'SUB'}, "
        f"imm12 field {imm12:#05x} -> rotate_imm={rotate_imm}, "
        f"imm8={imm8:#04x} -> {imm8:#04x} ROR {2 * rotate_imm} = {value:#x}"
    )
    return value, text


def main() -> int:
    if len(sys.argv) < 2:
        print(__doc__)
        return 2
    data = open(sys.argv[1], "rb").read()

    print("=== re-derivation of the LUT header checksum constant ===")
    total = 0
    for va in SUB_SITES:
        off = va - BASE_VA
        word = struct.unpack_from("<I", data, off)[0]
        raw = data[off:off + 4]
        try:
            value, text = decode_arm_sub_immediate(word)
        except ValueError as exc:
            print(f"  VA {va:#010x}: {exc}")
            return 1
        print(f"  VA {va:#010x} (file off {off:#x}) bytes {raw.hex()}")
        print(f"    {text}")
        total += value

    print()
    print(f"  K = 0x{total:x}  ({total})")
    print()
    print("  The driver therefore checks:")
    print("      100*A + 10*B + (checksum_byte - K) == 0x65      ('e')")
    print("  where A and B are the two version digits and checksum_byte is")
    print("  the byte at the checksum position of the 'rkf:v...' header.")
    print()
    print(f"  K = {total} = 0x{total:x}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
