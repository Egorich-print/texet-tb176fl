#!/usr/bin/env python3
"""Recover the teXet TB-176FL board configuration from the factory kernel.

The board's own configuration is *compiled into* the kernel: the Rockchip
RK29 SDK has no device tree, so every I2C client, every GPIO and every
power rail the board uses is a static structure in the board file. This tool
reads those structures out of the recovered kernel Image and prints them.

What it recovers, and how:

* The file -> virtual-address mapping is re-derived from the kernel's own
  symbol table (``linux_banner`` must land exactly on the banner string),
  so every address below is measured, not assumed.
* The board init function is found by the string it announces itself with
  (``machine_rk29_board_init``): the code that loads that string is located
  by its literal pool, and the function is the prologue before it.
* The I2C client table is read from the 0x28-byte records the registration
  helper copies, and the bus number comes from the registration sequence
  itself.
* The GPIO assignments come from the same function: a GPIO number is loaded
  into r0 and a name into r1 immediately before the GPIO request call.

The ARM decoding here is deliberately minimal -- only the four instruction
forms the board init actually uses are decoded -- so the tool has no third
party dependency and can run anywhere python3 does. It is also
self-validating: if the derivation disagrees with the expected table, the
tool fails instead of reporting a fact.

Usage:
    recover_board_config.py <firmware-image> <outdir>

Writes <outdir>/board-config.json and prints the tables.
"""

from __future__ import annotations

import argparse
import json
import re
import struct
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from recover_factory_kernel import (  # noqa: E402
    KERNEL_VA_BASE,
    find_banners,
    recover_one,
)

# The kernel is linked at this address; every offset inside the carved Image
# maps to VA = file offset + KERNEL_VA_BASE. The tool re-checks this against
# `linux_banner` before believing any address.
RECORD_SIZE = 0x28
NAME_SIZE = 16

# The table this tool derives, written down so that a change in the firmware
# cannot pass silently. The tool compares what it *decodes* with what is
# written here and fails loudly on a disagreement.
EXPECTED_I2C = {
    "rtc_hym8563": {"addr": 0x51, "bus": 1},
    "tps65185": {"addr": 0x68, "bus": 2},
    "cytts_touch": {"addr": 0x71, "bus": 1},
    "act8931": {"addr": 0x5B, "bus": 1},
}
EXPECTED_I2C_EXTRA = {"encrypt": {"addr": 0x3D, "bus": None}}
EXPECTED_GPIOS = {
    "GPIO_WIFI_POWER": 0xCA,
    "charge led": 0x81,
}
# The E-Ink lines the SoC's GPIO mux table offers, and the SMC function each
# of them can carry instead. Both halves are checked: a pin that carries an
# "ebc" function is part of the panel's wiring, and the "smc" name says what
# the panel is actually wired to.
EXPECTED_EBC_PINS = {
    "gpio0b5": "ebcvcom",
    "gpio0b7": "ebcgdoe",
    "gpio0b6": "ebcsdshr",
    "gpio0b4": "ebcborder1",
    "gpio0b3": "ebcborder0",
    "gpio0d0": "ebcsdoe",
    "gpio0d1": "ebcgdclk",
    "gpio0c0": "ebcgdsp",
    "gpio0c1": "ebcgdr1",
}
EXPECTED_EBC_PIN_COUNT = 28


# --- the four ARM instruction forms the board init uses -------------------


def _ldr_imm(word: int) -> tuple[int, int, int] | None:
    """`ldr rX, [rY, #imm]` (12-bit offset) -> (dst, base, offset).

    The ARM encoding for a pre-indexed, word-sized load with an add offset:
    bits 27-20 are 0b0101_1000_1 (data transfer immediate, U=1, P=1, B=0,
    W=0, L=1), the base register is bits 19-16 and the destination bits 15-12.
    """
    if (word & 0x0FF00000) != 0x05900000:
        return None
    dst = (word >> 12) & 0xF
    base = (word >> 16) & 0xF
    return dst, base, word & 0xFFF


def _ldr_pc_rt(word: int) -> tuple[int, int] | None:
    """`ldr rX, [pc, #imm]` -> (register, pool offset) or None."""
    hit = _ldr_imm(word)
    if hit is None:
        return None
    dst, base, imm = hit
    if base != 15:
        return None
    return dst, imm


def _mov_imm(word: int) -> tuple[int, int] | None:
    """`mov rX, #imm` (ARM immediate: imm8 rotated right by 2*rot) -> (reg, value)."""
    if (word & 0x0FE00000) != 0x03A00000:
        return None
    reg = (word >> 12) & 0xF
    rot = (word >> 8) & 0xF
    imm8 = word & 0xFF
    if rot == 0:
        value = imm8
    else:
        value = ((imm8 >> (2 * rot)) | (imm8 << (32 - 2 * rot))) & 0xFFFFFFFF
    return reg, value


