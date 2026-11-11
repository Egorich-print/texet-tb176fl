#!/usr/bin/env python3
"""Measure how long the panel actually took — from a console capture.

Why this exists
---------------

The simulator's refresh timings are **placeholders**: the *duration of a
phase* is still a placeholder (`docs/KNOWN-LIMITATIONS.md` §4). The phase
**counts** are real — they were read out of this board's own waveform
container (`E-209`) — but the milliseconds are not.

They can be measured, and in **two** ways, and the tool reports both:

* **the board's own measurement.** The kernel times the drive between the
  `GO` word and the frame-done bit and prints it on the report line:
  `panel: hw=mmio … refresh=635 ms … per-phase=11 ms over 54 phases`. This
  is the **measurement** — the panel's own work, bracketed by the board
  itself. Its `per-phase` figure is **integer milliseconds**, so it is
  rounded down (635 / 54 = 11.76 → 11): the tool divides the board's own
  `refresh` by the phase count and keeps the fraction.
* **the host's bracket.** The capture timestamps every chunk the adapter
  reads (`scripts/uart-capture.py`), so the interval between the console's
  markers is a measurement too — from **outside**, and therefore
  systematically a little **longer**: the console's own marker lines sit
  inside the bracket, and the frame-done detection costs a poll interval.

⇒ the tool's `phase_ms` is the **board's** number when the board measured
it, and the **host's** bracket when it could not (a board whose clock could
not be measured against the console's bit rate prints `rate=UNKNOWN` and
`refresh=unmeasured`). The JSON says which one it is in `source` — the
measurement's provenance has to name it.

What it measures, and what it does not
--------------------------------------

* The interval between two markers is measured at the **chunk** that carries
  the marker's first byte. A chunk is up to 4096 bytes and the console runs
  at 115200 baud, so the host's reading carries an uncertainty of about one
  chunk's worth of bytes (the script reports it: the median gap between
  chunks).
* The **frame** interval is the tightest one: `frame start` → `frame done`.
* The **phase duration** follows from the frame interval and the phase count
  the panel's own report gives (`codes=6480000/54ph`).

Usage
-----

    python3 scripts/refresh-timing.py /tmp/tb176/boot.log
    python3 scripts/refresh-timing.py /tmp/tb176/boot.log --json out.json
    python3 scripts/refresh-timing.py --self-test

Exit code 0 = the capture carried the markers and the durations were measured;
1 = it did not (nothing to measure — the capture is not the one this expects).
"""

from __future__ import annotations

import argparse
import json
import re
import sys
import tempfile
from pathlib import Path

# The capture's **lines** — rebuilt out of its chunks, in one place, so that
# every reader of a capture sees the same whole lines (`scripts/capture_lines.py`).
from capture_lines import find as find_in_lines
from capture_lines import lines_with_times, parse_capture, render_capture

# The adapter's own rate: 40 bytes every ~3.5 ms at 115200 baud. It is the
# capture's resolution, and the rehearsal writes it so the tool's reported
# resolution is the one a real capture would have.
ADAPTER_CHUNK_STEP = 0.0035

# The markers the board's panel path prints.
MARK_DRIVE_START = "panel: drive start"
MARK_FRAME_START = "panel: frame start"
MARK_FRAME_DONE = "panel: frame done"

# The panel's own report: `panel: hw=mmio mode=3 chunks=54 bytes=3456 … frame=done`
# — and, for the residue experiment's stages, `panel: residue: base hw=mmio …`
REPORT = re.compile(r"panel: (?P<label>.*?)hw=mmio\b")
# The phase count the geometry line carries: `codes=6480000/54ph`
PHASES = re.compile(r"codes=\d+/(?P<phases>\d+)ph")
# The board's own duration of the drive: `refresh=635 ms`
REFRESH = re.compile(r"refresh=(?P<ms>[0-9]+) ms")
# The board's own price of one phase: `per-phase=11 ms over 54 phases`
PER_PHASE = re.compile(r"per-phase=(?P<ms>[0-9]+) ms over (?P<phases>[0-9]+) phases")


