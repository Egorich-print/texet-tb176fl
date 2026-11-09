#!/usr/bin/env python3
"""Back up one NAND partition of the TB-176FL, read-only.

The device must already be in LOADER mode (`rkflashtool` answers there). The
script reads one partition, checks that the read is real, and writes the dump
plus a SHA-256 manifest next to it.

Why this exists. The loader's flash-boot path reads the kernel out of the
NAND partition `kernel` and jumps to it (`E-225`), which makes that partition
the place where our own firmware would have to live. Before anything is
written there, the partition has to be on the host, byte for byte, with a
hash — this script is that first half of the deal. It is **read-only**: the
only verb it ever runs is the reader.

The units are the trap. The tool's flash verbs count **512-byte sectors on
both axes** (`RKFT_BLOCKSIZE` is `0x4000`, `RKFT_OFF_INCR` is
`RKFT_BLOCKSIZE >> 9` = 32, one iteration per 16 KiB block) — passing a
byte offset instead makes the device clamp to sector 0 and repeat the first
block, which is a 4 GiB file of the parameter block (`E-226`). The layout
below is therefore in sectors, and the script verifies the result.

Usage:
    scripts/nand-partition-backup.py --list
    scripts/nand-partition-backup.py --partition kernel
    scripts/nand-partition-backup.py --offset-sector 16384 --size-sectors 16384

Exit codes: 0 = backup written, 2 = usage error, 3 = device or read error.
"""

from __future__ import annotations

import argparse
import datetime
import hashlib
import pathlib
import shutil
import subprocess
import sys

TOOL = "rkflashtool"

# The device's own partition table: the `mtdparts=rk29xxnand:…` string in the
# parameter block, whose units are 512-byte sectors (`E-008`, `E-226`).
# Byte offset = sector offset * 512.
PARTITIONS: dict[str, tuple[int, int]] = {
    # name: (sector offset, size in sectors)
    "misc": (0x2000, 0x2000),
    "kernel": (0x4000, 0x4000),
    "boot": (0x8000, 0x8000),
    "recovery": (0x10000, 0x8000),
}

BLOCK = 0x4000  # the tool's transfer block, 16 KiB


def fail(message: str) -> int:
    print(f"nand-partition-backup: error: {message}", file=sys.stderr)
    return 3


def sha256_of(path: pathlib.Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1 << 20), b""):
            digest.update(chunk)
    return digest.hexdigest()


def looks_repeated(path: pathlib.Path) -> bool:
    """True when the dump is one 16 KiB block repeated — the byte-offset trap.

    Two consecutive blocks being identical is the signature of a clamped
    read: the device answered every request with the same sector-0 content.
    """
    with path.open("rb") as handle:
        first = handle.read(BLOCK)
        second = handle.read(BLOCK)
    return bool(first) and first == second


def main() -> int:
    parser = argparse.ArgumentParser(
        description="Read one NAND partition and write it, with a hash, to the host.",
    )
    parser.add_argument("--partition", choices=sorted(PARTITIONS), help="partition name")
    parser.add_argument("--offset-sector", type=lambda v: int(v, 0), help="raw sector offset")
    parser.add_argument("--size-sectors", type=lambda v: int(v, 0), help="sectors to read")
    parser.add_argument("--out", help="output directory (default: ~/backups/<date>-nand-<name>)")
    parser.add_argument(
        "--list", action="store_true", help="print the partition table and exit"
    )
    args = parser.parse_args()

    if args.list:
        print(f"{'name':<10} {'sector off':>12} {'sectors':>10} {'byte off':>12} {'bytes':>12}")
        for name, (off, size) in PARTITIONS.items():
            print(
                f"{name:<10} {off:>#12x} {size:>#10x} {off * 512:>#12x} {size * 512:>#12x}"
            )
        return 0

    if args.partition:
        if args.offset_sectors is not None or args.size_sectors is not None:
            print("nand-partition-backup: error: give either --partition or raw sectors", file=sys.stderr)
            return 2
        offset, size = PARTITIONS[args.partition]
        label = args.partition
    elif args.offset_sectors is not None and args.size_sectors is not None:
        offset, size = args.offset_sectors, args.size_sectors
        label = f"sector{offset:x}-{size:x}"
    else:
        print("nand-partition-backup: error: --partition or --offset-sector/--size-sectors", file=sys.stderr)
        return 2

    if shutil.which(TOOL) is None:
        return fail(f"{TOOL} is not on PATH")

    stamp = datetime.datetime.now().strftime("%Y-%m-%d")
    out_dir = pathlib.Path(
        args.out or pathlib.Path.home() / "backups" / f"{stamp}-nand-{label}"
    )
    out_dir.mkdir(parents=True, exist_ok=True)
    dump_path = out_dir / f"{label}-part.bin"

    cmd = [TOOL, "r", str(offset), str(size)]
    print(f"reading {label}: sector {offset:#x}, {size} sectors ({size * 512} bytes)")
    print(f"  command: {' '.join(cmd)}")

    # Never interrupt a loader read: an interrupted read wedges the loader's
    # USB stack and the only recovery is a power cycle of the book (`E-206`).
    # The timeout below is generous on purpose.
    with dump_path.open("wb") as sink:
        try:
            completed = subprocess.run(cmd, stdout=sink, stderr=subprocess.PIPE, timeout=1800)
        except subprocess.TimeoutExpired:
            return fail("the read timed out — the loader may be wedged; do not kill it")
    if completed.returncode != 0:
        detail = completed.stderr.decode(errors="replace").strip().splitlines()
        return fail(f"the reader failed (rc={completed.returncode}): {detail[-1] if detail else 'no detail'}")

    written = dump_path.stat().st_size
    expected = size * 512
    if written != expected:
        return fail(f"short read: {written} bytes, expected {expected}")
    if looks_repeated(dump_path):
        return fail(
            "the dump is one 16 KiB block repeated — the offset was probably given "
            "in bytes; the tool counts 512-byte sectors (E-226)"
        )

    digest = sha256_of(dump_path)
    manifest = out_dir / "SHA256SUMS.txt"
    manifest.write_text(f"{digest}  {dump_path.name}\n", encoding="utf-8")
    print(f"  wrote {dump_path} ({written} bytes)")
    print(f"  sha256 {digest}")
    print(f"  manifest {manifest}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
