#!/usr/bin/env python3
"""Find the device's own waveform container in its NAND.

The factory kernel reads the E-Ink waveform with `epd_lut_from_nand_init`,
and the shared analyser `epd_lut_analying` checks the container's magic
**'Einks' or 'OED' at +0x1C** and its size field (which must not exceed
0x40000). The reference container the mission validated also carries
`'rkf:v'` at +8.

Two things follow, and both are what this tool does:

* **The magic must be looked for in the right place.** A bare search for
  'OED' anywhere matches the kernel's own string table — `COOKIE_ECHOED`
  contains it — which is how the first hunt produced two false positives in
  `boot` and `recovery`. The container is recognised by `'rkf:v'` at +8 and
  'Einks'/'OED' at +0x1C, not by a loose byte pattern.
* **The scan has to be bounded.** `rkflashtool r <partition>` reads the
  whole partition in one call, and on this board the read of `system`
  stalled with no error — it simply stopped moving. So the scan reads in
  chunks, with a timeout per chunk, and a stalled chunk is recorded and
  stepped over rather than allowed to block everything behind it.

The partition layout comes from the device's **own** parameter block (the
`mtdparts=` in its command line), so the scan covers exactly the regions the
kernel's MTD layer would.

    scripts/scan-flash-waveform.py [--out DIR] [partition ...]

Read-only: it only ever issues `rkflashtool r`.
"""

from __future__ import annotations

import argparse
import re
import subprocess
import sys
import time
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
DEFAULT_OUT = REPO / "research/device/rkflashtool"

# The container's shape, as the kernel checks it.
MAGIC_RKF = b"rkf:v"      # at +8
MAGIC_EINKS = b"Einks"    # at +0x1C
MAGIC_OED = b"OED"        # at +0x1C
SIZE_LIMIT = 0x40000      # the kernel's own limit

# One read is this many sectors (1 MiB with 512-byte sectors).
CHUNK_SECTORS = 2048
# A chunk that has not finished in this many seconds is abandoned.
CHUNK_TIMEOUT = 30.0
# The size field's offset inside the container.
#
# **+0, not +0x18.** The factory kernel's own `epd_lut_analying`
# (`0xC05A0E30`) reads it with `ldr r3, [r0]` — a **u32 at +0** — and
# rejects the blob when it exceeds 0x40000; the CRC then sits at `+size`.
# An earlier version of this script read the size at +0x18, which is a field
# the kernel never looks at: for the reference container that offset holds
# the tail of the header's date string, so the rule happened to pass by luck
# and could just as easily have rejected a real container. Same rule as
# `crates/platform-rk29/src/waveform.rs` (`size = blob[0..4]`).
SIZE_OFFSET = 0x00


def parameter_block_text() -> str:
    """The device's parameter block, as text."""
    path = DEFAULT_OUT / "parameter-block.bin"
    if not path.is_file():
        raise SystemExit(
            f"{path} is missing — capture the parameter block first "
            "(rkflashtool p)"
        )
    return path.read_bytes().decode("utf-8", "replace")


def parse_mtdparts(text: str) -> list[tuple[str, int, int]]:
    """The partition layout: (name, start sector, sector count)."""
    match = re.search(r"mtdparts=[^:]+:(.*)", text)
    if not match:
        raise SystemExit("no mtdparts in the parameter block")
    out: list[tuple[str, int, int]] = []
    for entry in match.group(1).split(","):
        entry = entry.strip()
        if not entry:
            continue
        size_at, _, name = entry.partition("(")
        name = name.rstrip(")")
        size_str, _, offset_str = size_at.partition("@")
        offset = int(offset_str, 16)
        if size_str == "-":
            # The last partition takes the rest of the flash.
            size = flash_sectors() - offset
        else:
            size = int(size_str, 16)
        out.append((name, offset, size))
    return out


def flash_sectors() -> int:
    """How many 512-byte sectors the flash has."""
    info = DEFAULT_OUT / "nand-info.txt"
    if info.is_file():
        match = re.search(r"Flash Size:\s*(\d+)MB", info.read_text(errors="replace"))
        if match:
            megabytes = int(match.group(1))
            return megabytes * 1024 * 1024 // 512
    # A 4 GB flash, the size the NAND info reported.
    return 4096 * 1024 * 1024 // 512


def read_sectors(start: int, count: int, timeout: float) -> bytes | None:
    """Read a run of sectors. `None` means the read did not finish."""
    cmd = ["rkflashtool", "r", str(start), str(count)]
    try:
        proc = subprocess.Popen(cmd, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    except Exception as exc:  # noqa: BLE001
        print(f"  cannot start the reader: {exc}", file=sys.stderr)
        return None
    try:
        out, _ = proc.communicate(timeout=timeout)
    except subprocess.TimeoutExpired:
        proc.kill()
        proc.communicate()
        return None
    return out or b""


def containers_in(chunk: bytes, base: int) -> list[tuple[int, bytes]]:
    """The waveform containers in a chunk: (flash offset, the container)."""
    hits: list[tuple[int, bytes]] = []
    index = chunk.find(MAGIC_RKF)
    while index >= 0:
        start = index - 8
        if start >= 0:
            header = chunk[start : start + 0x40000]
            magic_at_1c = header[0x1C : 0x1C + 5]
            if magic_at_1c.startswith(MAGIC_EINKS) or magic_at_1c.startswith(MAGIC_OED):
                size = int.from_bytes(header[SIZE_OFFSET : SIZE_OFFSET + 4], "little")
                if size <= SIZE_LIMIT and size > 0:
                    hits.append((base + start, header[: size + 0x40]))
        index = chunk.find(MAGIC_RKF, index + 1)
    return hits


def scan(name: str, start: int, sectors: int, out: Path) -> list[tuple[int, bytes]]:
    """Scan one partition, in bounded chunks."""
    print(f"--- {name}: {sectors} sectors from 0x{start:x} ---")
    found: list[tuple[int, bytes]] = []
    done = 0
    stalled = False
    while done < sectors:
        count = min(CHUNK_SECTORS, sectors - done)
        chunk = read_sectors(start + done, count, CHUNK_TIMEOUT)
        if chunk is None:
            print(
                f"  stalled after 0x{done:x} sectors — the read stopped moving; "
                "stepping over the rest of this partition"
            )
            stalled = True
            break
        hits = containers_in(chunk, (start + done) * 512)
        for offset, blob in hits:
            print(f"  *** {name}: 'rkf:v' at +0x{offset:x}")
            path = out / f"waveform-{name}-{offset:x}.bin"
            path.write_bytes(blob)
            print(f"      saved: {path} ({len(blob)} bytes)")
            found.append((offset, blob))
        done += count
        if done % (64 << 10) == 0:
            print(f"  {name}: {done >> 10} MiB scanned")
    if not stalled:
        print(f"  {name}: {done >> 10} MiB scanned, {len(found)} hit(s)")
    return found


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("partitions", nargs="*", help="which partitions to scan")
    parser.add_argument("--out", default=str(DEFAULT_OUT))
    args = parser.parse_args(argv)

    out = Path(args.out)
    out.mkdir(parents=True, exist_ok=True)

    layout = parse_mtdparts(parameter_block_text())
    print(f"the device's own partition layout ({len(layout)} partitions):")
    for name, start, size in layout:
        print(f"  {name:10s} 0x{start:08x} + 0x{size:x} sectors")

    wanted = args.partitions or [name for name, _, _ in layout]
    total = 0
    for name, start, size in layout:
        if name not in wanted:
            continue
        total += len(scan(name, start, size, out))
    print(f"waveform containers found: {total}")
    return 0 if total else 1


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
