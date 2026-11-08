#!/usr/bin/env python3
"""Probe every read-only door the Rockchip loader offers, in one pass.

Why
---
The loader is the only thing that can see the NAND's OTP/SysData blocks
`0x7FE`/`0x7FF` (`E-203`), where this board's E-Ink waveform container
lives. Four different host verbs can in principle reach them, and **each
one has behaved differently**:

| verb | what it is | what it did |
|---|---|---|
| `r <partition>` | read a partition **by name** | works (`boot` → 16 MiB, `misc` → zeros, `user` → streams) |
| `r <offset> <n>` | read **by offset** | works for FTL-mapped offsets — proved byte-wise against the stored `misc`/`kernel` dumps — but **0 bytes** for the OTP block `0x7FE000`, because the FTL's map stops short of it (`E-206`) |
| `i <offset> <n>` | read **IDBlocks** | the loader's own system-data path (`FtlSetSysProtAddr`, the `0xFA00` request) — untested on a healthy loader |
| `m <offset> <n>` | read the loader's **SDRAM** | would give the bytes the loader has just staged at `0x6BE00000` — the container's own header — untested on a healthy loader |

Rather than guess, this script runs the whole matrix and records **what each
verb actually returned**: the exit code, the byte count, the SHA-256 and
the first bytes. Everything is a read.

Usage
-----
    scripts/loader-probe.py [--wait 120] [--out research/device/rkflashtool]

Safety
------
Read-only by construction. The verbs used are **`v`**, **`n`**, **`p`**,
**`r`**, **`i`** and **`m`** — the destructive set `w j P e M B b` is never
invoked, and the ID block is never written. Nothing is written to the
device's flash.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import subprocess
import sys
import time
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent

RKFLASHTOOL = "rkflashtool"

# The matrix. `label` → the argv after the tool's name.
PROBES: list[tuple[str, list[str]]] = [
    ("v", ["v"]),
    ("n", ["n"]),
    ("p", ["p"]),
    # the raw read path, at three offsets
    ("r-misc-0x2000", ["r", "8192", "32"]),
    ("r-kernel-0x4000", ["r", "16384", "32"]),
    ("r-otp-0x7FE000", ["r", "8380416", "32"]),
    ("r-otp-0x7FF000", ["r", "8384512", "32"]),
    # the ID-block path, at the same three offsets
    ("i-0", ["i", "0", "32"]),
    ("i-otp-0x7FE000", ["i", "8380416", "32"]),
    ("i-otp-0x7FF000", ["i", "8384512", "32"]),
    # the loader's own SDRAM — the window it just filled with the header
    ("m-wav-window", ["m", "0x6be00000", "512"]),
    ("m-zero", ["m", "0", "512"]),
]


def wait_for_loader(seconds: float) -> bool:
    """A loader that *answers* is a loader that works — not one that merely
    claims the interface.

    `rkflashtool` prints its progress and its answers on **stderr**; stdout
    carries only the payload of a read. Looking for the answer on stdout
    therefore never succeeds — a bug this script had until it was measured.
    """
    deadline = time.time() + seconds
    while time.time() < deadline:
        try:
            probe = subprocess.run([RKFLASHTOOL, "v"], capture_output=True, timeout=25)
            answer = probe.stdout + probe.stderr
            if probe.returncode == 0 and b"chip version" in answer:
                return True
        except (OSError, subprocess.SubprocessError):
            pass
        time.sleep(2.0)
    return False


def run(argv: list[str], timeout: float) -> dict:
    """One read-only probe; never raises."""
    started = time.time()
    entry: dict = {"argv": argv}
    try:
        proc = subprocess.run([RKFLASHTOOL] + argv, capture_output=True, timeout=timeout)
    except subprocess.TimeoutExpired:
        entry["rc"] = "timeout"
        entry["seconds"] = round(time.time() - started, 1)
        return entry
    except (OSError, subprocess.SubprocessError) as exc:
        entry["rc"] = "error"
        entry["error"] = str(exc)
        return entry
    out = proc.stdout
    stderr = proc.stderr.decode("latin-1", "replace")
    entry["rc"] = proc.returncode
    entry["seconds"] = round(time.time() - started, 1)
    entry["stdout_bytes"] = len(out)
    entry["stdout_sha256"] = hashlib.sha256(out).hexdigest()
    entry["stdout_first_bytes"] = out[:32].hex()
    entry["stderr"] = stderr.strip().splitlines()[-6:]
    return entry


def main(argv: list[str]) -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--wait", type=float, default=120.0,
                    help="seconds to wait for the loader to enumerate")
    ap.add_argument("--timeout", type=float, default=90.0,
                    help="seconds allowed for one probe")
    ap.add_argument("--out", type=Path,
                    default=REPO / "research" / "device" / "rkflashtool")
    args = ap.parse_args(argv)

    if not wait_for_loader(args.wait):
        print("the device did not enumerate as a working Rockchip loader",
              file=sys.stderr)
        return 1

    args.out.mkdir(parents=True, exist_ok=True)
    report: dict = {"at": time.strftime("%Y-%m-%dT%H:%M:%S%z"), "probes": []}
    for label, argv in PROBES:
        entry = {"label": label}
        entry.update(run(argv, args.timeout))
        report["probes"].append(entry)
        print(json.dumps(entry, ensure_ascii=False), flush=True)

    out_path = args.out / "loader-probe-report.json"
    out_path.write_text(json.dumps(report, indent=2, ensure_ascii=False) + "\n")
    print(f"\n=== report: {out_path.relative_to(REPO)}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
