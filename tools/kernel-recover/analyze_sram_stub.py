#!/usr/bin/env python3
"""Reconstruct the factory's CPU-SRAM reset stub (firmware/kernel/data/factory_sram_stub.bin).

The stub is the factory kernel's own code, copied verbatim into the always-on
CPU SRAM before the hand-over to the Rockchip loader.  This script

  * disassembles the **code block** (0x2600 bytes, ARM mode) by recursive
    descent, so that embedded data is not mistaken for code;
  * resolves every PC-relative literal load to the value it loads;
  * classifies every literal that names a **virtual** address (0xFExxxxxx)
    and translates it through the factory's own iomap tables into the
    **physical** address the same word lives at;
  * prints the reachable call graph from the two entry points we use
    (block offset 0 and the reset routine at block offset 0x1760).

Usage:
    python3 tools/kernel-recover/analyze_sram_stub.py [--full] [--entry 0x1760]

Requires the capstone package and (for the iomap rows) the recovered factory
kernel in /tmp/texet-work/kernel_0.Image -- the iomap section degrades
gracefully if the image is absent.
"""
from __future__ import annotations

import argparse
import struct
import sys
from pathlib import Path

import capstone

REPO = Path(__file__).resolve().parents[2]
STUB = REPO / "firmware/kernel/data/factory_sram_stub.bin"
FACTORY_KERNEL = Path("/tmp/texet-work/kernel_0.Image")
FACTORY_BASE_VA = 0xC0408000

CODE_LEN = 0x2600
DATA_LEN = 0x228
DATA_OFFSET = 0x3000  # physical offset of the data block inside the SRAM

# The factory's iomap rows, read out of the factory image (see the report).
# (virtual base, physical base, size)
IOMAP_ROWS_FILE_OFFSET = 0x01E908
IOMAP_ROWS_COUNT = 24
# The CPU-SRAM row is a separate one-row table (factory file 0x01EA94).
IOMAP_SRAM_ROW_FILE_OFFSET = 0x01EA94


def load_iomap():
    """Return the factory's virtual->physical map as a list of rows."""
    rows = []
    if not FACTORY_KERNEL.exists():
        return rows
    data = FACTORY_KERNEL.read_bytes()
    for i in range(IOMAP_ROWS_COUNT):
        off = IOMAP_ROWS_FILE_OFFSET + i * 16
        vaddr, pfn, size, _sect = struct.unpack_from("<IIII", data, off)
        rows.append((vaddr, pfn << 12, size))
    off = IOMAP_SRAM_ROW_FILE_OFFSET
    vaddr, pfn, size, _sect = struct.unpack_from("<IIII", data, off)
    rows.append((vaddr, pfn << 12, size))
    rows.sort()
    return rows


IOMAP = load_iomap()


def v2p(vaddr):
    """Translate a virtual address to physical through the factory's iomap.

    Returns (physical_or_None, row_or_None).
    """
    for vbase, pbase, size in IOMAP:
        if vbase <= vaddr < vbase + size:
            return pbase + (vaddr - vbase), (vbase, pbase, size)
    return None, None


class Dis:
    def __init__(self, code: bytes):
        self.code = code
        self.md = capstone.Cs(capstone.CS_ARCH_ARM, capstone.CS_MODE_ARM)
        self.md.detail = True

    def one(self, addr):
        """Decode the single instruction at `addr` (block offset)."""
        if addr < 0 or addr + 4 > len(self.code):
            return None
        for insn in self.md.disasm(self.code[addr:addr + 4], addr):
            return insn
        return None

    def pool(self, addr, imm):
        """The literal pool address a `ldr rX, [pc, #imm]` reads."""
        return (addr + 8 + imm) & ~3

    def word(self, addr):
        if addr < 0 or addr + 4 > len(self.code):
            return None
        return struct.unpack_from("<I", self.code, addr)[0]


def is_data_penalty(insn):
    """True for instructions that make no sense in this block's code."""
    return insn.mnemonic.startswith(("mrc", "mcr", "cdp", "mrrc", "mcrr", "stc", "ldc"))


