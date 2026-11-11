#!/usr/bin/env python3
"""The factory's ACT8931 power-up recipe, read out of the recovered kernel.

The board's PMIC is programmed in exactly one place — `act8931_set_init` —
and this tool re-derives that recipe from the binary itself: which rails the
factory enables, at what voltage, in what mode, and in what order. Nothing
here is a datasheet guess: every number is the constant the factory's own
code passes to `regulator_set_voltage`.

Usage:
    act8931_rails.py [--kernel PATH] [--map PATH] [--va 0xC0448688] [--json]

Defaults:
    --kernel  /tmp/texet-work/kernel_0.Image   (recover_kernel.py)
    --map     /tmp/texet-work/System.map

The recipe is what the *factory* does at every boot (0.306 s, `shy 1224
act8931_set_init`). Our kernel programs none of it, so the recipe is also
the fallback candidate: if the E-Ink PMIC's supply is one of these rails,
the factory's own sequence is the thing to mirror.
"""
from __future__ import annotations

import argparse
import json
import os
import re
import struct
import sys

BASE_VA = 0xC0408000
DEFAULT_VA = 0xC0448688  # act8931_set_init

# The regulator framework's own entry points — the calls this script watches
# for. The names come from the kernel's own symbol table.
WATCH = {
    "regulator_get",
    "regulator_enable",
    "regulator_disable",
    "regulator_set_voltage",
    "regulator_get_voltage",
    "regulator_set_mode",
    "regulator_put",
}


def load_kernel(path: str) -> bytes:
    with open(path, "rb") as handle:
        return handle.read()


def load_symbols(path: str) -> dict[int, str]:
    syms: dict[int, str] = {}
    if not os.path.exists(path):
        return syms
    with open(path) as handle:
        for line in handle:
            parts = line.split(None, 2)
            if len(parts) == 3:
                try:
                    syms[int(parts[0], 16)] = parts[2].strip()
                except ValueError:
                    continue
    return syms


def cstring(data: bytes, va: int) -> str:
    off = va - BASE_VA
    if off < 0 or off >= len(data):
        return ""
    end = data.find(b"\0", off)
    if end < 0:
        return ""
    return data[off:end].decode("latin1")


def u32(data: bytes, va: int) -> int:
    off = va - BASE_VA
    if off < 0 or off + 4 > len(data):
        return 0
    return struct.unpack_from("<I", data, off)[0]


def disassemble(data: bytes, va: int, length: int):
    import capstone

    md = capstone.Cs(capstone.CS_ARCH_ARM, capstone.CS_MODE_ARM)
    md.detail = True
    off = va - BASE_VA
    return list(md.disasm(data[off : off + length], va))


def decode(data: bytes, insns, syms: dict[int, str]) -> list[dict]:
    """A tiny ARM interpreter: enough for this function's shape."""
    regs: dict[int, int] = {}
    out: list[dict] = []
    for insn in insns:
        mnemonic = insn.mnemonic
        ops = insn.op_str
        note = ""

        if mnemonic.startswith("ldr") and "[pc" in ops:
            # ARM: the literal pool is at PC + 8 (the instruction + 4 + the
            # offset). The value is the constant itself, not a pointer to it.
            dest = int(ops.split(",")[0].strip().lstrip("r"))
            imm = int(re.search(r"#(0x[0-9a-fA-F]+|\d+)", ops).group(1), 0)
            value = u32(data, insn.address + 8 + imm)
            regs[dest] = value
            note = f"=0x{value:08x}"
        elif mnemonic == "mov" and ops.startswith("r") and "#" in ops:
            dest = int(ops.split(",")[0].strip().lstrip("r"))
            value = int(re.search(r"#(0x[0-9a-fA-F]+|\d+)", ops).group(1), 0)
            regs[dest] = value
            note = f"=0x{value:x}"
        elif mnemonic == "mov":
            dest = int(ops.split(",")[0].strip().lstrip("r"))
            src = int(ops.split(",")[1].strip().lstrip("r"))
            regs[dest] = regs.get(src, 0)
            note = f"=r{src}"
        elif mnemonic == "bl":
            target = int(ops.lstrip("#"), 0)
            name = syms.get(target, f"0x{target:x}")
            note = name
            out.append(
                {
                    "va": insn.address,
                    "call": name,
                    "target": target,
                    "r0": regs.get(0),
                    "r1": regs.get(1),
                    "r2": regs.get(2),
                }
            )
        out.append(
            {
                "va": insn.address,
                "text": f"{mnemonic} {ops}".strip(),
                "note": note,
            }
        )
    return out


def recipe(data: bytes, decoded: list[dict], syms: dict[int, str]) -> list[dict]:
    """Walks the calls and rebuilds the recipe."""
    rails: list[dict] = []
    current: dict | None = None
    for item in decoded:
        call = item.get("call")
        if call is None:
            continue
        if call == "regulator_get":
            name = cstring(data, item["r1"] or 0)
            current = {
                "rail": name,
                "voltage_uv": None,
                "mode": None,
                "enabled": False,
                "disabled": False,
            }
            rails.append(current)
        elif call == "regulator_enable" and current is not None:
            current["enabled"] = True
        elif call == "regulator_disable" and current is not None:
            current["disabled"] = True
        elif call == "regulator_set_voltage" and current is not None:
            current["voltage_uv"] = item["r1"]
        elif call == "regulator_set_mode" and current is not None:
            current["mode"] = item["r1"]
        elif call == "regulator_put":
            current = None
    return rails


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--kernel", default="/tmp/texet-work/kernel_0.Image")
    parser.add_argument("--map", dest="map_path", default="/tmp/texet-work/System.map")
    parser.add_argument("--va", default=hex(DEFAULT_VA))
    parser.add_argument("--length", type=lambda s: int(s, 0), default=0x1E4)
    parser.add_argument("--json", action="store_true")
    parser.add_argument("--trace", action="store_true", help="print the disassembly")
    args = parser.parse_args()

    if not os.path.exists(args.kernel):
        print(
            f"the recovered kernel is missing: {args.kernel}\n"
            "run tools/kernel-recover/recover_kernel.py first",
            file=sys.stderr,
        )
        return 2

    data = load_kernel(args.kernel)
    syms = load_symbols(args.map_path)
    va = int(args.va, 0)
    insns = disassemble(data, va, args.length)
    decoded = decode(data, insns, syms)

    if args.trace:
        for item in decoded:
            note = f"   ; {item['note']}" if item.get("note") else ""
            print(f"{item['va']:08x}  {item['text']}{note}")

    rails = recipe(data, decoded, syms)
    if args.json:
        print(json.dumps(rails, indent=1))
        return 0

    print(f"the factory's ACT8931 power-up recipe (from {args.kernel}, va {va:#x})")
    print()
    print(f"{'rail':<12} {'voltage':>10}  {'mode':>4}  {'end state':<12}")
    for rail in rails:
        micro = rail["voltage_uv"]
        volts = f"{micro / 1_000_000:.2f} V" if micro else "-"
        state = "off" if rail["disabled"] else ("on" if rail["enabled"] else "-")
        print(
            f"{rail['rail']:<12} {volts:>10}  {str(rail['mode']):>4}  {state:<12}"
        )
    print()
    print("the order is the factory's: enable -> set_voltage -> set_mode -> put")
    print("mode 8 is the ACT's own 'normal' (on) mode")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
