#!/usr/bin/env python3
"""Measure how long the panel actually took — from a console capture.

Why this exists
---------------

The simulator's refresh timings are **placeholders**: `full_refresh_ms = 1200`,
`partial_refresh_ms = 180`, `fast_refresh_ms = 90` (`texet-eink-core`'s
`SchedulerPolicy`), and the *duration of a phase* is still a placeholder too
(`docs/KNOWN-LIMITATIONS.md` §4). The phase **counts** are real — they were
read out of this board's own waveform container (`E-209`) — but the
milliseconds are not.

They can be measured. This kernel has no working timer (`Milestone::TimerReady`
is still pending), but the **host** has a clock, and the board's console
carries a marker line at each edge of the refresh:

    panel: drive start      ← the rail and the bring-up are about to happen
    panel: frame start      ← the frame itself begins
    panel: frame done       ← the frame finished
    panel: hw=mmio …        ← the whole cycle, including the teardown

The capture tool timestamps every chunk it reads (`scripts/uart-capture.py`),
so the intervals between those markers are a **measurement**.

What it measures, and what it does not
--------------------------------------

* The interval between two markers is measured at the **chunk** that carries
  the marker's first byte. A chunk is up to 4096 bytes and the console runs
  at 115200 baud, so the reading carries an uncertainty of about one chunk's
  worth of bytes (the script reports it: the median gap between chunks).
* The **frame** interval is the tightest one: `frame start` → `frame done`.
* The **phase duration** follows from the frame interval and the phase count
  the panel's own report gives (`codes=6480000/54ph`).

Usage
-----

    python3 scripts/refresh-timing.py /tmp/tb176/boot.log
    python3 scripts/refresh-timing.py /tmp/tb176/boot.log --json out.json

Exit code 0 = the capture carried the markers and the durations were measured;
1 = it did not (nothing to measure — the capture is not the one this expects).
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path

# A capture line: `[   12.345s] 4e 85 … | N..%|`
LINE = re.compile(r"^\[\s*(?P<seconds>[0-9]+\.[0-9]+)s\]\s+(?P<hex>[0-9a-f ]*?)\s*\|")

# The markers the board's panel path prints.
MARK_DRIVE_START = "panel: drive start"
MARK_FRAME_START = "panel: frame start"
MARK_FRAME_DONE = "panel: frame done"

# The panel's own report: `panel: hw=mmio mode=3 chunks=54 bytes=3456 … frame=done`
REPORT = re.compile(r"panel: hw=mmio\b")
# The phase count the geometry line carries: `codes=6480000/54ph`
PHASES = re.compile(r"codes=\d+/(?P<phases>\d+)ph")


def parse_capture(path: Path) -> list[tuple[float, bytes]]:
    """The capture's chunks: the time they arrived and the bytes they carried."""
    chunks: list[tuple[float, bytes]] = []
    for raw in path.read_text(encoding="utf-8", errors="replace").splitlines():
        match = LINE.match(raw)
        if not match:
            continue
        hex_bytes = match.group("hex").replace(" ", "")
        if len(hex_bytes) % 2:
            continue
        chunks.append((float(match.group("seconds")), bytes.fromhex(hex_bytes)))
    return chunks


def lines_with_times(chunks: list[tuple[float, bytes]]) -> list[tuple[float, str]]:
    """The logical lines, each with the time its **first** byte arrived.

    The console's lines are split across chunks — the capture reads whatever
    the adapter has — so the line's time is the time of the chunk that carried
    its first byte, and the line's *last* byte may have arrived a chunk later.
    That spread is the uncertainty, and it is reported, not hidden.
    """
    lines: list[tuple[float, str]] = []
    started: float | None = None
    buffer = bytearray()
    for seconds, data in chunks:
        # A line begins in the chunk that carries its **first** byte: that
        # chunk's time is the line's time. (Taking the time of the chunk that
        # carried the line's *last* byte would charge the line for the bytes
        # that came after it.)
        if not buffer:
            started = seconds
        buffer.extend(data)
        while True:
            index = buffer.find(b"\n")
            if index < 0:
                break
            raw = bytes(buffer[:index])
            del buffer[: index + 1]
            lines.append((started, raw.decode("utf-8", errors="replace").rstrip("\r")))
    if buffer:
        lines.append((started or 0.0, bytes(buffer).decode("utf-8", errors="replace")))
    return lines


def find_marker(lines: list[tuple[float, str]], marker: str) -> float | None:
    for seconds, text in lines:
        if marker in text:
            return seconds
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


def measure(path: Path) -> dict:
    chunks = parse_capture(path)
    if not chunks:
        raise SystemExit(f"refresh-timing: {path} carries no timestamped capture lines")
    lines = lines_with_times(chunks)

    drive_start = find_marker(lines, MARK_DRIVE_START)
    frame_start = find_marker(lines, MARK_FRAME_START)
    frame_done = find_marker(lines, MARK_FRAME_DONE)
    report_time = next((seconds for seconds, text in lines if REPORT.search(text)), None)

    phases = None
    for _, text in lines:
        found = PHASES.search(text)
        if found:
            phases = int(found.group("phases"))
            break

    result: dict = {
        "capture": str(path),
        "chunks": len(chunks),
        "resolution_ms": round(chunk_gap(chunks) * 1000, 1),
        "phases": phases,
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

    if result["frame_ms"] is not None and phases:
        result["phase_ms"] = round(result["frame_ms"] / phases, 3)
    else:
        result["phase_ms"] = None

    result["markers"] = {
        "drive_start": drive_start,
        "frame_start": frame_start,
        "frame_done": frame_done,
        "report": report_time,
    }
    return result


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("capture", type=Path, help="the capture log (scripts/uart-capture.py)")
    ap.add_argument("--json", type=Path, help="write the measurement here as JSON")
    args = ap.parse_args()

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
        print(f"    per phase:     {result['phase_ms']} ms")
    print()
    print("    The frame interval is the panel's own: the markers bracket it")
    print("    exactly. The others include the rail, the bring-up and the")
    print("    teardown, so they are longer by design.")

    if args.json:
        args.json.write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
        print(f"    written: {args.json}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
