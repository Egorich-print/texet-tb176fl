#!/usr/bin/env python3
"""Record the teXet TB-176FL's UART console while a RAM boot runs.

What it is
----------
A small, dependency-free serial *capture* utility. It opens the board's
console port read-only in spirit, writes every byte it reads to a text log
(with relative timestamps and a hex/ASCII rendering) and to a raw `.bin`
sidecar, and stops when told to.

Why it exists
-------------
The RAM-boot experiment (`docs/flashing/RAM-BOOT-BRIEF.md`) is a race: the
bootloader and our kernel print to UART1 at 115200 8N1, and the operator has
to start `rkflashtool` over a *different* USB path at the same time. The
console adapter is a CH341A on `/dev/cu.wchusbserial10`.

So the capture has to be:

* **backgroundable** — it must not compete for the operator's terminal while
  `rkflashtool` runs;
* **self-terminating** — the operator ends it by touching a *stop file*
  right after the boot command, without hunting for a PID;
* **honest** — a capture that captured nothing must say so loudly, so an
  empty log is never mistaken for "the book booted silently".

The existing `uart-console-watch.py` was built for a *reconnect* watcher
(survive the adapter browning out) and prints the console to stdout. This
tool is the opposite trade: it never reconnects, it *fails loudly* if the
device disappears (exit code 3), and it writes everything to files.

Pure stdlib on purpose
----------------------
`python3` here is 3.15 and has **no pyserial**; `python3.14` does. The tool
therefore uses only `termios`/`fcntl`/`os`/`select`/`time`, so it runs under
plain `python3` on any machine. A pyserial path is *not* required and is
not used.

Usage
-----
    scripts/uart-capture.py [options]

    --port PATH        console port (default: the adapter that is plugged in)
    --baud N           console speed (default: 115200)
    --out FILE         text log (default: /tmp/tb176/uart-capture.log)
    --duration SEC     hard stop after SEC seconds (default: 120)
    --stop-file PATH   stop cleanly when this path appears
    --no-timestamps    omit the relative-time prefix

Example
-------
    # 1. start the capture in the background
    scripts/uart-capture.py --out /tmp/tb176/ram-boot.log &

    # 2. run the RAM boot (rkflashtool talks over another USB path)

    # 3. end the capture
    touch /tmp/tb176/stop

Both output files are truncated at start: `OUT` is the text log and
`OUT.bin` is the raw byte stream, so nothing is lost to formatting.

Exit codes
----------
    0  the capture ran and finished (even if it captured zero bytes)
    2  usage error
    3  device error (the port could not be opened, or disappeared mid-run)
"""

from __future__ import annotations

import console_lines

from capture_lines import start_marker

import argparse
import errno
import fcntl
import os
import select
import signal
import struct
import sys
import termios
import time
from pathlib import Path

# macOS cannot set a non-standard line speed through termios, but the Apple
# serial driver takes one through IOSSIOSerialSpeed.
IOSSIOSerialSpeed = 0x80045402

DEFAULT_OUT = "/tmp/tb176/uart-capture.log"
DEFAULT_BAUD = 115200
DEFAULT_DURATION = 120.0

# The select() timeout. It doubles as the stop-file poll interval, so the
# stop file is checked ~10x/s — comfortably above the required 5x/s.
POLL_INTERVAL = 0.1

# Exit codes.
EXIT_OK = 0
EXIT_USAGE = 2
EXIT_DEVICE = 3

# Set by the SIGINT/SIGTERM handler; checked once per loop iteration.
STOP_SIGNAL: str | None = None


def _handle_signal(signum: int, _frame) -> None:
    """Ask the capture loop to finish and print its summary."""
    global STOP_SIGNAL
    if STOP_SIGNAL is None:
        STOP_SIGNAL = signal.Signals(signum).name


def find_console_port() -> str | None:
    """The console adapter's port, whatever number macOS gave it.

    The CH341A's device node is numbered by the order in which the adapters
    appeared — `/dev/cu.wchusbserial10` becomes `...110` after the next one
    is plugged in — so the port has to be **found** on every run, not
    remembered. The highest number is the most recently attached adapter.

    `None` when no adapter is there at all.
    """
    return console_lines.find_console_port()


