#!/usr/bin/env python3
"""Recover the Rockchip USB loader from the factory image and read its NAND interface.

The RKFW package carries a "USB plug" loader in its BOOT section.  The loader
blobs are RC4-encrypted with Rockchip's constant key (rkdeveloptool,
`crc.cpp`, `P_RC4`).  The *variant* is not the same for every entry, so this
tool decides it by measuring the decrypted output instead of assuming one:

  * whole-blob decryption -> the 471 entry (DDR init) and `rk29usbplug`;
  * per-512-byte-sector decryption, re-running the key schedule per sector
    -> `FlashData` and `FlashBoot`.

Whole-blob decryption of a per-sector blob produces *no* meaningful strings,
and per-sector decryption of a whole-blob blob still produces a readable
*first* sector - so "count the strings" is a misleading check and the printable
ratio is worse (random bytes are ~37% printable).  This tool therefore scores a
candidate by the number of *recognisable* Rockchip SDK strings and asserts the
winner against a per-entry anchor list.

Nothing extracted here is executed.  The output is a decrypted blob, a string
table, and a report of the NAND-controller facts that the driver states.

Usage:
    recover_loader.py <factory.img> <outdir>

Requires the `capstone` package only for the optional ARM pass.
"""

from __future__ import annotations

import hashlib
import json
import os
import re
import struct
import sys
from pathlib import Path

# Set RECOVER_LOADER_TRACE=1 to have the ARM interpreter print every step.
TRACE = bool(os.environ.get("RECOVER_LOADER_TRACE"))

# ---------------------------------------------------------------------------
# Rockchip's constant RC4 key (rkdeveloptool: crc.cpp, P_RC4)
# ---------------------------------------------------------------------------
RC4_KEY = bytes([124, 78, 3, 4, 85, 5, 9, 7, 45, 44, 123, 56, 23, 13, 23, 17])

# The NAND controller window this board uses.  The factory kernel's own board
# resource list declares the same window (evidence E-160); the loader must
# agree with it.
NANDC_BASE = 0x10500000
NANDC_SIZE = 0x4000

# BOOT-relative entry layout (verified contiguous in this package), the
# decryption variant that validates, and the strings that prove it.
ENTRIES = (
    {
        "name": "RK29XX_DDR_USB_V2.0",
        "offset": 0x014A,
        "size": 0x0F00,
        "variant": "whole",
        "anchors": (
            b"Loader DDR Init Version 2.06",
            b"Unkown Device",
            b"col err",
            b"row err",
            b"CS0 DTT err",
        ),
    },
    {
        "name": "rk29usbplug",
        "offset": 0x104A,
        "size": 0x0DB8C,
        "variant": "whole",
        "anchors": (
            b"AccessTime = %d ns",
            b"CycleTiming = %d ns",
            b"FLASH INFO:",
            b"Micron row=",
            b"Samsung row=",
            b"Toshiba row=",
            b"Hynix row=",
            b"randomizer = %x",
        ),
    },
    {
        "name": "FlashData",
        "offset": 0xEBD6,
        "size": 0x1000,
        "variant": "per512",
        "anchors": (b"Loader DDR Init Version 2.06",),
    },
    {
        "name": "FlashBoot",
        "offset": 0xFBD6,
        "size": 0x1B200,
        "variant": "per512",
        "anchors": (
            b"RK28XX",
            b"RockChip",
            b"rk29xx",
            b"wav_addr = %x",
            b"WAV_ADDR:",
            b"FlashReadPage error!!,row = %lx",
            b"FlashReadRetry error!!,row = %lx",
            b"Hynix row=0x%x offset = %d , try count = %d ,status=%x",
            b"OtpBlk %x %x",
            b"FtlSetSysProtAddr",
            b"bootloader",
        ),
    },
)


def rc4_keystream(key: bytes, n: int) -> bytes:
    """Standard RC4 KSA + PRGA."""
    s = list(range(256))
    j = 0
    for i in range(256):
        j = (j + s[i] + key[i % len(key)]) & 0xFF
        s[i], s[j] = s[j], s[i]
    out = bytearray()
    i = j = 0
    for _ in range(n):
        i = (i + 1) & 0xFF
        j = (j + s[i]) & 0xFF
        s[i], s[j] = s[j], s[i]
        out.append(s[(s[i] + s[j]) & 0xFF])
    return bytes(out)


