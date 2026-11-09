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
import hashlib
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

# The magics the loader accepts at the start of a partition (E-230).
ACCEPTED_MAGIC = (b"ANDROID!", b"KRNL", b"2908", b"2906")

# The address window the loader allows for kernel_addr and ramdisk_addr:
# [0x60000000, 0x60e00000) and [0x61000000, 0xa0000000) — a 2 MiB hole at
# 0x60e00000 (E-231).
ADDRESS_WINDOW = (0x6000_0000, 0x60E0_0000, 0x6100_0000, 0xA000_0000)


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


def payload_offsets(kernel_size: int, page_size: int) -> tuple[int, int]:
    """Where the kernel and the ramdisk sit inside the container.

    The loader starts the payload **one page** into the partition
    (`part + 0x20` sectors = 16 KiB) and rounds every payload size up to a
    whole page — the ramdisk starts after the kernel's *pages*, not after
    the kernel's bytes (E-230). For the factory image: the kernel at
    `0x4000`, 326 pages, the ramdisk at `0x51c000`.
    """
    kernel_at = align_up(HEADER_SIZE, page_size)
    ramdisk_at = kernel_at + align_up(kernel_size, page_size)
    return kernel_at, ramdisk_at


def extract_ramdisk(container: bytes) -> bytes:
    """The ramdisk payload of an existing container, gzip-compressed as it is."""
    fields = read_container_header(container)
    size = fields["ramdisk_size"]
    if size == 0:
        return b""
    page = fields["page_size"]
    _, start = payload_offsets(fields["kernel_size"], page)
    end = start + size
    if end > len(container):
        raise ContainerError(
            f"the container is {len(container)} bytes, but its ramdisk ends at {end}"
        )
    return container[start:end]


def extract_kernel(container: bytes) -> bytes:
    """The kernel payload of an existing container — raw code, no wrapper."""
    fields = read_container_header(container)
    size = fields["kernel_size"]
    page = fields["page_size"]
    start = align_up(HEADER_SIZE, page)
    if start + size > len(container):
        raise ContainerError(
            f"the container is {len(container)} bytes, but its kernel ends at {start + size}"
        )
    return container[start : start + size]


def loader_digest(header: bytes, kernel: bytes, ramdisk: bytes) -> bytes:
    """The SHA-1 the loader computes over an image, reproduced bit-exactly.

    The loader hashes the **image bytes**, not the size words the stock
    Android recipe hashes — and it hashes the header from `dt_size` up to the
    `id` field, so the digest covers the name and the command line too:

        SHA1( kernel || u32le(kernel_size)
            || ramdisk || u32le(ramdisk_size)
            || u32le(second_size) || u32le(tags_addr) || u32le(page_size)
            || header[0x28..0x240] )

    and compares it with `id[0..20]` at offset 0x240 (E-230). The recipe was
    verified against the factory image: recomputing it reproduces the stored
    `id` byte for byte.
    """
    fields = read_container_header(header)
    digest = hashlib.sha1()
    digest.update(kernel)
    digest.update(struct.pack("<I", fields["kernel_size"]))
    digest.update(ramdisk)
    digest.update(struct.pack("<I", fields["ramdisk_size"]))
    digest.update(struct.pack("<I", fields["second_size"]))
    digest.update(struct.pack("<I", fields["tags_addr"]))
    digest.update(struct.pack("<I", fields["page_size"]))
    digest.update(header[0x28:0x240])
    return digest.digest()