def open_port(port: str, baud: int) -> int:
    """Open the console port and put it into raw 8N1 mode.

    Read/write (`O_RDWR`) because macOS refuses `tcsetattr` on some serial
    devices that were opened read-only. Nothing is ever transmitted: the
    file descriptor is only ever read from.
    """
    fd = os.open(port, os.O_RDWR | os.O_NOCTTY | os.O_NONBLOCK)
    # The adapter's DTR is the relay's control line, and the driver
    # asserts it on open: an asserted DTR is a held power button
    # (`scripts/console_lines.py`).
    console_lines.release(fd)
    try:
        attrs = termios.tcgetattr(fd)
        attrs[0] = 0  # iflag: raw (no IXON/IXOFF/ICRNL/INLCR)
        attrs[1] = 0  # oflag: raw (no OPOST, no \n -> \r\n)
        attrs[2] = termios.CS8 | termios.CREAD | termios.CLOCAL  # 8N1, no flow control
        attrs[3] = 0  # lflag: raw (no ECHO, no ICANON, no ISIG)
        known = getattr(termios, f"B{baud}", None)
        if known is not None:
            attrs[4] = known
            attrs[5] = known
        attrs[6][termios.VMIN] = 0
        attrs[6][termios.VTIME] = 0
        termios.tcsetattr(fd, termios.TCSANOW, attrs)
        if known is None:
            try:
                fcntl.ioctl(fd, IOSSIOSerialSpeed, struct.pack("i", baud))
            except OSError:
                pass
    except Exception:
        os.close(fd)
        raise
    return fd


def preview(data: bytes) -> str:
    """Render bytes as text; every non-printable byte becomes a dot."""
    return "".join(chr(b) if 32 <= b < 127 else "." for b in data)


