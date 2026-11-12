#!/usr/bin/env python3
"""Watch the teXet TB-176FL's UART console continuously, across a reboot.

Why this exists
---------------
The board's console is **UART1 at 115200** (`console=ttyS1,115200n8n`, VERIFIED —
E-027/E-101), on SoC pins `GPIO2a4` (uart1sin) and `GPIO2a5` (uart1sout). The
speed is therefore not a guess and does not need a sweep.

The capture still produced **zero bytes** at every speed (E-151). The strongest
explanation is *electrical*, not protocol: the USB-TTL adapter was powered
**from the board's own `3.3V` pad**, and a 3.3 V rail that collapses during a
reboot takes the adapter's receiver down **exactly while the console is
talking**. The adapter is also known to have left the USB bus mid-session.

So this watcher is built for the case the sweep could not survive:

* it **reopens the port whenever it disappears** (the adapter browned out, was
  unplugged, or the driver renumbered the node) and keeps listening;
* it **timestamps every chunk**, so the gaps tell the story of the reboot;
* it runs **in the background**, so the owner's hands are free for the power
  cycle that produces the boot log.

Wiring (the fix for the brown-out):

    adapter TX  -> board RX pad
    adapter RX  -> board TX pad
    adapter GND -> board GND pad
    adapter VCC -> **the Mac's USB** — NOT the board's 3.3 V pad

The adapter's VCCIO jumper must be at **3.3 V** or its TX pin drives 5 V into
the board's RX pad.

    scripts/uart-console-watch.py [--port PORT] [--baud BAUD] [--seconds N]

Read-only on the wire in the sense that matters: it never writes anything to
the board. (A carriage return can be requested with --poke, which is harmless
on a console and only prompts a shell that already exists.)
"""

from __future__ import annotations

import console_lines

from capture_lines import start_marker

import argparse
import fcntl
import os
import select
import signal
import struct
import sys
import termios
import time
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
OUT = REPO / "research/device/uart"

# macOS cannot set a non-standard line speed through termios, but the Apple
# serial driver takes one through IOSSIOSerialSpeed.
IOSSIOSerialSpeed = 0x80045402

STOP = False


def _stop(_signum, _frame):
    global STOP
    STOP = True


def find_port() -> str | None:
    candidates = (
        sorted(Path("/dev").glob("cu.usbserial*"))
        + sorted(Path("/dev").glob("cu.SLAB*"))
        + sorted(Path("/dev").glob("cu.wchusbserial*"))
        + sorted(Path("/dev").glob("cu.usbmodem*"))
    )
    return str(candidates[0]) if candidates else None


def open_at(port: str, speed: int):
    """Open the port at a speed. Returns (fd, None) or (None, error)."""
    try:
        fd = os.open(port, os.O_RDWR | os.O_NOCTTY | os.O_NONBLOCK)
        # The adapter's DTR is the relay's control line, and the driver
        # asserts it on open: an asserted DTR is a held power button
        # (`scripts/console_lines.py`).
        console_lines.release(fd)
    except OSError as exc:
        return None, exc
    try:
        attrs = termios.tcgetattr(fd)
        attrs[0] = 0  # iflag: raw
        attrs[1] = 0  # oflag: raw
        attrs[2] = termios.CS8 | termios.CREAD | termios.CLOCAL
        attrs[3] = 0  # lflag: raw
        known = getattr(termios, f"B{speed}", None)
        if known is not None:
            attrs[4] = known
            attrs[5] = known
        attrs[6][termios.VMIN] = 0
        attrs[6][termios.VTIME] = 0
        termios.tcsetattr(fd, termios.TCSANOW, attrs)
        if known is None:
            try:
                fcntl.ioctl(fd, IOSSIOSerialSpeed, struct.pack("i", speed))
            except OSError:
                pass
    except Exception as exc:  # noqa: BLE001
        os.close(fd)
        return None, exc
    return fd, None


def main(argv: list[str]) -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--port", default=None)
    ap.add_argument("--baud", type=int, default=115200,
                    help="the board's console speed (VERIFIED: 115200)")
    ap.add_argument("--seconds", type=float, default=0.0,
                    help="stop after N seconds (0 = run until Ctrl-C)")
    ap.add_argument("--poke", action="store_true",
                    help="send a carriage return when the port opens")
    args = ap.parse_args(argv)

    signal.signal(signal.SIGINT, _stop)
    signal.signal(signal.SIGTERM, _stop)

    OUT.mkdir(parents=True, exist_ok=True)
    stamp = time.strftime("%Y%m%d-%H%M%S")
    # Two files: the RAW stream (the console bytes, untouched — this is the
    # evidence) and the ANNOTATED log (the same bytes plus the watcher's own
    # notes).  Writing the notes into the data stream interleaves them with
    # the console text and destroys the lines, which is what the first
    # capture did to the kernel banner.
    raw_path = OUT / f"console-watch-{stamp}.raw"
    log_path = OUT / f"console-watch-{stamp}.log"
    log = log_path.open("ab", buffering=0)
    raw = raw_path.open("ab", buffering=0)

    def note(msg: str) -> None:
        line = f"[{time.strftime('%H:%M:%S')}] {msg}"
        log.write(line.encode() + b"\n")
        print(line, flush=True)

    note(f"watching the console at {args.baud} baud -> {raw_path} (raw) / {log_path} (annotated)")
    deadline = time.time() + args.seconds if args.seconds else None
    fd = None
    port = args.port
    total = 0
    opened_at = None
    first_chunk = False

    while not STOP:
        if deadline and time.time() > deadline:
            break
        if fd is None:
            if port is None:
                port = find_port()
                if port is None:
                    time.sleep(1.0)
                    continue
            fd, err = open_at(port, args.baud)
            if fd is None:
                # The adapter is not there (or the node changed). Re-discover
                # it — a brown-out or a re-plug changes the node name.
                note(f"cannot open {port}: {err} — waiting for the adapter")
                port = None
                time.sleep(1.0)
                continue
            opened_at = time.time()
            note(f"port {port} open")
            if args.poke:
                try:
                    os.write(fd, b"\r")
                    note("sent a carriage return")
                except OSError:
                    pass
        try:
            ready, _, _ = select.select([fd], [], [], 0.5)
        except (OSError, ValueError):
            ready = []
        if ready:
            try:
                chunk = os.read(fd, 4096)
            except OSError as exc:
                note(f"read failed: {exc} — reopening")
                os.close(fd)
                fd = None
                continue
            if chunk:
                total += len(chunk)
                raw.write(chunk)
                log.write(chunk)
                sys.stdout.write(chunk.decode("latin-1"))
                sys.stdout.flush()
                if not first_chunk:
                    # The first chunk decides what the capture's **first
                    # line** is: a console has no framing, so bytes that the
                    # adapter hands over with the open are the *tail* of a
                    # line the board was already printing (`E-331`). The
                    # note says so, in the log, next to the bytes.
                    first_chunk = True
                    note(start_marker(0.0, time.time() - opened_at))
                note(f"{len(chunk)} bytes (total {total})")
        if fd is not None and opened_at and time.time() - opened_at > 3600:
            note("an hour on this port — reopening it")
            os.close(fd)
            fd = None

    if fd is not None:
        os.close(fd)
    note(f"stopped, {total} bytes in total")
    log.close()
    raw.close()
    print(f"\nraw: {raw_path}")
    print(f"log: {log_path}")
    return 0 if total else 1


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