def loader_check(container: bytes) -> list[tuple[str, bool, str]]:
    """Check a container against the loader's own rules, one line per rule.

    The rules are the loader's, not ours (E-230, E-231, E-232):

    * the magic must be one it accepts;
    * `kernel_addr` and `ramdisk_addr` must lie in the window the loader
      allows — `[0x60000000,0x60e00000) ∪ [0x61000000,0xa0000000)`, with a
      2 MiB hole at `0x60e00000`;
    * the page size is 16 KiB, and the loader places the kernel one page in
      and the ramdisk after the kernel's *pages*;
    * the SHA-1 in `id[0..20]` must match the image's own bytes, and the
      twelve bytes after the digest must be zero — the loader compares 32
      bytes;
    * the kernel must have a size at all.
    """
    checks: list[tuple[str, bool, str]] = []
    try:
        fields = read_container_header(container)
    except ContainerError as error:
        # A header that cannot even be read is the first rule failing.
        return [("the container header can be read", False, str(error))]
    checks.append(("magic is one the loader accepts", container[:8] in ACCEPTED_MAGIC, container[:8].decode(errors="replace")))

    for name in ("kernel_addr", "ramdisk_addr"):
        value = fields[name]
        ok = ADDRESS_WINDOW[0] <= value < ADDRESS_WINDOW[1] or ADDRESS_WINDOW[2] <= value < ADDRESS_WINDOW[3]
        checks.append((f"{name} is in the loader's window", ok, f"{value:#010x}"))

    checks.append(("page_size is 16 KiB", fields["page_size"] == PAGE_SIZE, f"{fields['page_size']:#x}"))
    checks.append(("kernel_size is not zero", fields["kernel_size"] > 0, str(fields["kernel_size"])))

    page = fields["page_size"]
    kernel_at, ramdisk_at = payload_offsets(fields["kernel_size"], page)
    checks.append(("the kernel sits one page in", kernel_at == PAGE_SIZE, f"{kernel_at:#x}"))
    if fields["ramdisk_size"]:
        checks.append(
            (
                "the ramdisk follows the kernel's pages",
                container[ramdisk_at : ramdisk_at + 2] == b"\x1f\x8b",
                f"{ramdisk_at:#x}",
            )
        )

    kernel = extract_kernel(container)
    ramdisk = extract_ramdisk(container)
    header = container[:HEADER_SIZE + 512 + 32 + 1024]
    recomputed = loader_digest(header, kernel, ramdisk)
    stored = container[0x240:0x254]
    checks.append(("the SHA-1 matches the image's bytes", recomputed == stored, stored.hex()))
    checks.append(
        ("the twelve bytes after the digest are zero", container[0x254:0x260] == b"\x00" * 12, "")
    )
    return checks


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
        kernel_at, ramdisk_at = payload_offsets(fields["kernel_size"], page)
        print(f"  kernel at     = {kernel_at:#x}")
        print(f"  ramdisk at    = {ramdisk_at:#x}")
        # The loader's own check: a SHA-1 over the image, compared with id.
        try:
            kernel = extract_kernel(data)
            ramdisk = extract_ramdisk(data)
            recomputed = loader_digest(data[:HEADER_SIZE + 512 + 32 + 1024], kernel, ramdisk)
        except ContainerError as error:
            print(f"  id            = cannot check ({error})")
            return 0
        stored = data[0x240:0x254]
        print(f"  id[0:20]      = {stored.hex()}")
        print(f"  recomputed    = {recomputed.hex()}")
        print(f"  id matches    = {recomputed == stored}")
        print("\nloader check:")
        checks = loader_check(data)
        for name, ok, detail in checks:
            print(f"  [{'PASS' if ok else 'FAIL'}] {name}" + (f" ({detail})" if detail else ""))
        return 0 if all(ok for _, ok, _ in checks) else 1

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

    header = bytearray(
        build_header(len(kernel), len(ramdisk), PAGE_SIZE, args.name, args.cmdline)
    )
    # The loader compares a SHA-1 over the image with the id field; a
    # container whose id does not match is not the image it says it is.
    digest = loader_digest(bytes(header), kernel, ramdisk)
    header[0x240:0x254] = digest

    image = bytearray(header)
    kernel_at, ramdisk_at = payload_offsets(len(kernel), PAGE_SIZE)
    image += b"\x00" * (kernel_at - len(image))
    image += kernel
    image += b"\x00" * (ramdisk_at - len(image))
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
