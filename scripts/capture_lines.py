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

#: The prefix of the **marker** a capture writes into its own log: a note
#: about how the capture began. It is not a chunk, so the parser skips it
#: (`LINE` does not match it) — the log carries the note and the bytes stay
#: untouched.
MARKER_PREFIX = "# capture: "


def start_marker(opened_at: float, first_chunk_at: float | None,
                 tolerance: float = 1.0) -> str:
    """The note a capture carries about **how it began**.

    A serial console has **no framing**: a capture that opens on a board that
    is already printing begins **in the middle of a line**, and the first
    line it shows is a **fragment** — a tail whose beginning was never
    captured. That is not a rare accident. On 2026-11-12 a capture opened on
    a halted book and delivered exactly **32 bytes**: the tail of our own
    kernel's exception line, cut after `sp=0` (`E-331`). Read as a line, it
    is a fragment; read as a fact, it is a trap.

    There is one **positive** signal that the capture began mid-line: the
    adapter hands over the bytes it has buffered the moment the port is
    opened, so a first chunk that arrives *with* the open came from the
    buffer, not from the board. A first chunk that arrives later is the board
    talking live — but the board may still have been mid-line, so the first
    line is only *possibly* a fragment then.

    ⇒ the note names which of the two it is, and it never claims that a line
    is whole when nothing proves it.
    """
    if first_chunk_at is None:
        return (f"{MARKER_PREFIX}opened at {opened_at:.3f}s; no bytes arrived "
                "at all — the capture holds nothing")
    delta = first_chunk_at - opened_at
    if delta <= tolerance:
        return (f"{MARKER_PREFIX}opened at {opened_at:.3f}s; the first chunk "
                f"arrived with the open ({delta:.3f}s) — the adapter had bytes "
                "buffered, so the capture BEGAN MID-LINE and its first line is "
                "a FRAGMENT")
    return (f"{MARKER_PREFIX}opened at {opened_at:.3f}s; the first chunk "
            f"arrived {delta:.3f}s later — the board was talking live, but the "
            "first line may still be a FRAGMENT (a console has no framing)")


def read_start_marker(path: Path) -> str | None:
    """The capture's own note about how it began — if it wrote one.

    An older capture has none: it was made before the rule existed, and its
    first line is a fragment whenever it happens to be one.
    """
    try:
        text = path.read_text(encoding="utf-8", errors="replace")
    except OSError:
        return None
    for line in text.splitlines():
        if line.startswith(MARKER_PREFIX):
            return line
    return None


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
    return rebuild(chunks)[0]


def rebuild(chunks: list[tuple[float, bytes]]) -> tuple[list[tuple[float, str]], bool]:
    """The logical lines — and whether the capture's **last** line was cut.

    A console line ends with a newline. A capture whose last line has **no**
    newline was **cut**: the adapter's FIFO overflowed while nobody was
    reading, and the rest of that line is gone for good. The line is then a
    **fragment**, and a number that reads as complete inside it may be
    truncated — on 2026-11-12 a capture of a halted book delivered 32 bytes:
    the tail of our own kernel's exception line, cut in the middle of the
    stack pointer's digits (`E-331`).

    ⇒ the flag travels with the lines, so a reader can say that the last
    line is not a whole line. A capture that ends on a newline has no cut
    line, and the flag is `False`.
    """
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
            # The bytes left in the buffer arrived in **this** chunk: a line
            # that begins among them began now, at this chunk's time — not at
            # the time of the chunk that carried the line before it.
            if buffer:
                started = seconds
    cut = bool(buffer)
    if buffer:
        lines.append((started or 0.0, bytes(buffer).decode("utf-8", errors="replace")))
    return lines, cut


def read_lines(path: Path) -> list[tuple[float, str]]:
    """The capture's console lines — rebuilt, in order, with their times."""
    return read_capture(path)[0]


def read_capture(path: Path) -> tuple[list[tuple[float, str]], bool]:
    """The capture's console lines — and whether its **last** line was cut."""
    return rebuild(parse_capture(path))


def raw_capture_lines(path: Path) -> tuple[list[tuple[float, str]], bool]:
    """A **raw** capture's lines — the bytes themselves, without the times.

    The watcher's raw file is the evidence (`console-watch-*.raw`): plain
    console bytes, no chunk times, no notes. The rules are the same ones —
    the first line may have begun before the capture, and the last line may
    be cut — so the same reader rebuilds them.
    """
    return rebuild([(0.0, path.read_bytes())])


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
