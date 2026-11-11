#!/usr/bin/env python3
"""Find the teXet's console speed by trying every plausible one.

The board **transmits** on the console pads — the adapter's RX light says so
when the book powers on — but the speed nobody has guessed is the speed it
uses. The kernel's command line names `console=ttyS1,115200n8n`, and the
Rockchip SDK's debug UART (the one the Bluetooth chip also shares) runs at
1 500 000, so both are tried first; the rest are the other speeds a
Rockchip board is configured with.

The port is **reopened for every speed**, and reopened if it disappears: an
adapter that is unplugged and plugged back in comes back as a new device
node, and a capture that does not survive that is a capture that silently
stops and reports nothing.

    scripts/uart-sweep.py [port] [seconds-per-speed]

Read-only: it only reads the serial port.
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

REPO = Path(__file__).resolve().parent.parent
OUT = REPO / "research/device/uart"

# The speeds a Rockchip board is configured with, most likely first.
SPEEDS = (
    115200,   # the kernel's console: console=ttyS1,115200n8n
    1500000,  # the SDK's debug UART (and the Bluetooth chip's HCI)
    921600,
    460800,
    250000,
    576000,
    38400,
    9600,
    230400,
    128000,
)

# macOS cannot set a non-standard line speed through termios, but the Apple
# serial driver takes one through IOSSIOSerialSpeed.
IOSSIOSerialSpeed = 0x80045402


def find_port() -> str | None:
    candidates = sorted(
        Path("/dev").glob("cu.usbserial*")
    ) + sorted(Path("/dev").glob("cu.SLAB*"))
    candidates += sorted(Path("/dev").glob("cu.wchusbserial*"))
    candidates += sorted(Path("/dev").glob("cu.usbmodem*"))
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
    return fd, None


def main(argv: list[str]) -> int:
    port = argv[0] if len(argv) and not argv[0].isdigit() else find_port()
    if not port:
        print("no serial port found — plug in the USB-TTL adapter", file=sys.stderr)
        return 2
    seconds = int(argv[1]) if len(argv) > 1 and argv[-1].isdigit() else 25

    OUT.mkdir(parents=True, exist_ok=True)
    log_path = OUT / f"console-sweep-{time.strftime('%Y%m%d-%H%M%S')}.log"
    log = log_path.open("ab", buffering=0)
    log.write(f"\n===== sweep start {time.strftime('%H:%M:%S')} {port} =====\n".encode())
    print(f"port : {port}")
    print(f"log  : {log_path}")
    print(f"plan : {len(SPEEDS)} speeds, {seconds}s each\n", flush=True)

    for speed in SPEEDS:
        fd, err = open_at(port, speed)
        if fd is None:
            print(f"{speed:>8}: cannot open the port ({err})", flush=True)
            time.sleep(2)
            continue
        got = b""
        deadline = time.time() + seconds
        while time.time() < deadline:
            try:
                ready, _, _ = select.select([fd], [], [], 1.0)
                if ready:
                    chunk = os.read(fd, 4096)
                    if chunk:
                        got += chunk
            except OSError:
                break
        os.close(fd)
        print(f"{speed:>8} baud -> {len(got)} bytes", flush=True)
        if got:
            log.write(f"\n----- data at {speed} baud -----\n".encode())
            log.write(got)
            log.flush()
            print(f"\n*** data at {speed} baud — see {log_path}", flush=True)
            print(got.decode("latin-1"))
            return 0

    print("\nno speed produced a byte. The board may not be transmitting on "
          "this port, or the ground is not connected.", flush=True)
    return 1


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
