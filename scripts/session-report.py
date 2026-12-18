#!/usr/bin/env python3
"""What the board said — read out of a console capture, line by line.

Why this tool exists
--------------------

The capture's **lines** are longer than the adapter's **chunks** (about 40
bytes), so a search over the raw log finds a pattern only when it happens
to fall inside one chunk. The panel's own report line is ~140 characters
with `per-phase=` at its **end** — and in the board's real capture of
2026-11-11 (`boot-console-10b.log`, 65 613 chunks) that string appears
**zero** times in the raw log, while the number it carries is there, whole,
in the bytes.

⇒ the lines are rebuilt first (`scripts/capture_lines.py`), and only then
searched. **A number the board printed is a number this tool finds.**

And when a number is **not** there, the tool says **why**. Two reasons are
distinguished, because they call for different repairs:

* the capture **began too late** — the kernel's first line
  (`TB176FL-HANDOVER`, the proof that the loader reached us) is not in it, so
  the lines before that moment were never captured (`E-317`);
* the capture is complete and the board never said it.

⇒ a number that reads as *absent* without a reason is the worst kind of
missing number, because it is a plausible one.

What it prints
--------------

The numbers a visit exists to get — the clock's own rate, the chip's held
VCOM code, the rail's verdict, the refresh's duration and the price of one
phase — each with the line it was read from. A number that is **absent** is
printed as absent: the tool never invents a reading, and it never prints a
number whose line it could not find.

Usage
-----

    scripts/session-report.py <capture.log>
    scripts/session-report.py --write-synthetic <capture.log>
    scripts/session-report.py --self-test

Exit codes
----------

    0  the capture was read (items may still be absent — that is reported)
    1  the capture carries no console lines at all
    2  usage error
"""

from __future__ import annotations

import argparse
import contextlib
import io
import re
import sys
import tempfile
from dataclasses import dataclass
from pathlib import Path

from capture_lines import parse_capture, read_capture, read_lines, rebuild, render_capture
from capture_lines import read_start_marker, start_marker

# The board's lines this report reads. Each item is a **search** (which line
# carries the reading) and, where the line says more than the number does, a
# **value** (which part of it is the number).
#
# The value pattern is tried on the same line; if it does not match, the
# whole line is printed — a reader that cannot find the number still gets
# the sentence it came from, rather than nothing.
@dataclass(frozen=True)
class Item:
    label: str
    search: str
    value: str | None = None
    every: bool = False


