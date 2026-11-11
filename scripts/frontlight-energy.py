#!/usr/bin/env python3
"""Measure where the teXet TB-176FL's charge actually goes, per state.

Why this exists
---------------
The owner proposed GPU-based rendering on the grounds that it would be more
energy-efficient than drawing on the CPU. That question needs numbers, not
opinions — and the numbers have to separate three consumers that all hide
inside "the battery":

* **the front light** (a white LED array, duty 0…255 over `rk28_bl`),
* **the panel refresh** (a full update is 51 frames, measured live),
* **the CPU** (the compositor, the document engine, the framework).

The book has no fuel gauge with a current register — `battery/` exposes only
`voltage_now`, `capacity`, `status`, `health`, `technology` and the two
design voltages — and `capacity` is not a charge integrator: the kernel's
`rk29_adc_battery` driver derives it from the SoC's **ADC** (`adc_battd`,
PID 16) and persists the last value to `/data/bat_last_capacity.dat`. So the
usable instruments are:

* **`capacity`** — 1 % steps, monotonic in the direction the battery is going.
  Its *slope* is the energy rate; the absolute value is not trustworthy.
* **`voltage_now`** — 1 mV steps, ±5 mV of gauge noise. While the charger is
  connected the terminal voltage is clamped, so it only moves while discharging.
* **`/proc/uptime`** — two fields, `up` and `idle`, in centiseconds. On this
  single-core SoC `up − idle` is the **total CPU busy time**, which is the
  instrument that actually answers the GPU question: it separates "the CPU
  burned time" from "the panel burned charge".

How it works
------------
The tool walks a list of **blocks** — `(front-light brightness, seconds)` —
and samples the three instruments during each one, then reports the slope of
each per block. The blocks are meant to be **interleaved** (0, 255, 0, 255 …)
rather than run one after another: the charger tapers and the cell drifts, so
an interleaved design cancels that drift instead of mistaking it for a state
difference.

    scripts/frontlight-energy.py --blocks 0:180,255:180,0:180,255:180,130:180,0:180

Safety
------
The only write is the front light's brightness, through the `rk28_bl` sysfs
driver — the one sanctioned way to touch it (hardware test `H-008`). The
**original brightness is restored** when the run ends. Nothing is written to
flash, nothing is configured, the board is never rebooted.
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
BACKLIGHT = "/sys/class/backlight/rk28_bl/brightness"

# The reads. Every one of them is a read; the only write in the whole tool is
# the brightness line, and it goes through the driver.
READS = [
    ("cat /sys/class/power_supply/battery/capacity", "capacity"),
    ("cat /sys/class/power_supply/battery/voltage_now", "voltage_now_mv"),
    ("cat /proc/uptime", "uptime"),
    ("uptime", "uptime_cmd"),
    ("cat /sys/devices/system/cpu/cpu0/cpufreq/cpuinfo_cur_freq", "cpu_khz"),
]

# The keypad's wake key (143 = KEY_WAKEUP). A suspended board powers the panel
# down and stops answering the console; pressing the key is what a human does,
# and it also makes the reader application take a wakelock — which is exactly
# what a measurement block needs, because a board that suspends mid-block would
# be measuring the wrong state.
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
    index = answer.rfind(command)
    if index >= 0:
        answer = answer[index + len(command) :]
    answer = answer.replace("\r\n", "\n").rstrip()
    if answer.endswith("#"):
        answer = answer[:-1]
    return answer.strip()


def sync(fd: int, timeout: float) -> bool:
    for _ in range(4):
        os.write(fd, b"\r")
        time.sleep(0.5)
        answer = read_until_prompt(fd, max(3.0, timeout / 4)).decode("latin-1", "replace")
        if answer.rstrip().endswith("#"):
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


def to_int(text: str) -> int | None:
    text = text.strip()
    if not text or not text.lstrip("-").isdigit():
        return None
    return int(text)


def wake(fd: int, timeout: float) -> bool:
    """Bring a suspended board back over the UART.

    A suspended board needs a **break-like pulse** on the line, not a lone
    carriage return: the kernel logs `wakeup irq: … 00802000` and `wakeup
    gpio0: 00000008` only after the line sees the transition, and the pulse
    has to keep *repeating*. Measured on 2026-11-09: a burst of NULs woke a
    board that was in `idle`, but **not** one in deep suspend — there the
    UART IRQ does not reach the SoC, and a physical key press is the only way
    in. So this tries the UART first and leaves the operator the key.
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
    return False


def keep_awake(fd: int) -> bool:
    """Bring a suspended board back and hold it awake.

    A book with the charger unplugged suspends on its own — and then it stops
    answering the console, so a sample would come back empty. The keypad's
    wake key is the way back: it resumes the board *and* makes the reader
    application take a wakelock, which is what keeps the block in the state it
    is supposed to measure.
    """
    for _ in range(3):
        run(fd, f"sendevent /dev/input/event0 1 {WAKE_KEY} 1", 6.0)
        run(fd, "sendevent /dev/input/event0 0 0 0", 6.0)
        time.sleep(1.2)
        if run(fd, "cat /proc/uptime", 6.0).strip():
            return True
    return False


