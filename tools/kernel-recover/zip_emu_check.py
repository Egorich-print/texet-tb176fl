#!/usr/bin/env python3
"""Cross-validate zip_ref.py against the ACTUAL kernel code under Unicorn.

Emulates zip_init @ 0xC05A19F8 and zip_decode @ 0xC05A1B8C straight from
kernel_0.Image, then compares:
  1. the 511-entry tree table the kernel writes at 0xC095D458
     against zip_ref.zip_init()'s table (bit-exact, all 4 words per entry);
  2. the kernel decoder's output against the original data when fed
     zip_ref.zip_encode()'s bitstreams (end-to-end encoder validation).

Nothing from the kernel image is modified; everything runs in emulated RAM.
"""
import random
import struct
import sys

import unicorn
from unicorn.arm_const import (UC_ARM_REG_R0, UC_ARM_REG_R1, UC_ARM_REG_R2,
                               UC_ARM_REG_LR, UC_ARM_REG_SP, UC_ARM_REG_PC)

sys.path.insert(0, "/tmp/texet-work")
import zip_ref

BASE = 0xC0408000
IMG = open("/tmp/texet-work/kernel_0.Image", "rb").read()
IMG_END = BASE + len(IMG)
ZIP_INIT = 0xC05A19F8
ZIP_DECODE = 0xC05A1B8C
TABLE_VA = 0xC095D458
N = 256
RET_MAGIC = 0xE0000000

STACK = 0xD0000000
SCRATCH = 0xD1000000   # +0x0000 weights, +0x1000 stream, +0x8000 output, +0xC000 work


def make_uc():
    mu = unicorn.Uc(unicorn.UC_ARCH_ARM, unicorn.UC_MODE_ARM)
    def map_pad(start, size):
        size = (size + 0xFFF) & ~0xFFF
        mu.mem_map(start & ~0xFFF, size)
        return start & ~0xFFF, size
    map_pad(BASE, len(IMG))
    mu.mem_write(BASE, IMG)
    # bss beyond the Image end: the shared tree table lives at 0xC095D458
    bss_start = (IMG_END + 0xFFF) & ~0xFFF
    map_pad(bss_start, TABLE_VA + 0x4000 - bss_start)
    map_pad(STACK, 0x10000)
    map_pad(SCRATCH, 0x10000)
    map_pad(RET_MAGIC, 0x1000)   # landing page for the emulated `pop {..., pc}`
    return mu


def call(mu, func, r0, r1=0, r2=0):
    mu.reg_write(UC_ARM_REG_SP, STACK + 0x8000)
    mu.reg_write(UC_ARM_REG_LR, RET_MAGIC)   # zip_* return via pop {..., pc}
    mu.reg_write(UC_ARM_REG_R0, r0)
    mu.reg_write(UC_ARM_REG_R1, r1)
    mu.reg_write(UC_ARM_REG_R2, r2)
    mu.reg_write(UC_ARM_REG_PC, func)
    mu.emu_start(func, RET_MAGIC, timeout=0, count=50_000_000)
    if mu.reg_read(UC_ARM_REG_PC) != RET_MAGIC:
        raise RuntimeError("emulation did not return cleanly")


def emu_zip_init(mu, weights):
    mu.mem_write(SCRATCH, b"".join(struct.pack("<I", w & 0xFFFFFFFF) for w in weights))
    call(mu, ZIP_INIT, SCRATCH, len(weights))
    raw = mu.mem_read(TABLE_VA, (2 * len(weights) - 1) * 16)
    table = [list(struct.unpack_from("<4I", raw, 16 * i)) for i in range(2 * len(weights) - 1)]
    # normalise -1 links to -1 ints for comparison with the reference
    return [[w, p if p != 0xFFFFFFFF else -1,
             c0 if c0 != 0xFFFFFFFF else -1,
             c1 if c1 != 0xFFFFFFFF else -1] for w, p, c0, c1 in table]


def emu_zip_decode(mu, stream, out_len):
    mu.mem_write(SCRATCH + 0x1000, bytes(stream))
    call(mu, ZIP_DECODE, SCRATCH + 0x8000, SCRATCH + 0x1000, out_len)
    return bytes(mu.mem_read(SCRATCH + 0x8000, out_len))


