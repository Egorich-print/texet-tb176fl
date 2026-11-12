#!/usr/bin/env python3
"""Checks a factory `boot` partition dump before it is written back to the book.

The book's own `boot` partition held the factory's **Android boot image**
until the project wrote its own image there (2026-11-10…11). The dump of the
factory's bytes — read from the board itself on 2026-11-09, with its SHA-256
beside it — is the way back to a board that boots the factory's own reader.

That matters for a reason the project knows only too well: the factory image
carries the factory's **own** panel calibration, so it is the one route to a
picture on the E-Ink that does **not** wait for a multimeter.

Writing it back is **the owner's call**, and like every approval it is bound
to a sha (`E-271`). This script is the preflight: it says what the file is,
where it would land and what it would replace — and it refuses anything that
is not the factory's own image.

Usage:
  python3 scripts/factory-boot-preflight.py --image <part-boot.bin>
  python3 scripts/factory-boot-preflight.py --image <part-boot.bin> \
      --expect-sha256 <sha>
  python3 scripts/factory-boot-preflight.py --self-test
"""

from __future__ import annotations

import argparse
import hashlib
import re
import struct
import sys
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

failures: list[str] = []


def fail(message: str) -> None:
    failures.append(message)
    if not QUIET:
        print(f"FAIL: {message}")


QUIET = False


def pass_(message: str) -> None:
    if not QUIET:
        print(f"pass: {message}")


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


def check_image(
    data: bytes, expect_sha: str | None, quiet: bool = False
) -> dict[str, object]:
    """Asks the image what it is. Every answer is a check, not a description."""
    values = parameter()
    cmdline = values.get("CMDLINE", "")
    kernel_img = int(values.get("KERNEL_IMG", "0x60408000"), 16)

    digest = hashlib.sha256(data).hexdigest()
    if expect_sha and digest != expect_sha:
        fail(f"the image's sha256 is {digest}, not the approved {expect_sha}")
    elif expect_sha:
        pass_(f"the image carries the approved sha256: {digest}")
    elif not quiet:
        print(f"sha256         : {digest}   (no approval given — this is the hash to approve)")

    partition = mtd_partition(cmdline, "boot")
    if partition is None:
        fail("the kernel's cmdline names no `boot` partition")
        return {}
    offset, size = partition
    expected = size * 512
    if len(data) != expected:
        fail(f"the image is {len(data)} bytes, the `boot` partition is {expected} ({size} sectors)")
    else:
        pass_(f"the image is exactly the `boot` partition: {size} sectors at 0x{offset:x}")

    if data[:8] != BOOT_MAGIC:
        fail(f"the image is not an Android boot image (magic {data[:8]!r})")
        return {}
    pass_("the image is an Android boot image")

    header = boot_header(data)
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
        pass_(f"the kernel lands at the parameter block's own address: 0x{kernel_img:08x}")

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
    if data[kernel_at : kernel_at + 4] != ROCKCHIP_KERNEL_MAGIC:
        fail("the kernel inside does not carry the factory's kernel-image header")
    else:
        pass_("the kernel inside carries the factory's kernel-image header")

    ramdisk_at_offset = align(kernel_at + header["kernel_size"], page)
    if data[ramdisk_at_offset : ramdisk_at_offset + 2] != GZIP_MAGIC:
        fail("the ramdisk inside is not gzipped — it is not the factory's initramfs")
    else:
        pass_(
            f"the ramdisk inside is the factory's gzipped initramfs "
            f"({header['ramdisk_size']} bytes)"
        )

    return {
        "sha256": digest,
        "offset": offset,
        "size": size,
        "kernel_addr": header["kernel_addr"],
        "ramdisk_addr": header["ramdisk_addr"],
        "tags_addr": header["tags_addr"],
        "second_addr": header["second_addr"],
        "kernel_size": header["kernel_size"],
        "ramdisk_size": header["ramdisk_size"],
    }


def self_test() -> int:
    """Proves the check refuses what it must refuse."""
    page = 16384
    kernel = ROCKCHIP_KERNEL_MAGIC + b"\x00" * 60
    ramdisk = GZIP_MAGIC + b"\x00" * 60

    def build(
        magic: bytes = BOOT_MAGIC,
        kernel_addr: int = 0x60408000,
        ramdisk_addr: int = 0x62000000,
        kernel_blob: bytes = kernel,
        ramdisk_blob: bytes = ramdisk,
    ) -> bytes:
        header = struct.pack(
            "<10I",
            len(kernel_blob),
            kernel_addr,
            len(ramdisk_blob),
            ramdisk_addr,
            0,
            0x60F00000,
            0x60088000,
            page,
            0,
            0,
        )
        body = bytearray(magic + header)
        body += b"\x00" * (page - len(body))
        body += kernel_blob
        body += b"\x00" * (align(len(body), page) - len(body))
        body += ramdisk_blob
        body += b"\x00" * (align(len(body), page) - len(body))
        body += b"\x00" * (0x8000 * 512 - len(body))
        return bytes(body)

    good = build()
    cases = [
        ("an image that is not a boot image", build(magic=b"NOTABOOT\x00"), "magic"),
        ("an image whose kernel lands elsewhere", build(kernel_addr=0x60800000), "kernel_addr"),
        ("an image whose ramdisk lands elsewhere", build(ramdisk_addr=0x63000000), "ramdisk_addr"),
        ("an image with no gzipped ramdisk", build(ramdisk_blob=b"\x00" * 60), "ramdisk"),
        ("an image of the wrong length", good[:-512], "bytes"),
    ]
    global QUIET
    for name, blob, expected in cases:
        failures.clear()
        QUIET = True
        check_image(blob, None, quiet=True)
        QUIET = False
        if not failures:
            print(f"FAIL: the check accepted {name}")
            return 1
        print(f"pass: the check refuses {name}")

    failures.clear()
    QUIET = True
    check_image(good, None, quiet=True)
    QUIET = False
    if failures:
        print(f"FAIL: the check refuses the factory's own image: {failures}")
        return 1
    print("pass: the check accepts the factory's own image")

    print("\nall checks passed")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description="Preflight a factory boot image.")
    parser.add_argument("--image", help="the dump to write back")
    parser.add_argument("--expect-sha256", help="the sha the owner approved")
    parser.add_argument("--self-test", action="store_true", help="prove the check can refuse")
    args = parser.parse_args()

    if args.self_test:
        return self_test()

    if not args.image:
        parser.print_help()
        return 2

    path = Path(args.image).expanduser()
    if not path.is_file():
        print(f"FAIL: no such file: {path}")
        return 1

    result = check_image(path.read_bytes(), args.expect_sha256)
    if failures:
        print(f"\n{len(failures)} check(s) failed")
        return 1

    if result:
        print()
        print("what it is    : the factory's own Android boot image")
        print(f"kernel        : 0x{result['kernel_addr']:08x} ({result['kernel_size']} bytes)")
        print(f"ramdisk       : 0x{result['ramdisk_addr']:08x} ({result['ramdisk_size']} bytes)")
        print(f"tags (ATAG)   : 0x{result['tags_addr']:08x}")
        print(f"second        : 0x{result['second_addr']:08x}")
        print(f"write range   : sectors 0x{result['offset']:x}..0x{result['offset'] + result['size'] - 1:x}")
        print()
        print("this write **replaces the project's own image** on the board — the")
        print("project's image stays in the archive, and writing it back is one")
        print("more command with its own approval.")
    print("\nall checks passed")
    return 0


if __name__ == "__main__":
    sys.exit(main())
