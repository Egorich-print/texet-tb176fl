#!/usr/bin/env python3
"""Check everything about a boot-image write *before* the write happens.

Why this exists
---------------

The write is **one-shot and owner-gated**: the write verb may be used once per
approved image, and the fourth write taught the project what that costs when
one thing is wrong — the image went in perfectly (byte-for-byte read-back),
the loader verified it and jumped, and the board said nothing for ever. The
cause was the image's **link base**: it had been linked with the QEMU
model's script, so the kernel's stack pointer pointed outside DRAM and the
first store stalled the CPU on the bus (`E-266`,
`research/boot/BOARD-LINK-BASE.md`).

That class of defect is now caught by the build (`scripts/build-board-image.sh`
and `scripts/ram-boot-image.py --board`). This script checks the **other**
half of the same problem: that the *file about to be written* is the file
that was checked, that it is what the loader will accept, and that the
rollback is on disk.

It **never writes**: it only reads the image and the backup, and prints the
exact commands. The write itself stays a human decision, in
`docs/flashing/RECOVERY-PLAN.md`.

    python3 scripts/board-write-preflight.py \
        --image ~/backups/2026-11-10-board5-linkbase-fix/our-boot.bin \
        --backup ~/backups/2026-11-10-nand-boot-write-board5 \
        --expect-sha256 b632d4a8…

Exit code 0 = everything checked out; 1 = something is wrong and the write
must not happen; 2 = usage error.
"""

from __future__ import annotations

import argparse
import hashlib
import importlib.util
import pathlib
import struct
import sys

# The `boot` partition starts at this sector (the device's own parameter
# block and `mtdparts`: `0x00008000@0x00008000(boot)`, `E-147`).
BOOT_PARTITION_SECTOR = 0x8000

# The board's System RAM, as the board's own kernel reported it
# (`60000000-6bdfffff : System RAM`, `E-181`).
RAM_BASE = 0x6000_0000
RAM_TOP = 0x6BDF_FFFF

# The handover address: `KERNEL_IMG=0x60408000` in the parameter block
# (`E-023`) — where the vector table has to sit.
HANDOVER_ADDR = 0x6040_8000


def load_sibling(name: str):
    """Import a sibling script by file name (they are not a package)."""
    path = pathlib.Path(__file__).resolve().parent / name
    spec = importlib.util.spec_from_file_location(path.stem.replace("-", "_"), path)
    module = importlib.util.module_from_spec(spec)
    assert spec.loader is not None
    spec.loader.exec_module(module)
    return module


class Problem(Exception):
    """Something that must stop the write."""


def check_hash(path: pathlib.Path, expected: str | None) -> str:
    digest = hashlib.sha256(path.read_bytes()).hexdigest()
    if expected and digest != expected.lower():
        raise Problem(
            f"the image's sha256 is {digest}, not the expected {expected.lower()} — "
            "this is not the image that was built and checked"
        )
    return digest


def check_container(path: pathlib.Path) -> dict:
    """The loader's own rules, applied to this exact file."""
    make = load_sibling("make-boot-image.py")
    data = path.read_bytes()
    checks = make.loader_check(data)
    failed = [f"{name}: {detail}" for name, ok, detail in checks if not ok]
    if failed:
        raise Problem("the loader's own rules reject this image:\n    " + "\n    ".join(failed))
    fields = make.read_container_header(data)
    return fields


def check_layout(path: pathlib.Path) -> dict:
    """The kernel payload's stack pointer must be a board address.

    The container holds the flat kernel at the first page boundary, so the
    payload's head is the vector table and the trampoline's literal pool is
    read straight out of the file — the same check the build does, applied
    to the bytes that are about to be written.
    """
    make = load_sibling("make-boot-image.py")
    data = path.read_bytes()
    try:
        kernel = make.extract_kernel(data)
    except make.ContainerError as error:
        raise Problem(f"the container's kernel cannot be read: {error}") from error
    if len(kernel) < 0x50:
        raise Problem("the kernel payload is too short to hold a vector table")
    word, = struct.unpack_from("<I", kernel, 0x40)
    # `ldr sp, [pc, #imm]`: Rn = PC (0xF), Rd = SP (0xD).
    if (word & 0x0FFF0000) != 0x059F0000 or (word & 0x0000F000) != 0x0000D000:
        raise Problem(
            "the kernel's reset trampoline does not load the stack pointer with "
            "`ldr sp, [pc, #imm]` — the layout cannot be confirmed"
        )
    imm = word & 0xFFF
    pool = (0x40 + 8 + imm) & ~3
    stack_top, = struct.unpack_from("<I", kernel, pool)
    if not (RAM_BASE < stack_top <= RAM_TOP):
        raise Problem(
            f"the kernel's stack pointer is 0x{stack_top:08x}, outside the board's "
            f"System RAM [0x{RAM_BASE:08x}, 0x{RAM_TOP:08x}] — the board would "
            "stall on its first store, in silence (E-266)"
        )
    vector, = struct.unpack_from("<I", kernel, 0)
    if (vector & 0x0F000000) != 0x0A000000:
        raise Problem(
            f"the kernel's reset vector is 0x{vector:08x}, not a branch — the "
            "vector table is not at the head of the payload"
        )
    return {"stack_top": stack_top, "reset_target": HANDOVER_ADDR + 8 + ((vector & 0xFFFFFF) << 2)}


