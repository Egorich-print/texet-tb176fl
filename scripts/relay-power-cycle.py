#!/usr/bin/env python3
"""Power-cycle the teXet TB-176FL through a 5 V relay on its power button.

**Why this exists.** The book is hung in `EXCEPTION_HALT`: the eighth
image's hand-over died inside the factory's SRAM stub, the CPU is stopped,
there is no USB gadget in our kernel, and the exception handler does not
watch the power key (`docs/MISSION-STATE.md` §44.5). Nothing outside the
book can reach it — the **only** way back is a power cycle, and the owner's
recipe for one is a press of the power button
(`docs/flashing/RECOVERY-PLAN.md`):

| step | action | why |
|---|---|---|
| 1 | **hold ~15 s** | the factory's "hold to power off" — a forced off |
| 2 | **release ~3 s** | the board's rail has to drop |
| 3 | **press ~1 s** | power on |

**The relay turns that gesture into a software step.** The wiring is the
owner's (`docs/flashing/RECOVERY-PLAN.md`, "The automated option"):

| what | how |
|---|---|
| coil | the adapter's 5 V pin to the coil's `+`, the coil's `-` to GND, the coil driven **through a transistor**, a flyback diode across it |
| control | the adapter's **DTR** line to the transistor's base — the transistor inverts it, so **DTR asserted = the contact closed = the button pressed** |
| contacts | **COM + NO** across the power button's two pads |

**Nothing here writes flash.** The script closes a contact on a button; it
never touches a memory chip.

**Run it alone.** The DTR line belongs to the adapter, not to a file
descriptor, so a console capture running at the same time would fight it over
the same line — the capture holds the button down and the gesture does not
happen. The console tools release the lines on open
(`scripts/console_lines.py`), but a capture that is *already running* is a
conflict, not a race.

**DTR must be released while nothing is happening.** macOS's serial driver
may leave DTR asserted after the port is opened, so this module deasserts
DTR and RTS the moment it opens the port and keeps them released except
during the gesture. A console capture that runs while the relay is wired
would otherwise hold the button down for the whole capture — which is
exactly the failure this module must not cause.

The polarity is the owner's wiring, and the module cannot see it. If the
relay's transistor is wired the other way round, `--invert` flips the
meaning: the button is then pressed while DTR is **released**.

    scripts/relay-power-cycle.py --probe            # report the line's state
    scripts/relay-power-cycle.py --dry-run          # print the gesture, touch nothing
    scripts/relay-power-cycle.py                    # do it
    scripts/relay-power-cycle.py --wait-usb 30      # ... and wait for the board

exit codes: 0 = the gesture ran, 1 = the port could not be opened, 2 = usage
"""
from __future__ import annotations

import argparse
import fcntl
import glob
import os
import struct
import subprocess
import sys
import termios
import time

# The console's speed. The rate is irrelevant to DTR, but the port has to be
# configured anyway, and the console's own rate is the one the adapter is
# already clocked at.
BAUD = 115200

# The Rockchip USB identifiers: the loader's 0x2207 and the mask ROM's
# 0x290A. A board that answers one of them is in the loader.
ROCKCHIP_VENDORS = (0x2207, 0x290A)


def find_port() -> str | None:
    """The CH341A adapter's node, if it is plugged in."""
    for pattern in ("/dev/cu.wchusbserial*", "/dev/cu.usbserial*"):
        nodes = sorted(glob.glob(pattern))
        if nodes:
            return nodes[0]
    return None


def open_port(port: str) -> tuple[int, dict[str, bool]]:
    """Open the port in raw mode and **release** DTR and RTS.

    Returns the descriptor and the lines' state **as the driver left them** —
    the question that matters is whether macOS asserts DTR on open, because a
    console capture that held the button down for its whole run would be a
    fault of its own.
    """
    fd = os.open(port, os.O_RDWR | os.O_NOCTTY | os.O_NONBLOCK)
    try:
        opened = modem_status(fd)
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
        release_lines(fd)
    except Exception:
        os.close(fd)
        raise
    return fd, opened


def modem_status(fd: int) -> dict[str, bool]:
    """The modem lines' state, read out of the driver."""
    raw = fcntl.ioctl(fd, termios.TIOCMGET, struct.pack("i", 0))
    (bits,) = struct.unpack("i", raw[:4])
    return {
        "dtr": bool(bits & termios.TIOCM_DTR),
        "rts": bool(bits & termios.TIOCM_RTS),
    }


