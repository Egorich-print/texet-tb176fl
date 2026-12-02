#!/usr/bin/env python3
"""Reads a VCOM capture and says which branch the session took.

The session queue (docs/development/VCOM-QUEUE.md) has one decision after the
probe: did the chip answer, was SCL already low before our first transaction,
or did our own path pull it low? This tool answers that question from the
capture — and it reads the capture the only way a capture may be read: as
**rebuilt lines** (capture_lines.py, E-314), never by grepping the raw log.

    python3 scripts/vcom-verdict.py CAPTURE
    python3 scripts/vcom-verdict.py --self-test

It writes nothing and talks to no device.
"""

from __future__ import annotations

import argparse
import re
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import capture_lines  # noqa: E402

CHIP_ID = re.compile(r"vcom: chip id=0x([0-9a-fA-F]+)")
SNAPSHOT_LEVEL = re.compile(r"scan: b1 lvl high sda=([01]) scl=([01])")
ANY_LEVEL = re.compile(r"scan: b1 lvl high sda=([01]) scl=([01])")
SNAPSHOT_DDR = re.compile(r"scan: b1 ddr=([0-9a-fA-F]+)")

CHIP_ANSWERED = "CHIP ANSWERED"
SCL_LOW_BEFORE = "SCL LOW BEFORE OUR PATH"
SCL_PULLED_LATER = "SCL LOW AFTER THE SNAPSHOT"
NO_SNAPSHOT = "NO PRE-TRANSACTION SNAPSHOT"
NO_PROBE = "NO VCOM PROBE IN THE CAPTURE"

NEXT = {
    CHIP_ANSWERED: (
        "The rail and the chip answered. Hold the rail ('vcom hold'), measure "
        "VCOM against the GND pad beside it, record the magnitude with "
        "scripts/vcom-from-meter.py, then release."
    ),
    SCL_LOW_BEFORE: (
        "SCL was low before our display path. Do the static checks (power off: "
        "SCL/SDA against GND and 3.3 V, the 3.3 V pad) before another image; "
        "do not force the bus."
    ),
    SCL_PULLED_LATER: (
        "SCL was high at the snapshot and low later. Bisect the step that "
        "changed it from the capture's own lines; fix the kernel, not the board."
    ),
    NO_SNAPSHOT: (
        "The capture has no 'snapshot: begin/end' block. Run the scan image "
        "built with i2c-scan (BOARD_VARIANT=scan), not the plain probe image."
    ),
    NO_PROBE: (
        "The capture has neither a chip id nor a probe failure. It may be too "
        "short, from the wrong image, or from the loader path; capture the "
        "whole boot before drawing a conclusion."
    ),
}


def snapshot_block(lines: list[tuple[float, str]]) -> list[str]:
    block: list[str] = []
    inside = False
    for _seconds, text in lines:
        if "snapshot: begin" in text:
            inside = True
            continue
        if "snapshot: end" in text:
            inside = False
            continue
        if inside:
            block.append(text)
    return block


def classify(lines: list[tuple[float, str]]) -> tuple[str, list[str]]:
    """The verdict and the lines that support it."""
    evidence: list[str] = []
    chip: str | None = None
    for _seconds, text in lines:
        match = CHIP_ID.search(text)
        if match:
            chip = match.group(1)
            evidence.append(text)
            break

    block = snapshot_block(lines)
    snapshot_scl: int | None = None
    snapshot_ddr: str | None = None
    for text in block:
        match = SNAPSHOT_LEVEL.search(text)
        if match:
            snapshot_scl = int(match.group(2))
            evidence.append(text)
        match = SNAPSHOT_DDR.search(text)
        if match:
            snapshot_ddr = match.group(1)
            evidence.append(text)

    if chip is not None:
        return CHIP_ANSWERED, evidence

    if not block:
        # A probe failure without a snapshot is still a probe.
        if any("vcom-probe:" in text or "vcom: en=" in text for _t, text in lines):
            evidence.append("the capture has a probe but no snapshot block")
            return NO_SNAPSHOT, evidence
        return NO_PROBE, evidence

    if snapshot_scl == 0:
        return SCL_LOW_BEFORE, evidence

    if snapshot_scl == 1:
        later_scl: int | None = None
        seen_snapshot_end = False
        for _seconds, text in lines:
            if "snapshot: end" in text:
                seen_snapshot_end = True
                continue
            if not seen_snapshot_end:
                continue
            match = ANY_LEVEL.search(text)
            if match:
                later_scl = int(match.group(2))
                evidence.append(text)
                break
        if later_scl == 0:
            return SCL_PULLED_LATER, evidence

    return NO_PROBE, evidence