def decrypt(data: bytes, key: bytes, per_sector: bool) -> bytes:
    if not per_sector:
        ks = rc4_keystream(key, len(data))
        return bytes(a ^ b for a, b in zip(data, ks))
    out = bytearray()
    for off in range(0, len(data), 512):
        chunk = data[off : off + 512]
        ks = rc4_keystream(key, len(chunk))
        out += bytes(a ^ b for a, b in zip(chunk, ks))
    return bytes(out)


PRINTABLE = re.compile(rb"[\x20-\x7e]{4,}")


def score(blob: bytes, anchors: tuple[bytes, ...]) -> dict:
    """Objective quality of a decrypted candidate.

    `strings` counts all printable runs - on random bytes that is large, so it
    is not a quality signal by itself.  `anchors` counts only *recognisable*
    Rockchip SDK strings, which is the real signal.
    """
    strings = PRINTABLE.findall(blob)
    hits = {a.decode(): blob.count(a) for a in anchors}
    return {
        "strings": len(strings),
        "string_bytes": sum(len(s) for s in strings),
        "anchors_found": sum(1 for v in hits.values() if v),
        "anchors_total": len(anchors),
        "anchor_hits": hits,
        "sha256": hashlib.sha256(blob).hexdigest(),
    }


def parse_container(img: bytes) -> tuple[int, int]:
    """Locate the BOOT section; return (offset, size)."""
    if img[:4] != b"RKFW":
        raise SystemExit("not an RKFW container")
    # RKFW header: the low half-word of +0x04 is the BOOT header offset, and
    # the BOOT section size at +0x1c is counted in 256-byte units.
    boot_off = struct.unpack_from("<I", img, 0x04)[0] & 0xFFFF
    boot_size = struct.unpack_from("<I", img, 0x1C)[0] >> 8
    if img[boot_off : boot_off + 4] != b"BOOT":
        raise SystemExit(f"no BOOT section at {boot_off:#x}")
    return boot_off, boot_size


def check_layout(boot_off: int, boot_size: int) -> None:
    """The four loader payloads are contiguous inside the BOOT section."""
    prev_end = None
    for e in ENTRIES:
        start = boot_off + e["offset"]
        if prev_end is not None and start != prev_end:
            raise SystemExit(f"loader entries are not contiguous at {e['name']!r}")
        prev_end = start + e["size"]
    if prev_end > boot_off + boot_size:
        raise SystemExit("loader entries overflow the BOOT section")


def extract_strings(blob: bytes) -> list[tuple[int, str]]:
    return [(m.start(), m.group().decode("ascii")) for m in PRINTABLE.finditer(blob)]


# ---------------------------------------------------------------------------
# A tiny ARM interpreter, used to *derive* the command -> timing table from
# the dispatch function instead of guessing it from the instruction order.
# It only understands the handful of instructions that function uses, and it
# refuses to guess: an unsupported instruction aborts the simulation.
# ---------------------------------------------------------------------------

# ARM condition codes, evaluated against the flag dictionary.
CONDS = {
    "eq": lambda f: f["Z"],
    "ne": lambda f: not f["Z"],
    "ge": lambda f: not f["N"],            # N == V, and V is never set here
    "gt": lambda f: not f["N"] and not f["Z"],
    "le": lambda f: f["N"] or f["Z"],
    "lt": lambda f: f["N"],
    "hi": lambda f: f["C"] and not f["Z"],
    "ls": lambda f: (not f["C"]) or f["Z"],
    "cs": lambda f: f["C"],
    "cc": lambda f: not f["C"],
    "al": lambda f: True,
}


def imm_of(i) -> int | None:
    """The immediate of an instruction, or None."""
    if "#" not in i.op_str:
        return None
    try:
        return int(i.op_str.split("#")[1], 0)
    except ValueError:
        return None


def reachable(insns: dict, entry: int, span: int = 0x200) -> list:
    """The instructions reachable from `entry` by direct branches.

    Calls (`bl`) are not followed - the dispatch is a leaf block.
    """
    import capstone

    seen = set()
    stack = [entry]
    while stack:
        p = stack.pop()
        if p in seen or not (entry - 0x20 <= p <= entry + span):
            continue
        i = insns.get(p)
        if i is None:
            continue
        seen.add(p)
        mn = i.mnemonic
        if mn in ("bx", "bl", "blx"):
            continue
        if mn.startswith("b") and i.operands and i.operands[0].type == capstone.arm.ARM_OP_IMM:
            stack.append(i.operands[0].imm)
            if mn != "b":
                stack.append(p + 4)
            continue
        stack.append(p + 4)
    return [insns[p] for p in sorted(seen)]


