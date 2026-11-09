#!/usr/bin/env python3
"""Run the authorised RAM boot: write the kernel into device RAM and jump to it.

**This script is the one place in the repository that invokes a destructive
`rkflashtool` verb, and only two of them.** The owner authorised exactly one
RAM boot on 2026-11-09 (`AGENTS.md`):

* `M` — write a payload into the device's **RAM**;
* `B` — jump to an address in that RAM.

Neither writes a single byte of flash, installs nothing, and neither is
recoverable-by-failure: a power cycle brings the book back to Android. Every
other verb (`w`, `j`, `P`, `e`, `b`) stays forbidden, and `l`/`L` are not used
either — they would install a loader that cannot serve `M` and `B` (`E-220`).

The route was executed on 2026-11-09 and **did not boot**: the loader's
`EXECUTESDRAM` arm parks the two addresses and returns without jumping
(`E-222`, `docs/flashing/RAM-BOOT-BRIEF.md` §9). The script is kept because
the sequence is the project's reference for what a RAM boot *is*, and because
the loader's behaviour may differ on another bootloader.

    python3 scripts/ram-boot-run.py --image /tmp/ram-boot/tb176fl-kernel.bin

Use `--dry-run` to see the exact commands without touching the device.
"""

from __future__ import annotations

import argparse
import pathlib
import struct
import subprocess
import sys

# --- The addresses, and where they come from ---------------------------------

#: Where the loader jumps to: the kernel's link address.
#:
#: `KERNEL_IMG=0x60408000` in the device's own parameter block (`E-023`), and
#: the handover address the board's linker script places the vector table at.
KERNEL_ADDR = 0x6040_8000

#: The loader's bulk staging buffer, and the offset of the second address in
#: it.
#:
#: The `EXECUTESDRAM` arm reads a **big-endian u32** at `0x6009ab96` — that is
#: the staging buffer (`0x6009ab80`) plus `0x16` — and adds the SDRAM base to
#: it (`E-220`). So the value written there is **relative**: `0x800` puts the
#: ATAG block at `0x60000800` once the loader has added its base.
STAGING_ADDR = 0x6009_AB80
STAGING_WORD_OFFSET = 0x16

#: The ATAG block's address, as the loader should end up seeing it.
ATAG_ADDR = 0x6000_0800

#: The value the loader must find in the staging word: relative, because the
#: loader adds the base back.
ATAG_RELATIVE = ATAG_ADDR - 0x6000_0000


def build_staging_payload() -> bytes:
    """The bytes the second write leaves in the staging buffer.

    The word sits at offset `0x16` of the buffer, so the payload is that many
    zero bytes followed by the big-endian address. The loader zeroes `0x200`
    bytes past whatever it writes, so the payload must be **exactly** as long
    as the buffer's prefix that carries the word — otherwise the fill would
    land on top of it.
    """
    return b"\x00" * STAGING_WORD_OFFSET + struct.pack(">I", ATAG_RELATIVE)


def run(verb: str, *args: str, stdin: bytes | None = None) -> int:
    """Run one `rkflashtool` command and return its exit code."""
    command = ["rkflashtool", verb, *args]
    print(f"==> {' '.join(command)}", flush=True)
    if stdin is not None:
        print(f"    payload: {len(stdin)} bytes on stdin", flush=True)
    completed = subprocess.run(command, input=stdin, capture_output=True)
    # The tool logs to stderr, and its exit code does not say whether the
    # device accepted the command — the console does (`E-222`).
    for stream in (completed.stderr, completed.stdout):
        text = stream.decode(errors="replace").strip()
        if text:
            for line in text.splitlines():
                print(f"    {line}", flush=True)
    print(f"    exit code: {completed.returncode}", flush=True)
    return completed.returncode


def main(argv: list[str]) -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument(
        "--image",
        type=pathlib.Path,
        required=True,
        help="the flat kernel image (scripts/ram-boot-image.py writes one)",
    )
    ap.add_argument(
        "--dry-run",
        action="store_true",
        help="print the commands and exit without touching the device",
    )
    args = ap.parse_args(argv)

    if not args.image.exists():
        print(f"no such image: {args.image}", file=sys.stderr)
        return 2
    image = args.image.read_bytes()
    staging = build_staging_payload()

    steps = [
        ("M", (f"0x{KERNEL_ADDR:08x}", str(len(image))), image),
        ("M", (f"0x{STAGING_ADDR:08x}", str(len(staging))), staging),
        ("B", (f"0x{KERNEL_ADDR:08x}", f"0x{ATAG_ADDR:08x}"), None),
    ]

    if args.dry_run:
        print(f"image: {args.image} ({len(image)} bytes)")
        for verb, argv_tail, payload in steps:
            stdin_note = f"  < {len(payload)} bytes" if payload is not None else ""
            print(f"rkflashtool {verb} {' '.join(argv_tail)}{stdin_note}")
        return 0

    print(
        "This is the authorised RAM boot (AGENTS.md, 2026-11-09). It writes "
        "no flash.",
        flush=True,
    )
    for verb, argv_tail, payload in steps:
        code = run(verb, *argv_tail, stdin=payload)
        if code != 0:
            print(f"step '{verb}' failed with exit code {code}", file=sys.stderr)
            return code
    print(
        "The loader was told to jump. It did not do so on 2026-11-09 — the "
        "exec verb is a stub (E-222). Watch the console, not this tool.",
        flush=True,
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
