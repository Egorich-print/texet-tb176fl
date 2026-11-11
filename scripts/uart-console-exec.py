#!/usr/bin/env python3
"""Talk to the teXet TB-176FL's UART console, if a shell is listening.

Why
---
The console is a **kernel** console (`console=ttyS1,115200n8n`) and the
vendor userland runs `/init` — an Android-style init whose own messages we
have already seen on the wire. Whether anything *listens* on ttyS1 for input
was unknown; a single carriage return answered with `# ` — a **root shell
prompt**. That turns the console from a one-way log into a root shell, and
the root shell can answer the three questions the ADB route cannot reach
without root (`/proc/iomem` is unreadable to the adbd shell user):
the live peripheral map, the backlight's levels and the touch resolution.

This script sends one command and prints what comes back, both as text and
as hex, so a prompt is distinguishable from noise. It does **not** run any
command on the owner's behalf — the caller supplies the text, and the
mission's rule is that nothing destructive is ever sent.

    scripts/uart-console-exec.py "id" [--port PORT] [--listen SECONDS]

The commands this project sends are read-only by construction (`id`, `cat`,
`ls`). Nothing here writes to the board's flash and nothing here changes
the device's configuration.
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

IOSSIOSerialSpeed = 0x80045402


def find_port() -> str | None:
    """The adapter's node, whatever the driver calls it."""
    try:
        entries = sorted(os.listdir("/dev"))
    except OSError:
        return None
    for prefix in ("cu.wchusbserial", "cu.usbserial-"):
        for entry in entries:
            if entry.startswith(prefix):
                return "/dev/" + entry
    return None


def open_port(port: str, baud: int) -> int:
    import fcntl

    fd = os.open(port, os.O_RDWR | os.O_NOCTTY | os.O_NONBLOCK)
    # The adapter's DTR is the relay's control line, and the driver
    # asserts it on open: an asserted DTR is a held power button
    # (`scripts/console_lines.py`).
    console_lines.release(fd)
    attrs = termios.tcgetattr(fd)
    attrs[0] = 0  # no input processing: the board sees the bytes exactly
    attrs[1] = 0  # no output processing
    attrs[2] = termios.CLOCAL | termios.CREAD | termios.CS8
    attrs[3] = 0
    attrs[4] = baud
    attrs[5] = baud
    termios.tcsetattr(fd, termios.TCSANOW, attrs)
    try:
        fcntl.ioctl(fd, IOSSIOSerialSpeed, struct.pack("i", baud))
    except OSError:
        pass
    return fd


def main(argv: list[str]) -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("command", nargs="?", default="", help="the line to send (without newline)")
    ap.add_argument("--port", default=None)
    ap.add_argument("--baud", type=int, default=115200)
    ap.add_argument("--listen", type=float, default=8.0)
    ap.add_argument("--raw", action="store_true", help="print hex instead of text")
    args = ap.parse_args(argv)

    port = args.port or find_port()
    if port is None:
        print("no adapter node found", file=sys.stderr)
        return 2

    fd = open_port(port, args.baud)
    print(f"port {port} open at {args.baud} baud")

    if args.command:
        payload = (args.command + "\n").encode("latin-1")
        os.write(fd, payload)
        print(f"sent {payload!r}")
    else:
        os.write(fd, b"\r")
        print("sent CR")

    deadline = time.time() + args.listen
    buf = bytearray()
    while time.time() < deadline:
        r, _, _ = select.select([fd], [], [], 0.3)
        if not r:
            continue
        try:
            chunk = os.read(fd, 4096)
        except BlockingIOError:
            continue
        if chunk:
            buf.extend(chunk)

    os.close(fd)
    print(f"--- {len(buf)} bytes back:")
    if args.raw:
        for i in range(0, len(buf), 16):
            row = buf[i : i + 16]
            hexpart = " ".join(f"{b:02x}" for b in row)
            text = "".join(chr(b) if 32 <= b < 127 else "." for b in row)
            print(f"{i:04x}  {hexpart:<47}  {text}")
    else:
        sys.stdout.write(buf.decode("latin-1"))
        sys.stdout.flush()
        print()
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
