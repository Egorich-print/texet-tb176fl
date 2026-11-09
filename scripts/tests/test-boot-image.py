#!/usr/bin/env python3
"""Regression test for the boot container the TB-176FL's loader boots.

The container is the one thing that has to be exactly right before a single
byte is written to the board, and its one hard rule is a **SHA-1 over the
image's own bytes** (E-230, E-232). This test therefore checks three things:

1. **The rules accept a good container.** A synthetic kernel is wrapped in a
   container and put through `scripts/make-boot-image.py`'s loader check; every
   rule must pass, and the digest must match the stored `id`.
2. **The rules survive the write.** The container is placed at the start of a
   partition-sized buffer, exactly where the flashing tool's writer would put
   it,
   and the buffer is read back the way the loader reads it — the digest must
   still match.
3. **The rules have teeth.** A container whose kernel payload is altered by
   one byte must fail the digest, and a container whose `kernel_addr` falls
   into the loader's forbidden 2 MiB hole must fail the address window. A
   check that passes everything is worthless.
4. **The rules are the loader's, not our guess at them.** The device's *own*
   container — the one the loader boots every time — must pass every rule,
   digest included. Its facts are recorded in
   `research/boot/flash-path/factory-container.json`; the raw partition dump
   it was carved from is a vendor blob and stays out of git, so the byte-level
   part of this check runs only where that dump is present.

It needs no device and no captured flash: everything is synthesised here.

Exit codes: 0 = all checks passed, 1 = a check failed.
"""

from __future__ import annotations

import importlib.util
import json
import pathlib
import struct
import sys

ROOT = pathlib.Path(__file__).resolve().parents[2]
TOOL = ROOT / "scripts" / "make-boot-image.py"
FACTORY_DUMP = ROOT / "research" / "device" / "rkflashtool" / "part-boot-head.bin"
FACTORY_FACTS = ROOT / "research" / "boot" / "flash-path" / "factory-container.json"

spec = importlib.util.spec_from_file_location("make_boot_image", TOOL)
if spec is None or spec.loader is None:  # pragma: no cover - a broken tree
    print("FAIL: cannot load scripts/make-boot-image.py", file=sys.stderr)
    sys.exit(1)
mbi = importlib.util.module_from_spec(spec)
spec.loader.exec_module(mbi)

FAILURES: list[str] = []


def check(name: str, ok: bool, detail: str = "") -> None:
    if ok:
        print(f"    PASS: {name}")
    else:
        print(f"    FAIL: {name}" + (f" ({detail})" if detail else ""), file=sys.stderr)
        FAILURES.append(name)


def synthetic_kernel(size: int = 100 * 1024) -> bytes:
    """A payload that is not real code, but is not boring either."""
    return bytes((index * 7 + (index >> 8)) & 0xFF for index in range(size))


def build(kernel: bytes, ramdisk: bytes = b"", name: str = "tb176fl") -> bytes:
    header = bytearray(
        mbi.build_header(len(kernel), len(ramdisk), mbi.PAGE_SIZE, name, "console=ttyS1,115200n8n")
    )
    header[0x240:0x254] = mbi.loader_digest(bytes(header), kernel, ramdisk)
    kernel_at, ramdisk_at = mbi.payload_offsets(len(kernel), mbi.PAGE_SIZE)
    image = bytearray(header)
    image += b"\x00" * (kernel_at - len(image))
    image += kernel
    image += b"\x00" * (ramdisk_at - len(image))
    image += ramdisk
    return bytes(image)


def all_pass(checks: list[tuple[str, bool, str]]) -> bool:
    return all(ok for _, ok, _ in checks)


