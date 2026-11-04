#!/usr/bin/env python3
"""Watch the teXet's USB mode, so a capture session can be confirmed while it
is happening.

The book shows up in two different USB modes, and they want different
handling:

    0x0bb4:0x0c02   the factory Android's ADB gadget — the device is
                    running, but its adbd may be dead (the transport times
                    out, which is measured, not guessed)
    0x2207:xxxx     the Rockchip LOADER/MASKROM — the mode the vendor's
                    flashing tool uses, and the only one that can read the
                    whole NAND. No time window, no root, no writes.

So the question during a session is always "which mode is it in?", and that
is what this answers. It only reads the USB tree; it touches nothing.

    scripts/usb-mode-watch.py [seconds] [logfile]
"""

from __future__ import annotations

import re
import subprocess
import sys
import time
from pathlib import Path

DEFAULT_LOG = (
    Path("/Volumes/Netac_SSD/ai-workstation/Projects/texet-tb176fl")
    / "research/device/usb-mode.log"
)

# The USB device names the book has shown up under.
NAMES = ("teXet", "Rockchip", "rk3", "Loader")

NAME_RE = re.compile(r"^\s*\+?-?o\s+(.*?)\s+<class IOUSBHostDevice")
VID_RE = re.compile(r'"idVendor"\s*=\s*(\d+)')
PID_RE = re.compile(r'"idProduct"\s*=\s*(\d+)')


def devices() -> list[tuple[str, int, int]]:
    """The USB devices, as (name, vendor, product)."""
    try:
        out = subprocess.run(
            ["ioreg", "-p", "IOUSB", "-w", "0", "-r", "-c", "IOUSBHostDevice"],
            capture_output=True,
            text=True,
            timeout=10,
        ).stdout
    except Exception:
        return []
    found: list[tuple[str, int, int]] = []
    name = None
    vendor = product = None
    for line in out.splitlines():
        match = NAME_RE.match(line)
        if match:
            if name and vendor is not None and product is not None:
                found.append((name, vendor, product))
            name, vendor, product = match.group(1), None, None
            continue
        if name is None:
            continue
        v = VID_RE.search(line)
        if v:
            vendor = int(v.group(1))
        p = PID_RE.search(line)
        if p:
            product = int(p.group(1))
    if name and vendor is not None and product is not None:
        found.append((name, vendor, product))
    return found


def the_book() -> tuple[str, int, int] | None:
    """The book, if it is on the bus."""
    for name, vendor, product in devices():
        if vendor == 0x2207:
            return (name, vendor, product)
        if vendor == 0x0BB4 and any(n in name for n in NAMES):
            return (name, vendor, product)
    return None


def main() -> int:
    seconds = int(sys.argv[1]) if len(sys.argv) > 1 else 7200
    log_path = Path(sys.argv[2]) if len(sys.argv) > 2 else DEFAULT_LOG
    log_path.parent.mkdir(parents=True, exist_ok=True)

    def log(message: str) -> None:
        line = f"{time.strftime('%H:%M:%S')}  {message}"
        print(line, flush=True)
        with log_path.open("a") as handle:
            handle.write(line + "\n")

    log(f"watching the teXet's USB mode for {seconds}s ...")
    deadline = time.time() + seconds
    # The first reading is always reported, even if the book is absent.
    last: tuple[str, int, int] | None | object = object()
    while time.time() < deadline:
        current = the_book()
        if current != last:
            if current is None:
                log("the book is not on the USB bus")
            else:
                name, vendor, product = current
                if vendor == 0x2207:
                    log(
                        f"LOADER MODE — {name} {vendor:04x}:{product:04x}: "
                        "release the button; rkflashtool can read the NAND"
                    )
                else:
                    log(
                        f"ADB GADGET — {name} {vendor:04x}:{product:04x}: "
                        "the device is running; a power cycle is needed for adbd"
                    )
            last = current
        time.sleep(1)
    log("the watch ended")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
