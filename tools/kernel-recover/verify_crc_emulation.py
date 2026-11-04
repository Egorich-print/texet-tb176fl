#!/usr/bin/env python3
"""Verify the Python CRC-32 against the kernel's own crc_32, under Unicorn.

The vendor's `crc_32` lives at `0xC05A0648` in the factory kernel and is
what `epd_lut_analying` uses to check the waveform blob's trailing CRC.

This tool emulates that function - in emulated RAM, never on the device - and
compares its result with `validate_lut_blob.crc32_vendor()`, the pure-Python
re-implementation used by the NAND hunt. If the two agree bit-exactly on
random buffers of many lengths, the Python side can be trusted to *accept a
real blob and reject a corrupted one*.

It also builds a synthetic blob that satisfies the kernel's structural rules
(size at +0, `rkf:v` at +8, `Einks` at +0x1C, trailing CRC at +size) and
checks that the validator accepts it, while a one-bit tamper is rejected.

Usage:
    tools/kernel-recover/verify_crc_emulation.py [kernel_0.Image]
"""
from __future__ import annotations

import os
import random
import struct
import sys

import unicorn
from unicorn.arm_const import (UC_ARM_REG_LR, UC_ARM_REG_PC, UC_ARM_REG_R0,
                               UC_ARM_REG_R1, UC_ARM_REG_SP)

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from validate_lut_blob import crc32_vendor, validate  # noqa: E402

BASE = 0xC0408000
CRC32_FN = 0xC05A0648
RET_MAGIC = 0xE0000000
STACK = 0xD0000000
SCRATCH = 0xD1000000


def make_uc(image: bytes):
    mu = unicorn.Uc(unicorn.UC_ARCH_ARM, unicorn.UC_MODE_ARM)

    def map_pad(start: int, size: int) -> None:
        mu.mem_map(start & ~0xFFF, (size + 0xFFF) & ~0xFFF)

    map_pad(BASE, len(image))
    mu.mem_write(BASE, image)
    map_pad(STACK, 0x10000)
    map_pad(SCRATCH, 0x10000)
    map_pad(RET_MAGIC, 0x1000)
    return mu


def kernel_crc32(mu, data: bytes) -> int:
    mu.mem_write(SCRATCH, data)
    mu.reg_write(UC_ARM_REG_SP, STACK + 0x8000)
    mu.reg_write(UC_ARM_REG_LR, RET_MAGIC)
    mu.reg_write(UC_ARM_REG_R0, SCRATCH)
    mu.reg_write(UC_ARM_REG_R1, len(data))
    mu.reg_write(UC_ARM_REG_PC, CRC32_FN)
    mu.emu_start(CRC32_FN, RET_MAGIC, count=20_000_000)
    return mu.reg_read(UC_ARM_REG_R0) & 0xFFFFFFFF


def main(argv: list[str]) -> int:
    image_path = argv[0] if argv else "/tmp/texet-work/kernel_0.Image"
    if not os.path.exists(image_path):
        print(f"kernel image not found: {image_path}\n"
              "run: python3 tools/kernel-recover/recover_kernel.py "
              "<firmware.img> /tmp/texet-work")
        return 2
    image = open(image_path, "rb").read()
    mu = make_uc(image)

    rnd = random.Random(0x176)
    failures = 0
    print("== crc_32: kernel emulation vs the Python re-implementation ==")
    for length in (0, 1, 2, 3, 4, 7, 8, 15, 16, 63, 64, 255, 256, 1024, 4096, 65536):
        data = bytes(rnd.randrange(256) for _ in range(length))
        k = kernel_crc32(mu, data)
        p = crc32_vendor(data)
        ok = k == p
        failures += 0 if ok else 1
        print(f"  len={length:<6} kernel={k:#010x} python={p:#010x} "
              f"{'OK' if ok else 'MISMATCH'}")

    print("== structural validator on a synthetic blob ==")
    size = 0x2000
    blob = bytearray(size + 4)
    struct.pack_into("<I", blob, 0, size)
    blob[8:13] = b"rkf:v"
    blob[0x1C:0x21] = b"Einks"
    for i in range(0x24, size):
        blob[i] = (i * 7) & 0xFF
    struct.pack_into("<I", blob, size, kernel_crc32(mu, bytes(blob[:size])))
    good = validate(bytes(blob))
    print(f"  well-formed blob : ok={good['ok']} ({good['why']})")
    failures += 0 if good["ok"] else 1

    tampered = bytearray(blob)
    tampered[0x100] ^= 0xFF
    bad = validate(bytes(tampered))
    print(f"  one-bit tampered : ok={bad['ok']} ({bad['why']})")
    failures += 0 if not bad["ok"] else 1

    print("PASS" if failures == 0 else f"FAIL ({failures} problem(s))")
    return 0 if failures == 0 else 1


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