def find_dispatch(blob: bytes, insns: dict):
    """Locate the command dispatch: (entry, end, body).

    The dispatch is the run of code that loads the saved command byte out of
    the chip structure, compares it against the command bytes and selects the
    matching access-time constant.  It is a leaf function, so it has no push
    prologue to anchor on; it is found by its traits instead.
    """
    for p, i in insns.items():
        if i.mnemonic != "ldrb" or f"#{DISPATCH_CMD_DISP:#x}" not in i.op_str:
            continue
        entry = None
        for q in range(p - 16, p, 4):
            j = insns.get(q)
            if not j or j.mnemonic != "ldr" or "[pc" not in j.op_str:
                continue
            m = re.search(r"\[pc, #(-?(?:0x[0-9a-f]+|\d+))\]", j.op_str)
            if not m:
                continue
            pool = (q + 8 + int(m.group(1), 0)) & ~3
            if 0 <= pool <= len(blob) - 4:
                v = struct.unpack_from("<I", blob, pool)[0]
                if 0x50000000 <= v < 0x70000000:
                    entry = q
                    break
        if entry is None:
            continue
        # The dispatch is a small branchy block, so its body is found by
        # following the branches rather than by a straight-line range: the
        # timing constants live on the branch targets.
        body = reachable(insns, entry)
        if not body:
            continue
        end = max(i.address for i in body)
        has_probe = any(j.mnemonic == "cmp" and imm_of(j) == DISPATCH_PROBE_CMD for j in body)
        has_timing = any(
            j.mnemonic.startswith("mov") and imm_of(j) == DISPATCH_PROBE_TIMING for j in body
        )
        if has_probe and has_timing:
            return entry, end, body
    return None