ITEMS = [
    # The verdict is a **whole token**: `EXCEPTIONS_READY` is a milestone
    # that carries the word "EXCEPTION" inside it, and a pattern loose
    # enough to match it would report a milestone as the board's verdict.
    Item("the board's verdict", r"TB176FL_BOOT_OK|EXCEPTION_HALT|KERNEL_PANIC_HALT"),
    # The handover is the kernel's **first** line — the proof that the loader
    # reached us. Its absence is therefore a fact about the **capture**, not
    # about the board: the capture began too late (see `report`).
    Item("the boot's handover", r"TB176FL-HANDOVER"),
    Item(
        "the clock's own rate",
        r"clock: source=",
        r"rate=(?P<v>[0-9]+ Hz.*)",
    ),
    Item("the clock's milestone", r"TIMER_READY"),
    Item(
        "the chip's held code",
        r"chip held code=",
        r"code=(?P<v>[0-9]+ \([^)]*\))",
    ),
    Item("the rail's verdict", r"vcom-probe:"),
    # The **early** scan read-back: the board prints it before the rail comes
    # up, which is the whole point of the reading — it says what the EBC's
    # scan control held *before* anything this kernel did to the panel. The
    # end-of-frame line ('panel: ebc top=… scan=…') carries the same register
    # later; the search below names 'pre-rail' so the report quotes the
    # **early** value and not the last one it happens to see.
    Item(
        "the pre-rail scan",
        r"panel: pre-rail scan=",
        r"scan=(?P<v>0x[0-9A-Fa-f]{8})",
    ),
    # The raw IOMUX fields, as the board prints them: 'gdoe=Some(0)
    # sdoe=Some(0)'. The value pattern keeps the fields **as written**,
    # because 'None' here is a **reading** — the field could not be read —
    # and not an absence from the capture. Matching only 'Some(…)' would
    # turn a readable 'None' into a silent blank, which is the failure this
    # tool exists to prevent. What the fields do *not* do is identify which
    # peripheral drives the pads, so the report names the raw values and
    # infers no owner.
    Item(
        "the raw IOMUX fields",
        r"panel: iomux raw fields",
        r"(?P<v>gdoe=\S+ sdoe=\S+)",
    ),
    Item(
        "the refresh's duration",
        r"panel: .*refresh=",
        r"refresh=(?P<v>[0-9]+ ms)",
    ),
    Item(
        "the phase price",
        r"per-phase=",
        r"per-phase=(?P<v>[0-9]+ ms over [0-9]+ phases)",
    ),
    Item("power diagnostics", r"panel: (?:tps |teardown |shutdown failed )", every=True),
    # The photographs' cues. 'PHOTO A/B/C' are the three-stage
    # experiment's cues; 'PHOTO home' is the same instruction for the Home
    # screen, and the board prints it in **lower case** — a pattern that
    # only knew '[ABC]' reported the cue as absent while the line was in
    # the capture.
    #
    # A cue is a **photograph instruction**, not a reading: 'PHOTO home'
    # (like 'moved=') does not establish that the ink changed, so the
    # report repeats the cue and infers nothing from it.
    Item("the photo cues", r"PHOTO (?:[ABC]|home|reset|pair-[ab])\b", every=True),
]

# The panel's own report line — the source of the two numbers above it.
PANEL_LINE = re.compile(r"panel: .*refresh=")

# The three photographs, and the letters the board names them by.
PHOTO_LETTERS = ("A", "B", "C")
# Only the letters count towards the three-stage completeness warning: a
# 'PHOTO home' cue belongs to a different experiment, so a capture that
# carries it and none of A/B/C must not be named as ending before A/B/C.
PHOTO_CUE = re.compile(r"PHOTO ([ABC])")


def collect(lines: list[tuple[float, str]]) -> dict:
    """What the capture carries — one entry per item."""
    found: dict = {}
    for item in ITEMS:
        if item.every:
            found[item.label] = [
                (seconds, text)
                for seconds, text in lines
                if re.search(item.search, text)
            ]
            continue
        for seconds, text in lines:
            if not re.search(item.search, text):
                continue
            value = None
            if item.value:
                match = re.search(item.value, text)
                if match:
                    value = match.group("v")
            found[item.label] = (seconds, text, value)
            break
    return found


