#!/usr/bin/env python3
"""Preflights the write that puts the factory's own image back on the board.

The book's `boot` partition held the factory's **Android boot image** until
the project wrote its own container there (2026-11-09…11). The factory's
bytes were read from the board on 2026-11-09 and that dump is still on this
machine (`E-338`) — so the way back to the factory's own reader is a file,
not a hope, and it is the one route to a picture on the E-Ink that does
**not** wait for a multimeter.

Only the **first `0x60000` bytes** of that partition were ever destroyed: the
project's containers were 768 sectors long and the loader writes them from
the partition's first sector. Everything after that — the tail of the
factory's kernel and its whole ramdisk — is still on the board. So the write
that restores the book is a **prefix**: the factory's own first 24 blocks of
16 KiB.

This script is the preflight, and it asks four questions:

1. is the payload a **byte-exact prefix** of the factory's partition?
2. is its length a whole number of the loader's **16 KiB blocks**? A partial
   last block would keep the previous tail of that block (`E-236`).
3. does it **cover** everything that differs from the factory right now? The
   board's current bytes are the witness, so the destroyed region is
   **measured**, not assumed.
4. will the **loader accept the result**? The reconstructed container — the
   payload over the board's own bytes — is put through the loader's own ten
   rules (`scripts/make-boot-image.py`), including the **SHA-1** the loader
   computes over the kernel, the ramdisk and the header's eleven words and
   compares with the image's own `id` (`E-235`). If that digest does not
   match, the loader prints `SHA ERROR!` and refuses to boot.

The write itself is **the owner's** — the project never puts `w` into a
script (`AGENTS.md`, rule 19.1) — and the approval is bound to a sha
(`E-271`), so the payload's hash is printed and can be compared.

Usage:
  python3 scripts/factory-boot-preflight.py --dump <part-boot.bin> \\
      --image <payload.bin> [--readback <what the board holds now>] \\
      [--expect-sha256 <sha>]
  python3 scripts/factory-boot-preflight.py --self-test
"""

from __future__ import annotations

import argparse
import contextlib
import hashlib
import importlib.util
import io
import re
import struct
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
PARAMETER = ROOT / "research/factory-firmware/extracted/parameter.txt"

#: The Android boot image's magic (`ANDROID!`).
BOOT_MAGIC = b"ANDROID!"

#: The Rockchip kernel-image header the factory's kernel starts with.
#:
#: Measured from the dump on 2026-11-09 (`E-338`). **What the magic means is
#: UNKNOWN** — only that the factory's kernel carries it and that the loader
#: has always taken it.
ROCKCHIP_KERNEL_MAGIC = bytes.fromhex("d3f021e3")

#: The gzip magic — the factory's ramdisk is a gzipped cpio.
GZIP_MAGIC = bytes.fromhex("1f8b")

#: The loader's write granularity: 16 KiB blocks (`E-226`, `E-236`).
BLOCK = 0x4000

failures: list[str] = []
QUIET = False


def fail(message: str) -> None:
    failures.append(message)
    if not QUIET:
        print(f"FAIL: {message}")


def pass_(message: str) -> None:
    if not QUIET:
        print(f"pass: {message}")


def load_loader_rules():
    """The project's own implementation of the loader's ten rules.

    `make-boot-image.py` is a script with a dash in its name, so it is loaded
    by path. The rules are the loader's, not ours — they were read out of the
    loader's own code and confirmed against the factory's container (`E-235`).
    """
    path = ROOT / "scripts" / "make-boot-image.py"
    spec = importlib.util.spec_from_file_location("make_boot_image", path)
    if spec is None or spec.loader is None:  # pragma: no cover - a broken tree
        raise RuntimeError(f"cannot load the loader's rules: {path}")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def parameter() -> dict[str, str]:
    """The board's own parameter block, as the project extracted it."""
    values: dict[str, str] = {}
    if not PARAMETER.is_file():
        return values
    for line in PARAMETER.read_text(encoding="utf-8").splitlines():
        line = line.strip()
        if not line or line.startswith("#") or "=" not in line:
            continue
        key, _, value = line.partition("=")
        values[key.strip()] = value.strip()
    return values


def mtd_partition(cmdline: str, name: str) -> tuple[int, int] | None:
    """The partition's (offset, size) in sectors, out of the kernel's cmdline."""
    match = re.search(r"mtdparts=[^ ]+", cmdline)
    if not match:
        return None
    for part in match.group(0).split(":", 1)[-1].split(","):
        fields = re.findall(r"0x([0-9a-fA-F]+)@0x([0-9a-fA-F]+)\(([^)]+)\)", part)
        if not fields:
            continue
        size, offset, part_name = fields[0]
        if part_name == name:
            return int(offset, 16), int(size, 16)
    return None


