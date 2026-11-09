#!/usr/bin/env python3
"""Build (and inspect) the Android boot container the TB-176FL's loader boots.

The device's own `boot` partition holds one of these, and its header says
exactly where the loader puts things (`E-228`):

    offset  size  field
    0x00    8     magic "ANDROID!"
    0x08    4     kernel_size
    0x0c    4     kernel_addr      0x60408000  (= the parameter block's KERNEL_IMG)
    0x10    4     ramdisk_size
    0x14    4     ramdisk_addr     0x62000000  (= the cmdline's initrd= address)
    0x18    4     second_size
    0x1c    4     second_addr      0x60f00000
    0x20    4     tags_addr        0x60088000
    0x24    4     page_size        0x4000      (16 KiB)
    0x28    4     dt_size
    0x2c    4     unused
    0x30    16    name
    0x40    512   cmdline
    0x240   32    id
    0x260   1024  extra_cmdline

Everything is little-endian. The payload layout is: the header, then the
kernel at the first `page_size` boundary, then the ramdisk at the next one.
The factory kernel inside it is **raw ARM code** — no gzip, no uImage, no
zImage wrapper — which is exactly what this project's flat board image is.

This script only writes a file on the host. It never talks to the device.

Usage:
    scripts/make-boot-image.py --verify /tmp/ram-boot/boot-part.bin
    scripts/make-boot-image.py --kernel /tmp/ram-boot/tb176fl-kernel.bin \\
                               --out /tmp/ram-boot/our-boot.bin
    scripts/make-boot-image.py --kernel … --ramdisk boot-part.bin --out …

Exit codes: 0 = done, 2 = usage error, 3 = the input is not what it claims.
"""

from __future__ import annotations

import argparse
import pathlib
import struct
import sys

MAGIC = b"ANDROID!"

# The device's own values, read out of the factory container (E-228).
KERNEL_ADDR = 0x6040_8000
RAMDISK_ADDR = 0x6200_0000
SECOND_ADDR = 0x60F0_0000
TAGS_ADDR = 0x6008_8000
PAGE_SIZE = 0x4000

HEADER_SIZE = 0x40


class ContainerError(Exception):
    """The input is not the container it claims to be."""


def align_up(value: int, to: int) -> int:
    return (value + to - 1) // to * to


def read_container_header(data: bytes) -> dict[str, int]:
    if len(data) < HEADER_SIZE:
        raise ContainerError("the file is shorter than one header")
    if data[:8] != MAGIC:
        raise ContainerError(f"magic is {data[:8]!r}, not {MAGIC!r}")
    names = (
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
    )
    fields = dict(zip(names, struct.unpack_from("<10I", data, 0x08)))
    fields["name"] = data[0x30:0x40].split(b"\x00")[0].decode(errors="replace")
    fields["cmdline"] = data[0x40:0x240].split(b"\x00")[0].decode(errors="replace")
    return fields


def build_header(
    kernel_size: int,
    ramdisk_size: int,
    page_size: int,
    name: str,
    cmdline: str,
) -> bytes:
    header = bytearray(HEADER_SIZE + 512 + 32 + 1024)
    header[0x00:0x08] = MAGIC
    struct.pack_into(
        "<10I",
        header,
        0x08,
        kernel_size,
        KERNEL_ADDR,
        ramdisk_size,
        RAMDISK_ADDR,
        0,  # second_size
        SECOND_ADDR,
        TAGS_ADDR,
        page_size,
        0,  # dt_size
        0,  # unused
    )
    header[0x30:0x30 + 16] = name.encode()[:15]
    header[0x40:0x40 + 512] = cmdline.encode()[:511]
    return bytes(header)