def report(path: Path) -> int:
    """Print what the capture says."""
    if not path.is_file():
        print(f"session-report: {path} does not exist", file=sys.stderr)
        return 1

    lines, last_line_cut = read_capture(path)
    if not lines:
        size = path.stat().st_size
        print("session-report: the capture carries NO console lines.", file=sys.stderr)
        if size:
            print(
                f"    the file is {size} bytes, so the adapter wrote something — "
                "but no line of it is a capture chunk.",
                file=sys.stderr,
            )
            print(
                "    was it captured with `--no-timestamps`? Such a capture "
                "has no time prefix and this reader needs one.",
                file=sys.stderr,
            )
        else:
            print("    the file is empty: the adapter wrote nothing at all.",
                  file=sys.stderr)
        return 1

    found = collect(lines)
    out: list[str] = []

    for item in ITEMS:
        entry = found.get(item.label)
        if item.every:
            if entry:
                out.append(f"    {item.label}:")
                for seconds, text in entry:
                    out.append(f"      [{seconds:9.3f}s] {text}")
            else:
                out.append(f"    {item.label:<24} (absent from the capture)")
            continue
        if entry is None:
            out.append(f"    {item.label:<24} (absent from the capture)")
            continue
        seconds, text, value = entry
        shown = value if value else text
        out.append(f"    {item.label:<24} {shown}")

    # The panel's report line, once, whole: it carries the crc, the waveform
    # and the counts that the two numbers above were read out of.
    for seconds, text in lines:
        if PANEL_LINE.search(text):
            out.append("")
            out.append("    the line the panel's numbers came from:")
            out.append(f"      [{seconds:9.3f}s] {text}")
            break

    # **The capture may have ended too early.**
    #
    # The photograph experiment waits **120 s per photograph**, and the board
    # prints the cue *before* it waits. So a capture that is too short keeps
    # the first cues and loses the last ones — and a photograph whose cue is
    # missing cannot be tied to its stage: its residue would land in the
    # record against the **wrong** stage, silently.
    cues = found.get("the photo cues") or []
    letters = {
        match.group(1)
        for _, text in cues
        for match in [PHOTO_CUE.search(text)]
        if match
    }
    if letters and len(letters) < len(PHOTO_LETTERS):
        missing = [letter for letter in PHOTO_LETTERS if letter not in letters]
        out.append("")
        out.append("    the capture ended before the cue for photo "
                    + ", ".join(missing) + ".")
        out.append("      The experiment waits 120 s per photograph, so the panel")
        out.append("      image's capture needs 600 s (--capture 600). A photograph")
        out.append("      whose cue is missing cannot be tied to its stage, and its")
        out.append("      residue would land in the record against the wrong one.")

    # **The capture may have begun too late.**
    #
    # The handover is the kernel's **first** line — the proof that the loader
    # reached us — so a capture without it did not see the boot begin. The
    # lines before the handover's moment (the vectors, the clock's own rate,
    # the bootinfo) were then never captured, and a number that reads as
    # *absent* is really *too early*.
    #
    # This is the same failure as a lost chunk (E-314), one level up: the
    # number is not missing from the board's output, it is missing from the
    # **capture**, and the report has to say which.
    if found.get("the boot's handover") is None:
        out.append("")
        out.append("    the capture began AFTER the kernel's first output.")
        out.append("      The handover is the kernel's FIRST line — the proof that the")
        out.append("      loader reached us — so a capture without it started too late,")
        out.append("      and the lines before that moment (the handover, the vectors,")
        out.append("      the clock's own rate, the bootinfo) were never captured.")
        out.append("      A number that reads as absent above may simply be too early")
        out.append("      in the boot — start the capture BEFORE the board boots.")

    # The other end of the capture: a capture that **began mid-line**. A
    # console has no framing, so a capture that opens on a board that is
    # already printing starts in the middle of a line, and the first line it
    # shows is a **fragment** — a tail whose beginning was never captured
    # (`E-331`: a capture that delivered 32 bytes, the tail of our own
    # kernel's exception line, cut after `sp=0`). The capture's own marker
    # says which case it is (`capture_lines.start_marker`), and the report
    # repeats it, so a reader of the numbers knows that the first line is
    # not a whole line.
    marker = read_start_marker(path)
    if marker:
        out.append("")
        out.append(f"    {marker}")
        out.append("      A console has no framing: the capture's FIRST line may be the")
        out.append("      tail of a line the board was already printing — a FRAGMENT,")
        out.append("      not a whole line. Quote it only as a fragment.")

    # The other end of the same fact: a line the adapter **cut**. The CH341A
    # has a small FIFO; a burst that nobody was reading overflows it, and the
    # missing bytes are gone for good. A capture whose last line has no
    # newline was cut that way — and a number inside it may be truncated
    # (`E-331`: 32 bytes, the tail of our own kernel's exception line, cut in
    # the middle of a hex number).
    if last_line_cut:
        out.append("")
        out.append("    the capture's LAST line was CUT — it has no newline.")
        out.append("      The adapter's FIFO overflowed while nobody was reading, and")
        out.append("      the rest of that line is gone. A number in it may be truncated:")
        out.append("      quote it as a fragment, never as a whole value.")

    for line in out:
        print(line)
    return 0


