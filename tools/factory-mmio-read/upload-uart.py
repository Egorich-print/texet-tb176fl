#!/usr/bin/env python3
"""Upload the read-only MMIO probe to the book's volatile /dev tmpfs.

The factory userland has no base64 decoder. Android shell printf provides a
portable transport: every byte is sent as an octal escape. The remote path is
fixed deliberately; this tool cannot be used to overwrite a flash-mounted
file. No flash operation or device-register write is performed here.
"""
from __future__ import annotations

import hashlib
import importlib.util
import os
from pathlib import Path
import select
import sys
import time

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts"))
SESSION_PATH = ROOT / "scripts/uart-console-session.py"
SPEC = importlib.util.spec_from_file_location("texet_uart_session", SESSION_PATH)
assert SPEC is not None and SPEC.loader is not None
SESSION = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(SESSION)
open_port = SESSION.open_port
find_port = SESSION.find_port
read_until_prompt = SESSION.read_until_prompt

LOCAL = ROOT / "build/factory-mmio-read/mmio-read"
REMOTE = "/dev/texet-mmio-read"
CHUNK = 48


def command(fd: int, text: str, timeout: float = 20) -> bytes:
    # Discard a previous prompt or asynchronous adb_open line before sending;
    # otherwise it can be mistaken for this command's answer.
    while select.select([fd], [], [], 0)[0]:
        if not os.read(fd, 4096):
            break
    wire = (text + "\n").encode("ascii")
    # The book's UART input has no flow control. Short writes keep a long
    # octal-escape command from overrunning the tty buffer.
    for offset in range(0, len(wire), 32):
        os.write(fd, wire[offset:offset + 32])
        time.sleep(0.006)
    answer = bytearray()
    deadline = time.time() + timeout
    while time.time() < deadline:
        ready, _, _ = select.select([fd], [], [], 0.1)
        if not ready:
            continue
        chunk = os.read(fd, 4096)
        if chunk:
            answer.extend(chunk)
        # Kernel adb_open messages can follow the prompt in the same chunk.
        # A prompt is a line, not necessarily the capture's final two bytes.
        if answer.startswith(b"# ") or b"\n# " in answer or b"\r# " in answer:
            return bytes(answer)
    raise RuntimeError(f"no shell prompt after {text[:60]!r}: {bytes(answer[-200:])!r}")


def main() -> int:
    payload = LOCAL.read_bytes()
    port = find_port()
    if port is None:
        raise RuntimeError("UART adapter not found")
    fd = open_port(port, 115200)
    try:
        command(fd, "")
        for offset in range(0, len(payload), CHUNK):
            # Android toolbox printf accepts \ddd in the format string.
            escaped = "".join(f"\\{byte:03o}" for byte in payload[offset:offset + CHUNK])
            redirect = ">" if offset == 0 else ">>"
            command(fd, f"printf '{escaped}' {redirect} {REMOTE}")
            print(f"uploaded {min(offset + CHUNK, len(payload))}/{len(payload)}", flush=True)
        command(fd, f"chmod 700 {REMOTE}")
        answer = command(fd, f"busybox md5sum {REMOTE}; ls -l {REMOTE}")
        sys.stdout.buffer.write(answer.replace(b"\r\n", b"\n"))
        expected_md5 = hashlib.md5(payload).hexdigest()
        print(f"local_md5={expected_md5}")
        print(f"local_sha256={hashlib.sha256(payload).hexdigest()}")
        if expected_md5.encode() not in answer:
            raise RuntimeError("remote MD5 does not match; probe was not executed")
        answer = command(fd, REMOTE)
        sys.stdout.buffer.write(answer.replace(b"\r\n", b"\n"))
    finally:
        os.close(fd)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