def set_lines(fd: int, dtr: bool, rts: bool = False) -> None:
    """Set the DTR and RTS lines to the wanted state."""
    wanted = (termios.TIOCM_DTR if dtr else 0) | (termios.TIOCM_RTS if rts else 0)
    fcntl.ioctl(fd, termios.TIOCMSET, struct.pack("i", wanted))


def release_lines(fd: int) -> None:
    """Release DTR and RTS — the button must not be pressed."""
    fcntl.ioctl(fd, termios.TIOCMBIC, struct.pack("i", termios.TIOCM_DTR | termios.TIOCM_RTS))


def rockchip_present() -> bool:
    """Is a Rockchip device on the USB bus?"""
    try:
        tree = subprocess.run(
            ["ioreg", "-p", "IOUSB", "-l", "-w", "0"],
            capture_output=True,
            text=True,
            timeout=10,
        ).stdout
    except (OSError, subprocess.SubprocessError):
        return False
    for vendor in ROCKCHIP_VENDORS:
        if f'"idVendor" = {vendor}' in tree:
            return True
    return False


def gesture(fd: int, hold: float, gap: float, press: float, invert: bool) -> None:
    """The three steps of the owner's recipe."""
    pressed = not invert  # DTR asserted = the button pressed (the usual wiring)
    print("step 1: hold the button "
          f"({hold:.0f} s) — the factory's forced off", flush=True)
    set_lines(fd, dtr=pressed)
    time.sleep(hold)
    print("step 2: release "
          f"({gap:.0f} s) — the board's rail has to drop", flush=True)
    release_lines(fd)
    time.sleep(gap)
    print(f"step 3: press ({press:.0f} s) — power on", flush=True)
    set_lines(fd, dtr=pressed)
    time.sleep(press)
    print("released — the board is booting", flush=True)
    release_lines(fd)


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(
        prog="relay-power-cycle.py",
        description="Power-cycle the book through a 5 V relay on its power button.",
        epilog=(
            "examples:\n"
            "  scripts/relay-power-cycle.py --probe\n"
            "  scripts/relay-power-cycle.py --dry-run\n"
            "  scripts/relay-power-cycle.py --wait-usb 30\n"
        ),
    )
    parser.add_argument("--port", default=None, help="the adapter's node")
    parser.add_argument("--hold", type=float, default=15.0, help="seconds to hold the button")
    parser.add_argument("--gap", type=float, default=3.0, help="seconds to release")
    parser.add_argument("--press", type=float, default=1.0, help="seconds to press")
    parser.add_argument("--invert", action="store_true",
                        help="the transistor is wired the other way round")
    parser.add_argument("--probe", action="store_true",
                        help="report the line's state and exit")
    parser.add_argument("--dry-run", action="store_true",
                        help="print the gesture and touch nothing")
    parser.add_argument("--wait-usb", type=float, default=0.0,
                        help="seconds to wait for a Rockchip device on the bus")
    args = parser.parse_args(argv)

    if args.hold < 0 or args.gap < 0 or args.press < 0:
        print("the times must not be negative", file=sys.stderr)
        return 2

    port = args.port or find_port()
    if port is None:
        print("no adapter node found", file=sys.stderr)
        return 1

    if args.dry_run:
        print(f"port          : {port}")
        print(f"hold / gap / press : {args.hold:.0f} / {args.gap:.0f} / {args.press:.0f} s")
        print(f"inverted      : {args.invert}")
        print("nothing was touched")
        return 0

    try:
        fd, opened = open_port(port)
    except OSError as error:
        print(f"cannot open {port}: {error}", file=sys.stderr)
        return 1

    try:
        state = modem_status(fd)
        print(f"port          : {port}")
        print(f"lines as the driver left them : dtr={'on' if opened['dtr'] else 'off'} "
              f"rts={'on' if opened['rts'] else 'off'}")
        print(f"lines now (released)          : dtr={'on' if state['dtr'] else 'off'} "
              f"rts={'on' if state['rts'] else 'off'}")

        if args.probe:
            print("nothing else was touched")
            return 0

        gesture(fd, args.hold, args.gap, args.press, args.invert)

        if args.wait_usb > 0:
            deadline = time.time() + args.wait_usb
            while time.time() < deadline:
                if rockchip_present():
                    print("a Rockchip device is on the USB bus — the board is in the loader")
                    return 0
                time.sleep(1.0)
            print("no Rockchip device appeared "
                  f"within {args.wait_usb:.0f} s")
        return 0
    finally:
        try:
            release_lines(fd)
        finally:
            os.close(fd)


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