def initrd_address(cmdline: str) -> int | None:
    """The address the kernel's cmdline gives the ramdisk."""
    match = re.search(r"initrd=(0x[0-9a-fA-F]+)", cmdline)
    return int(match.group(1), 16) if match else None


def boot_header(data: bytes) -> dict[str, int]:
    """The Android boot image's header fields."""
    fields = struct.unpack_from("<10I", data, 8)
    names = [
        "kernel_size",
        "kernel_addr",
        "ramdisk_size",
        "ramdisk_addr",
        "second_size",
        "second_addr",
        "tags_addr",
        "page_size",
        "dt_size",
        "unused",
    ]
    return dict(zip(names, fields))


def align(value: int, page: int) -> int:
    return (value + page - 1) // page * page


def differing_sectors(readback: bytes, dump: bytes) -> list[int]:
    """The sectors where the board's bytes differ from the factory's."""
    limit = min(len(readback), len(dump))
    sectors: list[int] = []
    for offset in range(0, limit - 511, 512):
        if readback[offset : offset + 512] != dump[offset : offset + 512]:
            sectors.append(offset // 512)
    return sectors


def check_payload_is_prefix(payload: bytes, dump: bytes) -> None:
    """The payload must be the factory's own bytes, from the start."""
    if len(payload) > len(dump):
        fail(f"the payload ({len(payload)} B) is longer than the factory's partition")
        return
    if payload != dump[: len(payload)]:
        first = next(
            (i for i in range(len(payload)) if payload[i] != dump[i]),
            len(payload),
        )
        fail(
            f"the payload is not the factory's own bytes: it differs at byte "
            f"0x{first:x}"
        )
        return
    pass_(
        f"the payload is the factory's own bytes ({len(payload)} B, from the start)"
    )


def check_block_alignment(payload: bytes) -> None:
    """A partial last block would keep the previous tail of that block."""
    if len(payload) % BLOCK:
        fail(
            f"the payload is {len(payload)} B — not a whole number of the loader's "
            f"16 KiB blocks ({len(payload) % BLOCK} B over); the last block would "
            "keep the board's previous bytes"
        )
        return
    if len(payload) % 512:
        fail("the payload is not a whole number of 512-byte sectors")
        return
    pass_(
        f"the payload is a whole number of 16 KiB blocks ({len(payload) // BLOCK})"
    )


def check_dump(dump: bytes) -> dict[str, int]:
    """The factory's own image, asked what it is."""
    values = parameter()
    cmdline = values.get("CMDLINE", "")
    kernel_img = int(values.get("KERNEL_IMG", "0x60408000"), 16)

    if dump[:8] != BOOT_MAGIC:
        fail(f"the factory's dump is not an Android boot image (magic {dump[:8]!r})")
        return {}
    pass_("the factory's dump is an Android boot image")

    header = boot_header(dump)
    page = header["page_size"]
    if page < 2048 or page & (page - 1):
        fail(f"the header's page size is {page}, which is not a usable page")
        return {}
    pass_(f"the header's page size is {page}")

    if header["kernel_addr"] != kernel_img:
        fail(
            f"the header puts the kernel at 0x{header['kernel_addr']:08x}, the "
            f"parameter block says 0x{kernel_img:08x}"
        )
    else:
        pass_(
            f"the kernel lands at the parameter block's own address: 0x{kernel_img:08x}"
        )

    ramdisk_at = initrd_address(cmdline)
    if ramdisk_at is None:
        fail("the kernel's cmdline names no initrd")
    elif header["ramdisk_addr"] != ramdisk_at:
        fail(
            f"the header puts the ramdisk at 0x{header['ramdisk_addr']:08x}, the "
            f"cmdline says 0x{ramdisk_at:08x}"
        )
    else:
        pass_(f"the ramdisk lands where the cmdline expects it: 0x{ramdisk_at:08x}")

    kernel_at = page
    if dump[kernel_at : kernel_at + 4] != ROCKCHIP_KERNEL_MAGIC:
        fail("the kernel inside does not carry the factory's kernel-image header")
    else:
        pass_("the kernel inside carries the factory's kernel-image header")

    ramdisk_at_offset = align(kernel_at + header["kernel_size"], page)
    if dump[ramdisk_at_offset : ramdisk_at_offset + 2] != GZIP_MAGIC:
        fail("the ramdisk inside is not gzipped — it is not the factory's initramfs")
    else:
        pass_(
            f"the ramdisk inside is the factory's gzipped initramfs "
            f"({header['ramdisk_size']} bytes)"
        )
    return header


def check_coverage(payload: bytes, readback: bytes, dump: bytes) -> None:
    """The payload must cover everything the board lost."""
    sectors = differing_sectors(readback, dump)
    if not sectors:
        pass_("the board's bytes are already the factory's — nothing to restore")
        return
    first, last = sectors[0], sectors[-1]
    covered = len(payload) // 512
    if last >= covered:
        fail(
            f"the board differs from the factory in sectors {first}..{last} "
            f"({last + 1} sectors), and the payload covers only {covered} — the "
            "restore would leave a hole"
        )
        return
    pass_(
        f"the payload covers the board's difference: sectors {first}..{last} "
        f"({last + 1} of them), the payload covers {covered}"
    )


def check_loader_accepts(payload: bytes, readback: bytes) -> None:
    """The loader's own ten rules, on the container the board would hold."""
    rules = load_loader_rules()
    reconstructed = bytearray(readback)
    reconstructed[: len(payload)] = payload
    container = bytes(reconstructed)
    try:
        results = rules.loader_check(container)
    except Exception as error:  # pragma: no cover - a malformed container
        fail(f"the reconstructed container could not be read: {error}")
        return
    failed = [name for name, ok, _ in results if not ok]
    if failed:
        fail("the loader would refuse the result: " + ", ".join(failed))
        return
    pass_(f"the loader's own {len(results)} rules accept the result")


def build_container(folder: Path, kernel: bytes, out: Path) -> int:
    """Build a container with the project's own builder.

    The builder takes the ramdisk out of a **container**, so the synthetic
    one here has none — the loader's rules are the same either way, and the
    project's own sixteen images carried an empty ramdisk too.
    """
    kernel_path = folder / "kernel.bin"
    kernel_path.write_bytes(kernel)
    done = subprocess.run(
        [
            sys.executable,
            str(ROOT / "scripts" / "make-boot-image.py"),
            "--kernel",
            str(kernel_path),
            "--out",
            str(out),
        ],
        capture_output=True,
        text=True,
        check=False,
    )
    if done.returncode != 0:
        print(done.stdout)
        print(done.stderr)
    return done.returncode


def self_test() -> int:
    """Proves the check refuses what it must refuse."""
    global QUIET
    rules = load_loader_rules()

    with tempfile.TemporaryDirectory() as scratch:
        folder = Path(scratch)
        kernel = ROCKCHIP_KERNEL_MAGIC + b"\x11" * 500_000
        container_path = folder / "factory.bin"
        if build_container(folder, kernel, container_path) != 0:
            print("FAIL: the project's own builder could not make a container")
            return 1
        container = container_path.read_bytes()

        payload = container[: 24 * BLOCK]
        hollowed = bytearray(container)
        for offset in range(8 * BLOCK, 16 * BLOCK):
            hollowed[offset] = 0x99

        cases: list[tuple[str, bytes, bytes]] = [
            ("a payload that is not the factory's bytes", b"\x00" * len(payload), container),
            ("a payload that ends inside a block", payload[:-1], container),
            ("a payload that leaves a hole", payload[: 8 * BLOCK], bytes(hollowed)),
        ]
        for name, blob, readback in cases:
            failures.clear()
            QUIET = True
            check_payload_is_prefix(blob, container)
            check_block_alignment(blob)
            check_coverage(blob, readback, container)
            QUIET = False
            if not failures:
                print(f"FAIL: the check accepted {name}")
                return 1
            print(f"pass: the check refuses {name}")

        failures.clear()
        QUIET = True
        check_payload_is_prefix(payload, container)
        check_block_alignment(payload)
        check_coverage(payload, container, container)
        QUIET = False
        if failures:
            print(f"FAIL: the check refuses the factory's own prefix: {failures}")
            return 1
        print("pass: the check accepts the factory's own prefix")

        # The loader's rules must bite: a corrupted kernel must be caught.
        failures.clear()
        QUIET = True
        broken = bytearray(container)
        # The digest covers the kernel, the ramdisk and the header — not the
        # container's padding. So the corruption goes into the **kernel**.
        kernel_at = align(1632, 16384)
        broken[kernel_at : kernel_at + 16] = b"\x00" * 16
        try:
            caught = not all(ok for _, ok, _ in rules.loader_check(bytes(broken)))
        except Exception:
            caught = True
        QUIET = False
        if not caught:
            print("FAIL: the loader's rules accept a corrupted container")
            return 1
        print("pass: the loader's rules catch a corrupted container")

        # The **command** must refuse a run without the board's current bytes.
        # A preflight that answers three of its four questions and then prints
        # "all checks passed" is a claim that reads like a measurement and is
        # not one - an audit of 2026-11-12 found exactly that shape here.
        argv = sys.argv
        sys.argv = [
            "factory-boot-preflight.py",
            "--dump",
            str(container_path),
            "--image",
            str(container_path),
        ]
        captured = io.StringIO()
        try:
            with contextlib.redirect_stdout(captured):
                code = main()
        finally:
            sys.argv = argv
        if code == 0:
            print("FAIL: the preflight passed without the board's current bytes")
            return 1
        for line in captured.getvalue().splitlines():
            print(f"    (refused, as it must be: {line})")
        print("pass: the preflight refuses to pass without the board's current bytes")

    print("\nall checks passed")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description="Preflight the factory restore.")
    parser.add_argument("--dump", help="the factory's own partition (the reference)")
    parser.add_argument("--image", help="the payload that would be written")
    parser.add_argument("--readback", help="what the board holds right now")
    parser.add_argument("--expect-sha256", help="the sha the owner approved")
    parser.add_argument(
        "--self-test", action="store_true", help="prove the check can refuse"
    )
    args = parser.parse_args()

    if args.self_test:
        return self_test()

    if not args.dump or not args.image:
        parser.print_help()
        return 2

    if not args.readback:
        # The coverage question - "does the payload cover every sector where
        # the board differs from the factory?" - cannot be answered without
        # the board's current bytes. An audit (2026-11-12) found that the
        # preflight used to answer it with *silence* when no read-back was
        # given: it printed "all checks passed" having asked three of its four
        # questions. That is exactly the shape of a claim that reads like a
        # measurement and is not one, so the read-back is now **required**.
        print(
            "FAIL: --readback is required: the payload has to be checked against "
            "the board's CURRENT bytes (read the partition first: "
            "`rkflashtool r 0x8000 11776 > boot-now.bin`). Without it the "
            "question 'does the payload cover every sector where the board "
            "differs from the factory?' has no answer - and that question is "
            "the one the write depends on."
        )
        return 1

    dump_path = Path(args.dump).expanduser()
    image_path = Path(args.image).expanduser()
    for path, what in ((dump_path, "the factory's dump"), (image_path, "the payload")):
        if not path.is_file():
            print(f"FAIL: no such file — {what}: {path}")
            return 1

    dump = dump_path.read_bytes()
    payload = image_path.read_bytes()

    digest = hashlib.sha256(payload).hexdigest()
    if args.expect_sha256 and digest != args.expect_sha256:
        fail(f"the payload's sha256 is {digest}, not the approved {args.expect_sha256}")
    elif args.expect_sha256:
        pass_(f"the payload carries the approved sha256: {digest}")
    else:
        print(f"payload sha256: {digest}   (this is the hash to approve)")

    check_payload_is_prefix(payload, dump)
    check_block_alignment(payload)
    header = check_dump(dump)

    if args.readback:
        readback_path = Path(args.readback).expanduser()
        if not readback_path.is_file():
            print(f"FAIL: no such file — the board's current bytes: {readback_path}")
            return 1
        readback = readback_path.read_bytes()
        check_coverage(payload, readback, dump)
        check_loader_accepts(payload, readback)

    if failures:
        print(f"\n{len(failures)} check(s) failed")
        return 1

    if header:
        partition = mtd_partition(parameter().get("CMDLINE", ""), "boot")
        print()
        print("what it is    : the factory's own Android boot image, byte for byte")
        print(
            f"payload       : {len(payload)} B = {len(payload) // 512} sectors"
            f" = {len(payload) // BLOCK} blocks of 16 KiB"
        )
        print(f"kernel        : 0x{header['kernel_addr']:08x} ({header['kernel_size']} bytes)")
        print(
            f"ramdisk       : 0x{header['ramdisk_addr']:08x} ({header['ramdisk_size']} bytes)"
        )
        if partition:
            offset, size = partition
            print(
                f"write range   : sectors 0x{offset:x}.."
                f"0x{offset + len(payload) // 512 - 1:x} of 0x{offset:x}..0x{offset + size - 1:x}"
            )
        print()
        print("the write itself is the owner's verb; the approval is bound to the")
        print("payload's sha256 above.")
    print("\nall checks passed")
    return 0


if __name__ == "__main__":
    sys.exit(main())
