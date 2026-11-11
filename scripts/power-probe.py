#!/usr/bin/env python3
"""Probe the teXet TB-176FL's power state over the UART console.

Why this exists
---------------
The E-Ink panel's own consumption is dominated by the *waveform* (a full
update is 51 frames, measured live), and while a page is static the panel
draws almost nothing — so the interesting question for the owner is not
"who draws the pixels" but **"where does the energy actually go"**: the
front light, the refresh policy, and whether the SoC sleeps at all.

This tool answers that with the book's own numbers. It wakes the board over
the UART, reads the power supply, the front light and the suspend state, and
appends **one JSON line per probe** to a log, so a series of measurements
over hours can be compared afterwards.

    scripts/power-probe.py --label baseline-usb-connected
    scripts/power-probe.py --label after-6h-suspended

Waking the book
---------------
The shell is not running while the board is suspended, so a probe cannot
simply type a command. The UART itself has to wake it: the tool writes a
carriage return and waits for the `# ` prompt to come back. If the board does
not answer, the tool says so plainly instead of pretending to have measured
something — a probe that could not reach the shell is reported as
`"reachable": false`, and no values are invented.

Safety
------
Read-only: it types `cat`, `ls`, `dmesg` and `busybox grep`, plus the
`sendevent` that presses the keypad's wake key. It never writes to flash,
never configures anything and never reboots the board.
"""

from __future__ import annotations

import console_lines

import argparse
import json
import os
import select
import struct
import sys
import termios
import time
from datetime import datetime, timezone
from pathlib import Path

IOSSIOSerialSpeed = 0x80045402
PROMPT = b"# "
DEFAULT_TIMEOUT = 20.0

# The values the probe reads, and the commands that read them. Every one of
# them is a read; nothing here configures or writes anything.
#
# Note the last one: the **command** `uptime`, not `/proc/uptime`. The proc
# file has two fields (up, idle); busybox's `uptime` prints a third — the
# sleep accumulator — and that third clock is what separates "asleep" from
# "awake but idle".
READS = [
    ("cat /sys/class/power_supply/battery/capacity", "capacity"),
    ("cat /sys/class/power_supply/battery/voltage_now", "voltage_now_mv"),
    ("cat /sys/class/power_supply/battery/status", "status"),
    ("cat /sys/class/power_supply/battery/health", "health"),
    ("cat /sys/class/power_supply/battery/technology", "technology"),
    ("cat /sys/class/power_supply/battery/voltage_max_design", "voltage_max_design_mv"),
    ("cat /sys/class/power_supply/battery/voltage_min_design", "voltage_min_design_mv"),
    ("cat /sys/class/backlight/rk28_bl/brightness", "backlight_brightness"),
    ("cat /sys/class/backlight/rk28_bl/actual_brightness", "backlight_actual"),
    ("uptime", "uptime"),
]

# The keypad's wake key (143 = KEY_WAKEUP). Typing it through the shell
# wakes the board out of *idle*; a full suspend needs the UART itself.
WAKE_KEY = 143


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
    attrs[0] = 0
    attrs[1] = 0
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
            if buf.rstrip().endswith(PROMPT.strip()):
                break
    return bytes(buf)


def run(fd: int, command: str, timeout: float) -> str:
    os.write(fd, (command + "\n").encode("latin-1"))
    answer = read_until_prompt(fd, timeout).decode("latin-1", "replace")
    # The wake-up prints kernel messages that can contain a "#" of their own,
    # so the prompt detection may stop early and leave noise in front of the
    # answer. Take everything *after the last* echo of the command.
    index = answer.rfind(command)
    if index >= 0:
        answer = answer[index + len(command) :]
    answer = answer.replace("\r\n", "\n").rstrip()
    if answer.endswith("#"):
        answer = answer[:-1]
    return answer.strip()


