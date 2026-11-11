#!/usr/bin/env python3
"""Loopback test for the USB-TTL adapter — proves the Mac side works.

Short the adapter's **TX** to its **RX** (on the adapter's own header, with
the board disconnected) and run this. The script writes a marker and reads it
back.

* the marker comes back  → the adapter, the driver and this code are all
  good, and whatever is missing is on the **board** side: the wire, the pad,
  or the board does not drive that pad;
* nothing comes back  → the adapter or the capture is at fault, and no
  conclusion about the book may be drawn from it.

This is the test that separates "the book is not talking" from "we cannot
hear the book", which the console attempts so far could not.

    scripts/uart-loopback.py [port]
"""

from __future__ import annotations

import console_lines

import fcntl
import os
import select
import struct
import sys
import termios
import time
from pathlib import Path

IOSSIOSerialSpeed = 0x80045402
BAUD = 115200


def find_port() -> str | None:
    candidates = (
        sorted(Path("/dev").glob("cu.usbserial*"))
        + sorted(Path("/dev").glob("cu.SLAB*"))
        + sorted(Path("/dev").glob("cu.wchusbserial*"))
        + sorted(Path("/dev").glob("cu.usbmodem*"))
    )
    return str(candidates[0]) if candidates else None


def main(argv: list[str]) -> int:
    port = argv[0] if argv else find_port()
    if not port:
        print("no serial port found — plug in the USB-TTL adapter", file=sys.stderr)
        return 2

    fd = os.open(port, os.O_RDWR | os.O_NOCTTY | os.O_NONBLOCK)
    # The adapter's DTR is the relay's control line, and the driver
    # asserts it on open: an asserted DTR is a held power button
    # (`scripts/console_lines.py`).
    console_lines.release(fd)
    attrs = termios.tcgetattr(fd)
    attrs[0] = 0
    attrs[1] = 0
    attrs[2] = termios.CS8 | termios.CREAD | termios.CLOCAL
    attrs[3] = 0
    known = getattr(termios, f"B{BAUD}", None)
    if known is not None:
        attrs[4] = known
        attrs[5] = known
    attrs[6][termios.VMIN] = 0
    attrs[6][termios.VTIME] = 0
    termios.tcsetattr(fd, termios.TCSANOW, attrs)

    print(f"port : {port} @ {BAUD}")
    print("writing the marker...", flush=True)
    marker = b"TEXET-LOOPBACK-OK\r\n"
    os.write(fd, marker)

    got = b""
    deadline = time.time() + 10
    while time.time() < deadline:
        ready, _, _ = select.select([fd], [], [], 0.5)
        if not ready:
            continue
        try:
            chunk = os.read(fd, 4096)
        except BlockingIOError:
            continue
        if chunk:
            got += chunk
    os.close(fd)

    if marker.strip() in got:
        print(f"*** LOOPBACK OK: {len(got)} bytes came back, marker found.")
        print("The adapter, the driver and this code all work.")
        print("So the silence on the book's console is the BOARD's side: "
              "a wire, a pad, or nothing drives that pad.")
        return 0
    print(f"*** LOOPBACK FAILED: {len(got)} bytes came back, no marker.")
    if got:
        print(f"    got: {got[:120]!r}")
    print("The adapter or the capture is at fault — do not read anything "
          "into the book's silence yet.")
    return 1


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
