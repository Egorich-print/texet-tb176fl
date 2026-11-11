#!/usr/bin/env python3
"""Decode a UART capture log into readable text.

`scripts/uart-capture.py` writes two files next to each other: the raw
bytes (`.bin`) and a log with one line per **chunk**, in the shape

    [ 1234.567s] 54 42 31 37 ... |TB176FL...|

where the middle column is the chunk's bytes in hex and the last is their
ASCII. The adapter's reads are about **40 bytes**, so a console **line** —
the panel's own report line is ~140 characters — is spread over several
chunks, and the chunk's ASCII column is cut off in the middle of a word.

The old version of this tool printed one line per chunk, which is exactly
the wrong shape: `grep` over its output still missed the number that
happened to fall into a chunk's tail. This version rebuilds the console's
**lines** first (`scripts/capture_lines.py`) and prints those — one line
per line, whole, with the time its first byte arrived.

Usage:
    scripts/decode-uart-capture.py <capture.log> <decoded.txt>
    scripts/decode-uart-capture.py --self-test
"""

from __future__ import annotations

import argparse
import sys
import tempfile
from pathlib import Path

from capture_lines import read_lines, render_capture

# The board's own line shapes — a long one, so the split is exercised.
SYNTHETIC_LINES = [
    (1.0, "panel: drive start."),
    (
        2.0,
        "panel: hw=mmio mode=3 chunks=54 bytes=3456 nz=3456 crc=0x12345678 "
        "frame=done refresh=635 ms waveform=container per-phase=11 ms over 54 phases",
    ),
]


def decode(path: Path) -> list[str]:
    """The capture's console lines, each with the time its first byte came."""
    return [f"[{seconds:9.3f}s] {text}" for seconds, text in read_lines(path)]


def self_test() -> int:
    """The tool's own rehearsal — a capture whose answer is known.

    The capture is written the way the adapter writes it (40-byte chunks),
    so the long line is spread over four chunks and its tail falls into the
    last one. The decoded text must carry that tail **whole** — which is
    the whole point of the tool.
    """
    failures: list[str] = []

    with tempfile.TemporaryDirectory() as folder:
        capture = Path(folder) / "synthetic.log"
        capture.write_text(render_capture(SYNTHETIC_LINES), encoding="utf-8")
        raw = capture.read_text(encoding="utf-8")
        decoded = decode(capture)

        def check(name: str, got: object, expected: object) -> None:
            if got != expected:
                failures.append(f"{name}: got {got!r}, expected {expected!r}")

        check(
            "the raw log does not carry the price",
            "per-phase=11 ms over 54 phases" in raw,
            False,
        )
        check("the number of lines", len(decoded), len(SYNTHETIC_LINES))
        check(
            "the long line is whole",
            decoded[1].endswith("per-phase=11 ms over 54 phases"),
            True,
        )
        check("the time is kept", decoded[0].startswith("[    1.000s]"), True)

    if failures:
        print("decode-uart-capture: the self-test FAILED", file=sys.stderr)
        for failure in failures:
            print(f"    {failure}", file=sys.stderr)
        return 1

    print("decode-uart-capture: self-test passed")
    print("    a line spread over four chunks comes out whole")
    return 0


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(
        prog="decode-uart-capture.py",
        description="Turn a UART capture log into the console's own lines.",
    )
    parser.add_argument("capture", type=Path, nargs="?", help="the capture log")
    parser.add_argument("decoded", type=Path, nargs="?", help="where to write the text")
    parser.add_argument(
        "--self-test",
        action="store_true",
        help="rehearse the tool on a synthetic capture with a known answer",
    )
    args = parser.parse_args(argv)

    if args.self_test:
        return self_test()

    if args.capture is None or args.decoded is None:
        parser.error("a capture and a target are needed (or --self-test)")

    if not args.capture.is_file():
        print(f"decode-uart-capture: {args.capture} does not exist", file=sys.stderr)
        return 1

    lines = decode(args.capture)
    if not lines:
        print(
            f"decode-uart-capture: {args.capture} carries no console lines",
            file=sys.stderr,
        )
        return 1

    args.decoded.parent.mkdir(parents=True, exist_ok=True)
    args.decoded.write_text("\n".join(lines) + "\n", encoding="utf-8")
    print(f"{len(lines)} lines -> {args.decoded}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