def summarise(total: int, first: bytes, last: bytes, reason: str,
              log_path: Path, raw_path: Path) -> None:
    """Print the end-of-run report on stdout."""
    print("=== uart-capture summary ===", flush=True)
    print(f"bytes captured : {total}")
    print(f"output seen    : {'yes' if total else 'NO'}")
    print(f"first 120 bytes: {preview(first[:120])}")
    print(f"last 120 bytes : {preview(last[-120:])}")
    print(f"text log       : {log_path}")
    print(f"raw log        : {raw_path}")
    print(f"exit reason    : {reason}", flush=True)
    if total == 0:
        print("!!! NO OUTPUT CAPTURED !!!", flush=True)
        print("    The board printed nothing. Do NOT read this as a successful "
              "silent boot: check the wiring (adapter VCC on USB, not the "
              "board's 3.3V pad), the port name, and that the console pad "
              "is actually driven.", flush=True)


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(
        prog="uart-capture.py",
        description="Record the teXet TB-176FL's UART console (115200 8N1) "
                    "to a text log and a raw .bin sidecar.",
        epilog=(
            "examples:\n"
            "  scripts/uart-capture.py --out /tmp/tb176/ram-boot.log &\n"
            "  touch /tmp/tb176/stop        # ends the capture cleanly\n"
            "\n"
            "exit codes: 0 = finished (even with zero bytes), "
            "2 = usage error, 3 = device error\n"
        ),
        formatter_class=argparse.RawDescriptionHelpFormatter,
    )
    parser.add_argument("--port", default=None,
                        help="console serial port "
                             "(default: the adapter that is plugged in)")
    parser.add_argument("--baud", type=int, default=DEFAULT_BAUD,
                        help="console speed in baud "
                             f"(default: {DEFAULT_BAUD})")
    parser.add_argument("--out", default=DEFAULT_OUT,
                        help="text log file; the raw stream goes to <out>.bin "
                             f"(default: {DEFAULT_OUT})")
    parser.add_argument("--duration", type=float, default=DEFAULT_DURATION,
                        help="hard stop after this many seconds "
                             f"(default: {DEFAULT_DURATION:g})")
    parser.add_argument("--stop-file", default=None,
                        help="stop cleanly as soon as this path exists; the "
                             "operator creates it with `touch` (must not "
                             "already exist when the capture starts)")
    parser.add_argument("--no-timestamps", action="store_true",
                        help="omit the relative-time prefix on log lines")
    args = parser.parse_args(argv)

    if args.duration <= 0:
        parser.error("--duration must be greater than 0 seconds")
    if args.baud <= 0:
        parser.error("--baud must be greater than 0")

    log_path = Path(args.out).expanduser()
    raw_path = Path(str(log_path) + ".bin")
    try:
        log_path.parent.mkdir(parents=True, exist_ok=True)
        raw_path.parent.mkdir(parents=True, exist_ok=True)
    except OSError as exc:
        print(f"uart-capture: cannot create the output directory: {exc}",
              file=sys.stderr)
        return EXIT_USAGE

    stop_path = Path(args.stop_file).expanduser() if args.stop_file else None
    if stop_path is not None and stop_path.exists():
        print(f"uart-capture: WARNING — stop file {stop_path} already exists; "
              "the capture will stop immediately. Remove it first.",
              file=sys.stderr, flush=True)

    # The console port is **found**, not remembered.
    #
    # macOS numbers the CH341A's device node by the order in which the
    # adapters appeared — `/dev/cu.wchusbserial10` becomes `...110` when the
    # next one is plugged in — so a remembered default goes stale, and a
    # stale default silently loses the whole capture (`E-307`).
    port = args.port or find_console_port()
    if port is None:
        print("uart-capture: device error — no /dev/cu.wchusbserial* found. "
              "Is the console adapter plugged in?",
              file=sys.stderr)
        return EXIT_DEVICE

    # Installed before anything else can block, so a Ctrl-C during the setup
    # asks for a clean stop instead of raising a traceback.
    signal.signal(signal.SIGINT, _handle_signal)
    signal.signal(signal.SIGTERM, _handle_signal)

    try:
        fd = open_port(port, args.baud)
    except OSError as exc:
        print(f"uart-capture: device error — cannot open {port}: "
              f"[{errno.errorcode.get(exc.errno, exc.errno)}] {exc.strerror}",
              file=sys.stderr)
        return EXIT_DEVICE

    # The clock the log's timestamps are relative to is the moment the port
    # was **opened** — not the moment the log file was created. The gap
    # between the two is what tells a reader whether the capture began
    # mid-line (`capture_lines.start_marker`).
    started = time.monotonic()
    deadline = started + args.duration
    total = 0
    first = b""
    last = b""
    reason = "duration"

    try:
        log_file = log_path.open("w", encoding="utf-8", buffering=1)
    except OSError as exc:
        os.close(fd)
        print(f"uart-capture: cannot write the log file {log_path}: {exc}",
              file=sys.stderr)
        return EXIT_USAGE
    try:
        raw_file = raw_path.open("wb", buffering=0)
    except OSError as exc:
        log_file.close()
        os.close(fd)
        print(f"uart-capture: cannot write the raw file {raw_path}: {exc}",
              file=sys.stderr)
        return EXIT_USAGE

    print(f"uart-capture: {port} @ {args.baud} -> {log_path} "
          f"(text) / {raw_path} (raw)", flush=True)
    print(f"uart-capture: stopping after {args.duration:g}s"
          + (f" or when {stop_path} appears" if stop_path else ""),
          flush=True)

    device_error = None
    empty_reads = 0
    try:
        while True:
            if STOP_SIGNAL is not None:
                reason = STOP_SIGNAL
                break
            if time.monotonic() >= deadline:
                reason = "duration"
                break
            if stop_path is not None and stop_path.exists():
                reason = "stop-file"
                break

            try:
                ready, _, _ = select.select([fd], [], [], POLL_INTERVAL)
            except (OSError, ValueError) as exc:
                device_error = exc
                reason = "device disappeared"
                break
            if not ready:
                continue

            try:
                chunk = os.read(fd, 4096)
            except BlockingIOError:
                continue
            except OSError as exc:
                device_error = exc
                reason = "device disappeared"
                break
            if not chunk:
                # A zero-length read on a tty means end-of-stream (the other
                # end went away) — never "no data yet", which would be
                # EAGAIN.  On macOS a vanished USB adapter reports exactly
                # this, so treat a run of them as a hangup.
                empty_reads += 1
                if empty_reads >= 3:
                    device_error = OSError(errno.EIO, "the port hung up")
                    reason = "device disappeared"
                    break
                continue
            empty_reads = 0

            total += len(chunk)
            if not first:
                first = chunk[:120]
                # The note about **how the capture began**: the first chunk
                # may be the tail of a line the board was already printing —
                # a console has no framing, so a capture that opens on a
                # talking board begins mid-line (`E-331`). The note goes
                # into the log before the chunk it describes.
                log_file.write(start_marker(0.0, time.monotonic() - started) + "\n")
            last = (last + chunk)[-120:]
            raw_file.write(chunk)
            line = chunk.hex(" ") + " | " + preview(chunk) + "|"
            if not args.no_timestamps:
                line = f"[{time.monotonic() - started:9.3f}s] " + line
            log_file.write(line + "\n")
            log_file.flush()
    except KeyboardInterrupt:
        # Belt and braces: the handler may not have won the race.
        reason = "SIGINT"
    finally:
        try:
            raw_file.close()
            log_file.close()
        except OSError:
            pass
        try:
            os.close(fd)
        except OSError:
            pass

    summarise(total, first, last, reason, log_path, raw_path)
    if device_error is not None:
        code = getattr(device_error, "errno", None)
        detail = f"[{errno.errorcode.get(code, code)}] {device_error.strerror}" \
            if isinstance(device_error, OSError) else str(device_error)
        print(f"uart-capture: device error — the port {port} disappeared "
              f"mid-run: {detail}", file=sys.stderr)
        print("uart-capture: the capture is incomplete; the bytes captured "
              "so far are in the log.", file=sys.stderr)
        return EXIT_DEVICE
    return EXIT_OK


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
