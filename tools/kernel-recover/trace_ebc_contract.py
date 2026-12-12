#!/usr/bin/env python3
"""Stage 1 contract trace: EBC REG 0x24/0x28 and the TPS65185 ENABLE register.

Re-derives three yes/no facts from research/device/rkflashtool/kernel-from-device.bin
per docs/EMULATOR-PLAN.md section 3: (1) does the image-address pair ever take a
non-zero second word, and which code stores 0x24/0x28; (2) is 0x24/0x28 ever read
back; (3) does anything write 0x3F to the TPS65185 ENABLE register (0x01)?

The EBC iobase is recognised only by the driver's own idiom: in a function whose
kallsyms name contains "ebc", "ldr rD, [rCtx, #0xd8]" yields the register base.
Nothing is executed. Every row prints the file offset (VA - 0xC0408000), the
symbol and the instruction, so each claim is re-derived from the image.

    PYTHONPATH=tools/kernel-recover python3 -B tools/kernel-recover/trace_ebc_contract.py
"""

from __future__ import annotations

import bisect, hashlib, re, struct
from pathlib import Path

import capstone

from recover_factory_kernel import KERNEL_VA_BASE as B, find_kallsyms_array

IMAGE = Path(__file__).resolve().parents[2] / "research/device/rkflashtool/kernel-from-device.bin"
IMG = IMAGE.read_bytes()
ADDRS, PLAIN = (lambda k: (k["addrs"], k["plain"]))(find_kallsyms_array(IMG))
NAMES = {n: a for a, n in zip(ADDRS, PLAIN)}
IOBASE, PAIR = 0xd8, (0x24, 0x28)
KEPT = ("r4", "r5", "r6", "r7", "r8", "r9", "r10", "r11", "sl", "sb", "fp")
STORES = ("str", "strb", "strh", "strd", "strt")
NOWRITE = STORES + ("push", "stm", "cmp", "cmn", "tst", "teq", "b", "bx", "bl", "blx")
STEMS = ("str", "ldr", "mov", "movw", "mvn", "add", "sub", "orr", "and", "bic", "cmp",
         "cmn", "tst", "teq", "bl", "b", "bx", "blx", "ldm", "stm", "push")
CONDS = ("eq", "ne", "cs", "hs", "cc", "lo", "mi", "pl", "vs", "vc", "hi", "ls", "ge", "lt", "gt", "le")
DRIVER = re.compile(r"papyrus|tps65185|ebc")
IMM = re.compile(r"(r\d+|ip|sp|lr|sl|sb|fp)")
MD = capstone.Cs(capstone.CS_ARCH_ARM, capstone.CS_MODE_ARM)
MD.detail = MD.skipdata = True
INS = [i for i in MD.disasm(IMG[: NAMES["_etext"] - B], B) if i.id]
IA = [i.address for i in INS]
off = lambda i: i.address - B                 # file offset of an instruction
fname = lambda va: symof(va).split("+")[0]    # function holding an address


def symof(va):
    i = bisect.bisect_right(ADDRS, va) - 1
    return "?" if i < 0 else PLAIN[i] + (f"+{va - ADDRS[i]:#x}" if va != ADDRS[i] else "")


def fn_lo(va):
    return bisect.bisect_left(IA, ADDRS[bisect.bisect_right(ADDRS, va) - 1])


def mn(i):
    """Mnemonic without a condition suffix (strne -> str, bls -> b)."""
    m = i.mnemonic.split(".")[0]
    return next((m[:-2] for c in CONDS if m.endswith(c) and m[:-2] in STEMS), m)


def written(i):
    ok = bool(i.operands) and i.operands[0].type == capstone.CS_OP_REG and mn(i) not in NOWRITE
    return i.reg_name(i.operands[0].reg) if ok else None


def mem_of(i):
    return next(((i.reg_name(o.mem.base), o.mem.disp) for o in i.operands
                 if o.type == capstone.CS_OP_MEM and o.mem.base), None)


def stored(i):
    o = i.operands[0] if mn(i) in STORES else None
    return i.reg_name(o.reg) if o is not None and o.type == capstone.CS_OP_REG else None


