"""The console's **lines**, rebuilt out of a capture's chunks.

Why this module exists
-----------------------

`scripts/uart-capture.py` writes the console's bytes in **chunks** — the
adapter's reads are 40 bytes each — and every chunk is one line of the
capture log:

    [   26.254s] 70 61 6e 65 6c 3a 20 64 72 69 76 65 … | panel: drive start.|

The console's own **lines** are longer than a chunk, so a line is spread
over several of them. A `grep` over the log therefore finds a pattern only
when it happens to fall inside one chunk — and the panel's own report line
is about 130 characters long, with `per-phase=` at its **end**. So a search
for the number the whole visit exists to measure misses it in most
captures, while the number itself is sitting in the log, whole.

⇒ **every reader of a capture goes through this module**: the lines are
rebuilt first, and the *whole* line is what is searched. The cost is one
pass over the log; the gain is that a line is a line.

The **timestamp** is the time of the chunk that carried the line's **first**
byte — taking the chunk that carried the last byte would charge the line
for the bytes that came after it. The spread is the uncertainty of the
reading, and the tools that measure report it rather than hide it.
"""

from __future__ import annotations

import re
from pathlib import Path

# A capture line: `[   12.345s] 4e 85 … | N..%|`
LINE = re.compile(r"^\[\s*(?P<seconds>[0-9]+\.[0-9]+)s\]\s+(?P<hex>[0-9a-f ]*?)\s*\|")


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
    """The logical lines, each with the time its **first** byte arrived."""
    lines: list[tuple[float, str]] = []
    started: float | None = None
    buffer = bytearray()
    for seconds, data in chunks:
        # A line begins in the chunk that carries its **first** byte: that
        # chunk's time is the line's time.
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


def read_lines(path: Path) -> list[tuple[float, str]]:
    """The capture's console lines — rebuilt, in order, with their times."""
    return lines_with_times(parse_capture(path))


def read_text(path: Path) -> str:
    """The capture's console text — the lines, joined."""
    return "\n".join(text for _, text in read_lines(path))


def render_capture(lines: list[tuple[float, str]], chunk_size: int = 40,
                   chunk_step: float = 0.0) -> str:
    """A capture in the **adapter's own format** — the bytes, in chunks.

    This is the format `scripts/uart-capture.py` writes, byte for byte: the
    timestamp, the chunk's bytes in hex, and the chunk's ASCII with every
    non-printable byte shown as a dot.

    The **chunk size** is the whole point. The adapter's reads are about
    40 bytes, so a console line is spread over several of them — and a
    synthetic capture written one line per chunk would never show the
    problem this module exists to solve. Every rehearsal here therefore
    writes the chunks the way the adapter does, so that a reader which
    quietly went back to searching the raw log would **fail** the
    rehearsal instead of passing it.

    `chunk_step` is the gap between two chunks of the same line, in
    seconds — the adapter's own rate (about 3.5 ms for 40 bytes at
    115200 baud). It is the capture's **resolution**, and the tools that
    measure report it. It is zero by default, which is enough for a
    rehearsal that is about the *shape* of the log.
    """
    out: list[str] = []
    for seconds, text in lines:
        data = text.encode("utf-8") + b"\n"
        for index, offset in enumerate(range(0, len(data), chunk_size)):
            chunk = data[offset : offset + chunk_size]
            hexed = chunk.hex(" ")
            preview = "".join(chr(b) if 32 <= b < 127 else "." for b in chunk)
            at = seconds + index * chunk_step
            out.append(f"[{at:9.3f}s] {hexed} | {preview}|")
    return "".join(line + "\n" for line in out)


def find(lines: list[tuple[float, str]], needle: str) -> tuple[float, str] | None:
    """The first line that carries `needle` — and the line itself.

    The line is returned **whole**, because that is what a reader wants to
    see: the number, and the sentence it came from.
    """
    for seconds, text in lines:
        if needle in text:
            return seconds, text
    return None