def simulate_dispatch(blob: bytes, insns: dict, entry: int, cmd: int) -> int | None:
    """Run the dispatch for one command byte; return the timing constant.

    The dispatch reads the command byte out of the chip structure, so the
    structure is modelled as a small byte array.  Returns None when the
    instruction stream is not understood.
    """
    import capstone

    # the chip structure pointer comes from a literal pool right before the
    # dispatch; find it the same way the code does.
    mem = {}

    def w32(off: int):
        if 0 <= off <= len(blob) - 4:
            return struct.unpack_from("<I", blob, off)[0]
        return None

    # The structure pointer comes from a literal pool right before the
    # dispatch; find it the same way the code does.
    struct_ptr = None
    for p, i in insns.items():
        if i.mnemonic == "ldr" and "[pc" in i.op_str and p <= entry:
            m = re.search(r"\[pc, #(-?(?:0x[0-9a-f]+|\d+))\]", i.op_str)
            if m:
                pool = (p + 8 + int(m.group(1), 0)) & ~3
                v = w32(pool)
                if v is not None and 0x50000000 <= v < 0x70000000:
                    struct_ptr = v
    if struct_ptr is None:
        return None

    base = struct_ptr
    s = bytearray(0x100)
    s[0x12] = cmd & 0xFF
    s[0x16] = 1          # a plausible chip field
    s[0x7C] = 0          # a plausible shift
    chip_status = 3      # chip->status: 3 selects the 0x42e timing
    reg = {getattr(capstone.arm, f"ARM_REG_R{i}"): 0 for i in range(16)}
    reg[capstone.arm.ARM_REG_R15] = entry
    flags = {"Z": False, "C": True, "N": False, "V": False}

    def cond_holds(mnemonic: str) -> bool:
        for name, fn in CONDS.items():
            if mnemonic == name or mnemonic.endswith(name):
                return fn(flags)
        return False

    def set_flags(result: int, carry=None):
        flags["Z"] = (result & 0xFFFFFFFF) == 0
        flags["N"] = (result & 0xFFFFFFFF) & 0x80000000 != 0
        if carry is not None:
            flags["C"] = bool(carry)

    timing = None
    steps = 0
    while steps < 400:
        steps += 1
        pc = reg[capstone.arm.ARM_REG_R15]
        i = insns.get(pc)
        if i is None:
            return None
        mn = i.mnemonic
        ops = i.operands
        nxt = pc + 4
        if TRACE:
            print(f"  {pc:#08x} {mn:<8} {i.op_str}   flags={flags}")

        if mn in ("bx",) and ops and ops[0].type == capstone.arm.ARM_OP_REG:
            return timing  # left the dispatch: the timing has been captured
        if mn == "cmp" and len(ops) == 2:
            a = ops[0].reg, ops[1]
            rv = _val(ops[0], reg)
            iv = _val(ops[1], reg)
            if rv is None or iv is None:
                return None
            res = rv - iv
            set_flags(res, carry=rv >= iv)
            reg[capstone.arm.ARM_REG_R15] = nxt
            continue
        if mn.startswith("b") and mn not in ("bx", "bl", "blx"):
            base_mn = "b" if mn == "b" else mn
            target = int(ops[0].imm)
            if base_mn == "b" or cond_holds(base_mn):
                reg[capstone.arm.ARM_REG_R15] = target
                continue
            reg[capstone.arm.ARM_REG_R15] = nxt
            continue
        if mn.startswith("mov") and len(ops) == 2:
            # mov / movw / movne / moveq / movweq / movwne ...
            cond = "al" if mn in ("mov", "movw", "movt") else (mn[3:] if len(mn) > 3 else "al")
            if not (cond == "al" or cond_holds(cond)):
                reg[capstone.arm.ARM_REG_R15] = nxt
                continue
            dst = ops[0].reg
            v = _val(ops[1], reg)
            if v is None:
                return None
            reg[dst] = v
            reg[capstone.arm.ARM_REG_R15] = nxt
            continue
        if mn == "ldr" and len(ops) == 2:
            src = ops[1]
            if src.type == capstone.arm.ARM_OP_MEM and src.mem.base == capstone.arm.ARM_REG_PC:
                pool = (pc + 8 + src.mem.disp) & ~3
                v = w32(pool)
                if v is None:
                    return None
                reg[ops[0].reg] = v
                reg[capstone.arm.ARM_REG_R15] = nxt
                continue
            if src.type == capstone.arm.ARM_OP_MEM and src.mem.base in reg:
                addr = reg[src.mem.base] + src.mem.disp
                if addr == base:
                    reg[ops[0].reg] = chip_status
                elif base <= addr < base + len(s):
                    reg[ops[0].reg] = struct.unpack_from("<I", s, addr - base)[0]
                else:
                    return None
                reg[capstone.arm.ARM_REG_R15] = nxt
                continue
            return None
        if mn == "ldrb" and len(ops) == 2:
            src = ops[1]
            if src.type != capstone.arm.ARM_OP_MEM:
                return None
            addr = reg.get(src.mem.base)
            if addr is None:
                return None
            off = addr + src.mem.disp
            if off == base + 0x12:
                reg[ops[0].reg] = s[0x12]
            elif base <= off < base + len(s):
                reg[ops[0].reg] = s[off - base]
            else:
                return None
            reg[capstone.arm.ARM_REG_R15] = nxt
            continue
        if mn == "str" and len(ops) >= 2:
            reg[capstone.arm.ARM_REG_R15] = nxt
            continue
        if mn == "sub" and len(ops) == 3:
            a = _val(ops[1], reg)
            b = _val(ops[2], reg)
            if a is None or b is None:
                return None
            reg[ops[0].reg] = (a - b) & 0xFFFFFFFF
            set_flags(reg[ops[0].reg], carry=a >= b)
            reg[capstone.arm.ARM_REG_R15] = nxt
            continue
        if mn == "and" and len(ops) == 3:
            a = _val(ops[1], reg)
            b = _val(ops[2], reg)
            if a is None or b is None:
                return None
            reg[ops[0].reg] = a & b
            reg[capstone.arm.ARM_REG_R15] = nxt
            continue
        if mn == "orr" and len(ops) == 3:
            a = _val(ops[1], reg)
            b = _val(ops[2], reg)
            if a is None or b is None:
                return None
            reg[ops[0].reg] = a | b
            reg[capstone.arm.ARM_REG_R15] = nxt
            continue
        if mn == "lsr" and len(ops) >= 2:
            a = _val(ops[1], reg)
            # capstone puts an immediate shift in op.shift, not in a third
            # operand; a register shift arrives as a third operand.
            if len(ops) >= 3:
                b = _val(ops[2], reg)
            else:
                b = (
                    ops[1].shift.value
                    if ops[1].shift.type != capstone.arm.ARM_SFT_INVALID
                    else None
                )
            if a is None or b is None:
                return None
            reg[ops[0].reg] = a >> b
            reg[capstone.arm.ARM_REG_R15] = nxt
            continue
        if mn == "mul" and len(ops) == 3:
            a = _val(ops[1], reg)
            b = _val(ops[2], reg)
            if a is None or b is None:
                return None
            # the dispatch multiplies by the timing constant that r1 holds
            if ops[2].reg == capstone.arm.ARM_REG_R1:
                timing = reg.get(capstone.arm.ARM_REG_R1)
            reg[ops[0].reg] = (a * b) & 0xFFFFFFFF
            reg[capstone.arm.ARM_REG_R15] = nxt
            continue
        return None
    return None