def root(reg, n, lo):
    """Root register of a mov copy chain (mov r3, r0 -> r0)."""
    j = n - 1
    while j >= lo and n - j <= 60:
        i = INS[j]
        if mn(i) == "mov" and written(i) == reg:
            src = i.op_str.split(",")[1].strip()
            return root(src, j, lo) if IMM.fullmatch(src) else reg
        j -= 1
    return reg


def store_to(j, base, at, lo):
    """Latest store of the shadow idiom: same root base register, same offset."""
    want, k = root(base, j, lo), j - 1
    while k >= lo and j - k <= 400:
        m = mem_of(INS[k])
        if m and stored(INS[k]) and m[1] == at and root(m[0], k, lo) == want:
            return k
        k -= 1
    return None


def origin(n, reg, lo, depth=0):
    """Printable origin of the value in reg just before instruction n."""
    j = n - 1
    while j >= lo and n - j <= 400:
        i = INS[j]
        if mn(i) in ("bl", "blx") and reg not in KEPT:
            return f"{reg} clobbered by the call at {off(i):#x}"
        if written(i) != reg:
            j -= 1
            continue
        m, expr = mn(i), f"{i.mnemonic} {i.op_str}"
        if m in ("mov", "movw", "mvn", "mvnw"):
            src = i.op_str.split(",")[1].strip()
            if not src.startswith("#"):
                return origin(j, src, lo, depth + 1) if IMM.fullmatch(src) and depth < 4 else expr
            v = int(src[1:], 0)
            v = (~v) & 0xFFFFFFFF if m.startswith("mvn") else v
            return f"const {v:#x}" + (" (ZERO)" if v == 0 else "")
        mem = mem_of(i)
        if not (m.startswith("ldr") and mem):
            return expr
        base, at = mem
        if base == "pc":
            return f"const {struct.unpack_from('<I', IMG, ((i.address + 8 + at) & ~3) - B)[0]:#x}"
        if at == IOBASE and "ebc" in fname(i.address):
            return "EBC iobase (ctx+0xd8)"
        s = store_to(j, base, at, lo)
        if s is not None and depth < 4:
            return origin(s, stored(INS[s]), lo, depth + 1)
        bp = origin(j, base, lo, depth + 1)
        return f"memory [{bp[8:-1]}+{at:#x}]" if bp.startswith("memory [") and depth < 4 else f"memory [{base}+{at:#x}]"
    return f"argument {reg} of the function" if n - lo < 8 else f"{reg}: no definition in the function"


def row(i, tail=""):
    print(f"{off(i):>8x} {symof(i.address):28} {i.mnemonic:6} {i.op_str:26}{tail}")


def callee(c):
    try:
        return symof(int(c.op_str.lstrip("#"), 16)).split("+")[0]
    except ValueError:
        return "indirect"