def sync(fd: int, timeout: float) -> bool:
    """Make sure the shell is at a clean prompt before anything is typed."""
    for _ in range(4):
        os.write(fd, b"\r")
        time.sleep(0.5)
        answer = read_until_prompt(fd, max(3.0, timeout / 4)).decode("latin-1", "replace")
        if answer.rstrip().endswith("#"):
            # Drain anything that followed the prompt.
            time.sleep(0.3)
            while True:
                r, _, _ = select.select([fd], [], [], 0.2)
                if not r:
                    break
                try:
                    if not os.read(fd, 4096):
                        break
                except BlockingIOError:
                    break
            return True
    return False


def parse(values: dict[str, str], answer: str, key: str) -> None:
    text = answer.strip()
    if text and "No such file" not in text and "not found" not in text:
        values[key] = text


def read_value(fd: int, command: str, timeout: float, tries: int = 3) -> str:
    """Read one value, retrying an empty answer.

    Right after a wake the board is busy repainting the panel (an 18-frame
    and a 51-frame update), and a command typed into that window can come
    back empty. Retrying is what turns "the answer was lost" into a number.
    """
    for _ in range(tries):
        answer = run(fd, command, timeout)
        if answer.strip():
            return answer
        time.sleep(1.5)
    return ""


def hold_awake(fd: int) -> bool:
    """Keep the board awake so the values can actually be read.

    A UART wake resumes the board for about a second and it then suspends
    again, because nothing holds a wakelock — a command typed into that
    window is lost. The keypad's wake key is what a human does: it brings
    the reader up, the screen lights, and the application holds a wakelock
    while it is in the foreground. So the probe presses that key first.
    """
    for attempt in range(4):
        run(fd, f"sendevent /dev/input/event0 1 {WAKE_KEY} 1", 6.0)
        run(fd, "sendevent /dev/input/event0 0 0 0", 6.0)
        time.sleep(1.2)
        answer = run(fd, "cat /proc/uptime", 6.0)
        if answer.strip():
            return True
        if attempt == 1:
            # Not awake: pulse the line again.
            for _ in range(20):
                try:
                    os.write(fd, b"\x00" * 16 + b"\r")
                except BlockingIOError:
                    pass
                time.sleep(0.4)
                if read_until_prompt(fd, 1.0).decode("latin-1", "replace").rstrip().endswith("#"):
                    break
    return False


def wake(fd: int, timeout: float, use_key: bool) -> bool:
    """Bring the shell back. Returns True when the prompt answered.

    A suspended board needs a **break-like pulse** on the UART, not a lone
    carriage return: the kernel logs `wakeup irq: … 00802000` and
    `wakeup gpio0: 00000008` only after the line sees the transition — and
    the pulse has to keep *repeating*: one burst woke the board on
    2026-11-08, a single burst a minute later did not. So the wake is a
    continuous stream of NUL pulses (a break-like level) with a carriage
    return every few of them, checked after each pulse, for up to 45 s.
    """
    deadline = time.time() + 45.0
    while time.time() < deadline:
        try:
            os.write(fd, b"\x00" * 16 + b"\r")
        except BlockingIOError:
            pass
        time.sleep(0.4)
        answer = read_until_prompt(fd, 1.5).decode("latin-1", "replace")
        if answer.rstrip().endswith("#"):
            return True
    if use_key:
        # The shell may be alive but idle: the keypad's wake key works then.
        for _ in range(3):
            run(fd, f"sendevent /dev/input/event0 1 {WAKE_KEY} 1", 5.0)
            run(fd, "sendevent /dev/input/event0 0 0 0", 5.0)
            time.sleep(1.5)
            if read_until_prompt(fd, 3.0).decode("latin-1", "replace").rstrip().endswith("#"):
                return True
    return False