def _val(op, regs):
    """Value of an operand: an immediate, or a register's contents."""
    import capstone

    if op.type == capstone.arm.ARM_OP_IMM:
        return op.imm
    if op.type == capstone.arm.ARM_OP_REG:
        if op.reg == capstone.arm.ARM_REG_PC:
            return None
        return regs.get(op.reg)
    return None



# ---------------------------------------------------------------------------
# ARM pass: what the driver says about the NAND controller
# ---------------------------------------------------------------------------

# The command bytes the driver issues and the access-time constant (ns) it
# pairs with each.  The pairing is *read out of* the dispatch function below
# (it loads the saved command byte and selects a timing constant), and this
# table is only the expected result - the tool fails loudly if the code and
# the table disagree.
EXPECTED_COMMAND_TIMINGS = {
    0x00: 0x404,  # default branch
    0x08: 0x420,
    0x10: 0x420,
    0x0E: 0x42E,  # flash type 2 picks 0x434 instead
    0x18: 0x42E,
    0x28: 0x44A,
    0x3C: 0x46D,
}

# The dispatch function is recognised by these three traits together: it reads
# the saved command byte (ldrb [rX, #0x12]), it compares it against 0x18, and
# it holds the read/program timing constant 0x420.
DISPATCH_CMD_DISP = 0x12
DISPATCH_PROBE_CMD = 0x18
DISPATCH_PROBE_TIMING = 0x420