def main(argv: list[str]) -> int:
    ap = argparse.ArgumentParser(
        description=__doc__,
        formatter_class=argparse.RawDescriptionHelpFormatter,
    )
    ap.add_argument("capture", nargs="?", help="the adapter's raw capture log")
    ap.add_argument("--self-test", action="store_true")
    args = ap.parse_args(argv)

    if args.self_test:
        return self_test()
    if not args.capture:
        ap.error("a capture log is required (or --self-test)")
    path = Path(args.capture)
    if not path.is_file():
        print(f"vcom-verdict: no such capture: {path}", file=sys.stderr)
        return 2
    lines, cut = capture_lines.read_capture(path)
    marker = capture_lines.read_start_marker(path)
    verdict, evidence = classify(lines)
    print(f"capture   : {path}")
    print(f"lines     : {len(lines)}" + (" (the last line was cut)" if cut else ""))
    if marker:
        print(f"start     : {marker}")
    print(f"verdict   : {verdict}")
    for line in evidence:
        print(f"  evidence: {line}")
    print()
    print(NEXT[verdict])
    return 0


def render_case(lines: list[tuple[float, str]]) -> str:
    return capture_lines.render_capture(lines, chunk_size=40)


def self_test() -> int:
    cases: list[tuple[str, list[tuple[float, str]], str]] = [
        (
            "the chip answers on a long line",
            [
                (1.0, "snapshot: begin"),
                (1.1, "scan: b1 dr=00000000 ddr=00000020"),
                (1.2, "scan: b1 ext=fe7f205f"),
                (1.3, "scan: b1 lvl high sda=1 scl=1"),
                (1.4, "snapshot: end"),
                (
                    2.0,
                    "panel: probe " + "x" * 80 + " vcom: chip id=0x65 after a long preamble",
                ),
            ],
            CHIP_ANSWERED,
        ),
        (
            "SCL is low before our path",
            [
                (1.0, "snapshot: begin"),
                (1.1, "scan: b1 dr=00000000 ddr=00000020"),
                (1.2, "scan: b1 ext=fe7f205f"),
                (1.3, "scan: b1 lvl high sda=1 scl=0"),
                (1.4, "snapshot: end"),
                (2.0, "vcom-probe: FAILED: the rail did not come up: Bus(Timeout)"),
            ],
            SCL_LOW_BEFORE,
        ),
        (
            "SCL was high at the snapshot and low later",
            [
                (1.0, "snapshot: begin"),
                (1.1, "scan: b1 lvl high sda=1 scl=1"),
                (1.2, "scan: b1 dr=00000000 ddr=00000020"),
                (1.3, "snapshot: end"),
                (2.0, "scan: b1 lvl high sda=1 scl=0"),
                (2.1, "vcom-probe: FAILED: the rail did not come up: Bus(Timeout)"),
            ],
            SCL_PULLED_LATER,
        ),
        (
            "a probe without the snapshot",
            [
                (1.0, "early: heap:ok"),
                (2.0, "vcom-probe: FAILED: the rail did not come up: Bus(Timeout)"),
            ],
            NO_SNAPSHOT,
        ),
        (
            "no probe at all",
            [(1.0, "TB176FL-HANDOVER r0=0x0")],
            NO_PROBE,
        ),
    ]

    failures = 0
    for name, lines, expected in cases:
        with tempfile.NamedTemporaryFile("w", suffix=".log", delete=False) as handle:
            handle.write(render_case(lines))
            path = Path(handle.name)
        try:
            rebuilt, _cut = capture_lines.read_capture(path)
            verdict, _evidence = classify(rebuilt)
        finally:
            path.unlink(missing_ok=True)
        if verdict != expected:
            failures += 1
            print(f"FAIL: {name}: got {verdict!r}, expected {expected!r}", file=sys.stderr)
        else:
            print(f"ok: {name}")
    if failures:
        print(f"vcom-verdict: self-test FAILED ({failures})", file=sys.stderr)
        return 1
    print(f"vcom-verdict: self-test ok ({len(cases)} captures)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
