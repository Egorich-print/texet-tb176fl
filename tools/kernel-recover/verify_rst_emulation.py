#!/usr/bin/env python3
"""Verify the waveform expansion against the kernel's own `rst_format_change`.

The driver expands a decoded record into the final LUT buffer with
`rst_format_change` @`0xC05A06E0`:

    rst_format_change(r0 = {count, intermediate_ptr}, r1 = {?, out_ptr})

For every group of 16 phases it reads one u32 from the intermediate, splits it
into sixteen 2-bit fields (one per grey level) and broadcasts each field into
all sixteen 2-bit lanes of a word, writing 16 words (one per phase) per level
into a `[group][level][phase]` buffer of `count * 64` bytes.

This tool emulates that function - in emulated RAM, never on the device - and
compares its output with the Python expansion used by
`tools/kernel-recover/decode_waveform.py` (and mirrored in Rust by
`crates/platform-rk29/src/waveform.rs::expand_rst`).

Usage:
    tools/kernel-recover/verify_rst_emulation.py [kernel_0.Image] [blob]
"""
from __future__ import annotations

import hashlib
import os
import struct
import sys

import unicorn
from unicorn.arm_const import (UC_ARM_REG_LR, UC_ARM_REG_PC, UC_ARM_REG_R0,
                               UC_ARM_REG_R1, UC_ARM_REG_SP)

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import zip_ref  # noqa: E402
from validate_lut_blob import validate  # noqa: E402

BASE = 0xC0408000
RST_FORMAT_CHANGE = 0xC05A06E0
RET_MAGIC = 0xE0000000
STACK = 0xD0000000
SCRATCH = 0xD1000000
STRUCT_A = 0xD2000000   # {count, intermediate_ptr}
STRUCT_B = 0xD2000100   # {?, out_ptr}
INTERMEDIATE = 0xD2001000
OUTPUT = 0xD2010000


def expand_rst(intermediate: bytes, phases: int) -> bytes:
    """The Python twin of the Rust `expand_rst`."""
    groups = (phases + 15) // 16
    out = bytearray(phases * 64)
    for group in range(groups):
        word = struct.unpack_from("<I", intermediate, group * 4)[0]
        for level in range(16):
            v = (word >> (2 * level)) & 3
            lane = 0
            for shift in range(0, 32, 2):
                lane |= v << shift
            block = group * 1024 + level * 64
            for phase in range(16):
                off = block + phase * 4
                if off + 4 <= len(out):
                    out[off:off + 4] = struct.pack("<I", lane)
    return bytes(out)


def emulate(image: bytes, count: int, intermediate: bytes) -> bytes:
    mu = unicorn.Uc(unicorn.UC_ARCH_ARM, unicorn.UC_MODE_ARM)

    def map_pad(start: int, size: int) -> None:
        mu.mem_map(start & ~0xFFF, (size + 0xFFF) & ~0xFFF)

    map_pad(BASE, len(image))
    mu.mem_write(BASE, image)
    map_pad(STACK, 0x10000)
    map_pad(SCRATCH, 0x10000)
    map_pad(0xD2000000, 0x20000)   # the two structs, the intermediate, the output
    map_pad(RET_MAGIC, 0x1000)
    mu.mem_write(INTERMEDIATE, intermediate)
    mu.mem_write(STRUCT_A, struct.pack("<II", count, INTERMEDIATE))
    mu.mem_write(STRUCT_B, struct.pack("<II", 0, OUTPUT))
    mu.reg_write(UC_ARM_REG_SP, STACK + 0x8000)
    mu.reg_write(UC_ARM_REG_LR, RET_MAGIC)
    mu.reg_write(UC_ARM_REG_R0, STRUCT_A)
    mu.reg_write(UC_ARM_REG_R1, STRUCT_B)
    mu.reg_write(UC_ARM_REG_PC, RST_FORMAT_CHANGE)
    mu.emu_start(RST_FORMAT_CHANGE, RET_MAGIC, count=100_000_000)
    return bytes(mu.mem_read(OUTPUT, count * 64))


def main(argv: list[str]) -> int:
    image_path = argv[0] if len(argv) else "/tmp/texet-work/kernel_0.Image"
    blob_path = argv[1] if len(argv) > 1 else "/tmp/waveform.rkf"
    if not os.path.exists(image_path):
        print(f"kernel image not found: {image_path}")
        return 2
    if not os.path.exists(blob_path):
        print(f"blob not found: {blob_path}")
        return 2
    image = open(image_path, "rb").read()
    blob = open(blob_path, "rb").read()
    verdict = validate(blob)
    if not verdict["ok"]:
        print(f"blob rejected by the kernel's rules: {verdict['why']}")
        return 1

    seeds = (0xAA55AA55, 0x55AA55AA)
    raw = [struct.unpack_from("<I", blob, 0x6D0 + 4 * i)[0] for i in range(256)]
    weights = [raw[i] ^ seeds[i & 1] for i in range(256)]
    tree = zip_ref.zip_init(weights)

    # the mode-1 record for 20 °C: band 6 → offset 0xB24 in this blob
    offset = 0xB24
    phases = blob[offset]
    out_len = (phases + 3) // 4
    intermediate = zip_ref.zip_decode(blob[offset + 4:], out_len, tree)

    kernel = emulate(image, phases, intermediate)
    ours = expand_rst(intermediate, phases)
    print(f"record @0x{offset:x}: {phases} phases, intermediate {len(intermediate)} bytes")
    print(f"  kernel  sha256 {hashlib.sha256(kernel).hexdigest()}")
    print(f"  ours    sha256 {hashlib.sha256(ours).hexdigest()}")
    if kernel == ours:
        print("PASS: the expansion matches the kernel's own code byte for byte")
        for level in range(4):
            off = level * 64
            print(f"  level {level} word0 = {struct.unpack_from('<I', kernel, off)[0]:#010x}")
        return 0
    diff = next(i for i in range(min(len(kernel), len(ours))) if kernel[i] != ours[i])
    print(f"FAIL: first difference at byte {diff:#x}")
    return 1


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
