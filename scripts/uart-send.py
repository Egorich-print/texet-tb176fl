#!/usr/bin/env python3
"""Send a line to the teXet TB-176FL's UART console.

What it is
----------
The board's console is a **bidirectional** line: the loader and our kernel
print on it, and our kernel also **listens** on it. The listener is the
loader hand-over trigger — the line `reboot loader` makes the running
kernel write the boot reason and the boot mode, reset the SoC, and drop
the board into the Rockchip loader's USB function
(`firmware/kernel/src/loader_reboot.rs`).

That trigger is what makes a flashing cycle **autonomous**: the book does
not have to be unplugged and plugged back in by hand, so the whole
"write an image, boot it, read the console" loop can run without anyone
touching the device.

So this tool is the other half of `scripts/uart-capture.py`: that one
reads the console, this one writes to it.

Why it is a separate tool
-------------------------
`uart-capture.py` opens the port **read-only in spirit** and never
transmits. Mixing the two in one process would make "what did the board
say" and "what did we tell the board" indistinguishable in the log. Two
processes, two logs, two directions.

Pure stdlib on purpose
----------------------
Like the capture tool, this uses only `termios`/`fcntl`/`os`/`select`/`time`,
so it runs under plain `python3` on any machine — no pyserial.

Usage
-----
    scripts/uart-send.py "reboot loader"          # send the line, add CR+LF
    scripts/uart-send.py --raw $'reboot loader'   # send the bytes as they are
    scripts/uart-send.py --listen 5 "reboot loader"  # send, then print 5 s

The board is on a CH341A at 115200 8N1. The port's **number is not
remembered** — macOS numbers the device node by the order the adapters
appeared, so the port is **found** on every run (`--port` overrides it).

Exit codes
----------
    0  the line was written
    2  usage error
    3  device error (the port could not be opened)
"""

from __future__ import annotations

import console_lines
from console_lines import find_console_port

import argparse
import errno
import fcntl
import os
import select
import struct
import sys
import termios
import time

IOSSIOSerialSpeed = 0x80045402

DEFAULT_BAUD = 115200
POLL_INTERVAL = 0.1

EXIT_OK = 0
EXIT_USAGE = 2
EXIT_DEVICE = 3


def open_port(port: str, baud: int) -> int:
    """Open the console port and put it into raw 8N1 mode."""
    fd = os.open(port, os.O_RDWR | os.O_NOCTTY | os.O_NONBLOCK)
    # The adapter's DTR is the relay's control line, and the driver
    # asserts it on open: an asserted DTR is a held power button
    # (`scripts/console_lines.py`).
    console_lines.release(fd)
    try:
        attrs = termios.tcgetattr(fd)
        attrs[0] = 0  # iflag: raw
        attrs[1] = 0  # oflag: raw
        attrs[2] = termios.CS8 | termios.CREAD | termios.CLOCAL  # 8N1
        attrs[3] = 0  # lflag: raw
        known = getattr(termios, f"B{baud}", None)
        if known is not None:
            attrs[4] = known
            attrs[5] = known
        attrs[6][termios.VMIN] = 0
        attrs[6][termios.VTIME] = 0
        termios.tcsetattr(fd, termios.TCSANOW, attrs)
        if known is None:
            try:
                fcntl.ioctl(fd, IOSSIOSerialSpeed, struct.pack("i", baud))
            except OSError:
                pass
    except Exception:
        os.close(fd)
        raise
    return fd


def listen(fd: int, seconds: float) -> bytes:
    """Reads whatever the board says for `seconds`, and returns it."""
    deadline = time.monotonic() + seconds
    out = bytearray()
    while time.monotonic() < deadline:
        try:
            ready, _, _ = select.select([fd], [], [], POLL_INTERVAL)
        except (OSError, ValueError):
            break
        if not ready:
            continue
        try:
            chunk = os.read(fd, 4096)
        except BlockingIOError:
            continue
        except OSError:
            break
        if not chunk:
            break
        out += chunk
    return bytes(out)


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(
        prog="uart-send.py",
        description="Send a line to the teXet TB-176FL's UART console.",
        epilog=(
            "examples:\n"
            "  scripts/uart-send.py 'reboot loader'\n"
            "  scripts/uart-send.py --listen 5 'reboot loader'\n"
        ),
        formatter_class=argparse.RawDescriptionHelpFormatter,
    )
    parser.add_argument("text", help="the text to send")
    parser.add_argument("--port", default=None,
                        help="console serial port "
                             "(default: the adapter that is plugged in)")
    parser.add_argument("--baud", type=int, default=DEFAULT_BAUD,
                        help=f"console speed in baud (default: {DEFAULT_BAUD})")
    parser.add_argument("--raw", action="store_true",
                        help="send the bytes exactly as given, with no line ending")
    parser.add_argument("--listen", type=float, default=0.0,
                        help="after sending, print what the board says for this many seconds")
    args = parser.parse_args(argv)

    if args.baud <= 0:
        parser.error("--baud must be greater than 0")
    if args.listen < 0:
        parser.error("--listen must not be negative")

    payload = args.text.encode("utf-8", "replace")
    if not args.raw:
        payload += b"\r\n"

    # The console port is **found**, not remembered: macOS numbers the
    # CH341A's device node by the order the adapters appeared, so a stale
    # default would send the command into a port that is no longer there —
    # or, worse, into another adapter's.
    port = args.port or find_console_port()
    if port is None:
        print("uart-send: device error — no /dev/cu.wchusbserial* found. "
              "Is the console adapter plugged in?",
              file=sys.stderr)
        return EXIT_DEVICE

    try:
        fd = open_port(port, args.baud)
    except OSError as exc:
        print(f"uart-send: device error — cannot open {port}: "
              f"[{errno.errorcode.get(exc.errno, exc.errno)}] {exc.strerror}",
              file=sys.stderr)
        return EXIT_DEVICE

    try:
        written = 0
        while written < len(payload):
            try:
                written += os.write(fd, payload[written:])
            except BlockingIOError:
                time.sleep(0.05)
        print(f"uart-send: {written} bytes to {port}: {payload!r}", flush=True)
        if args.listen > 0:
            answer = listen(fd, args.listen)
            print(f"uart-send: {len(answer)} bytes back: "
                  f"{answer.decode('utf-8', 'replace')!r}", flush=True)
    except OSError as exc:
        print(f"uart-send: device error — {exc}", file=sys.stderr)
        return EXIT_DEVICE
    finally:
        try:
            os.close(fd)
        except OSError:
            pass
    return EXIT_OK


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
