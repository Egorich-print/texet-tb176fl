#!/usr/bin/env python3
"""Wake a suspended teXet TB-176FL over the UART, persistently.

A suspended board does not answer a lone carriage return. It wakes on a
**break-like level** on the line: a continuous burst of NUL bytes with a
carriage return every few of them. The kernel logs

    wakeup irq: 00000000 00802000 0
    wakeup gpio0: 00000008
    ttyS1: 1 input overrun(s)

when it works — but it works only about **one attempt in three**, so the
pulse has to keep repeating for a while before giving up.

    scripts/wake-book.py [--seconds 180]
"""
from __future__ import annotations

import argparse
import importlib.util
import os
import select
import sys
import time

# `power-probe.py` has a hyphen in its name, so it cannot be imported by
# name — load it by path instead of duplicating the serial helpers.
_HERE = os.path.dirname(os.path.abspath(__file__))
_spec = importlib.util.spec_from_file_location(
    "power_probe", os.path.join(_HERE, "power-probe.py")
)
assert _spec is not None and _spec.loader is not None
_power_probe = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(_power_probe)
find_port = _power_probe.find_port
open_port = _power_probe.open_port
read_until_prompt = _power_probe.read_until_prompt


def main(argv: list[str]) -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--port", default=None)
    ap.add_argument("--baud", type=int, default=115200)
    ap.add_argument("--seconds", type=float, default=180.0)
    args = ap.parse_args(argv)

    port = args.port or find_port()
    if port is None:
        print("no adapter node found", file=sys.stderr)
        return 2
    fd = open_port(port, args.baud)

    deadline = time.time() + args.seconds
    attempt = 0
    while time.time() < deadline:
        attempt += 1
        # A burst of NULs (the break-like level) with a carriage return at
        # the end, so the shell gets a chance to answer if it is alive.
        for _ in range(6):
            try:
                os.write(fd, b"\x00" * 32)
            except BlockingIOError:
                pass
            time.sleep(0.25)
            try:
                os.write(fd, b"\r")
            except BlockingIOError:
                pass
        answer = read_until_prompt(fd, 2.0).decode("latin-1", "replace")
        if answer.rstrip().endswith("#"):
            print(f"woke it on attempt {attempt}")
            os.close(fd)
            return 0
    print("the board did not wake", file=sys.stderr)
    os.close(fd)
    return 1


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