def reachable(code, entry):
    """Recursive descent from `entry`; returns {offset: insn}."""
    dis = Dis(code)
    seen = {}
    stack = [entry]
    while stack:
        addr = stack.pop()
        if addr in seen or addr < 0 or addr + 4 > len(code):
            continue
        if addr % 4:
            continue
        insn = dis.one(addr)
        if insn is None:
            continue
        seen[addr] = insn
        mnem = insn.mnemonic
        if mnem in ("b", "bl"):
            tgt = insn.operands[0].imm
            if tgt != addr:
                stack.append(tgt)
            continue
        if mnem in ("bx", "blx") and insn.operands and insn.operands[0].type == capstone.arm.ARM_OP_REG:
            reg = insn.operands[0].reg
            if reg in (capstone.arm.ARM_REG_LR, capstone.arm.ARM_REG_PC):
                continue  # return / indirect -- not a static edge
            continue
        if mnem in ("beq", "bne", "bge", "bgt", "ble", "blt", "bhi", "bls", "bcc",
                    "bcs", "bpl", "bmi", "bvs", "bvc"):
            tgt = insn.operands[0].imm
            if tgt != addr:
                stack.append(tgt)
            stack.append(addr + 4)
            continue
        stack.append(addr + 4)
    return seen


def fmt(insn, dis):
    """One annotated disassembly line."""
    txt = f"{insn.address:#07x}  {insn.bytes.hex():<10} {insn.mnemonic:<8} {insn.op_str}"
    ann = []
    op = insn.op_str
    if insn.mnemonic.startswith("ldr") and "[pc," in op:
        # literal pool
        try:
            imm = int(op.split("#")[1].rstrip("]"), 0)
        except (IndexError, ValueError):
            imm = None
        if imm is not None:
            pool = dis.pool(insn.address, imm)
            val = dis.word(pool)
            if val is not None:
                ann.append(f"; pool[{pool:#06x}] = {val:#010x}")
                if (val & 0xFF000000) == 0xFE000000:
                    p, row = v2p(val)
                    if p is not None:
                        ann.append(f"VIRTUAL -> phys {p:#010x}")
                    else:
                        ann.append("VIRTUAL -> NO iomap row")
    if (insn.address % 4) == 0:
        pass
    if ann:
        txt += "   " + "  ".join(ann)
    return txt


def function_starts(code, dis):
    """Every address that is the target of a `bl`, plus the block's entry."""
    starts = {0}
    for addr in range(0, len(code) - 3, 4):
        insn = dis.one(addr)
        if insn is None:
            continue
        if insn.mnemonic in ("bl", "blx", "b") and insn.operands:
            op = insn.operands[0]
            if op.type == capstone.arm.ARM_OP_IMM and 0 <= op.imm < len(code):
                starts.add(op.imm)
    return sorted(starts)