def nandc_stores(blob: bytes, insns: dict) -> tuple[list, dict]:
    """Every constant store the driver makes into the controller window.

    The controller base arrives as a parameter, is parked in a RAM structure
    and is reloaded from there later, so the analysis keeps a *symbolic* value
    ("BASE + delta") and a small symbolic memory for the RAM structures.  The
    base is discovered rather than assumed: the driver holds the literal
    0x10500000, loads it and branches into the initialiser, which stores it
    into the structure at +4.

    Returns (stores, info) where each store is
    (register offset, value, instruction address, text).
    """
    import capstone

    REG, IMM, MEM = (
        capstone.arm.ARM_OP_REG,
        capstone.arm.ARM_OP_IMM,
        capstone.arm.ARM_OP_MEM,
    )

    def w32(off):
        if 0 <= off <= len(blob) - 4:
            return struct.unpack_from("<I", blob, off)[0]
        return None

    def is_sym(v):
        return isinstance(v, tuple) and v and v[0] == "B"

    def padd(a, b):
        if isinstance(a, int) and isinstance(b, int):
            return a + b
        if is_sym(a) and isinstance(b, int):
            return ("B", a[1] + b)
        if isinstance(a, int) and is_sym(b):
            return ("B", b[1] + a)
        return None

    def psub(a, b):
        if isinstance(a, int) and isinstance(b, int):
            return a - b
        if is_sym(a) and isinstance(b, int):
            return ("B", a[1] - b)
        return None

    # --- find the init function: the literal 0x10500000 is loaded and branched to
    init = None
    base_pool = None
    for p, i in insns.items():
        if i.mnemonic != "ldr" or "[pc" not in i.op_str:
            continue
        m = re.search(r"\[pc, #(-?(?:0x[0-9a-f]+|\d+))\]", i.op_str)
        if not m:
            continue
        pool = (p + 8 + int(m.group(1), 0)) & ~3
        if w32(pool) != NANDC_BASE:
            continue
        base_pool = pool
        nxt = insns.get(p + 4)
        if nxt and nxt.mnemonic == "b" and nxt.operands:
            init = nxt.operands[0].imm
        break
    if init is None:
        return [], {"error": "the controller base literal was not found"}

    # --- find the structure the base is parked in: `str rX, [rY, #4]`
    prologues = sorted(
        q
        for q in range(0, len(blob) - 3, 4)
        if blob[q + 2] == 0x2D
        and blob[q + 3] == 0xE9
        and (struct.unpack_from("<H", blob, q + 2)[0] & 0x7FFF) & (1 << 14)
    )

    def func_start(p):
        lo = None
        for b in prologues:
            if b <= p:
                lo = b
            else:
                break
        return lo

    # The base arrives in r0; the initialiser parks it in a RAM structure at
    # offset +4.  Follow the copies of r0 until the store is found.
    struct_addr = None
    regs = {capstone.arm.ARM_REG_R0: ("B", 0)}
    for q in range(func_start(init) or init, init + 0x200, 4):
        i = insns.get(q)
        if i is None:
            continue
        ops = i.operands
        if i.mnemonic == "mov" and len(ops) == 2 and ops[0].type == REG:
            if ops[1].type == REG and ops[1].reg in regs:
                regs[ops[0].reg] = regs[ops[1].reg]
            elif ops[1].type == IMM:
                regs[ops[0].reg] = ops[1].imm
            else:
                regs.pop(ops[0].reg, None)
        elif i.mnemonic == "ldr" and len(ops) == 2 and ops[0].type == REG:
            src = ops[1]
            if src.type == MEM and src.mem.base == capstone.arm.ARM_REG_PC:
                m = re.search(r"\[pc, #(-?(?:0x[0-9a-f]+|\d+))\]", i.op_str)
                if m:
                    regs[ops[0].reg] = w32((q + 8 + int(m.group(1), 0)) & ~3)
        elif i.mnemonic == "str" and len(ops) >= 2 and ops[0].type == REG:
            dst = ops[1]
            val = regs.get(ops[0].reg)
            if (
                dst.type == MEM
                and dst.mem.disp == 4
                and dst.mem.base in regs
                and isinstance(val, tuple)
                and val[0] == "B"
            ):
                struct_addr = regs[dst.mem.base]
                break
    if struct_addr is None:
        return [], {"error": "the structure holding the base was not found"}

    # --- the analysis proper
    mem = {struct_addr + 4: ("B", 0)}
    stores = []
    reg = {}

    for p in sorted(insns):
        i = insns[p]
        ops = i.operands
        mn = i.mnemonic
        if p in prologues:
            reg = {}
            if func_start(p) == init:
                reg[capstone.arm.ARM_REG_R0] = ("B", 0)

        def setr(r, v):
            if v is None:
                reg.pop(r, None)
            else:
                reg[r] = v

        if mn == "mov" and len(ops) == 2 and ops[0].type == REG:
            v = ops[1].imm if ops[1].type == IMM else reg.get(ops[1].reg)
            setr(ops[0].reg, v)
        elif mn == "movw" and len(ops) == 2 and ops[1].type == IMM:
            c = reg.get(ops[0].reg)
            setr(ops[0].reg, ((c & 0xFFFF0000) | (ops[1].imm & 0xFFFF)) if isinstance(c, int) else ops[1].imm & 0xFFFF)
        elif mn == "movt" and len(ops) == 2 and ops[1].type == IMM:
            c = reg.get(ops[0].reg)
            setr(ops[0].reg, ((c & 0xFFFF) | ((ops[1].imm & 0xFFFF) << 16)) if isinstance(c, int) else (ops[1].imm & 0xFFFF) << 16)
        elif mn == "mvn" and len(ops) == 2 and ops[1].type == IMM:
            setr(ops[0].reg, (~ops[1].imm) & 0xFFFFFFFF)
        elif mn in ("orr", "and", "eor", "bic") and len(ops) == 3 and ops[1].type == REG and ops[2].type == IMM:
            b = reg.get(ops[1].reg)
            setr(ops[0].reg, {"orr": b | ops[2].imm, "and": b & ops[2].imm,
                              "eor": b ^ ops[2].imm, "bic": b & ~ops[2].imm}[mn] if isinstance(b, int) else None)
        elif mn in ("add", "sub") and len(ops) == 3 and ops[0].type == REG:
            if ops[1].type == REG and ops[1].reg in reg:
                b = reg[ops[1].reg]
                if ops[2].type == IMM:
                    setr(ops[0].reg, padd(b, ops[2].imm) if mn == "add" else psub(b, ops[2].imm))
                elif ops[2].type == REG and ops[2].reg in reg:
                    o = reg[ops[2].reg]
                    setr(ops[0].reg, padd(b, o) if mn == "add" else (b - o if isinstance(b, int) and isinstance(o, int) else None))
                else:
                    setr(ops[0].reg, None)
            elif ops[1].type == IMM and mn == "add":
                setr(ops[0].reg, ops[1].imm)
            else:
                setr(ops[0].reg, None)
        elif mn in ("ldr", "ldrb", "ldrh") and len(ops) == 2 and ops[0].type == REG:
            src = ops[1]
            v = None
            if src.type == MEM:
                if src.mem.base == capstone.arm.ARM_REG_PC:
                    v = w32((p + 8 + src.mem.disp) & ~3)
                elif src.mem.base in reg:
                    a = padd(reg[src.mem.base], src.mem.disp)
                    if isinstance(a, int):
                        v = mem.get(a)
            setr(ops[0].reg, v)
        elif ops and ops[0].type == REG and mn not in ("cmp", "cmn", "tst", "str", "strb", "strh",
                                                       "push", "pop", "stmdb", "ldmia", "ldmdb"):
            setr(ops[0].reg, None)

        if mn in ("str", "strb", "strh") and len(ops) >= 2 and ops[0].type == REG:
            dst = ops[1]
            if dst.type == MEM and dst.mem.base in reg:
                a = padd(reg[dst.mem.base], dst.mem.disp)
                val = reg.get(ops[0].reg)
                if a is not None:
                    if isinstance(a, int):
                        mem[a] = val
                    if is_sym(a) and 0 <= a[1] < NANDC_SIZE:
                        stores.append((a[1], val, p, f"{mn} {i.mnemonic} {i.op_str}"))

    info = {
        "base_literal_at": f"{base_pool:#08x}" if base_pool is not None else None,
        "init_function": f"{init:#08x}",
        "base_held_at": f"{struct_addr + 4:#010x}",
    }
    return stores, info


