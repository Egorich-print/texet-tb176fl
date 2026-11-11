#!/usr/bin/env python3
"""Dump the EBC window (physical 0x6BE00000) out of the RUNNING board.

Why
---
The loader stages only **1 KiB** into the window (`E-194`), yet the kernel's
own parser needs a **complete** container there — the size field says
**0x9714 = 38 676** bytes (`E-208`, `E-209`) — and the live boot shows **no**
`=========lut error==========` line.  Whatever fills the window must therefore be visible **at run time**.

The board's UART console is a **root shell** (`scripts/uart-console-exec.py`),
and `/dev/mem` maps the physical DRAM linearly, so the window can be read
straight out of the running Android — **no loader involved**, which matters:
every loader read risks wedging it (a 2048-byte `m` read hangs it, and only a
physical power cycle recovers it).

Read-only by construction: the only thing sent is a `dd if=/dev/mem` piped
into a text encoder.  Nothing is written to the board and no flash command is
ever used.

Usage
-----
    scripts/uart-window-dump.py [--base 0x6BE00000] [--size 9728]
                                [--chunk 2048] [--port PORT] [--listen 30]
                                [--out research/device/uart/window-<date>]

The dump, its SHA-256 and the decoded header land in the output directory as
JSON; the raw bytes stay out of git (vendor blob policy).
"""

from __future__ import annotations

import console_lines

import argparse
import base64
import hashlib
import json
import os
import re
import select
import struct
import subprocess
import sys
import termios
import time
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(REPO / "tools" / "kernel-recover"))
from validate_lut_blob import crc32_vendor  # noqa: E402

IOSSIOSerialSpeed = 0x80045402

MAX_SIZE = 0x40000
TAG_OFFSET = 0x1C
HEADER_CHECKSUM = 5429
PANEL_CODE_OFFSET = 0x2C
PANEL_CODE_LENGTH = 0x30

# The root shell's prompt — the end marker of every command.
PROMPT = b"#"

HEX_TOKEN = re.compile(r"^[0-9a-fA-F]{2}$")
B64_LINE = re.compile(r"^[A-Za-z0-9+/]+={0,2}$")


def find_port() -> str | None:
    for prefix in ("cu.wchusbserial", "cu.usbserial-"):
        for entry in sorted(os.listdir("/dev")):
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


def read_until(fd: int, deadline: float, stop: bytes | None = None) -> bytes:
    """Read until the console's prompt comes back (or the deadline passes).

    Waiting the whole timeout on every command would turn a five-chunk dump
    into minutes of nothing; the root shell's prompt is the real end marker.
    """
    buf = bytearray()
    while time.time() < deadline:
        r, _, _ = select.select([fd], [], [], 0.3)
        if not r:
            continue
        try:
            chunk = os.read(fd, 8192)
        except BlockingIOError:
            continue
        if chunk:
            buf.extend(chunk)
            if stop is not None and buf.rstrip().endswith(stop):
                break
    return bytes(buf)


def parse_hex_lines(text: str) -> bytes:
    """`od -An -v -tx1` output: every token is one two-digit byte."""
    out = bytearray()
    for line in text.splitlines():
        tokens = line.strip().split()
        if not tokens:
            continue
        if not all(HEX_TOKEN.match(tok) for tok in tokens):
            continue
        out += bytes(int(tok, 16) for tok in tokens)
    return bytes(out)


def parse_b64_lines(text: str) -> bytes:
    out = bytearray()
    for line in text.splitlines():
        line = line.strip()
        if not line or not B64_LINE.match(line) or len(line) % 4:
            continue
        try:
            out += base64.b64decode(line, validate=True)
        except Exception:
            continue
    return bytes(out)


def kernel_rule(data: bytes, start: int = 0) -> dict:
    """The kernel's own rule (`epd_lut_analying`) on a candidate container."""
    out: dict = {"ok": False, "why": ""}
    if len(data) - start < 0x24:
        out["why"] = "too short"
        return out
    size = struct.unpack_from("<I", data, start)[0]
    out["size_field"] = size
    out["magic_at_8"] = data[start + 8:start + 13].decode("ascii", "replace")
    out["magic_at_1c"] = data[start + TAG_OFFSET:start + TAG_OFFSET + 8].decode("ascii", "replace")
    if size > MAX_SIZE:
        out["why"] = f"size field {size:#x} exceeds the kernel limit {MAX_SIZE:#x}"
        return out
    if size < 0x24:
        out["why"] = f"size field {size:#x} is smaller than the header"
        return out
    tag = data[start + TAG_OFFSET:start + TAG_OFFSET + 5]
    if tag[:5] != b"Einks" and tag[:3] != b"OED":
        out["why"] = f"no 'Einks'/'OED' at +{TAG_OFFSET:#x}"
        return out
    out["kind"] = "Einks" if tag[:5] == b"Einks" else "OED"
    checksum = 100 * data[start + 13] + 10 * data[start + 15] + data[start + 17]
    out["header_checksum"] = checksum
    out["header_checksum_ok"] = checksum == HEADER_CHECKSUM
    if len(data) - start < size + 4:
        out["why"] = f"blob is shorter than size+4 ({size + 4} needed)"
        return out
    stored = struct.unpack_from("<I", data, start + size)[0]
    computed = crc32_vendor(data[start:start + size])
    out["crc_stored"] = f"{stored:#010x}"
    out["crc_computed"] = f"{computed:#010x}"
    out["crc_ok"] = stored == computed
    out["ok"] = out["crc_ok"]
    out["why"] = ("size, tag and the trailing CRC-32 agree with the kernel"
                  if out["ok"] else "the trailing CRC-32 does not match")
    return out