def main(argv: list[str]) -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--port", default=None)
    ap.add_argument("--baud", type=int, default=115200)
    ap.add_argument("--timeout", type=float, default=DEFAULT_TIMEOUT)
    ap.add_argument("--label", default="probe", help="what this measurement is")
    ap.add_argument("--out", type=Path, help="append one JSON line per probe here")
    ap.add_argument("--no-wake", action="store_true", help="do not try to wake the board")
    args = ap.parse_args(argv)

    port = args.port or find_port()
    if port is None:
        print("no adapter node found", file=sys.stderr)
        return 2

    fd = open_port(port, args.baud)
    values: dict[str, str] = {}
    record: dict[str, object] = {
        "label": args.label,
        "at": datetime.now(timezone.utc).astimezone().isoformat(timespec="seconds"),
        "port": port,
        "reachable": False,
    }

    reachable = True
    if not args.no_wake:
        reachable = wake(fd, args.timeout, use_key=True)
    else:
        os.write(fd, b"\r")
        time.sleep(0.5)
        reachable = read_until_prompt(fd, 5.0).rstrip().endswith(PROMPT.strip())

    if reachable:
        record["reachable"] = True
        # The wake prints kernel messages; make sure the shell is at a clean
        # prompt before a single value is read.
        sync(fd, args.timeout)
        # ...and keep the board awake, or it suspends before the first answer.
        record["held_awake"] = hold_awake(fd)
        pairs = [
            ("cat /sys/class/power_supply/battery/capacity", "capacity"),
            ("cat /sys/class/power_supply/battery/voltage_now", "voltage_now_mv"),
            ("cat /sys/class/power_supply/battery/status", "status"),
            ("cat /sys/class/power_supply/battery/health", "health"),
            ("cat /sys/class/power_supply/battery/technology", "technology"),
            ("cat /sys/class/power_supply/battery/voltage_max_design", "voltage_max_design_mv"),
            ("cat /sys/class/power_supply/battery/voltage_min_design", "voltage_min_design_mv"),
            ("cat /sys/class/backlight/rk28_bl/brightness", "backlight_brightness"),
            ("cat /sys/class/backlight/rk28_bl/actual_brightness", "backlight_actual"),
            # The *command* `uptime`, not /proc/uptime: /proc/uptime has two
            # fields, while busybox's uptime prints the third clock — the
            # sleep accumulator — that this whole experiment is about.
            ("uptime", "uptime"),
        ]
        for command, key in pairs:
            parse(values, read_value(fd, command, min(args.timeout, 10.0)), key)
        # `/proc/uptime` carries three clocks: up, idle and **sleep**. The
        # sleep counter is what says how long the board was actually in
        # suspend — the number the energy experiment is about.
        uptime = values.get("uptime", "")
        for field, key in (("up time", "uptime_up"), ("idle time", "uptime_idle"), ("sleep time", "uptime_sleep")):
            if field in uptime:
                rest = uptime.split(field, 1)[1]
                value = rest.split(",")[0].strip().lstrip(":").strip()
                values[key] = value
        # The CPU's own busy time: `/proc/uptime` carries `up` and `idle` in
        # centiseconds, and on this single-core SoC `up - idle` is the total
        # CPU busy time. A probe pair therefore brackets the work done.
        proc_uptime = run(fd, "cat /proc/uptime", min(args.timeout, 8.0))
        fields = proc_uptime.split()
        if len(fields) >= 2:
            try:
                values["up_cs"] = int(float(fields[0]) * 100)
                values["idle_cs"] = int(float(fields[1]) * 100)
                values["cpu_busy_cs"] = values["up_cs"] - values["idle_cs"]
            except ValueError:
                pass
        dmesg_tail = run(fd, "dmesg | busybox tail -6", args.timeout)
        record["dmesg_tail"] = dmesg_tail
        record["suspend_seen_in_dmesg"] = "suspend" in dmesg_tail.lower()
        record.update(values)
    else:
        record["error"] = "the board did not answer the console — it is asleep or unreachable"

    os.close(fd)

    line = json.dumps(record, ensure_ascii=False)
    print(line)
    if args.out:
        args.out.parent.mkdir(parents=True, exist_ok=True)
        with args.out.open("a") as sink:
            sink.write(line + "\n")
    return 0 if reachable else 1


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