def arm_nand_facts(blob: bytes) -> dict:
    """Recover the NAND-controller facts the driver states.

    Nothing is executed; capstone only decodes and a small interpreter only
    simulates the *decoded* instructions.  Every item reported here is a
    constant that can be checked by hand against the disassembly.
    """
    try:
        import capstone
    except ImportError:
        return {"error": "capstone not installed - ARM pass skipped"}

    md = capstone.Cs(capstone.CS_ARCH_ARM, capstone.CS_MODE_ARM)
    md.detail = True

    def w32(off: int):
        if 0 <= off <= len(blob) - 4:
            return struct.unpack_from("<I", blob, off)[0]
        return None

    insns = {}
    for p in range(0, len(blob) - 3, 4):
        got = list(md.disasm(blob[p : p + 4], p))
        if got:
            insns[p] = got[0]

    facts: dict = {
        "nandc_window": [f"{NANDC_BASE:#010x}", f"{NANDC_BASE + NANDC_SIZE - 1:#010x}"],
        "nandc_base_constant_offsets": [
            f"{off:#08x}" for off in range(0, len(blob) - 3, 4) if w32(off) == NANDC_BASE
        ],
        "controller_registers": [],
        "control_word_handshake": None,
        "dispatch_function": None,
        "command_bytes": [],
    }

    stores, info = nandc_stores(blob, insns)
    if "error" in info:
        facts["note"] = info["error"]
        return facts
    facts["base_evidence"] = info

    seen = set()
    for off, val, addr, txt in stores:
        key = (off, val if isinstance(val, int) else None, addr)
        if key in seen:
            continue
        seen.add(key)
        facts["controller_registers"].append(
            {
                "offset": f"{off:#06x}",
                "value": f"{val:#x}" if isinstance(val, int) else None,
                "at": f"{addr:#08x}",
                "text": txt,
            }
        )
        if val == 0xFF and off == 0 and facts["control_word_handshake"] is None:
            # Not a "RESET command": the byte is written to the control
            # register and read straight back (write 0x00 -> expect 0, write
            # 0xFF -> expect 0xFF). What the controller *does* with it is
            # the hardware's business; the bytes do not say more.
            facts["control_word_handshake"] = {"value": "0xff", "at": f"{addr:#08x}"}

    dispatch = find_dispatch(blob, insns)
    if dispatch is None:
        facts["note"] = "dispatch function not located"
        return facts
    start, end, body = dispatch
    facts["dispatch_function"] = f"{start:#08x}..{end:#08x}"

    compared = {}
    for j in body:
        if j.mnemonic == "cmp":
            imm = imm_of(j)
            if imm is not None and imm in EXPECTED_COMMAND_TIMINGS:
                compared[imm] = f"{j.address:#08x}"
    # 0x00 is not compared explicitly - it takes the default branch - but it is
    # a command the driver issues, so it is simulated too.
    for cmd in sorted(set(compared) | {0x00}):
        timing = simulate_dispatch(blob, insns, start, cmd)
        facts["command_bytes"].append(
            {
                "command": f"{cmd:#04x}",
                "compared_at": compared.get(cmd),
                "access_time_ns": timing,
                "matches_expected": timing == EXPECTED_COMMAND_TIMINGS[cmd],
            }
        )
    facts["all_timings_match_expected"] = all(
        c["matches_expected"] for c in facts["command_bytes"]
    )
    return facts