def extract_ramdisk(container: bytes) -> bytes:
    """The ramdisk payload of an existing container, gzip-compressed as it is."""
    fields = read_container_header(container)
    size = fields["ramdisk_size"]
    if size == 0:
        return b""
    page = fields["page_size"]
    start = align_up(HEADER_SIZE + fields["kernel_size"], page)
    end = start + size
    if end > len(container):
        raise ContainerError(
            f"the container is {len(container)} bytes, but its ramdisk ends at {end}"
        )
    return container[start:end]


def main() -> int:
    parser = argparse.ArgumentParser(
        description="Build or inspect the Android boot container the loader boots.",
    )
    parser.add_argument("--kernel", help="the flat kernel image to wrap")
    parser.add_argument("--ramdisk", help="a container to take the ramdisk from")
    parser.add_argument("--out", help="where to write the container")
    parser.add_argument("--verify", help="read a container and print its header")
    parser.add_argument("--name", default="tb176fl", help="the container's name field")
    parser.add_argument(
        "--cmdline",
        default="console=ttyS1,115200n8n androidboot.console=ttyS1",
        help="the container's command line",
    )
    args = parser.parse_args()

    if args.verify:
        try:
            data = pathlib.Path(args.verify).read_bytes()
            fields = read_container_header(data)
        except (OSError, ContainerError) as error:
            print(f"make-boot-image: error: {error}", file=sys.stderr)
            return 3
        print(f"file: {args.verify} ({len(data)} bytes)")
        for key in (
            "kernel_size",
            "kernel_addr",
            "ramdisk_size",
            "ramdisk_addr",
            "second_size",
            "second_addr",
            "tags_addr",
            "page_size",
            "dt_size",
        ):
            print(f"  {key:<13} = {fields[key]:#010x} ({fields[key]})")
        print(f"  name          = {fields['name']!r}")
        print(f"  cmdline       = {fields['cmdline']!r}")
        page = fields["page_size"]
        kernel_at = align_up(HEADER_SIZE, page)
        print(f"  kernel at     = {kernel_at:#x}")
        print(f"  ramdisk at    = {align_up(kernel_at + fields['kernel_size'], page):#x}")
        return 0

    if not args.kernel or not args.out:
        print(
            "make-boot-image: error: --kernel and --out are required (or --verify)",
            file=sys.stderr,
        )
        return 2

    kernel = pathlib.Path(args.kernel).read_bytes()
    ramdisk = b""
    if args.ramdisk:
        try:
            ramdisk = extract_ramdisk(pathlib.Path(args.ramdisk).read_bytes())
        except (OSError, ContainerError) as error:
            print(f"make-boot-image: error: {error}", file=sys.stderr)
            return 3

    header = build_header(len(kernel), len(ramdisk), PAGE_SIZE, args.name, args.cmdline)
    image = bytearray(header)
    image += b"\x00" * (align_up(len(image), PAGE_SIZE) - len(image))
    image += kernel
    image += b"\x00" * (align_up(len(image), PAGE_SIZE) - len(image))
    image += ramdisk
    image += b"\x00" * (align_up(len(image), PAGE_SIZE) - len(image))

    out = pathlib.Path(args.out)
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_bytes(bytes(image))

    print(f"wrote {out} ({len(image)} bytes)")
    fields = read_container_header(bytes(image))
    print(f"  kernel_size  = {fields['kernel_size']} ({fields['kernel_size']:#x})")
    print(f"  kernel_addr  = {fields['kernel_addr']:#x}")
    print(f"  ramdisk_size = {fields['ramdisk_size']}")
    print(f"  ramdisk_addr = {fields['ramdisk_addr']:#x}")
    print(f"  page_size    = {fields['page_size']:#x}")
    print(f"  kernel at    = {align_up(HEADER_SIZE, PAGE_SIZE):#x}")
    print(
        "  ramdisk at   = "
        f"{align_up(align_up(HEADER_SIZE, PAGE_SIZE) + len(kernel), PAGE_SIZE):#x}"
    )
    print(
        "\nThis file is NOT on the device. Writing it is a separate, "
        "owner-approved step (docs/flashing/RECOVERY-PLAN.md)."
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