def find_marker(lines: list[tuple[float, str]], marker: str) -> float | None:
    found = find_in_lines(lines, marker)
    return found[0] if found else None


def find_marker_index(lines: list[tuple[float, str]], marker: str) -> int | None:
    """Where the marker is — the **index**, so the search can continue after it."""
    for index, (_, text) in enumerate(lines):
        if marker in text:
            return index
    return None


def chunk_gap(chunks: list[tuple[float, bytes]]) -> float:
    """The median gap between chunks — the resolution of a reading."""
    gaps = [
        chunks[index + 1][0] - chunks[index][0]
        for index in range(len(chunks) - 1)
        if chunks[index + 1][0] > chunks[index][0]
    ]
    if not gaps:
        return 0.0
    gaps.sort()
    return gaps[len(gaps) // 2]


def board_measurement(lines: list[tuple[float, str]], from_index: int) -> dict:
    """What the **board** measured about the first frame.

    The search starts **after** the frame-done marker, so the numbers belong
    to the frame the markers bracket and not to an earlier one: the residue
    experiment drives five frames, and each of them reports its own.

    * `refresh_ms` — the drive's own duration, measured on the board between
      the `GO` word and the frame-done bit. **Integer milliseconds.**
    * `per_phase_ms` — the board's own price of one phase. Also integer
      milliseconds, and therefore **rounded down**: 635 ms over 54 phases is
      11.76 ms, and the board prints `11`.
    * `phases` — the phase count the board counted.
    * `codes_phases` — the count the geometry line carries (`codes=…/54ph`).
    """
    found: dict = {
        "refresh_ms": None,
        "per_phase_ms": None,
        "phases": None,
        "codes_phases": None,
    }
    for _, text in lines[from_index:]:
        if found["per_phase_ms"] is None:
            match = PER_PHASE.search(text)
            if match:
                found["per_phase_ms"] = int(match.group("ms"))
                found["phases"] = int(match.group("phases"))
        if found["refresh_ms"] is None:
            match = REFRESH.search(text)
            if match:
                found["refresh_ms"] = int(match.group("ms"))
        if found["codes_phases"] is None:
            match = PHASES.search(text)
            if match:
                found["codes_phases"] = int(match.group("phases"))
        if all(value is not None for value in found.values()):
            break
    return found


def every_frame(lines: list[tuple[float, str]]) -> list[dict]:
    """**Every** frame the board reported, with the board's own numbers.

    The panel image drives **five** frames — the reader's page and the
    calibration pattern's four stages — and each of them reports its own
    duration and its own phase count. That matters: the stages do not all
    read the **same** waveform (the fast monochrome one reads the two-level
    row, ten phases), and the phase counts of two families are not
    comparable (`E-193`) — so the prices have to be read per frame, not
    assumed equal.

    The first frame is the **reader's page**, a full refresh on the GC16 row
    — and it is the one whose price the simulator's cost model wants.
    """
    frames: list[dict] = []
    for seconds, text in lines:
        report = REPORT.search(text)
        if not report:
            continue
        refresh = REFRESH.search(text)
        per_phase = PER_PHASE.search(text)
        if refresh is None and per_phase is None:
            continue
        refresh_ms = int(refresh.group("ms")) if refresh else None
        per_phase_ms = int(per_phase.group("ms")) if per_phase else None
        phases = int(per_phase.group("phases")) if per_phase else None
        frames.append(
            {
                "label": report.group("label").strip() or "the reader's page",
                "at": round(seconds, 3),
                "refresh_ms": refresh_ms,
                "per_phase_ms": per_phase_ms,
                "phases": phases,
                # The fraction the board's integer per-phase figure rounds
                # away: the frame's own duration over its own phase count.
                "phase_ms": (
                    round(refresh_ms / phases, 3)
                    if refresh_ms is not None and phases
                    else None
                ),
            }
        )
    return frames


def measure(path: Path) -> dict:
    chunks = parse_capture(path)
    if not chunks:
        raise SystemExit(f"refresh-timing: {path} carries no timestamped capture lines")
    lines = lines_with_times(chunks)

    drive_start = find_marker(lines, MARK_DRIVE_START)
    frame_start = find_marker(lines, MARK_FRAME_START)
    frame_done = find_marker(lines, MARK_FRAME_DONE)
    report_time = next((seconds for seconds, text in lines if REPORT.search(text)), None)

    # The board's own numbers, from the frame the markers bracket.
    frame_done_index = find_marker_index(lines, MARK_FRAME_DONE)
    board = board_measurement(lines, (frame_done_index + 1) if frame_done_index is not None else 0)

    # The phase count to divide by: the board's own count first, then the
    # geometry line's, then the first count anywhere in the capture.
    phases = board["phases"] or board["codes_phases"]
    if not phases:
        for _, text in lines:
            found = PHASES.search(text)
            if found:
                phases = int(found.group("phases"))
                if phases:
                    break

    result: dict = {
        "capture": str(path),
        "chunks": len(chunks),
        "resolution_ms": round(chunk_gap(chunks) * 1000, 1),
        "phases": phases,
        # Every frame the board reported — the reader's page and the
        # calibration pattern's four stages, each with its own price.
        "frames": every_frame(lines),
    }

    def interval(name: str, start: float | None, end: float | None) -> None:
        if start is None or end is None:
            result[name] = None
        else:
            result[name] = round((end - start) * 1000, 1)

    interval("bring_up_ms", drive_start, frame_start)
    interval("frame_ms", frame_start, frame_done)
    interval("teardown_ms", frame_done, report_time)
    interval("cycle_ms", drive_start, report_time)

    # The **host's** bracket — measured from outside, so it is longer.
    result["host_phase_ms"] = (
        round(result["frame_ms"] / phases, 3)
        if result["frame_ms"] is not None and phases
        else None
    )

    # What the **board** measured — the measurement, when it took one.
    result["board_refresh_ms"] = board["refresh_ms"]
    result["board_per_phase_ms"] = board["per_phase_ms"]
    if board["refresh_ms"] is not None and phases:
        # The board's own `per-phase` is integer milliseconds and therefore
        # rounded down; the fraction is the better number, and it is the
        # same quantity.
        result["phase_ms"] = round(board["refresh_ms"] / phases, 3)
        result["source"] = "board"
    elif result["host_phase_ms"] is not None:
        result["phase_ms"] = result["host_phase_ms"]
        result["source"] = "host"
    else:
        result["phase_ms"] = None
        result["source"] = None

    result["markers"] = {
        "drive_start": drive_start,
        "frame_start": frame_start,
        "frame_done": frame_done,
        "report": report_time,
    }
    return result


def synthetic_capture(lines: list[tuple[float, str]]) -> str:
    """A capture in the **adapter's own format** — the bytes, in chunks.

    The chunk size is the point: the adapter's reads are about 40 bytes, so
    a console line is spread over several of them, and the panel's own
    report line carries its price (`per-phase=`) in its **tail**. A capture
    written one line per chunk would hide the very defect this tool has to
    survive — a reader that went back to searching the raw log would pass
    such a test and fail on the board.
    """
    return render_capture(lines, chunk_step=ADAPTER_CHUNK_STEP)


# The board's own frame — the shape a real capture of the panel path has.
# The markers bracket the drive, the panel's report carries the board's own
# measurement, and the residue experiment's fast monochrome stage follows
# with a **different** waveform and its own phase count (E-193).
FRAMES = [
    (1.0, "panel: drive start"),
    (2.0, "panel: frame start"),
    (2.7, "panel: frame done"),
    (
        2.71,
        "panel: hw=mmio mode=3 chunks=54 bytes=3456 nz=3456 crc=0x12345678 "
        "frame=done refresh=635 ms waveform=container per-phase=11 ms over 54 phases",
    ),
    (
        2.71,
        "panel: geometry=600x800 words=120000 irq=0x00000000 img=ok "
        "codes=6480000/54ph win=0x02580320",
    ),
    (
        5.0,
        "panel: residue: fast hw=mmio mode=12 chunks=10 bytes=1200 nz=1200 "
        "crc=0x87654321 frame=done refresh=117 ms waveform=container "
        "per-phase=11 ms over 10 phases",
    ),
]


def self_test() -> int:
    """The tool's own rehearsal — a capture with a **known** answer.

    Two captures, because there are two ways to measure:

    * one where the **board** measured the drive (`refresh=635 ms`,
      `per-phase=11 ms over 54 phases`) — the tool must use the board's
      number, divided with the fraction the board's integer figure loses;
    * one where the board could **not** measure it (the clock was down:
      `refresh=unmeasured`, no `per-phase`) — the tool must fall back to the
      host's bracket and say so.

    The host's bracket is **longer** than the board's measurement by
    construction here: the console's marker lines sit inside it.
    """
    frames = FRAMES
    without_a_clock = [
        (1.0, "panel: drive start"),
        (2.0, "panel: frame start"),
        (2.7, "panel: frame done"),
        (
            2.71,
            "panel: hw=mmio mode=3 chunks=54 bytes=3456 nz=3456 crc=0x12345678 "
            "frame=done refresh=unmeasured waveform=container",
        ),
        (
            2.71,
            "panel: geometry=600x800 words=120000 irq=0x00000000 img=ok "
            "codes=6480000/54ph win=0x02580320",
        ),
    ]

    failures: list[str] = []

    def check(name: str, got: object, expected: object) -> None:
        if got != expected:
            failures.append(f"{name}: got {got!r}, expected {expected!r}")

    with tempfile.TemporaryDirectory() as folder:
        measured = Path(folder) / "measured.log"
        measured.write_text(synthetic_capture(frames), encoding="utf-8")
        result = measure(measured)

        check("the board's duration is read", result["board_refresh_ms"], 635)
        check("the board's own figure is read", result["board_per_phase_ms"], 11)
        check("the phase count is read", result["phases"], 54)
        check("the source is the board", result["source"], "board")
        # 635 / 54 — the board's integer figure (11) loses the fraction.
        check("the phase price keeps the fraction", result["phase_ms"], round(635 / 54, 3))
        check("the host's bracket is the frame", result["frame_ms"], 700.0)
        check(
            "the host's bracket is longer",
            result["host_phase_ms"] > result["phase_ms"],
            True,
        )
        check("the bring-up is measured", result["bring_up_ms"], 1000.0)

        # The defect the chunked capture reproduces: a price can be **split**
        # across two chunks, and then the raw log's searchable text does not
        # carry it — even though the bytes do. On the board's real capture of
        # 2026-11-11 **every** price was missing from the raw text that way.
        # If the synthetic capture were written one line per chunk, this
        # check would stop noticing, and the defect would come back with it.
        raw_text = measured.read_text(encoding="utf-8")
        rebuilt = "\n".join(
            text for _, text in lines_with_times(parse_capture(measured))
        )
        prices = [
            f"per-phase={frame['per_phase_ms']} ms over {frame['phases']} phases"
            for frame in result["frames"]
            if frame["per_phase_ms"] is not None
        ]
        check(
            "the rebuilt lines carry every price",
            all(price in rebuilt for price in prices),
            True,
        )
        check(
            "at least one price is missing from the raw log",
            any(price not in raw_text for price in prices),
            True,
        )

        # Every frame the board reported — and the fast monochrome stage is
        # read on its own, with its own waveform and its own phase count.
        reported = result["frames"]
        check("two frames are reported", len(reported), 2)
        check("the first frame is the reader's page", reported[0]["label"], "the reader's page")
        check("its duration is read", reported[0]["refresh_ms"], 635)
        check("its price keeps the fraction", reported[0]["phase_ms"], round(635 / 54, 3))
        check("the fast stage is named", reported[1]["label"], "residue: fast")
        check("the fast stage's duration is read", reported[1]["refresh_ms"], 117)
        check("the fast stage's phase count is read", reported[1]["phases"], 10)
        check(
            "the fast stage's price is its own",
            reported[1]["phase_ms"],
            round(117 / 10, 3),
        )

        unmeasured = Path(folder) / "unmeasured.log"
        unmeasured.write_text(synthetic_capture(without_a_clock), encoding="utf-8")
        result = measure(unmeasured)

        check("the board measured nothing", result["board_refresh_ms"], None)
        check("the source is the host", result["source"], "host")
        check(
            "the host's bracket is the phase price",
            result["phase_ms"],
            round(700.0 / 54, 3),
        )

    if failures:
        print("refresh-timing: the self-test FAILED", file=sys.stderr)
        for failure in failures:
            print(f"    {failure}", file=sys.stderr)
        return 1

    print("refresh-timing: self-test passed")
    print("    the board's own measurement is read and used (635 ms over 54 phases)")
    print("    a board that could not measure falls back to the host's bracket")
    return 0


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("capture", type=Path, nargs="?", help="the capture log (scripts/uart-capture.py)")
    ap.add_argument("--json", type=Path, help="write the measurement here as JSON")
    ap.add_argument(
        "--self-test",
        action="store_true",
        help="rehearse the tool on a synthetic capture with a known answer",
    )
    ap.add_argument(
        "--write-synthetic",
        type=Path,
        metavar="PATH",
        help="write a synthetic capture in the adapter's own format and stop",
    )
    args = ap.parse_args()

    if args.self_test:
        return self_test()

    if args.write_synthetic is not None:
        args.write_synthetic.parent.mkdir(parents=True, exist_ok=True)
        args.write_synthetic.write_text(synthetic_capture(FRAMES), encoding="utf-8")
        print(f"refresh-timing: synthetic capture -> {args.write_synthetic}")
        return 0

    if args.capture is None:
        ap.error("a capture is needed (or --self-test)")

    if not args.capture.is_file():
        print(f"refresh-timing: {args.capture} does not exist", file=sys.stderr)
        return 1

    result = measure(args.capture)

    if result["frame_ms"] is None:
        print("refresh-timing: the capture carries no frame markers — "
              "this is not a capture of the panel path", file=sys.stderr)
        print(f"  markers seen: {result['markers']}", file=sys.stderr)
        if args.json:
            args.json.write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
        return 1

    print("==> the panel's own timings (measured from the console)")
    print(f"    resolution:    {result['resolution_ms']} ms (the capture's chunk gap)")
    print(f"    phases:        {result['phases']}")
    print(f"    bring-up:      {result['bring_up_ms']} ms")
    print(f"    frame:         {result['frame_ms']} ms")
    print(f"    teardown:      {result['teardown_ms']} ms")
    print(f"    whole cycle:   {result['cycle_ms']} ms")
    if result["phase_ms"] is not None:
        print(f"    per phase:     {result['phase_ms']} ms  (source: {result['source']})")
    print()
    if result["source"] == "board":
        print("    The price is the BOARD's own measurement: the drive timed on")
        print("    the board, between the GO word and the frame-done bit. The")
        print("    board's own per-phase figure is integer milliseconds and is")
        print(f"    therefore rounded down ({result['board_per_phase_ms']} ms);")
        print("    the figure above keeps the fraction.")
    else:
        print("    The board could NOT measure the drive (no clock, or the")
        print("    capture carries no `refresh=` line), so the price is the")
        print("    HOST's bracket — measured from outside, and therefore a")
        print("    little longer than the board's own would be.")
    if result["host_phase_ms"] is not None:
        print(f"    (the host's bracket: {result['host_phase_ms']} ms per phase)")

    frames = result.get("frames") or []
    if len(frames) > 1:
        print()
        print("    every frame the board reported:")
        for frame in frames:
            print(
                f"      {frame['label']:<18} refresh={frame['refresh_ms']} ms"
                f"  per-phase={frame['per_phase_ms']} ms over {frame['phases']} phases"
                f"  ({frame['phase_ms']} ms per phase, with the fraction)"
            )
        prices = {
            frame["phase_ms"] for frame in frames if frame["phase_ms"] is not None
        }
        if len(prices) > 1 and max(prices) - min(prices) > 0.5:
            print("    the frames do NOT cost the same per phase — the fast")
            print("    monochrome pass reads the two-level row, and the phase")
            print("    counts of two waveform families are not comparable")
            print("    (E-193). The simulator's cost model needs them apart.")

    if args.json:
        args.json.write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
        print(f"    written: {args.json}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
