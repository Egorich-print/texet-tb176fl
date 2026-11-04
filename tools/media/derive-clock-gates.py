#!/usr/bin/env python3
"""Compute the clock-gate register and bit for every clock the VPU needs.

The gate registers live in the CRU, and the mapping from a clock id to a
register/bit is computed by the clock driver, not written down in a header.
The factory kernel's `gate_mode` (`0xC043C930`) does it in four instructions:

    id  = clk->id                      ; [r0+0x44]
    off = (id >> 5) * 4 + 0x5C          ; the gate register's offset in the CRU
    bit = id & 0x1F                     ; the bit inside that register

and the CRU base is `RK29_CRU_BASE` = `RK29_ADDR_BASE1` = `0xFED00000` (the
value the kernel's own clock functions use, e.g. `arm_pll_clk_set_rate`).

The clock *ids* come from the tree's `cru.h` enum, which is public source.
This tool fetches it, evaluates the enum, applies the formula and prints the
answer for the clocks the VPU driver touches.

Usage:
    tools/media/derive-clock-gates.py [outdir]
"""
from __future__ import annotations

import os
import re
import sys
import urllib.request

TREE = "https://github.com/DJNoXD/rockchip-kernel-rk2918"
REF = "39c3d4980d3a7451d5d7e0d7f64feb03f5516d72"
BASE = f"https://raw.githubusercontent.com/DJNoXD/rockchip-kernel-rk2918/{REF}/arch/arm/mach-rk29/include/mach"

# The formula from the factory kernel's gate_mode (0xC043C930).
GATE_OFFSET_FORMULA = "((id >> 5) * 4) + 0x5C"
GATE_BIT_FORMULA = "id & 0x1F"

INTEREST = (
    "ACLK_VEPU", "ACLK_DDR_VEPU", "ACLK_VDPU", "ACLK_DDR_VDPU",
    "HCLK_VEPU", "HCLK_VDPU", "HCLK_CPU_VCODEC",
    "ACLK_LCDC", "HCLK_LCDC", "HCLK_EBOOK",
)


def fetch(name: str, outdir: str) -> str:
    dest = os.path.join(outdir, name)
    with urllib.request.urlopen(f"{BASE}/{name}", timeout=60) as fh:
        data = fh.read()
    with open(dest, "wb") as fh:
        fh.write(data)
    return data.decode("utf-8", "replace")


def enum_ids(text: str, first: str) -> dict[str, int]:
    """Evaluate the clock-gate enum, honouring explicit values."""
    start = text.index(first)
    block_start = text.rfind("enum", 0, start)
    block_end = text.index("};", start)
    block = text[block_start:block_end]
    out: dict[str, int] = {}
    value = 0
    for raw in block.split("\n"):
        line = raw.split("/*")[0].split("//")[0].strip().rstrip(",")
        if not line or line.startswith("enum") or line.startswith("{"):
            continue
        if "=" in line:
            name, val = [x.strip() for x in line.split("=")]
            try:
                value = int(val, 0)
            except ValueError:
                continue
        else:
            name = line
        m = re.fullmatch(r"CLK_GATE_(\w+)", name)
        if m:
            out[m.group(1)] = value
            value += 1
    return out


def main(argv: list[str]) -> int:
    outdir = argv[0] if argv else "/tmp/vpu"
    os.makedirs(outdir, exist_ok=True)
    cru = fetch("cru.h", outdir)
    iomap = fetch("rk29_iomap.h", outdir)

    base1 = re.search(r"#define\s+RK29_ADDR_BASE1\s+(0x[0-9a-fA-F]+)", iomap)
    cru_base = int(base1.group(1), 16) if base1 else 0xFED00000

    ids = enum_ids(cru, "CLK_GATE_ACLK_CPU")
    print(f"RK29_CRU_BASE = {cru_base:#x}")
    print(f"gate offset = {GATE_OFFSET_FORMULA}, bit = {GATE_BIT_FORMULA}\n")
    print(f"{'clock':<18} {'id':>4}  {'gate register':>16}  bit")
    for name in INTEREST:
        if name not in ids:
            continue
        clk_id = ids[name]
        offset = (clk_id >> 5) * 4 + 0x5C
        print(f"{name:<18} {clk_id:>4}  {cru_base + offset:#018x}  {clk_id & 0x1F}")
    print(f"\nsource: {TREE} @ {REF}:arch/arm/mach-rk29/include/mach/{{cru.h,rk29_iomap.h}}")
    print("formula: the factory kernel's gate_mode @0xC043C930")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