def literal_loads(insns, dis):
    """All (offset, pool_offset, value) triples of PC-relative literal loads."""
    out = []
    for addr, insn in sorted(insns.items()):
        op = insn.op_str
        if not insn.mnemonic.startswith("ldr") or "[pc," not in op:
            continue
        try:
            imm = int(op.split("#")[1].rstrip("]"), 0)
        except (IndexError, ValueError):
            continue
        pool = dis.pool(addr, imm)
        val = dis.word(pool)
        if val is not None:
            out.append((addr, pool, val))
    return out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--full", action="store_true",
                    help="print every reachable instruction, not just the summary")
    ap.add_argument("--entry", default="0,0x1760",
                    help="comma separated block offsets to start from")
    ap.add_argument("--patch", action="store_true",
                    help="emit the byte-exact MMU-off patch (virtual -> physical literals)")
    args = ap.parse_args()

    blob = STUB.read_bytes()
    code = blob[:CODE_LEN]
    dis = Dis(code)

    print("=" * 100)
    print("factory_sram_stub.bin — code block 0x2600 bytes at physical 0x0000_0000")
    print("                    data block 0x228 bytes at physical 0x0000_3000")
    print("=" * 100)

    entries = [int(x, 0) for x in args.entry.split(",")]

    # ---- per-entry reachability -------------------------------------------
    all_reach = {}
    for e in entries:
        reach = reachable(code, e)
        all_reach[e] = reach
        print(f"\n### entry {e:#06x}: {len(reach)} instructions reachable")

    # ---- literal table ----------------------------------------------------
    union = {}
    for reach in all_reach.values():
        union.update(reach)
    lits = literal_loads(union, dis)

    print("\n### PC-relative literal loads in the reachable set")
    print(f"{'code off':>9} {'pool off':>9} {'value':>12}  note")
    virt = []
    for addr, pool, val in lits:
        note = ""
        if (val & 0xFF000000) == 0xFE000000:
            p, row = v2p(val)
            if p is not None:
                note = f"VIRTUAL -> physical {p:#010x}  (iomap row v={row[0]:#x} p={row[1]:#x})"
                virt.append((addr, pool, val, p))
            else:
                note = "VIRTUAL -> NO iomap row -> NOT DERIVABLE"
                virt.append((addr, pool, val, None))
        elif 0x00000000 <= val < 0x10000000:
            p, row = v2p(val)
            if p is not None and p != val:
                note = f"in-window -> physical {p:#010x}"
        print(f"{addr:#09x} {pool:#09x} {val:#012x}  {note}")

    # ---- the reset routine ------------------------------------------------
    print("\n### the reset routine at block offset 0x1760 (entered at 0x10131760)")
    for addr, insn in sorted(reachable(code, 0x1760).items()):
        print("   " + fmt(insn, dis))

    # ---- the entry at block offset 0 --------------------------------------
    print("\n### the code at block offset 0 (what `mov pc, #0` reaches)")
    for addr, insn in sorted(reachable(code, 0).items()):
        print("   " + fmt(insn, dis))

    # ---- per-function listing ---------------------------------------------
    print("\n### the code block's function starts (targets of `bl`, plus offset 0)")
    for f in function_starts(code, dis):
        insn = dis.one(f)
        if insn is None:
            continue
        print(f"  {f:#06x}  {insn.bytes.hex():<10} {insn.mnemonic:<8} {insn.op_str}")

    # ---- the byte-exact MMU-off patch --------------------------------------
    if args.patch:
        import hashlib

        # The reset routine's literal pool at 0x1890/0x1894 is the ONE pair
        # that must NOT be translated: `ldr r1, [r2, r3]` with
        # r2 = 0xFEF031CC and r3 = 0x11230000 computes 0x101331CC.  The two
        # literals are an addend pair, not two addresses.
        KEEP = {0x1894}
        out = bytearray(blob)
        changes = []
        for pool in range(0, CODE_LEN - 3, 4):
            val = struct.unpack_from("<I", blob, pool)[0]
            if (val & 0xFF000000) != 0xFE000000 or pool in KEEP:
                continue
            phys, row = v2p(val)
            if phys is None or phys == val:
                continue
            changes.append((pool, val, phys))
            struct.pack_into("<I", out, pool, phys)
        # the data block's device-base table
        for o in range(0, DATA_LEN - 3, 4):
            val = struct.unpack_from("<I", blob, CODE_LEN + o)[0]
            if (val & 0xFF000000) != 0xFE000000:
                continue
            phys, row = v2p(val)
            if phys is None or phys == val:
                continue
            changes.append((CODE_LEN + o, val, phys))
            struct.pack_into("<I", out, CODE_LEN + o, phys)

        print(f"\n### the byte-exact MMU-off patch: {len(changes)} four-byte edits")
        print(f"{'file off':>9} {'old bytes':>10} {'new bytes':>10}   value")
        for off, val, phys in changes:
            print(f"{off:#09x} {blob[off:off+4].hex():>10} {out[off:off+4].hex():>10}   "
                  f"{val:#010x} -> {phys:#010x}")
        print(f"\npatched code block sha256 : {hashlib.sha256(bytes(out[:CODE_LEN])).hexdigest()}")
        print(f"patched data  block sha256 : {hashlib.sha256(bytes(out[CODE_LEN:])).hexdigest()}")
        print(f"patched whole binary sha256: {hashlib.sha256(bytes(out)).hexdigest()}")
        print("\nNOT patched: the literal pool word at file offset 0x1894 "
              "(0xFEF031CC) -- it is an addend, paired with 0x11230000 at 0x1890.")

    if args.full:
        for e in entries:
            print(f"\n### full reachable set from {e:#06x}")
            for addr, insn in sorted(all_reach[e].items()):
                print("   " + fmt(insn, dis))


if __name__ == "__main__":
    main()
