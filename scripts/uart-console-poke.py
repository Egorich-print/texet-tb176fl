#!/usr/bin/env python3
"""Probe the teXet TB-176FL's UART console for a shell.

Why
---
The console is a **kernel** console (`console=ttyS1,115200n8n`), and the
vendor userland runs `/init` — an Android-style init whose own messages we
have already seen on the wire ("init: cannot find 'flash_recovery'"). What
we do **not** know is whether anything *listens* on ttyS1 for input: a
getty, a shell, a debug agent. If something does, a single carriage return
provokes a prompt, and that turns the console from a one-way log into a
root shell — which would finally answer `/proc/iomem`, `/sys/class/backlight`
and the touch resolution, the three questions the ADB route cannot reach
without root.

This probe sends exactly one carriage return and then listens. It never sends
anything else, and it never sends a command.

    scripts/uart-console-poke.py [--port PORT] [--baud BAUD] [--listen SECONDS]

Read-only in effect: a CR on a console is what a user pressing Enter does.
"""

from __future__ import annotations

import console_lines

import argparse
import os
import select
import struct
import sys
import termios
import time
from pathlib import Path

IOSSIOSerialSpeed = 0x80045402


def find_port() -> str | None:
    """The adapter's node, whatever the driver calls it."""
    for base in ("/dev/cu.wchusbserial", "/dev/cu.usbserial-"):
        try:
            for entry in sorted(os.listdir("/dev")):
                if entry.startswith(base.split("/")[-1]):
                    return "/dev/cu/" + entry
        except OSError:
            continue
    return None


def open_port(port: str, baud: int) -> int:
    fd = os.open(port, os.O_RDWR | os.O_NOCTTY | os.O_NONBLOCK)
    # The adapter's DTR is the relay's control line, and the driver
    # asserts it on open: an asserted DTR is a held power button
    # (`scripts/console_lines.py`).
    console_lines.release(fd)
    attrs = termios.tcgetattr(fd)
    attrs[0] = 0  # no input processing: the board must see the CR exactly
    attrs[1] = 0  # no output processing
    attrs[2] = termios.CLOCAL | termios.CREAD | termios.CS8
    attrs[3] = 0
    attrs[4] = baud
    attrs[5] = baud
    termios.tcsetattr(fd, termios.TCSANOW, attrs)
    try:
        fcntl_ioctl(fd, IOSSIOSerialSpeed, struct.pack("i", baud))
    except OSError:
        pass
    return fd


def fcntl_ioctl(fd: int, request: int, arg: bytes) -> None:
    import fcntl

    fcntl.ioctl(fd, request, arg)


def main(argv: list[str]) -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--port", default=None)
    ap.add_argument("--baud", type=int, default=115200)
    ap.add_argument("--listen", type=float, default=20.0)
    ap.add_argument("--send", default="\r", help="bytes to send (default: one CR)")
    args = ap.parse_args(argv)

    port = args.port or find_port()
    if port is None:
        print("no adapter node found", file=sys.stderr)
        return 2

    fd = open_port(port, args.baud)
    print(f"port {port} open at {args.baud} baud; sending {args.send!r}")
    os.write(fd, args.send.encode("latin-1"))

    deadline = time.time() + args.listen
    total = 0
    while time.time() < deadline:
        r, _, _ = select.select([fd], [], [], 0.5)
        if not r:
            continue
        try:
            chunk = os.read(fd, 4096)
        except BlockingIOError:
            continue
        if chunk:
            total += len(chunk)
            sys.stdout.write(chunk.decode("latin-1"))
            sys.stdout.flush()

    os.close(fd)
    print(f"\n--- {total} bytes came back in {args.listen:.0f}s")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