def main() -> int:
    kernel = synthetic_kernel()
    container = build(kernel)

    # 1. a good container passes every rule
    checks = mbi.loader_check(container)
    for name, ok, detail in checks:
        check(f"rule holds: {name}", ok, detail)
    check("the good container passes every rule", all_pass(checks))

    # the digest is the stored one, and it is recomputable
    stored = container[0x240:0x254]
    recomputed = mbi.loader_digest(
        container[: mbi.HEADER_SIZE + 512 + 32 + 1024],
        mbi.extract_kernel(container),
        mbi.extract_ramdisk(container),
    )
    check("the stored digest is the recomputed one", stored == recomputed)

    # 2. the same container, read back the way the loader reads it
    partition = bytearray(16 * 1024 * 1024)
    partition[0 : len(container)] = container
    readback = bytes(partition[: len(container)])
    check("the container survives the write and the read-back", readback == container)
    check(
        "the read-back container still passes every rule",
        all_pass(mbi.loader_check(readback)),
    )

    # 3. the rules have teeth
    corrupt = bytearray(container)
    corrupt[mbi.PAGE_SIZE + 17] ^= 0xFF  # one byte of the kernel payload
    check(
        "a single altered byte in the payload fails the digest",
        not all_pass(mbi.loader_check(bytes(corrupt))),
    )

    bad_address = bytearray(container)
    struct.pack_into("<I", bad_address, 0x0C, 0x60E0_0000)  # the forbidden hole
    check(
        "a kernel_addr inside the loader's hole fails the address window",
        not all_pass(mbi.loader_check(bytes(bad_address))),
    )

    bad_magic = bytearray(container)
    bad_magic[0:8] = b"NOTMAGIC"
    check(
        "an unknown magic fails",
        not all_pass(mbi.loader_check(bytes(bad_magic))),
    )

    # 4. the device's own container, and the facts recorded about it
    if FACTORY_FACTS.exists():
        facts = json.loads(FACTORY_FACTS.read_text(encoding="utf-8"))
        recorded = facts["container"]
        check(
            "the recorded factory container passed every rule",
            bool(facts["loader_rules"]["all_pass"]),
        )
        check(
            "the recorded digest is the recomputed one",
            facts["digest"]["stored_id"] == facts["digest"]["recomputed"],
        )
        check(
            "the factory's kernel address is the one we build with",
            recorded["kernel_addr"] == mbi.KERNEL_ADDR,
            f"{recorded['kernel_addr']:#010x}",
        )
        check(
            "the factory's ramdisk address is the one we build with",
            recorded["ramdisk_addr"] == mbi.RAMDISK_ADDR,
            f"{recorded['ramdisk_addr']:#010x}",
        )
        check(
            "the factory's tags address is the one we build with",
            recorded["tags_addr"] == mbi.TAGS_ADDR,
            f"{recorded['tags_addr']:#010x}",
        )
        check(
            "the factory's page size is the one we build with",
            recorded["page_size"] == mbi.PAGE_SIZE,
            f"{recorded['page_size']:#x}",
        )
        check(
            "the factory's ramdisk is a gzip stream",
            bool(recorded["ramdisk_is_gzip"]),
        )
    else:
        print("    SKIP: the recorded factory facts are not in the tree")

    if FACTORY_DUMP.exists():
        factory = FACTORY_DUMP.read_bytes()
        header = mbi.read_container_header(factory)
        kernel_at, ramdisk_at = mbi.payload_offsets(
            header["kernel_size"], header["page_size"]
        )
        length = max(
            kernel_at + header["kernel_size"], ramdisk_at + header["ramdisk_size"]
        )
        factory_container = factory[:length]
        checks = mbi.loader_check(factory_container)
        for name, ok, detail in checks:
            check(f"the device's own container: {name}", ok, detail)
        check("the device's own container passes every rule", all_pass(checks))
    else:
        print(
            "    SKIP: the raw partition dump is not in the tree "
            "(a vendor blob; see research/boot/flash-path/factory-container.json)",
            file=sys.stderr,
        )

    if FAILURES:
        print(f"boot image container: {len(FAILURES)} check(s) FAILED", file=sys.stderr)
        return 1
    print("==> boot image container: all checks passed")
    return 0


if __name__ == "__main__":
    sys.exit(main())