# The board's own line shapes — the shapes a visit must be able to read.
SYNTHETIC_LINES = [
    # The kernel's **first** line — the proof that the loader reached us. Its
    # presence is what says the capture saw the boot begin.
    (2.100, "TB176FL-HANDOVER r0=0x00000000 r1=0x00000b71 r2=0x60000800"),
    # The milestone that carries "EXCEPTION" inside it comes **before** the
    # verdict, as it does on the board — so a pattern loose enough to match
    # it would report a milestone as the board's verdict.
    (2.190, "[03] EXCEPTIONS_READY vectors=16,vbar=set"),
    (2.193, "TB176FL_BOOT_OK"),
    (
        25.422,
        "clock: source=timer3 ref=uart115200 rate=18000000 Hz "
        "(+/-42 ppm spread over 128 bytes)",
    ),
    (25.430, "[05] TIMER_READY clock=up"),
    (
        120.556,
        "vcom: chip held code=150 (1500 mV) before this kernel wrote anything",
    ),
    (120.600, "vcom-probe: FAILED: the rail did not come up: Bus(Timeout)"),
    (
        170.789,
        "panel: hw=mmio mode=3 chunks=54 bytes=3456 nz=3456 crc=0x12345678 "
        "frame=done refresh=635 ms waveform=container per-phase=11 ms over 54 phases",
    ),
    (
        170.800,
        "panel: residue: PHOTO A — the glass shows the fast stage; photograph it now",
    ),
    (
        171.200,
        "panel: residue: PHOTO B — the glass shows the slow stage; photograph it now",
    ),
]


def write_synthetic(path: Path) -> None:
    """Write a synthetic capture in the **adapter's own format**."""
    path.write_text(render_capture(SYNTHETIC_LINES), encoding="utf-8")


def _report_text(path: Path) -> str:
    """The report's own text — what the reader would see."""
    buffer = io.StringIO()
    with contextlib.redirect_stdout(buffer):
        report(path)
    return buffer.getvalue()