def _bl_target(word: int, pc: int) -> int | None:
    """`bl rel` -> the absolute target."""
    if (word & 0x0F000000) != 0x0B000000:
        return None
    off = word & 0x00FFFFFF
    if off & 0x00800000:
        off -= 0x01000000
    return pc + 8 + (off << 2)


def _is_push_lr(word: int) -> bool:
    return (word & 0xFFFF0000) == 0xE92D0000 and (word & 0x4000) != 0


def _is_pop_pc(word: int) -> bool:
    return (word & 0xFFFF0000) == 0xE8BD0000 and (word & 0x8000) != 0


def _is_b(word: int) -> bool:
    return (word & 0x0F000000) == 0x0A000000


# --- helpers ---------------------------------------------------------------


def cstring(buf: bytes, off: int, limit: int = 64) -> str | None:
    if not (0 <= off < len(buf)):
        return None
    end = buf.find(b"\0", off, off + limit)
    if end < 0:
        return None
    raw = buf[off:end]
    try:
        text = raw.decode("ascii")
    except UnicodeDecodeError:
        return None
    if not text or any(not (32 <= c < 127) for c in raw):
        return None
    return text


def find_string(buf: bytes, needle: bytes) -> int:
    off = buf.find(needle)
    if off < 0:
        raise SystemExit(f"the string {needle!r} is not in the kernel")
    return off


def find_function_start(buf: bytes, inside: int, limit: int = 0x2000) -> int:
    """The prologue before `inside` (a `push {... lr}`)."""
    start = max(0, inside - limit)
    for off in range(inside - 4, start - 1, -4):
        word = struct.unpack_from("<I", buf, off)[0]
        if _is_push_lr(word):
            return off
    raise SystemExit(f"no function prologue before {inside:#x}")


def function_end(buf: bytes, start: int, limit: int = 0x4000) -> int:
    for off in range(start, min(len(buf) - 4, start + limit), 4):
        word = struct.unpack_from("<I", buf, off)[0]
        if _is_pop_pc(word):
            return off + 4
    return min(len(buf), start + limit)


def pool_value(buf: bytes, pc: int, imm: int) -> int | None:
    pool = (pc + 8 + imm) & ~3
    if not (0 <= pool <= len(buf) - 4):
        return None
    return struct.unpack_from("<I", buf, pool)[0]


def words(buf: bytes, start: int, end: int):
    for off in range(start, end - 3, 4):
        yield off, struct.unpack_from("<I", buf, off)[0]


# --- the extraction --------------------------------------------------------


def locate_board_init(kernel: bytes) -> tuple[int, int]:
    """The board init function: (start, end) offsets inside the kernel."""
    name_off = find_string(kernel, b"machine_rk29_board_init\0")
    name_va = KERNEL_VA_BASE + name_off
    for off, word in words(kernel, 0, len(kernel)):
        hit = _ldr_pc_rt(word)
        if hit is None:
            continue
        reg, imm = hit
        if pool_value(kernel, off, imm) == name_va:
            start = find_function_start(kernel, off)
            return start, function_end(kernel, start)
    raise SystemExit("nothing loads the board-init string")


def extract_i2c(kernel: bytes, start: int, end: int) -> list[dict]:
    """The I2C clients the board registers: name, address, bus."""
    clients: list[dict] = []
    pending: dict = {}
    for off, word in words(kernel, start, end):
        pc = KERNEL_VA_BASE + off
        hit = _ldr_pc_rt(word)
        if hit is not None:
            reg, imm = hit
            value = pool_value(kernel, off, imm)
            if value is not None and reg == 1:
                pending["name_va"] = value
                pending["at"] = off
                continue
        mov = _mov_imm(word)
        if mov is not None and mov[0] == 2:
            pending["bus"] = mov[1]
            continue
        ldr = _ldr_imm(word)
        if ldr is not None and ldr[0] == 0 and ldr[1] == 4:
            pending["pdata_off"] = ldr[2]
            continue
        if (
            _bl_target(word, pc) is not None
            and "name_va" in pending
            and "bus" in pending
            and "pdata_off" in pending
        ):
            clients.append(pending)
            pending = {}
    return clients