def check_backup(backup: pathlib.Path, sectors: int) -> pathlib.Path:
    """The rollback has to be on disk, and it has to cover the write."""
    if not backup.is_dir():
        raise Problem(f"the backup directory {backup} does not exist")
    candidates = sorted(backup.glob("*.bin"))
    if not candidates:
        raise Problem(f"the backup directory {backup} holds no .bin file")
    covering = [c for c in candidates if c.stat().st_size >= sectors * 512]
    if not covering:
        biggest = max(c.stat().st_size for c in candidates)
        raise Problem(
            f"no backup file in {backup} covers {sectors} sectors "
            f"({sectors * 512} bytes); the largest is {biggest} bytes"
        )
    return max(covering, key=lambda c: c.stat().st_size)


def loader_enumerated() -> str:
    """Is the board in loader mode right now? (reported, not fatal)"""
    try:
        import subprocess

        out = subprocess.run(
            ["system_profiler", "SPUSBDataType"], capture_output=True, text=True, timeout=20
        ).stdout
    except Exception:  # noqa: BLE001 - the report is best effort
        return "unknown (could not query the USB tree)"
    for needle in ("2207", "290a", "Rockchip"):
        if needle in out:
            return f"yes (found {needle!r} in the USB tree)"
    return "no (no 2207/290a/Rockchip in the USB tree)"


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--image", type=pathlib.Path, required=True,
                    help="the container to write (the ANDROID! image)")
    ap.add_argument("--backup", type=pathlib.Path,
                    help="the directory holding the pre-write backup")
    ap.add_argument("--expect-sha256", default=None,
                    help="the sha256 the image is supposed to have")
    args = ap.parse_args()

    print("board-write-preflight:")
    problems: list[str] = []

    if not args.image.is_file():
        print(f"  FAIL  image            {args.image} does not exist")
        return 1

    digest = ""
    try:
        digest = check_hash(args.image, args.expect_sha256)
        print(f"  PASS  image sha256     {digest}")
    except Problem as error:
        problems.append(str(error))
        print(f"  FAIL  image sha256     {error}")

    fields = {}
    try:
        fields = check_container(args.image)
        print(
            f"  PASS  loader's rules   magic, addresses, page size, SHA-1 — "
            f"kernel_size={fields['kernel_size']}"
        )
    except Problem as error:
        problems.append(str(error))
        print(f"  FAIL  loader's rules   {error}")

    layout = {}
    try:
        layout = check_layout(args.image)
        print(
            f"  PASS  kernel layout    stack=0x{layout['stack_top']:08x} "
            f"(inside System RAM), reset vector is a branch"
        )
    except Problem as error:
        problems.append(str(error))
        print(f"  FAIL  kernel layout    {error}")

    size = args.image.stat().st_size
    sectors = (size + 511) // 512
    first = BOOT_PARTITION_SECTOR
    last = first + sectors - 1
    print(f"  ----  write range      sectors {first:#x}..{last:#x} ({sectors} sectors, {size} bytes)")

    if args.backup:
        try:
            backup = check_backup(args.backup, sectors)
            print(f"  PASS  rollback         {backup} ({backup.stat().st_size} bytes)")
        except Problem as error:
            problems.append(str(error))
            print(f"  FAIL  rollback         {error}")
    else:
        print("  ----  rollback         no --backup given (the pre-write backup is mandatory)")

    print(f"  ----  loader mode      {loader_enumerated()}")

    if problems:
        print()
        print("board-write-preflight: FAILED — the write must not happen:")
        for problem in problems:
            print(f"  - {problem}")
        return 1

    print()
    print("board-write-preflight: OK — the write may go ahead (owner approval):")
    print("  write step:  docs/flashing/RECOVERY-PLAN.md, the section on the fifth")
    print("               write — the one-shot command is spelled out there. A")
    print("               script never carries the destructive verb (rule 19.1).")
    print(f"  rkflashtool r {first:#x} {sectors} > <readback.bin>")
    print("  python3 scripts/boot-readback-verify.py --image "
          f"{args.image} --readback <readback.bin>")
    return 0


if __name__ == "__main__":
    sys.exit(main())