def self_test() -> int:
    """The tool's own rehearsal — a capture with a **known** answer.

    The capture is written the way the adapter writes it (40-byte chunks),
    so the panel's report line is spread over four of them and its tail —
    where `per-phase=` lives — falls into the last one.

    Two things are asserted, and the second is the point:

    * the **rebuilt** lines carry every number;
    * the **raw** log does **not** — `per-phase=` appears in it zero times.

    A reader that quietly went back to searching the raw log would pass the
    first assertion and fail the second — so the second is the one that
    keeps the defect from coming back.
    """
    failures: list[str] = []

    def check(name: str, got: object, expected: object) -> None:
        if got != expected:
            failures.append(f"{name}: got {got!r}, expected {expected!r}")

    with tempfile.TemporaryDirectory() as folder:
        capture = Path(folder) / "synthetic.log"
        write_synthetic(capture)
        raw = capture.read_text(encoding="utf-8")

        # The defect, asserted. The number is in the log — as **bytes**, hexed
        # — but the log's *searchable* text does not carry it: the adapter's
        # chunk boundary falls between `per-phase` and `=`, so no chunk holds
        # the whole word, and a search over the raw log finds nothing.
        carried = b"".join(data for _, data in parse_capture(capture))
        price = "per-phase=11 ms over 54 phases"
        check(f"the raw log does not carry {price!r}", price in raw, False)
        check("the bytes carry the price", price.encode("utf-8") in carried, True)

        lines = read_lines(capture)
        found = collect(lines)

        check(
            "the board's verdict",
            found["the board's verdict"][1],
            "TB176FL_BOOT_OK",
        )
        check(
            "the clock's rate",
            found["the clock's own rate"][2],
            "18000000 Hz (+/-42 ppm spread over 128 bytes)",
        )
        check(
            "the chip's code",
            found["the chip's held code"][2],
            "150 (1500 mV)",
        )
        check("the refresh's duration", found["the refresh's duration"][2], "635 ms")
        check(
            "the phase price",
            found["the phase price"][2],
            "11 ms over 54 phases",
        )
        check("the rail's verdict is a line", "Bus(Timeout)" in found["the rail's verdict"][1], True)
        check("the photo cues", len(found["the photo cues"]), 2)
        check("the panel's line is whole", "per-phase=11 ms over 54 phases" in found["the refresh's duration"][1], True)

        # **A capture that began too late.** The handover is the kernel's
        # FIRST line, so a capture without it never saw the boot begin — and
        # every number that reads as *absent* may simply be too early. The
        # report has to say that, not leave the reader to guess.
        complete = _report_text(capture)
        check(
            "a complete capture raises no warning",
            "began AFTER the kernel's first output" in complete,
            False,
        )
        check("the handover is reported", "TB176FL-HANDOVER" in complete, True)

        late = Path(folder) / "late.log"
        late.write_text(
            render_capture([line for line in SYNTHETIC_LINES
                            if "HANDOVER" not in line[1]]),
            encoding="utf-8",
        )
        late_text = _report_text(late)
        check(
            "a late capture is named as late",
            "began AFTER the kernel's first output" in late_text,
            True,
        )
        check(
            "a late capture still finds the price",
            "11 ms over 54 phases" in late_text,
            True,
        )

        # The other end of the capture: one that **began mid-line**. A
        # console has no framing, so a capture that opens on a board that is
        # already printing starts in the middle of a line, and its first line
        # is a **fragment** — a tail whose beginning was never captured
        # (`E-331`: 32 bytes, the tail of our own kernel's exception line,
        # cut after `sp=0`). The capture's own marker says so, and the
        # report has to repeat it — a fragment quoted as a whole line reads
        # as a fact.
        fragment = Path(folder) / "fragment.log"
        fragment.write_text(
            start_marker(0.0, 0.004) + "\n" + render_capture(SYNTHETIC_LINES),
            encoding="utf-8",
        )
        fragment_text = _report_text(fragment)
        check(
            "a capture that began mid-line is named as such",
            "BEGAN MID-LINE" in fragment_text,
            True,
        )
        check(
            "the first line is called a fragment",
            "FRAGMENT" in fragment_text,
            True,
        )
        check(
            "a complete capture raises no fragment warning",
            "BEGAN MID-LINE" in complete,
            False,
        )
        check(
            "a capture that began mid-line still finds the price",
            "11 ms over 54 phases" in fragment_text,
            True,
        )

        # A capture whose **last** line was **cut**: the adapter's FIFO
        # overflowed while nobody was reading and the rest of that line is
        # gone (`E-331`: 32 bytes, the tail of our own kernel's exception
        # line, cut in the middle of a hex number). A number inside a cut
        # line may be truncated, so the report has to say the line is cut.
        cut = Path(folder) / "cut.log"
        # The last chunk carries the line's bytes **without** the newline
        # that ends it — that is what a cut line looks like on the wire.
        cut_data = SYNTHETIC_LINES[-1][1].encode("utf-8")
        cut_preview = "".join(chr(b) if 32 <= b < 127 else "." for b in cut_data)
        cut.write_text(
            render_capture(SYNTHETIC_LINES[:-1])
            + f"[{SYNTHETIC_LINES[-1][0]:9.3f}s] {cut_data.hex(' ')} | {cut_preview}|"
            + "\n",
            encoding="utf-8",
        )
        cut_text = _report_text(cut)
        check(
            "a cut last line is named as cut",
            "LAST line was CUT" in cut_text,
            True,
        )
        check(
            "a complete capture raises no cut warning",
            "LAST line was CUT" in complete,
            False,
        )
        check(
            "a cut capture still finds the price",
            "11 ms over 54 phases" in cut_text,
            True,
        )

        # A capture that ended **too early**: the first two cues are there
        # and the third is not. The experiment waits 120 s per photograph, so
        # a short capture loses the last cue — and a photograph without its
        # cue cannot be tied to its stage.
        check(
            "a short capture is named as short",
            "the capture ended before the cue for photo C" in complete,
            True,
        )
        whole = Path(folder) / "whole.log"
        whole.write_text(
            render_capture(
                SYNTHETIC_LINES
                + [(171.6, "panel: residue: PHOTO C — the glass shows the "
                           "differential stage; photograph it now")]
            ),
            encoding="utf-8",
        )
        whole_text = _report_text(whole)
        check(
            "a capture with every cue raises no such warning",
            "the capture ended before the cue" in whole_text,
            False,
        )

        # **Board72's own report.** The capture this tool was asked to read
        # carries three lines the earlier rehearsals did not:
        #
        #   panel: pre-rail scan=0x00E16403          (before the rail)
        #   panel: iomux raw fields gdoe=Some(0) sdoe=Some(0)
        #   panel: residue: PHOTO home — …
        #
        # The cue is **lower case**, and a pattern that only knew PHOTO A/B/C
        # reported it as absent while the line was in the capture. The scan
        # must be the **early** one, not the end-of-frame 'scan=' that
        # follows it, and 'None' in the mux fields is a reading, not a blank.
        board72_lines = [
            (2.100, "TB176FL-HANDOVER r0=0x00000000"),
            (76.161, "panel: pre-rail scan=0x00E16403"),
            (77.965, "panel: iomux raw fields gdoe=Some(0) sdoe=Some(0)"),
            (208.028, "panel: ebc top=0x00000D5 scan=0x00E16403 dsp=0xF0030000"),
            (208.042, "ui: frame=home"),
            (
                208.044,
                "panel: residue: PHOTO home — the glass shows the home stage; "
                "photograph it now",
            ),
        ]
        board72 = Path(folder) / "board72.log"
        board72.write_text(render_capture(board72_lines), encoding="utf-8")
        board72_found = collect(read_lines(board72))
        board72_text = _report_text(board72)
        check(
            "board72: the pre-rail scan",
            board72_found["the pre-rail scan"][2],
            "0x00E16403",
        )
        check(
            "board72: the early scan, not the end-of-frame one",
            board72_found["the pre-rail scan"][1].startswith("panel: pre-rail scan="),
            True,
        )
        check(
            "board72: the raw IOMUX fields",
            board72_found["the raw IOMUX fields"][2],
            "gdoe=Some(0) sdoe=Some(0)",
        )
        check("board72: the home cue is found", len(board72_found["the photo cues"]), 1)
        check("board72: the home cue is reported", "PHOTO home" in board72_text, True)
        check(
            "board72: a home cue alone raises no A/B/C warning",
            "ended before the cue" in board72_text,
            False,
        )
        # The chunking is the point: the adapter's 40-byte read cuts the mux
        # pair in two, so the raw log does not carry it whole — while the
        # rebuilt lines do.
        check(
            "board72: the raw log does not carry the IOMUX pair",
            "gdoe=Some(0) sdoe=Some(0)" in board72.read_text(encoding="utf-8"),
            False,
        )

        # 'None' is a **reading**, not an absence: the board printed the
        # field, and its value says the field could not be read. A pattern
        # that only matched 'Some(…)' would show this as absent from the
        # capture — a plausible blank, which is the worst kind of missing
        # reading.
        no_raw = Path(folder) / "board72-none.log"
        no_raw.write_text(
            render_capture(
                [
                    (2.100, "TB176FL-HANDOVER r0=0x00000000"),
                    (77.965, "panel: iomux raw fields gdoe=None sdoe=None"),
                ]
            ),
            encoding="utf-8",
        )
        no_raw_found = collect(read_lines(no_raw))
        check(
            "board72: None is a reading, not an absence",
            no_raw_found["the raw IOMUX fields"][2],
            "gdoe=None sdoe=None",
        )
        check(
            "board72: None is shown, not dropped",
            "gdoe=None sdoe=None" in _report_text(no_raw),
            True,
        )

        # **A line's time is the time of its first byte.** The adapter's
        # reads are ~40 bytes, so a line is spread over several chunks — and
        # one chunk can carry the *end* of one line and the *beginning* of
        # the next. A line stamped with the chunk that carried its last byte
        # (or with the chunk that opened the buffer) shifts every interval
        # between diagnostic markers. The plan's case: three chunks, the
        # middle line finished inside the second one.
        spread = rebuild(
            [
                (1.0, b"one"),
                (2.0, b" done\r\ntwo\npar"),
                (3.0, b"tial\n"),
            ]
        )
        check(
            "a line finished mid-chunk carries the time of its first byte",
            spread[0],
            [(1.0, "one done"), (2.0, "two"), (2.0, "partial")],
        )
        check("the spread capture's last line is complete", spread[1], False)

        # Several lines inside **one** chunk: each carries that chunk's time.
        one_chunk = rebuild([(5.0, b"a\nb\nc\n")])
        check(
            "several lines in one chunk share that chunk's time",
            one_chunk[0],
            [(5.0, "a"), (5.0, "b"), (5.0, "c")],
        )
        check("a chunk of whole lines cuts nothing", one_chunk[1], False)

        # A CRLF split **across** the chunk boundary: the \r ends up in the
        # chunk before the \n, and the line still ends at the \n — with the
        # time of its first byte, not of the chunk that carried the \n.
        crlf = rebuild([(7.0, b"x\r"), (8.0, b"\ny\n")])
        check(
            "a CRLF split across chunks times each line by its first byte",
            crlf[0],
            [(7.0, "x"), (8.0, "y")],
        )
        check("a CRLF split across chunks cuts nothing", crlf[1], False)

        # The last line has **no** LF: the capture was cut, the flag says so,
        # and the fragment carries the time of its first byte.
        cut = rebuild([(9.5, b"tail"), (10.0, b" of the line")])
        check(
            "a cut last line carries the time of its first byte",
            cut[0],
            [(9.5, "tail of the line")],
        )
        check("a cut last line raises the cut flag", cut[1], True)

    if failures:
        print("session-report: the self-test FAILED", file=sys.stderr)
        for failure in failures:
            print(f"    {failure}", file=sys.stderr)
        return 1

    print("session-report: self-test passed")
    print("    every number the board prints is found in the rebuilt lines")
    print("    and the raw log does NOT carry the price — that is the defect")
    print("    this tool exists to keep fixed")
    print("    a capture that began too late is named as late, not as empty")
    print("    and a capture that began MID-LINE says so — its first line is a fragment")
    print("    and a capture whose last line was CUT says so too")
    return 0


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(
        prog="session-report.py",
        description="Read the numbers a board printed out of a console capture.",
    )
    parser.add_argument("capture", type=Path, nargs="?", help="the capture log")
    parser.add_argument(
        "--write-synthetic",
        type=Path,
        metavar="PATH",
        help="write a synthetic capture in the adapter's own format and stop",
    )
    parser.add_argument(
        "--self-test",
        action="store_true",
        help="rehearse the tool on a synthetic capture with a known answer",
    )
    args = parser.parse_args(argv)

    if args.self_test:
        return self_test()

    if args.write_synthetic is not None:
        args.write_synthetic.parent.mkdir(parents=True, exist_ok=True)
        write_synthetic(args.write_synthetic)
        print(f"session-report: synthetic capture -> {args.write_synthetic}")
        return 0

    if args.capture is None:
        parser.error("a capture is needed (or --self-test)")

    return report(args.capture)


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
