#!/usr/bin/env python3
"""Derive which waveform table each refresh mode reads — from the kernel itself.

The driver reaches the waveform through **two** dispatch tables, and the mode
id touches neither of them directly:

1. the mode id picks a block in the 13-entry jump table at `0xC05A21E4`
   (`ldrls pc, [pc, r3, lsl #2]` @`0xC05A21DC`); the block supplies the
   **LUT slot** `r1` (`mov r1, #imm`);
2. the slot picks one of six copies of the selection code
   (`sub r6, r6, #1` @`0xC05A08B0`, then `cmp r6, #5` /
   `ldrls pc, [pc, r6, lsl #2]` @`0xC05A08CC`); each copy carries its own
   temperature-band table (`ldrb lr, [ip, #imm]`).

This tool replays both dispatches under Unicorn and prints the resulting
mode → table mapping, so the claim can be re-checked instead of trusted.

**Why this matters:** an earlier reading of the same code treated the *copy
index* as the *mode id* and published a mapping that was wrong for every mode
but one. The mistake survived because the container happens to carry the same
temperature boundaries in all five tables, so the wrong table still produced
plausible-looking phase counts.

Usage:
    tools/kernel-recover/derive_lut_paths.py [kernel_0.Image]
"""
from __future__ import annotations

import os
import struct
import sys

import unicorn
from unicorn.arm_const import UC_ARM_REG_PC, UC_ARM_REG_R6

BASE = 0xC0408000
MODE_JUMP_TABLE = 0xC05A21E4      # 13 entries: mode id -> block
SLOT_DISPATCH = 0xC05A08CC        # cmp r6,#5 ; ldrls pc,[pc,r6,lsl #2]
LDRB_LR_IP = 0xE5DCE000           # "ldrb lr, [ip, #imm]"

# The five distinct temperature-band tables in the container.
PATHS = {0x91: "Mode1", 0xD1: "Mode2", 0x151: "Mode3", 0x191: "Mode4", 0x111: "Default"}
# The vendor's names for the 13 modes (Rockchip's `panel_refresh_mode`).
VENDOR = {
    0: "EPD_AUTO", 1: "EPD_OVERLAY", 2: "EPD_FULL_GC16", 3: "EPD_FULL_GL16",
    4: "EPD_FULL_GLR16", 5: "EPD_FULL_GLD16", 6: "EPD_FULL_GCC16",
    7: "EPD_PART_GC16", 8: "EPD_PART_GL16", 9: "EPD_PART_GLR16",
    10: "EPD_PART_GLD16", 11: "EPD_PART_GCC16", 12: "EPD_A2",
}


def main(argv: list[str]) -> int:
    image_path = argv[0] if argv else "/tmp/texet-work/kernel_0.Image"
    if not os.path.exists(image_path):
        print(f"kernel image not found: {image_path}\n"
              "run: python3 tools/kernel-recover/recover_kernel.py "
              "<firmware.img> /tmp/texet-work")
        return 2
    image = open(image_path, "rb").read()
    mu = unicorn.Uc(unicorn.UC_ARCH_ARM, unicorn.UC_MODE_ARM)
    mu.mem_map(BASE & ~0xFFF, (len(image) + 0xFFF) & ~0xFFF)
    mu.mem_write(BASE, image)

    def word(va: int) -> int:
        return struct.unpack_from("<I", image, va - BASE)[0]

    def slot_copy(r1: int) -> int:
        """Replay the slot dispatch: the copy that runs for this slot."""
        mu.reg_write(UC_ARM_REG_R6, (r1 - 1) & 0xFFFFFFFF)
        mu.reg_write(UC_ARM_REG_PC, SLOT_DISPATCH)
        mu.emu_start(SLOT_DISPATCH, SLOT_DISPATCH + 8, count=2)
        return mu.reg_read(UC_ARM_REG_PC)

    def band_base(copy: int) -> int | None:
        for k in range(0, 0x120, 4):
            w = word(copy + k)
            if (w & 0xFFFFF000) == LDRB_LR_IP:
                return w & 0xFFF
        return None

    def slot_of(block: int) -> int | None:
        for k in range(0, 0x18, 4):
            w = word(block + k)
            if (w & 0xFFFFF000) == 0xE3A01000:      # mov r1, #imm
                return w & 0xFFF
        return None

    print(f"{'mode':>4}  {'vendor':<15} {'slot r1':>7}  {'copy':>11}  "
          f"{'band table':>10}  path")
    mapping: dict[int, str] = {}
    for mode in range(13):
        block = word(MODE_JUMP_TABLE + 4 * mode)
        r1 = slot_of(block)
        copy = slot_copy(r1) if r1 is not None else 0
        base = band_base(copy) if copy else None
        path = PATHS.get(base, "?")
        mapping[mode] = path
        print(f"{mode:>4}  {VENDOR[mode]:<15} {r1 if r1 is not None else 0:>7}  "
              f"{copy:#11x}  {hex(base) if base else '-':>10}  {path}")

    print()
    for name in ("Mode1", "Mode2", "Mode3", "Mode4", "Default"):
        modes = [m for m, p in mapping.items() if p == name]
        print(f"  {name:<8} <- modes {modes}")

    print()
    print("Offset table (word base) = temp table base - 0x1D; its BYTE offset is")
    print("four times that (`ldr r2, [blob, (band + base) << 2]` @0xC05A0958).")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