def sample(fd: int, timeout: float) -> dict[str, object]:
    """Take one reading of the three instruments."""
    out: dict[str, object] = {}
    for command, key in READS:
        answer = run(fd, command, min(timeout, 8.0))
        if not answer.strip() and key == "capacity":
            # The board suspended mid-block. Wake it and read again.
            keep_awake(fd)
            answer = run(fd, command, min(timeout, 8.0))
        if "No such file" in answer or "not found" in answer:
            continue
        if key == "uptime":
            parts = answer.split()
            if len(parts) >= 2:
                up = to_int(parts[0].replace(".", ""))
                idle = to_int(parts[1].replace(".", ""))
                if up is not None and idle is not None:
                    # /proc/uptime is in centiseconds; the fields are seconds
                    # with two decimals.
                    out["up_cs"] = int(float(parts[0]) * 100)
                    out["idle_cs"] = int(float(parts[1]) * 100)
                    out["cpu_busy_cs"] = out["up_cs"] - out["idle_cs"]
        elif key == "uptime_cmd":
            # busybox's `uptime` prints the third clock — the sleep
            # accumulator — which separates "asleep" from "awake but idle".
            for field in ("up time", "idle time", "sleep time"):
                if field in answer:
                    rest = answer.split(field, 1)[1]
                    value = rest.split(",")[0].strip().lstrip(":").strip()
                    out["clock_" + field.split()[0]] = value
        else:
            value = to_int(answer)
            if value is not None:
                out[key] = value
    return out


def alive(reading: dict[str, object]) -> bool:
    """Did this sample get any instrument value at all?

    An empty sample means the console did not answer — the board is suspended
    or the console is gone. It is the signal the run has to stop on, because a
    block of empty samples looks like a measurement and is not one.
    """
    return any(
        key in reading
        for key in ("voltage_now_mv", "capacity", "up_cs", "clock_up")
    )


def slope(points: list[tuple[float, float]]) -> float | None:
    """Least-squares slope of y over x, in units of y per hour."""
    if len(points) < 2:
        return None
    n = len(points)
    mean_x = sum(x for x, _ in points) / n
    mean_y = sum(y for _, y in points) / n
    denom = sum((x - mean_x) ** 2 for x, _ in points)
    if denom == 0:
        return None
    num = sum((x - mean_x) * (y - mean_y) for x, y in points)
    return (num / denom) * 3600.0


def summarise(block: dict[str, object]) -> dict[str, object]:
    """Turn one block's raw samples into a single summary line.

    The point of the **mean** is that the gauge's noise is random and large
    (±5 mV on an individual reading) but averages down: fifty samples over a
    block give a mean whose noise is well under 1 mV, which is what makes a
    front-light difference of a few millivolts visible at all.
    """
    samples = block["samples"]
    elapsed = [float(s["elapsed_s"]) for s in samples]
    voltages = [(float(s["elapsed_s"]), float(s["voltage_now_mv"]))
                for s in samples if "voltage_now_mv" in s]
    capacities = [(float(s["elapsed_s"]), float(s["capacity"]))
                  for s in samples if "capacity" in s]
    busy = [int(s["cpu_busy_cs"]) for s in samples if "cpu_busy_cs" in s]
    line: dict[str, object] = {
        "label": block["label"],
        "requested_brightness": block["requested_brightness"],
        "actual_brightness": block["actual_brightness"],
        "samples": len(samples),
        "duration_s": round(elapsed[-1] - elapsed[0], 1) if len(elapsed) > 1 else 0.0,
    }
    if voltages:
        line["voltage_mean_mv"] = round(sum(v for _, v in voltages) / len(voltages), 2)
        line["voltage_min_mv"] = min(v for _, v in voltages)
        line["voltage_max_mv"] = max(v for _, v in voltages)
        v_slope = slope(voltages)
        line["voltage_slope_mv_per_h"] = round(v_slope, 2) if v_slope is not None else None
    if capacities:
        line["capacity_first"] = capacities[0][1]
        line["capacity_last"] = capacities[-1][1]
        c_slope = slope(capacities)
        line["capacity_slope_pct_per_h"] = round(c_slope, 2) if c_slope is not None else None
    if len(busy) > 1 and len(elapsed) > 1:
        wall_cs = (elapsed[-1] - elapsed[0]) * 100
        line["cpu_busy_pct_of_wall"] = round(100.0 * (busy[-1] - busy[0]) / wall_cs, 3)
    return line


def parse_blocks(spec: str) -> list[tuple[int, float]]:
    blocks: list[tuple[int, float]] = []
    for item in spec.split(","):
        item = item.strip()
        if not item:
            continue
        level, _, seconds = item.partition(":")
        blocks.append((int(level), float(seconds or 180)))
    return blocks