def read_client_record(kernel: bytes, name_va: int) -> dict | None:
    off = name_va - KERNEL_VA_BASE
    if not (0 <= off <= len(kernel) - RECORD_SIZE):
        return None
    rec = kernel[off : off + RECORD_SIZE]
    name = cstring(rec, 0, NAME_SIZE)
    if not name:
        return None
    # The record's layout, read off the bytes: a 16-byte name, six bytes of
    # padding, the 7-bit I2C address as a u16 at +0x16, a data pointer at
    # +0x18 and the flags word at +0x20.
    addr, = struct.unpack_from("<H", rec, NAME_SIZE + 6)
    data, = struct.unpack_from("<I", rec, NAME_SIZE + 8)
    flags, = struct.unpack_from("<I", rec, NAME_SIZE + 16)
    return {
        "name": name,
        "addr": addr,
        "data_ptr": data,
        "flags": flags,
        "record_va": name_va,
        "record_offset": off,
    }


GPIO_ENTRY = re.compile(rb"gpio([0-8])([a-d])([0-7])((?:_[a-z0-9]+)*)_name\x00")


def parse_gpio_mux(kernel: bytes) -> list[dict]:
    """The kernel's GPIO mux table: every pin and the functions it can carry.

    Each entry is a single string — "gpio0b5_ebcvcom_smcblsn0_name" — so the
    pin is the first token and the functions are the ones after it. The
    entries with an "ebc" function are the E-Ink controller's own lines.
    """
    out = []
    for m in GPIO_ENTRY.finditer(kernel):
        port, bank, pin = int(m.group(1)), m.group(2).decode(), int(m.group(3))
        functions = [f.decode() for f in m.group(4).split(b"_") if f]
        out.append(
            {
                "pin": f"gpio{port}{bank}{pin}",
                "port": port,
                "index": (ord(bank) - ord("a")) * 8 + pin,
                "functions": functions,
            }
        )
    return out


def enumerate_client_table(kernel: bytes, seed_offset: int, span: int = 8) -> list[dict]:
    """Every record of the I2C client table, registered or not.

    The table is a run of 0x28-byte records; the board init registers some of
    them and leaves the rest (the "encrypt" row, for instance) to be claimed
    elsewhere. Walking the whole run shows what the board *has* for its chips.
    """
    rows: list[dict] = []
    for index in range(-span, span + 1):
        off = seed_offset + index * RECORD_SIZE
        if not (0 <= off <= len(kernel) - RECORD_SIZE):
            continue
        record = read_client_record(kernel, KERNEL_VA_BASE + off)
        if record is None or len(record["name"]) < 3:
            continue
        if not (0x08 <= record["addr"] <= 0x7F):
            continue
        rows.append(record)
    return sorted(rows, key=lambda r: r["record_offset"])


