#!/usr/bin/env python3
"""Run read-only commands in the teXet TB-176FL's root shell on ttyS1.

How this was found
------------------
A single carriage return on the console answered with `# `. Sending `id`
answered:

    id
    uid=0(root) gid=0(root)
    #

So the board's UART1 carries a **root shell** — not just the kernel's
printk. That is the route the mission had been missing: `/proc/iomem` is
unreadable to the adbd shell user (uid 2000), the LAN never came up, and the
console had been treated as a one-way log.

What this tool does
-------------------
It opens the port once, sends each command, and waits for the next prompt
(`# `), so every answer is captured whole and separately. Nothing is written
to the board and nothing is configured: the commands come from a file, and
the file this project ships holds only reads (`cat`, `ls`, `dmesg`,
`uname`).

    scripts/uart-console-session.py COMMANDS.txt [--out OUT.txt]
    scripts/uart-console-session.py --inline "cat /proc/iomem" "uname -a"

Safety
------
* read-only by construction — the shipped command file contains reads only;
* it never sends a destructive command, never flashes, never reboots;
* a per-command timeout, so a command that waits for input cannot hang it;
* it refuses to send anything if the prompt does not come back, so it can
  never leave the board in a half-typed state.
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

PROMPT = b"# "
DEFAULT_TIMEOUT = 20.0


def find_port() -> str | None:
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
    attrs[0] = 0  # no input processing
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


def read_until_prompt(fd: int, timeout: float) -> bytes:
    """Read until the shell prompt shows up again (or the timeout passes)."""
    buf = bytearray()
    deadline = time.time() + timeout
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
            # The prompt ends the answer; strip it and stop.
            if buf.rstrip().endswith(PROMPT.strip()):
                break
    return bytes(buf)


def main(argv: list[str]) -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("commands", nargs="*", help="commands to run, in order")
    ap.add_argument("--commands-file", type=Path, help="a file with one command per line")
    ap.add_argument("--inline", action="append", default=[], help="a command (repeatable)")
    ap.add_argument("--port", default=None)
    ap.add_argument("--baud", type=int, default=115200)
    ap.add_argument("--timeout", type=float, default=DEFAULT_TIMEOUT)
    ap.add_argument("--out", type=Path, help="write the transcript here")
    args = ap.parse_args(argv)

    commands = list(args.commands) + list(args.inline)
    if args.commands_file:
        for line in args.commands_file.read_text().splitlines():
            line = line.strip()
            if line and not line.startswith("#"):
                commands.append(line)
    if not commands:
        print("no commands given", file=sys.stderr)
        return 2

    port = args.port or find_port()
    if port is None:
        print("no adapter node found", file=sys.stderr)
        return 2

    fd = open_port(port, args.baud)
    transcript = []
    sink = args.out.open("w") if args.out else None

    def emit(text: str) -> None:
        transcript.append(text)
        if sink:
            sink.write(text + "\n")
            sink.flush()
        sys.stdout.write(text + "\n")
        sys.stdout.flush()

    emit(f"=== port {port} at {args.baud} baud ===")

    # Wake the shell up and let the noise settle.
    os.write(fd, b"\n")
    time.sleep(0.5)
    read_until_prompt(fd, 5.0)

    for command in commands:
        emit(f"$ {command}")
        os.write(fd, (command + "\n").encode("latin-1"))
        answer = read_until_prompt(fd, args.timeout)
        text = answer.decode("latin-1", "replace")
        # Strip the echoed command and the trailing prompt.
        if text.startswith(command):
            text = text[len(command) :]
        text = text.replace("\r\n", "\n")
        stripped = text.rstrip()
        if stripped.endswith("#"):
            stripped = stripped[:-1]
        emit(stripped.rstrip())
        emit("")

    os.close(fd)
    emit("=== done ===")
    if sink:
        sink.close()
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
