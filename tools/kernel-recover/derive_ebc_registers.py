#!/usr/bin/env python3
"""Scan the factory EBC driver for every register offset it touches.

`crates/platform-rk29/src/regs.rs` carries the EBC register map that the
project uses. ADR 0009 says an address that is not verified must not appear —
the converse matters too: a register the factory driver *does* touch and that
is missing from the map is a gap.

This tool decodes the ARM instructions of the EBC driver functions in the
recovered kernel Image and collects:

  * `add/sub rX, rY, #imm` — the base+offset computations (the driver keeps
    the EBC base in a register and adds the offset before storing);
  * `ldr/str rT, [rN, #imm]` — direct accesses with an immediate offset.

Usage:
    tools/kernel-recover/derive_ebc_registers.py <kernel_0.Image> <System.map>
"""
from __future__ import annotations

import re
import struct
import sys

BASE_VA = 0xC0408000


def load_syms(path):
    syms = {}
    with open(path) as fh:
        for line in fh:
            parts = line.split(None, 2)
            if len(parts) == 3:
                syms.setdefault(parts[2].strip(), int(parts[0], 16))
    return syms


def ebc_symbols(syms):
    out = {}
    for name, addr in syms.items():
        if name.startswith(("ebc_", "rk29_ebc", "epd_lut")) or "ebc" in name.lower():
            out[name] = addr
    return out


def decode(word):
    """Return (kind, detail) for the ARM words we care about."""
    cond = (word >> 28) & 0xF
    if cond == 0xF:
        return None
    # data processing (immediate)
    if ((word >> 26) & 0x3) == 0 and ((word >> 25) & 1) == 1:
        op = (word >> 21) & 0xF
        imm12 = word & 0xFFF
        rot = (imm12 >> 8) & 0xF
        imm8 = imm12 & 0xFF
        val = ((imm8 >> (2 * rot)) | (imm8 << (32 - 2 * rot))) & 0xFFFFFFFF if rot else imm8
        return ("dp", (op, val))
    # load/store immediate
    if ((word >> 26) & 0x3) == 1 and ((word >> 25) & 1) == 1:
        up = (word >> 23) & 1
        byte = (word >> 22) & 1
        imm12 = word & 0xFFF
        off = imm12 if byte else imm12 << 2
        if not up:
            off = -off
        return ("ls", off)
    return None


def main() -> int:
    if len(sys.argv) < 3:
        print(__doc__)
        return 2
    data = open(sys.argv[1], "rb").read()
    syms = load_syms(sys.argv[2])
    ebcs = ebc_symbols(syms)
    if not ebcs:
        print("no EBC symbols in the map")
        return 1

    order = sorted(syms.items(), key=lambda kv: kv[1])
    addrs = sorted(set(ebcs.values()))
    lo, hi = min(addrs), max(addrs)
    print(f"EBC driver symbols: {len(ebcs)}  span {lo:#x}..{hi:#x}")

    # offsets used as base+offset (data processing immediates)
    dp_offsets = {}
    ls_offsets = {}
    for name, start in sorted(ebcs.items(), key=lambda kv: kv[1]):
        end = next((v for _, v in order if v > start), start + 0x400)
        if end - start > 0x800:
            end = start + 0x800
        for va in range(start, end - 3, 4):
            word = struct.unpack_from("<I", data, va - BASE_VA)[0]
            d = decode(word)
            if not d:
                continue
            kind, payload = d
            if kind == "dp":
                op, val = payload
                if op in (0b0100, 0b0010) and val <= 0x200:   # ADD / SUB
                    dp_offsets.setdefault(val, []).append(f"{name}+{va - start:#x}")
            else:
                if 0 <= payload <= 0x200:
                    ls_offsets.setdefault(payload, []).append(f"{name}+{va - start:#x}")

    print("\n-- base+offset computations (ADD/SUB immediates <= 0x200) --")
    for off in sorted(dp_offsets):
        print(f"  +{off:#05x}  {len(dp_offsets[off])}x   e.g. {dp_offsets[off][0]}")
    print("\n-- direct ldr/str offsets <= 0x200 --")
    for off in sorted(ls_offsets):
        print(f"  [{off:#05x}]  {len(ls_offsets[off])}x   e.g. {ls_offsets[off][0]}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
