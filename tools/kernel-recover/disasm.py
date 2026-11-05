#!/usr/bin/env python3
"""Annotated ARM disassembler for a recovered factory kernel Image.

Usage: disasm.py <symbol|va_hex> [<length>]
Requires: /tmp/texet-work/{kernel_0.Image,System.map} (recover_kernel.py) and
the capstone package.
"""
import re, struct, sys
import capstone

WORK = "/tmp/texet-work"
BASE_VA = 0xC0408000
data = open(f"{WORK}/kernel_0.Image", "rb").read()

syms = {}
for line in open(f"{WORK}/System.map"):
    parts = line.split(None, 2)
    if len(parts) == 3:
        syms[int(parts[0], 16)] = parts[2].strip()
addr_sorted = sorted(syms)

def sym_of(va):
    lo, hi = 0, len(addr_sorted)
    while lo < hi:
        mid = (lo + hi) // 2
        if addr_sorted[mid] <= va: lo = mid + 1
        else: hi = mid
    if lo == 0: return None
    a = addr_sorted[lo - 1]
    return f"{syms[a]}+{va-a:#x}" if va != a else syms[a]

def word(va):
    off = va - BASE_VA
    if 0 <= off <= len(data) - 4:
        return struct.unpack_from("<I", data, off)[0]
    return None

md = capstone.Cs(capstone.CS_ARCH_ARM, capstone.CS_MODE_ARM)
md.detail = True

def dis(start_va, length):
    off = start_va - BASE_VA
    code = data[off:off+length]
    out = []
    for insn in md.disasm(code, start_va):
        line = f"{insn.address:08x}  {insn.bytes.hex():<10} {insn.mnemonic:<8} {insn.op_str}"
        ann = []
        if insn.group(capstone.CS_GRP_JUMP) or insn.group(capstone.CS_GRP_CALL) or insn.mnemonic == "b":
            try:
                tgt = int(insn.op_str.replace("#", "").split(",")[0], 16)
                s = sym_of(tgt)
                if s: ann.append(f"-> {s}")
            except ValueError:
                pass
        m = re.match(r"(\w+), \[pc, #(0x[0-9a-fA-F]+|-?\d+)\]", insn.op_str)
        if m and insn.mnemonic.startswith("ldr"):
            imm = int(m.group(2), 0)
            pool = (insn.address + 8 + imm) & ~3
            v = word(pool)
            if v is not None:
                ann.append(f"; pool[{pool:#x}]={v:#x}")
                s = sym_of(v) if 0xC0000000 <= v < 0xC1000000 else None
                if s: ann.append(f"({s})")
        if ann:
            line += "  " + " ".join(ann)
        out.append(line)
    return "\n".join(out)

if __name__ == "__main__":
    arg = sys.argv[1]
    if re.fullmatch(r"[0-9a-fA-F]{8}", arg):
        va = int(arg, 16)
    else:
        va = next((a for a, n in syms.items() if n == arg), None)
        if va is None:
            sys.exit(f"symbol {arg} not found")
    length = int(sys.argv[2], 0) if len(sys.argv) > 2 else 0x100
    print(dis(va, length))
