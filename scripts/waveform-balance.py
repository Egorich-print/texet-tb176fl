#!/usr/bin/env python3
"""The **drive balance** of this board's own waveform tables.

What it is
----------
The vendor's tables are indexed by **(target grey, the tone the driver carries
for the pixel)** (`E-281`). Every phase of a table holds, for each such pair,
a two-bit **drive code**: `0` — no drive, `1` — one polarity, `2` — the other
(`3` never appears in the rows this board drives). Counting the two polarities
over the whole waveform gives the **balance** of the pair: how many more
pulses push it towards the target than away from it.

The balance is the quantitative form of the two boolean masks the project
pins in `crates/platform-rk29/src/waveform.rs`
(`BOARD_DRIVE_PAIRS`, `BOARD_STILL_PAIRS`): a pair with a **zero** balance is
a pair the waveform does not move — the pixel keeps its tone, ghost included
(`E-282`) — and a pair with a large balance is pushed hard.

Why it matters here
-------------------
The residual image is measured by photographing the glass after the
calibration pattern's stages (`research/simulator/RESIDUAL-EXPERIMENT.md`),
and the photograph is read per patch: sixteen patches, sixteen
`(old → target)` pairs, sixteen residues. The balance says **how hard the
board's own table pushes each of those pairs** — from two pulses to
twenty-one — so the measurement is read against a number that is *not* a
constant, and a residue that turns out to differ between the patches means
something the table already predicted.

This tool reads the **container on the disk** (`E-209`) with the project's own
decoder (`tools/kernel-recover/decode_waveform.py`) and prints the balance.
It writes no flash and touches no hardware.

Usage
-----
    scripts/waveform-balance.py                       # the three modes at 22 C
    scripts/waveform-balance.py --mode 3 --temp 10    # one mode, one band
    scripts/waveform-balance.py --json out.json       # machine-readable
    scripts/waveform-balance.py --self-test           # the built-in test

Exit codes: 0 = printed, 1 = the container could not be read, 2 = usage.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(REPO / "tools" / "kernel-recover"))

import decode_waveform  # noqa: E402

# The container this board's own loader stages into the EBC window.
DEFAULT_BLOB = REPO / "research" / "eink" / "artifacts" / "waveform-tb176fl-board.rkf"

# The three refresh kinds the compositor drives, and the vendor mode id each
# of them is (`texet_platform_rk29::mode::ModeKind::representative`).
COMPOSITOR_MODES = (
    (3, "EPD_FULL_GL16", "the full refresh"),
    (7, "EPD_PART_GC16", "the partial refresh"),
    (12, "EPD_A2", "the fast monochrome pass"),
)

# The drive codes, as the tables carry them.
NO_DRIVE = 0
PUSH_ONE = 1
PUSH_TWO = 2


def load_blob(path: Path) -> bytes:
    blob = path.read_bytes()
    verdict = decode_waveform.validate(blob)
    if not verdict["ok"]:
        raise SystemExit(
            f"waveform-balance: {path} is not a waveform container the kernel "
            f"would accept: {verdict.get('why')}"
        )
    return blob


def mode_slot(mode_id: int) -> int:
    """The slot a refresh-mode id dispatches to (the factory's own table)."""
    if not 0 <= mode_id < len(decode_waveform.MODE_SLOTS):
        raise SystemExit(f"waveform-balance: no mode {mode_id}")
    return decode_waveform.MODE_SLOTS[mode_id]


def slot_of(result: dict, slot: int) -> dict:
    for entry in result["slots"]:
        if entry["slot"] == slot:
            return entry
    raise SystemExit(f"waveform-balance: the container has no slot {slot}")


def record_at(slot: dict, band: int) -> dict:
    for record in slot["records"]:
        if record["band"] == band:
            return record
    raise SystemExit(f"waveform-balance: slot {slot['slot']} has no band {band}")


def phase_table(record: dict) -> bytes:
    """The record's expanded table: `phases × 64` bytes."""
    expanded = record.get("expanded_hex") or ""
    table = bytes.fromhex(expanded)
    if len(table) != record["phases"] * 64:
        raise SystemExit(
            f"waveform-balance: the record's table is {len(table)} B, not "
            f"{record['phases'] * 64} B"
        )
    return table


def balance(table: bytes, phases: int) -> list[list[int]]:
    """The balance of every `(target, carried)` pair.

    Rows are the **target** grey, columns the **tone the driver carries**.
    A cell is the number of drive pulses towards the target minus the number
    away from it — zero means the waveform does not move that pixel at all.
    """
    out = [[0] * 16 for _ in range(16)]
    for target in range(16):
        for carried in range(16):
            balance_value = 0
            for phase in range(phases):
                base = phase * 64 + target * 4
                word = int.from_bytes(table[base:base + 4], "little")
                code = (word >> (2 * carried)) & 3
                if code == PUSH_ONE:
                    balance_value += 1
                elif code == PUSH_TWO:
                    balance_value -= 1
                elif code != NO_DRIVE:
                    raise SystemExit(
                        f"waveform-balance: the table carries the code {code}, "
                        f"which this project has not seen"
                    )
            out[target][carried] = balance_value
    return out


def still_pairs(matrix: list[list[int]]) -> list[tuple[int, int]]:
    return [
        (target, carried)
        for target in range(16)
        for carried in range(16)
        if matrix[target][carried] == 0
    ]


def collapsed_groups(pairs: list[tuple[int, int]]) -> list[list[int]]:
    """The groups of greys the waveform cannot tell apart.

    A pair on the diagonal is a pixel that is already at its target. The
    other zero pairs come in couples: the greys collapse into eleven
    distinguishable states (`E-282`).
    """
    groups: list[list[int]] = []
    for target, carried in pairs:
        if target == carried:
            continue
        if any(target in group and carried in group for group in groups):
            continue
        group = sorted({target, carried} | {
            other for other_target, other in pairs
            if other_target == target and other != target
        })
        groups.append(group)
    return groups


def anti_diagonal(matrix: list[list[int]]) -> list[tuple[int, int, int]]:
    """The pairs the residual experiment measures.

    The pattern's residual ladder asks each level for the opposite end of the
    scale, and the differential stage asks for the base picture again — so
    the pairs are `(15 − level → level)`, the **anti-diagonal**
    (`crates/eink-core/src/pattern.rs`).
    """
    out = []
    for level in range(16):
        old = 15 - level
        target = level
        out.append((old, target, matrix[target][old]))
    return out


def report_mode(result: dict, mode_id: int, name: str, what: str, temp: int) -> dict:
    slot_number = mode_slot(mode_id)
    slot = slot_of(result, slot_number)
    band = decode_waveform.band_for_temp(slot["bands"], temp)
    record = record_at(slot, band)
    phases = record["phases"]
    matrix = balance(phase_table(record), phases)
    zeros = still_pairs(matrix)
    groups = collapsed_groups(zeros)

    extremes = max(abs(value) for row in matrix for value in row)
    signs_follow = all(
        (matrix[target][carried] > 0 and target > carried)
        or (matrix[target][carried] < 0 and target < carried)
        or matrix[target][carried] == 0
        for target in range(16)
        for carried in range(16)
    )

    print(f"mode {mode_id} ({name}) — {what}")
    print(f"  slot {slot_number} (0x{slot['temp_base']:X} row), "
          f"band {band} ({decode_waveform.band_temp(slot['bands'], band)} C), "
          f"{phases} phases")
    print("  the balance — rows: the target grey, columns: the tone carried")
    print("        " + "".join(f"{carried:4d}" for carried in range(16)))
    for target in range(16):
        print(f"    {target:2d}: " + "".join(f"{matrix[target][carried]:4d}"
                                            for carried in range(16)))
    print(f"  the pairs the waveform leaves alone (a zero balance): {len(zeros)}")
    print(f"    on the diagonal: {sum(1 for t, c in zeros if t == c)}")
    if groups:
        print("    in the collapsed groups: "
              + " ".join("{" + ",".join(str(g) for g in group) + "}"
                        for group in groups))
    print(f"  the strongest drive: {extremes} pulses")
    print(f"  the sign always follows target − carried: {signs_follow}")
    print("  the residual experiment's pairs (the anti-diagonal):")
    print("    old → target   distance   balance")
    for old, target, value in anti_diagonal(matrix):
        print(f"      {old:2d} → {target:2d}      {target - old:+3d}      {value:+4d}")

    return {
        "mode": mode_id,
        "name": name,
        "what": what,
        "slot": slot_number,
        "temp_base": slot["temp_base"],
        "band": band,
        "phases": phases,
        "balance": matrix,
        "still_pairs": zeros,
        "collapsed_groups": groups,
        "strongest": extremes,
        "sign_follows_target_minus_carried": signs_follow,
        "anti_diagonal": [
            {"old": old, "target": target, "distance": target - old,
             "balance": value}
            for old, target, value in anti_diagonal(matrix)
        ],
    }


def self_test() -> int:
    """A synthetic table with a known balance must come back with it.

    The tool's whole value is the number it prints, so the number is checked
    against a table whose balance is known by construction: three phases,
    two of one polarity and one of the other, for one pair.
    """
    print("waveform-balance: self-test — a synthetic table with a known balance")
    phases = 3
    table = bytearray(phases * 64)
    # Target 5, carried 2: two "push one" phases and one "push two" phase.
    for phase in (0, 1):
        base = phase * 64 + 5 * 4
        word = PUSH_ONE << (2 * 2)
        table[base:base + 4] = word.to_bytes(4, "little")
    base = 2 * 64 + 5 * 4
    table[base:base + 4] = (PUSH_TWO << (2 * 2)).to_bytes(4, "little")

    matrix = balance(bytes(table), phases)
    failures = []
    if matrix[5][2] != 1:
        failures.append(f"the pair (5, 2) balances to {matrix[5][2]}, not 1")
    if matrix[5][3] != 0:
        failures.append(f"the pair (5, 3) balances to {matrix[5][3]}, not 0")
    if matrix[2][5] != 0:
        failures.append(f"the pair (2, 5) balances to {matrix[2][5]}, not 0")
    # Every other pair is untouched.
    others = [
        (target, carried)
        for target in range(16)
        for carried in range(16)
        if (target, carried) != (5, 2) and matrix[target][carried] != 0
    ]
    if others:
        failures.append(f"pairs that should be quiet are not: {others[:4]}")

    if failures:
        for failure in failures:
            print(f"  FAIL: {failure}", file=sys.stderr)
        print("waveform-balance: self-test FAILED", file=sys.stderr)
        return 1
    print("waveform-balance: self-test passed", file=sys.stderr)
    return 0


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(
        prog="waveform-balance.py",
        description="The drive balance of this board's own waveform tables.",
        epilog=(
            "examples:\n"
            "  scripts/waveform-balance.py\n"
            "  scripts/waveform-balance.py --mode 12 --temp 5\n"
            "  scripts/waveform-balance.py --json /tmp/balance.json\n"
            "  scripts/waveform-balance.py --self-test\n"
        ),
        formatter_class=argparse.RawDescriptionHelpFormatter,
    )
    parser.add_argument("--blob", default=str(DEFAULT_BLOB),
                        help="the waveform container (default: this board's own)")
    parser.add_argument("--temp", type=int, default=22,
                        help="the panel temperature in degrees (default: 22)")
    parser.add_argument("--mode", type=int, default=None,
                        help="one vendor mode id (default: all three)")
    parser.add_argument("--json", default=None,
                        help="write the balance as JSON to this path")
    parser.add_argument("--self-test", action="store_true",
                        help="run the built-in test and exit")
    args = parser.parse_args(argv)

    if args.self_test:
        return self_test()

    blob_path = Path(args.blob)
    if not blob_path.is_file():
        print(f"waveform-balance: {blob_path} is not on this machine",
              file=sys.stderr)
        return 1

    blob = load_blob(blob_path)
    digest = hashlib.sha256(blob).hexdigest()
    result = decode_waveform.decode_blob(blob)

    print(f"waveform-balance: {blob_path}")
    print(f"  sha256 {digest}")
    print(f"  the container declares the panel "
          f"{blob[0x2C:0x2C + 33].split(b'\\x1f')[0].decode('ascii', 'replace')}")
    print()

    modes = COMPOSITOR_MODES
    if args.mode is not None:
        modes = tuple(m for m in COMPOSITOR_MODES if m[0] == args.mode)
        if not modes:
            print(f"waveform-balance: {args.mode} is not one of the three "
                  f"modes the compositor drives", file=sys.stderr)
            return 2

    reports = []
    for mode_id, name, what in modes:
        reports.append(report_mode(result, mode_id, name, what, args.temp))
        print()

    if args.json:
        payload = {
            "schema": "texet.waveform-balance/1",
            "blob": str(blob_path),
            "blob_sha256": digest,
            "temp_c": args.temp,
            "modes": reports,
        }
        Path(args.json).write_text(json.dumps(payload, indent=1) + "\n")
        print(f"waveform-balance: {args.json}")

    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