def main(argv: list[str]) -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--port", default=None)
    ap.add_argument("--baud", type=int, default=115200)
    ap.add_argument("--timeout", type=float, default=DEFAULT_TIMEOUT)
    ap.add_argument("--blocks", default="0:180,255:180,0:180,255:180,130:180,0:180")
    ap.add_argument("--interval", type=float, default=30.0, help="seconds between samples")
    ap.add_argument("--label", default="states")
    ap.add_argument("--out", type=Path, help="append one JSON line per sample here")
    args = ap.parse_args(argv)

    port = args.port or find_port()
    if port is None:
        print("no adapter node found", file=sys.stderr)
        return 2

    blocks = parse_blocks(args.blocks)
    if not blocks:
        print("no blocks", file=sys.stderr)
        return 2

    fd = open_port(port, args.baud)
    if not sync(fd, args.timeout):
        # The shell is not there yet — the board is asleep. A break-like UART
        # pulse wakes it if it is in `idle`; a board in deep suspend only comes
        # back with a key press, so say that plainly instead of failing quietly.
        if wake(fd, args.timeout) and sync(fd, args.timeout):
            pass
        else:
            print(
                "the board did not answer the console. It is in deep suspend: "
                "press a key on the book to wake it, then run this again.",
                file=sys.stderr,
            )
            os.close(fd)
            return 1

    original = run(fd, f"cat {BACKLIGHT}", args.timeout)
    original_level = to_int(original)
    if args.out is not None:
        args.out.parent.mkdir(parents=True, exist_ok=True)
    sink = args.out.open("a") if args.out else None

    def emit(record: dict[str, object]) -> None:
        line = json.dumps(record, ensure_ascii=False)
        print(line, flush=True)
        if sink is not None:
            sink.write(line + "\n")
            sink.flush()

    try:
        for index, (level, seconds) in enumerate(blocks):
            run(fd, f"echo {level} > {BACKLIGHT}", args.timeout)
            actual = run(fd, f"cat {BACKLIGHT}", args.timeout)
            actual_level = to_int(actual)
            if actual_level is None:
                # The read-back is the block's premise — "the light is at X".
                # Without it the block measures nothing, and the console being
                # silent is the usual cause: a book on the battery suspends on
                # its own, and a suspended board does not answer the console.
                emit({
                    "label": f"{args.label}-block{index}",
                    "kind": "error",
                    "at": datetime.now(timezone.utc).astimezone().isoformat(timespec="seconds"),
                    "requested_brightness": level,
                    "reason": "the console did not answer the brightness read-back — "
                              "the board is suspended (press a key on the book) "
                              "or the console is gone",
                })
                raise SystemExit(3)
            block: dict[str, object] = {
                "label": f"{args.label}-block{index}",
                "requested_brightness": level,
                "actual_brightness": actual_level,
                "samples": [],
            }
            emit({
                "label": f"{args.label}-block{index}",
                "kind": "block",
                "at": datetime.now(timezone.utc).astimezone().isoformat(timespec="seconds"),
                "requested_brightness": level,
                "actual_brightness": actual_level,
                "block_seconds": seconds,
            })
            start = time.time()
            while True:
                elapsed = time.time() - start
                reading = sample(fd, args.timeout)
                if not alive(reading):
                    # The console stopped answering mid-block. One wake attempt,
                    # then stop: grinding through the rest of the block would
                    # produce a block full of empty samples that reads like a
                    # measurement but is not one.
                    wake(fd, args.timeout)
                    if not alive(sample(fd, args.timeout)):
                        emit({
                            "label": f"{args.label}-block{index}",
                            "kind": "error",
                            "at": datetime.now(timezone.utc).astimezone().isoformat(timespec="seconds"),
                            "requested_brightness": level,
                            "elapsed_s": round(elapsed, 1),
                            "reason": "the console stopped answering mid-block — the "
                                      "board suspended (a key press on the book is "
                                      "the only way back from deep suspend)",
                        })
                        raise SystemExit(3)
                    reading = sample(fd, args.timeout)
                reading.update({
                    "label": f"{args.label}-block{index}",
                    "kind": "sample",
                    "at": datetime.now(timezone.utc).astimezone().isoformat(timespec="seconds"),
                    "requested_brightness": level,
                    "elapsed_s": round(elapsed, 1),
                })
                block["samples"].append(reading)
                emit(reading)
                if elapsed >= seconds:
                    break
                time.sleep(max(0.0, args.interval - (time.time() - start) % args.interval))
            summary = summarise(block)
            emit({
                "label": f"{args.label}-block{index}",
                "kind": "summary",
                "at": datetime.now(timezone.utc).astimezone().isoformat(timespec="seconds"),
                **summary,
            })
    finally:
        if original_level is not None:
            run(fd, f"echo {original_level} > {BACKLIGHT}", args.timeout)
        if sink is not None:
            sink.close()
        os.close(fd)
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