def check_blob_path(mu):
    """Emulate epd_lut_analying @0xC05A0E30 on synthetic waveform blobs for
    BOTH magic variants ('Einks' and 'OED'): CRC32'd, 256 u32 weights at
    +0x6D0 XORed with the seed pair the corresponding path ldm's, and confirm
    the tree it builds matches zip_ref.zip_init() over the de-XORed weights.
      'Einks' -> ldm from 0xC07DE444 (pool 0xC05A0FC8): (0xAA55AA55, 0x55AA55AA)
      'OED'   -> ldm from 0xC07DE44C (pool 0xC05A0FCC): (0x55AA55AA, 0xAA55AA55)
    """
    import struct
    EPD_LUT_ANALYING = 0xC05A0E30
    BLOB = 0xD2000000
    try:
        mu.mem_map(BLOB, 0x2000)
    except unicorn.UcError:
        pass

    failures = 0
    for magic, seed0, seed1 in (("Einks", 0xAA55AA55, 0x55AA55AA),
                                ("OED", 0x55AA55AA, 0xAA55AA55)):
        rnd = random.Random(0x6D0)
        weights = [rnd.randrange(1, 1 << 20) for _ in range(256)]
        xored = [w ^ (seed1 if i & 1 else seed0) for i, w in enumerate(weights)]

        size = 0x6D0 + 4 * 256                # blob[0] == size, weights end at size
        blob = bytearray(size)
        blob[0:4] = struct.pack("<I", size)
        blob[0x1C:0x1C + len(magic)] = magic.encode()
        blob[0x6D0:size] = b"".join(struct.pack("<I", w & 0xFFFFFFFF) for w in xored)
        mu.mem_write(BLOB, bytes(blob))

        # emulate the in-image crc_32 to append the trailing checksum it expects
        call(mu, 0xC05A0648, BLOB, size)      # crc_32(blob, size) -> r0
        crc = mu.reg_read(UC_ARM_REG_R0)
        mu.mem_write(BLOB + size, struct.pack("<I", crc))

        call(mu, EPD_LUT_ANALYING, BLOB)
        ret = mu.reg_read(UC_ARM_REG_R0)
        ktable = emu_table(mu)
        rtable = zip_ref.zip_init(weights)
        ok = (ret == 0) and (ktable == rtable)
        failures += 0 if ok else 1
        print("%-24s ret=%d, tree %s" % ("blob(%s,de-xor@0x6d0)" % magic, ret,
                                         "OK" if ok else "MISMATCH"))
    return failures


def emu_table(mu, n=N):
    raw = mu.mem_read(TABLE_VA, (2 * n - 1) * 16)
    return [[w, p if p != 0xFFFFFFFF else -1,
             c0 if c0 != 0xFFFFFFFF else -1,
             c1 if c1 != 0xFFFFFFFF else -1]
            for w, p, c0, c1 in
            (struct.unpack_from("<4I", raw, 16 * i) for i in range(2 * n - 1))]


def main():
    mu = make_uc()
    rnd = random.Random(0xC0FFEE)
    failures = 0

    corpora = list(zip_ref._corpora())
    payload = bytes(rnd.randrange(256) for _ in range(3000))
    cases = []
    for name, data in corpora:
        comp, weights = zip_ref.encode_bytes(data)
        cases.append((name, weights, comp, data))
    for name, weights in zip_ref._adversarial_weights():
        cases.append(("adv:" + name, weights, None, payload))

    for name, weights, comp, data in cases:
        # 1. tree table: kernel zip_init vs reference
        ktable = emu_zip_init(mu, [w & 0xFFFFFFFF for w in weights])
        rtable = zip_ref.zip_init(weights)
        same_tree = ktable == rtable

        ok = same_tree
        detail = "tree %s" % ("OK" if same_tree else "MISMATCH")
        if not same_tree:
            failures += 1
            for i, (k, r) in enumerate(zip(ktable, rtable)):
                if k != r:
                    print("   first diff entry %d: kernel=%s ref=%s" % (i, k, r))
                    break

        # 2. decoder: kernel zip_decode on the reference encoder's stream
        if comp is not None:
            kout = emu_zip_decode(mu, comp, len(data))
            dec_ok = kout == data
            rout = zip_ref.zip_decode(comp, len(data), rtable)
            ref_ok = rout == data
            detail += ", kernel-decode %s, ref-decode %s" % (
                "OK" if dec_ok else "FAIL", "OK" if ref_ok else "FAIL")
            ok = ok and dec_ok and ref_ok
            if not (dec_ok and ref_ok):
                failures += 1
        else:
            comp = zip_ref.zip_encode(payload, weights, rtable)
            kout = emu_zip_decode(mu, comp, len(payload))
            dec_ok = kout == payload
            detail += ", kernel-decode(adv payload) %s" % ("OK" if dec_ok else "FAIL")
            ok = ok and dec_ok
            if not dec_ok:
                failures += 1
        if not ok:
            failures += 1
        print("%-24s %s" % (name, detail))

    failures += check_blob_path(mu)

    print("EMU CROSS-CHECK: %s" % ("ALL PASSED" if failures == 0 else "%d FAILURES" % failures))
    return failures


if __name__ == "__main__":
    raise SystemExit(1 if main() else 0)