def main():
    print(f"image {IMAGE.name} {len(IMG)} B  sha256 {hashlib.sha256(IMG).hexdigest()}")
    print(f"kallsyms {len(ADDRS)} symbols; _etext {NAMES['_etext']:#x}; EBC iobase ctx+{IOBASE:#x}; {len(INS)} instructions")
    print("\n== Q1/Q2  REG 0x24 / 0x28 on the EBC iobase")
    second, loads = [], []
    for n, i in enumerate(INS):
        mem, m = mem_of(i), mn(i)
        if not mem or mem[1] not in PAIR or not m.startswith(("str", "ldr")):
            continue
        if not origin(n, mem[0], fn_lo(i.address)).startswith("EBC iobase"):
            continue
        if m.startswith("ldr"):
            loads.append((i, mem[1]))
            row(i, f" -> READS REG {mem[1]:#x}")
        else:
            v = origin(n, stored(i), fn_lo(i.address))
            row(i, f" -> writes {v}")
            second += [(i, v)] if mem[1] == 0x28 else []
    print("\n== Q1  ops table at ctx+0x134: the only route into ebc_image_addr_set")
    ops = next((int(v[6:], 16) for n, i in enumerate(INS)
                if mem_of(i) and stored(i) and mem_of(i)[1] == 0x134 and DRIVER.search(fname(i.address))
                for v in [origin(n, stored(i), fn_lo(i.address))] if v.startswith("const")), None)
    print(f"    ops pointer {ops:#x} (installed in {fname(NAMES['rk29_ebc_probe'])})" if ops else "    ops not found")
    for n, i in enumerate(INS):
        mem = mem_of(i)
        if not ops or i.mnemonic != "ldr" or not i.op_str.startswith("pc, [") or not mem or mem[1] > 0x1c:
            continue
        if origin(n, mem[0], fn_lo(i.address)) != "memory [r4+0x134]":
            continue
        tgt = struct.unpack_from("<I", IMG, ops - B + mem[1])[0]
        row(i, f" -> slot +{mem[1]:#04x} = {symof(tgt)}")
        if tgt == NAMES["ebc_image_addr_set"]:
            lo = fn_lo(i.address)
            print(f"    r1 = {origin(n, 'r1', lo)};  r2 = {origin(n, 'r2', lo)}")
    print("\n== Q1  direct bl call sites (not through the table)")
    for name in ("ebc_image_addr_set", "ebc_frame_start", "ebc_register_update"):
        s = [i for i in INS if i.mnemonic == "bl" and i.op_str == f"#{NAMES[name]:#x}"]
        print(f"    {name:22} {len(s)}: " + ", ".join(f"{off(x):#x} in {fname(x.address)}" for x in s))
    print("\n== Q3  papyrus_hw_setreg(reg, value) constants")
    writes = []
    for n, i in enumerate(INS):
        if i.mnemonic != "bl" or i.op_str != f"#{NAMES['papyrus_hw_setreg']:#x}":
            continue
        lo = fn_lo(i.address)
        reg, val = origin(n, "r1", lo), origin(n, "r2", lo)
        writes.append((i, reg, val))
        row(i, f" reg={reg:26} val={val}" + ("  <- ENABLE 0x01" if reg == "const 0x1" else ""))
    print("\n== Q3  0x3f constants: in driver functions, and any that reach an i2c write")
    n_3f = n_hit = 0
    for n, i in enumerate(INS):
        if "#0x3f" in i.op_str.lower() and DRIVER.search(fname(i.address)) and mn(i) in ("mov", "movw", "mvn"):
            row(i, f" -> {origin(n + 1, written(i), fn_lo(i.address))}")
        if mn(i) not in ("mov", "movw", "mvn"):
            continue
        v = origin(n + 1, written(i), fn_lo(i.address))
        if not v.startswith("const") or int(v[6:].split()[0], 16) & 0xFF != 0x3F:
            continue
        n_3f += 1
        hit = [c for c in INS[n + 1: n + 10] if mn(c) in ("bl", "blx") and ("i2c" in callee(c) or callee(c) == "papyrus_hw_setreg")]
        if hit:
            n_hit += 1
            row(i, f" = {v[6:]} -> {callee(hit[0])}")
    print(f"    {n_3f} constant(s) with low byte 0x3f; {n_hit} within 9 instructions of an i2c write")
    en = [v for _, r, v in writes if r == "const 0x1"]
    live = [(i, v) for i, v in second if "ZERO" not in v]
    print("\n== answers")
    print(f"Q1 second word of the image pair: {'YES (not proven zero)' if live else 'NO'}  - {len(second)} store(s) to 0x28, {len(live)} not a zero constant")
    for i, v in live:
        print(f"    {off(i):#x} {symof(i.address)} -> {v}")
    print(f"Q2 read-back of 0x24/0x28: {'YES' if loads else 'NO'}  (0x24: {sum(1 for _, r in loads if r == 0x24)}, 0x28: {sum(1 for _, r in loads if r == 0x28)})")
    print(f"Q3 literal 0x3f to ENABLE 0x01: {'YES' if 'const 0x3f' in en else 'NO'}  - {len(en)} write(s) to reg 0x01, values " + ", ".join(sorted(set(en))))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