def main(argv: list[str]) -> int:
    if len(argv) != 3:
        print(__doc__)
        return 2
    img_path, outdir = Path(argv[1]), Path(argv[2])
    outdir.mkdir(parents=True, exist_ok=True)

    img = img_path.read_bytes()
    boot_off, boot_size = parse_container(img)
    check_layout(boot_off, boot_size)

    report = {
        "source": str(img_path),
        "source_sha256": hashlib.sha256(img).hexdigest(),
        "rc4_key": list(RC4_KEY),
        "boot_section": {"offset": f"{boot_off:#x}", "size": boot_size},
        "entries": [],
    }

    for e in ENTRIES:
        raw = img[boot_off + e["offset"] : boot_off + e["offset"] + e["size"]]
        if len(raw) != e["size"]:
            raise SystemExit(f"{e['name']}: truncated")
        cands = {}
        for variant, per_sector in (("whole", False), ("per512", True)):
            dec = decrypt(raw, RC4_KEY, per_sector)
            cands[variant] = (dec, score(dec, e["anchors"]))
        want = e["variant"]
        dec, sc = cands[want]
        if sc["anchors_found"] != sc["anchors_total"]:
            other = "per512" if want == "whole" else "whole"
            raise SystemExit(
                f"{e['name']}: {want} decryption failed - found "
                f"{sc['anchors_found']}/{sc['anchors_total']} anchor strings "
                f"(the {other} variant found "
                f"{cands[other][1]['anchors_found']}/{sc['anchors_total']})"
            )
        stem = e["name"]
        (outdir / f"{stem}.dec.bin").write_bytes(dec)
        strings = extract_strings(dec)
        with (outdir / f"{stem}.strings.tsv").open("w") as fh:
            fh.write("offset\tstring\n")
            for so, s in strings:
                fh.write(f"{so:#08x}\t{s}\n")
        report["entries"].append(
            {
                "name": e["name"],
                "image_offset": f"{boot_off + e['offset']:#010x}",
                "size": e["size"],
                "variant": want,
                "sha256": sc["sha256"],
                "strings": len(strings),
                "scores": {v: cands[v][1] for v in cands},
            }
        )
        if e["name"] == "rk29usbplug":
            report["nand"] = arm_nand_facts(dec)

    (outdir / "loader-facts.json").write_text(json.dumps(report, indent=2))
    for e in report["entries"]:
        sc = e["scores"][e["variant"]]
        print(
            f"{e['name']:<22} @{e['image_offset']} {e['size']:>6} B  "
            f"variant={e['variant']:<7} "
            f"anchors={sc['anchors_found']}/{sc['anchors_total']} "
            f"strings={e['strings']:>4}"
        )
    nand = report.get("nand")
    if nand and "error" not in nand:
        if not nand.get("all_timings_match_expected", False):
            bad = [c for c in nand["command_bytes"] if not c["matches_expected"]]
            raise SystemExit(
                "the dispatch does not produce the expected command -> access-time "
                f"table: {bad}"
            )
        print("\nNAND controller facts stated by the driver:")
        print(f"  window            : {nand['nandc_window'][0]}..{nand['nandc_window'][1]}")
        print(f"  base constant at  : {nand['nandc_base_constant_offsets']}")
        if nand.get("control_word_handshake"):
            print(
                f"  control word      : {nand['control_word_handshake']['value']} "
                f"written to NANDC+0x0000 at {nand['control_word_handshake']['at']} "
                f"(read back right after - a handshake, not a command)"
            )
        print("  command bytes     :")
        for c in nand["command_bytes"]:
            print(f"      {c['command']}  access time {c['access_time_ns']} ns"
                  f"   (compared at {c['compared_at']})")
    print(f"\nwrote {outdir}/loader-facts.json")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