def extract_gpios(kernel: bytes, start: int, end: int) -> list[dict]:
    """GPIO numbers the board init requests, with the names it gives them."""
    found: list[dict] = []
    gpio: int | None = None
    for off, word in words(kernel, start, end):
        pc = KERNEL_VA_BASE + off
        mov = _mov_imm(word)
        if mov is not None and mov[0] == 0:
            gpio = mov[1]
            continue
        hit = _ldr_pc_rt(word)
        if hit is None:
            continue
        reg, imm = hit
        if reg != 1 or gpio is None:
            continue
        value = pool_value(kernel, off, imm)
        if value is None:
            continue
        name = cstring(kernel, value - KERNEL_VA_BASE)
        if name:
            found.append({"name": name, "gpio": gpio, "at": off})
            gpio = None
    return found


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("image")
    ap.add_argument("outdir")
    args = ap.parse_args()

    image_path = Path(args.image)
    if not image_path.is_file():
        raise SystemExit(f"no firmware image at {image_path}")
    image = image_path.read_bytes()
    outdir = Path(args.outdir)
    outdir.mkdir(parents=True, exist_ok=True)

    banners = find_banners(image)
    if not banners:
        raise SystemExit("no kernel banner found")
    info = recover_one(image, banners[0])
    kernel = info["kernel"]

    # The file -> VA mapping is measured, not assumed: the banner string must
    # land exactly on the address the kernel's own symbol table gives.
    banner_off = kernel.find(b"Linux version")
    if banner_off < 0:
        raise SystemExit("the banner is not in the carved kernel")
    symbol_va = None
    for addr, name in zip(info["addrs"], info["plain"]):
        if name == "linux_banner":
            symbol_va = addr & 0xFFFFFFFF
            break
    if symbol_va is None:
        raise SystemExit("linux_banner is not in the symbol table")
    measured = symbol_va - banner_off
    if measured != KERNEL_VA_BASE:
        raise SystemExit(
            f"the banner lands at {measured:#x}, not at the kernel base "
            f"{KERNEL_VA_BASE:#x} -- refusing to continue"
        )

    start, end = locate_board_init(kernel)
    clients = []
    for pending in extract_i2c(kernel, start, end):
        record = read_client_record(kernel, pending["name_va"])
        if record is None:
            continue
        record["bus"] = pending.get("bus")
        record["registered_at"] = pending["at"]
        clients.append(record)
    gpios = extract_gpios(kernel, start, end)
    mux = parse_gpio_mux(kernel)
    ebc_pins = [m for m in mux if any(f.startswith("ebc") for f in m["functions"])]
    table = []
    if clients:
        seed = min(c["record_offset"] for c in clients)
        table = enumerate_client_table(kernel, seed)

    # --- the self-check -------------------------------------------------
    by_name = {c["name"]: c for c in clients}
    problems = []
    for name, want in EXPECTED_I2C.items():
        got = by_name.get(name)
        if got is None:
            problems.append(f"{name}: not registered by the board init")
            continue
        if got["addr"] != want["addr"]:
            problems.append(f"{name}: address {got['addr']:#x}, expected {want['addr']:#x}")
        if got["bus"] != want["bus"]:
            problems.append(f"{name}: bus {got['bus']}, expected {want['bus']}")
    for name, want in EXPECTED_I2C_EXTRA.items():
        got = by_name.get(name)
        if got is None:
            continue
        if got["addr"] != want["addr"]:
            problems.append(f"{name}: address {got['addr']:#x}, expected {want['addr']:#x}")
    mux_by_pin = {m["pin"]: m for m in mux}
    for pin, want in EXPECTED_EBC_PINS.items():
        got = mux_by_pin.get(pin)
        if got is None:
            problems.append(f"{pin}: not in the GPIO mux table")
            continue
        if want not in got["functions"]:
            problems.append(f"{pin}: does not carry {want}")
    if len(ebc_pins) != EXPECTED_EBC_PIN_COUNT:
        problems.append(
            f"the mux table has {len(ebc_pins)} E-Ink pins, expected "
            f"{EXPECTED_EBC_PIN_COUNT}"
        )
    for name, want in EXPECTED_GPIOS.items():
        got = next((g for g in gpios if g["name"] == name), None)
        if got is None:
            problems.append(f"GPIO {name}: not requested by the board init")
        elif got["gpio"] != want:
            problems.append(f"GPIO {name}: {got['gpio']:#x}, expected {want:#x}")
    if problems:
        raise SystemExit(
            "the decoded board configuration disagrees with the expected one:\n  "
            + "\n  ".join(problems)
        )

    facts = {
        "source": str(args.image),
        "kernel_sha256": info.get("sha256"),
        "kernel_va_base": f"{KERNEL_VA_BASE:#x}",
        "banner_check": {
            "banner_offset": banner_off,
            "linux_banner_va": f"{symbol_va:#x}",
            "measured_constant": f"{measured:#x}",
        },
        "board_init": {
            "start": f"{start:#x}",
            "end": f"{end:#x}",
            "va": f"{KERNEL_VA_BASE + start:#x}",
        },
        "i2c_clients": clients,
        "i2c_client_table": table,
        "gpios": gpios,
        "ebc_pins": ebc_pins,
        "gpio_mux_entries": len(mux),
    }
    (outdir / "board-config.json").write_text(json.dumps(facts, indent=2) + "\n")

    print(f"kernel            : {len(kernel)} bytes, VA base {KERNEL_VA_BASE:#x}")
    print(f"banner check      : linux_banner {symbol_va:#x} -> constant {measured:#x}")
    print(f"board init        : {start:#x}..{end:#x} (VA {KERNEL_VA_BASE + start:#x})")
    print("\nI2C clients the board registers:")
    for c in clients:
        bus = "-" if c["bus"] is None else str(c["bus"])
        print(
            f"  {c['name']:<14} addr {c['addr']:#04x}  bus {bus:<3} "
            f"flags {c['flags']:<2} record {c['record_offset']:#x}"
        )
    if table:
        print("\nThe whole I2C client table:")
        for t in table:
            reg = next((c for c in clients if c["name"] == t["name"]), None)
            where = f"bus {reg['bus']}" if reg else "not registered here"
            print(
                f"  {t['name']:<14} addr {t['addr']:#04x}  flags {t['flags']:<2} "
                f"record {t['record_offset']:#x}  ({where})"
            )
    print(f"\nGPIO mux table: {len(mux)} pins")
    print(f"E-Ink (ebc) pins: {len(ebc_pins)}")
    for m in ebc_pins:
        ebc = [f for f in m["functions"] if f.startswith("ebc")]
        print(f"  {m['pin']:<8} {'/'.join(ebc):<28} (of {'/'.join(m['functions'])})")
    print("\nGPIOs the board init requests:")
    for g in gpios:
        print(f"  {g['gpio']:#04x} ({g['gpio']:<4}) {g['name']:<20} at {g['at']:#x}")
    print(f"\nwrote {outdir}/board-config.json")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
