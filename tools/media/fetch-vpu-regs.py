#!/usr/bin/env python3
"""Fetch the open-source RK3288 VPU register header, which also names our
RK29xx VPU's registers.

The TB-176FL's VPU is the same silicon as the RK3288's: the same base
addresses (`VEPU 0x10104000`, `VDPU 0x10104200`), the same 60-word decoder
register file, and the same `'l'`-magic ioctl ABI. Rockchip published the
driver for the RK3288 as source, so its register names and bit definitions
apply to the RK29xx VPU as well.

This tool fetches the header and prints the register names, so the mapping
can be re-checked instead of remembered.

Usage:
    tools/media/fetch-vpu-regs.py [outdir]
"""
from __future__ import annotations

import os
import re
import sys
import urllib.request

TREE = "https://github.com/friendlyarm/kernel-rockchip"
BRANCH = "release-4.4"
PATH = "drivers/media/platform/rockchip-vpu/rk3288_vpu_regs.h"
URL = f"https://raw.githubusercontent.com/friendlyarm/kernel-rockchip/{BRANCH}/{PATH}"

# The register file the RK29xx blob copies: hardware word index -> offset.
WORD_OFFSET = 0x4


def main(argv: list[str]) -> int:
    outdir = argv[0] if argv else "/tmp/vpu"
    os.makedirs(outdir, exist_ok=True)
    dest = os.path.join(outdir, "rk3288_vpu_regs.h")
    with urllib.request.urlopen(URL, timeout=60) as fh:
        data = fh.read()
    with open(dest, "wb") as fh:
        fh.write(data)
    print(f"{len(data)} bytes -> {dest}")
    print(f"source: {TREE} @ {BRANCH}:{PATH}\n")

    text = data.decode("utf-8", "replace")
    names: dict[int, str] = {}
    for m in re.finditer(r"^#define\s+(VDPU_REG_[A-Z_0-9]+)\s+(0x[0-9a-fA-F]+)\s*$", text, re.M):
        names.setdefault(int(m.group(2), 16), m.group(1))

    print(f"{'swreg':>5} {'offset':>7}  register")
    for word in range(0, 16):
        offset = word * WORD_OFFSET
        name = names.get(offset, "—")
        print(f"{word:>5} {offset:#07x}  {name}")

    print("\nThe bits the RK29xx blob's own code sets:")
    for label, pattern in (
        ("the decoder interrupt", r"VDPU_REG_INTERRUPT_DEC_IRQ\s+BIT\((\d+)\)"),
        ("the interrupt disable", r"VDPU_REG_INTERRUPT_DEC_IRQ_DIS\s+BIT\((\d+)\)"),
        ("the clock gate", r"VDPU_REG_CONFIG_DEC_CLK_GATE_E\s+BIT\((\d+)\)"),
    ):
        m = re.search(pattern, text)
        if m:
            print(f"  {label:<22} bit {m.group(1)}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
