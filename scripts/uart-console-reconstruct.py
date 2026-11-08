#!/usr/bin/env python3
"""Rebuild a clean console log out of an annotated `uart-console-watch.py` capture.

Why
---
The watcher writes **two** things into one file: the console's own bytes, and
its own `[HH:MM:SS] N bytes (total N)` notes. The notes land *between* the
data chunks, and a chunk that did not end on a newline puts a note in the
middle of a kernel line — that is what shredded the first captures.

Since the notes are written whole (one `write()` per note) they can be
removed again, exactly, leaving the console bytes as they arrived. That is
the difference between a readable boot log and a pile of shards.

    scripts/uart-console-reconstruct.py CAPTURE.log [-o OUT.log] [--split]

With `--split` the result is additionally cut into per-boot segments, so a
capture that spans two power cycles yields one file per boot. The segment
boundary is the loader's `Loader DDR Init` line, which starts every boot.

Read-only: it touches no hardware.
"""

from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

# The watcher's own note: "[16:04:55] 32 bytes (total 734)" and friends.
NOTE = re.compile(r"\[\d{2}:\d{2}:\d{2}\][^\n]*\n?")

# The loader's banner opens every boot.
BOOT_MARK = re.compile(r"^.*Loader DDR Init Version.*$", re.MULTILINE)


def strip_notes(text: str) -> str:
    """Remove the watcher's notes, keep the console's bytes."""
    return NOTE.sub("", text)


def split_boots(text: str) -> list[str]:
    """Cut the text into per-boot segments at the loader banner."""
    marks = [m.start() for m in BOOT_MARK.finditer(text)]
    if not marks:
        return [text]
    segments = []
    for i, start in enumerate(marks):
        end = marks[i + 1] if i + 1 < len(marks) else len(text)
        segments.append(text[start:end])
    return segments


def main(argv: list[str]) -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("capture", type=Path, help="the annotated .log from uart-console-watch.py")
    ap.add_argument("-o", "--out", type=Path, help="write the cleaned log here (default: stdout)")
    ap.add_argument(
        "--split",
        action="store_true",
        help="also write one file per boot next to the output",
    )
    ap.add_argument("--split-dir", type=Path, help="where the per-boot files go (default: alongside --out)")
    args = ap.parse_args(argv)

    if not args.capture.is_file():
        print(f"no such capture: {args.capture}", file=sys.stderr)
        return 2

    raw = args.capture.read_bytes().decode("latin-1")
    cleaned = strip_notes(raw)

    out = args.out
    if out:
        out.write_bytes(cleaned.encode("latin-1"))
        print(f"cleaned: {out} ({len(cleaned)} bytes)")
    else:
        sys.stdout.write(cleaned)

    if args.split:
        d = args.split_dir or (out.parent if out else args.capture.parent)
        d.mkdir(parents=True, exist_ok=True)
        segments = split_boots(cleaned)
        stem = out.stem if out else args.capture.stem
        for i, seg in enumerate(segments, start=1):
            p = d / f"{stem}-boot{i}.log"
            p.write_bytes(seg.encode("latin-1"))
            print(f"boot {i}: {p} ({len(seg)} bytes)")
        if not segments or not BOOT_MARK.search(cleaned):
            print("note: no loader banner found — the capture holds no boot", file=sys.stderr)
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