def panel_code(blob: bytes) -> str:
    raw = blob[PANEL_CODE_OFFSET:PANEL_CODE_OFFSET + PANEL_CODE_LENGTH]
    return "".join(chr(b) if 32 <= b < 127 else "." for b in raw)


def main(argv: list[str]) -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--base", type=lambda v: int(v, 0), default=0x6BE00000)
    ap.add_argument("--size", type=int, default=9728,
                    help="how many bytes to read (38 676-byte container + slack)")
    ap.add_argument("--chunk", type=int, default=2048,
                    help="bytes per command (one command per chunk)")
    ap.add_argument("--port", default=None)
    ap.add_argument("--baud", type=int, default=115200)
    ap.add_argument("--listen", type=float, default=30.0,
                    help="seconds to listen after each command")
    ap.add_argument("--out", type=Path, default=None)
    args = ap.parse_args(argv)

    port = args.port or find_port()
    if port is None:
        print("no adapter node found", file=sys.stderr)
        return 2
    out_dir = args.out or (REPO / "research" / "device" / "uart" /
                            ("window-" + time.strftime("%Y%m%d")))
    out_dir.mkdir(parents=True, exist_ok=True)

    fd = open_port(port, args.baud)
    print(f"port {port} open at {args.baud} baud")

    # --- probe: is there a shell, and which encoder does it have? ----------
    os.write(fd, b"echo __OK__\n")
    probe = read_until(fd, time.time() + 12, PROMPT).decode("latin-1", "replace")
    if "__OK__" not in probe:
        print("the console did not answer — the board is not in Android, or the "
              "shell is not listening", file=sys.stderr)
        print(probe[-400:], file=sys.stderr)
        os.close(fd)
        return 1

    # Probe the encoders by *running* them: `command -v` claims success for
    # applets this shell does not have.
    encoder = None
    for candidate, probe in (
        ("base64", "base64"),
        ("/system/bin/busybox base64", "/system/bin/busybox base64"),
        ("od -An -v -tx1", "od -An -v -tx1"),
        ("/system/bin/busybox od -An -v -tx1", "/system/bin/busybox od -An -v -tx1"),
    ):
        os.write(fd, f"echo TEST | {probe}\n".encode())
        reply = read_until(fd, time.time() + 12, PROMPT).decode("latin-1", "replace")
        if "VEVTVA==" in reply:
            encoder = candidate
            break
        if "54 45 53 54" in reply:
            encoder = candidate
            break
    if encoder is None:
        print("no usable text encoder on the board "
              "(tried base64 and od, plain and through busybox)", file=sys.stderr)
        os.close(fd)
        return 1
    print(f"encoder: {encoder}")

    blob = bytearray()
    chunks: list[dict] = []
    for offset in range(0, args.size, args.chunk):
        count = min(args.chunk, args.size - offset)
        skip = (args.base + offset) // 512
        cmd = (f"dd if=/dev/mem bs=512 skip={skip} count={count} 2>/dev/null | "
               f"{encoder}; echo __END__\n")
        os.write(fd, cmd.encode("latin-1"))
        raw = read_until(fd, time.time() + args.listen, PROMPT).decode("latin-1", "replace")
        data = parse_b64_lines(raw) if encoder == "base64" else parse_hex_lines(raw)
        chunks.append({"offset": hex(args.base + offset), "count": count,
                       "bytes": len(data), "sha256": hashlib.sha256(data).hexdigest()})
        print(json.dumps(chunks[-1]), flush=True)
        blob += data
        if len(data) != count:
            print(f"short read at {args.base + offset:#x}: {len(data)} of {count}",
                  file=sys.stderr)

    os.close(fd)

    raw_bytes = bytes(blob)
    (out_dir / "ebc-window.bin").write_bytes(raw_bytes)
    report: dict = {
        "at": time.strftime("%Y-%m-%dT%H:%M:%S%z"),
        "base": hex(args.base),
        "requested": args.size,
        "bytes": len(raw_bytes),
        "sha256": hashlib.sha256(raw_bytes).hexdigest(),
        "encoder": encoder,
        "chunks": chunks,
        "header_hex": raw_bytes[:64].hex(),
    }
    if len(raw_bytes) >= 0x24:
        report["rule"] = kernel_rule(raw_bytes, 0)
        report["panel_code"] = panel_code(raw_bytes)
    report_path = out_dir / "ebc-window-report.json"
    report_path.write_text(json.dumps(report, indent=2, ensure_ascii=False) + "\n")
    print(json.dumps({k: v for k, v in report.items() if k != "chunks"}, indent=2,
                     ensure_ascii=False))
    print(f"\n=== report: {report_path.relative_to(REPO)}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
