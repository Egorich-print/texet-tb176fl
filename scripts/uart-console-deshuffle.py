#!/usr/bin/env python3
"""De-shuffle the teXet TB-176FL console log: two writers, one UART.

The problem
-----------
The board's console is **UART1**, and the kernel registers **two** console
drivers on it:

    [    0.000000] bootconsole [earlycon0] enabled
    [    2.443666] console [ttyS1] enabled

Both write the *same* printk stream into the *same* UART, so the byte stream
is the interleaving of two copies of every message. Where the two copies
land relative to each other varies with scheduling, and the result is lines
like:

    [    4.312725] No.1 FLASH INFO:[    4.317358] ATime: 32 ns AHB: 140 ...

which is really two messages:

    [    4.312725] No.1 FLASH INFO: 2c 68 04 4a a9
    [    4.317358] ATime: 32 ns AHB: 140 timming: 1061

with the hex ID swallowed by the other writer's timestamp.

The rule that makes recovery possible
-------------------------------------
Every message begins with a kernel timestamp of the form

    [<spaces><seconds>.<microseconds>] <text>\r\n

So the stream can be split on timestamps. Each *fragment* between two
timestamps belongs to the message that started it. When the untimestamped
fragment (the text of a message whose own timestamp was overwritten by the
other writer) is the same length as the timestamp it replaced, the two
streams stay aligned; when they do not, the fragment has to be re-attached
by hand.

What this tool does
-------------------
1. Splits the stream on kernel timestamps.
2. Groups fragments by their **relative order within one writer's stream**,
   detecting the doubled lines: a message printed twice (once by earlycon,
   once by ttyS1) appears as two fragments with the *same* text.
3. Emits, per message, the fragment that is **complete** — the one whose text
   is not truncated by a foreign timestamp — and reports the fragments that
   stay ambiguous.

It is deliberately conservative: it never invents text. Where the two writers
destroyed each other, the output says so.

    scripts/uart-console-deshuffle.py CAPTURE.log [-o OUT.log]

Read-only: it touches no hardware.
"""

from __future__ import annotations

import argparse
import re
import sys
from collections import defaultdict
from pathlib import Path

# A kernel printk timestamp: "[    4.312725] " — spaces pad the seconds.
TIMESTAMP = re.compile(r"\[\s*(\d+)\.(\d{6})\]")


def split_stream(text: str) -> list[tuple[str | None, str]]:
    """Split into (timestamp, text) fragments.

    A fragment with timestamp ``None`` is the text before the first
    timestamp (the loader's own output) or a piece whose timestamp was
    overwritten by the other writer.
    """
    out: list[tuple[str | None, str]] = []
    pos = 0
    for m in TIMESTAMP.finditer(text):
        if m.start() > pos:
            out.append((None, text[pos : m.start()]))
        out.append((f"{int(m.group(1))}.{m.group(2)}", ""))
        pos = m.end()
    if pos < len(text):
        out.append((None, text[pos:]))
    # attach the text that follows each timestamp to it
    merged: list[tuple[str | None, str]] = []
    for ts, txt in out:
        if ts is not None:
            merged.append((ts, ""))
        elif merged and merged[-1][0] is not None:
            merged[-1] = (merged[-1][0], merged[-1][1] + txt)
        else:
            merged.append((None, txt))
    return merged


def normalise(fragment: str) -> str:
    """Trim a fragment to its comparable text."""
    return fragment.replace("\r\n", "\n").strip()


def collect(capture: Path) -> tuple[dict[str, list[str]], list[str]]:
    """Return (fragments grouped by timestamp, untimestamped fragments)."""
    text = capture.read_bytes().decode("latin-1")
    fragments = split_stream(text)
    by_ts: dict[str, list[str]] = defaultdict(list)
    untimestamped: list[str] = []
    for ts, txt in fragments:
        if ts is None:
            if normalise(txt):
                untimestamped.append(txt)
        else:
            by_ts[ts].append(txt)
    return by_ts, untimestamped


def main(argv: list[str]) -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("capture", type=Path, nargs="+",
                    help="one capture, or several captures of the SAME boot "
                         "— merging them recovers text each one lost")
    ap.add_argument("-o", "--out", type=Path)
    args = ap.parse_args(argv)

    for capture in args.capture:
        if not capture.is_file():
            print(f"no such capture: {capture}", file=sys.stderr)
            return 2

    merged_by_ts: dict[str, list[str]] = defaultdict(list)
    untimestamped: list[str] = []
    for capture in args.capture:
        by_ts, un = collect(capture)
        for ts, texts in by_ts.items():
            merged_by_ts[ts].extend(texts)
        untimestamped.extend(un)

    by_ts = merged_by_ts

    lines: list[str] = []
    ambiguous: list[str] = []
    for ts in sorted(by_ts, key=lambda s: float(s)):
        texts = [normalise(t) for t in by_ts[ts] if normalise(t)]
        if not texts:
            continue
        if len(texts) == 1:
            lines.append(f"[{ts}] {texts[0]}")
            continue
        # Two writers: keep the longer text (the less truncated copy).
        texts.sort(key=len, reverse=True)
        best = texts[0]
        if best in texts[1:]:
            lines.append(f"[{ts}] {best}")  # identical copies — clean
        else:
            lines.append(f"[{ts}] {best}")
            ambiguous.append(f"[{ts}] {best}   (other copy: {texts[1]!r})")

    header = [
        "# De-shuffled console log — two writers, one UART",
        "#",
        "# Source capture(s): " + ", ".join(c.name for c in args.capture),
        "# The board's console is UART1; the kernel registers both earlycon0 and",
        "# ttyS1 on it, so every printk appears twice and the two copies interleave.",
        "# Timestamps belong to the kernel, so the stream is split on them and the",
        "# longer copy of each doubled message is kept.  Several captures of the same",
        "# boot are merged: each one lost different bytes, so the longest wins.",
        "",
    ]

    body = header + lines
    if ambiguous:
        body += ["", "# --- messages whose two copies disagree (interleaving damage) ---"]
        body += ambiguous

    out_text = "\n".join(body) + "\n"
    if args.out:
        args.out.write_bytes(out_text.encode("utf-8"))
        print(f"wrote {args.out} ({len(lines)} messages, {len(ambiguous)} ambiguous)")
    else:
        sys.stdout.write(out_text)
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
