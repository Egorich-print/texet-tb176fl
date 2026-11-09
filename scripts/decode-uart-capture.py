#!/usr/bin/env python3
"""Decode a UART capture log into readable text.

`scripts/uart-capture.py` writes two files next to each other: the raw
bytes (`.bin`) and a log with one line per chunk, in the shape

    [ 1234.567s] 54 42 31 37 ... |TB176FL...|

where the middle column is the chunk's bytes in hex and the last is their
ASCII. This tool turns that log into the plain text a human reads: the
timestamp and the ASCII column, one line per chunk.

Usage:
    scripts/decode-uart-capture.py <capture.log> <decoded.txt>
"""

import pathlib
import re
import sys

LINE = re.compile(r"\[\s*([0-9.]+)s\]\s+([0-9a-f ]+?)\s*\|(.*)\|\s*$")


def main() -> int:
    if len(sys.argv) != 3:
        print(__doc__, file=sys.stderr)
        return 2
    source = pathlib.Path(sys.argv[1])
    target = pathlib.Path(sys.argv[2])
    lines = []
    for line in source.read_text(errors="replace").splitlines():
        match = LINE.match(line)
        if match is None:
            continue
        timestamp, _hex, ascii_ = match.groups()
        lines.append(f"[{timestamp}s] {ascii_}")
    target.write_text("\n".join(lines) + "\n", encoding="utf-8")
    print(f"{len(lines)} lines -> {target}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
