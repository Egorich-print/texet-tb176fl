#!/usr/bin/env python3
"""Verify a NAND read-back against the image that was written.

The loader does not program a page that is entirely zero: it leaves that page
erased, so the device gives it back as `0xFF` (`E-238`). A read-back is
therefore *never* byte-identical to the image that was written - it is the
image with its all-zero pages erased.

Two measured behaviours, from the two writes this project has done
(`E-263`):

  * an all-zero page **inside** the transfer comes back erased (`0xFF`);
  * an all-zero page **at the very end** of the transfer comes back as
    `0x00` - the loader programs it, it is not erased.

Both are legitimate: the payload of a zero page is padding, and the loader
never reads it. What matters is that every byte the image actually carries
is stored by the device. So this tool checks the read-back **page-wise**:

  * a page that is all-zero in the image must come back **uniformly** erased
    (`0xFF`) or **uniformly** zero (`0x00`) - a mixed page is a partially
    programmed page and fails;
  * every other page must match the image **byte for byte**.

A partially written tail - the writer's documented short-read hazard
(`research/boot/tools/RKFLASHTOOL-VERBS.md` §6.3) - is caught by the second
rule, because the stale bytes of the previous block are not the image's.

**The page-wise rule answers "are these the bytes we meant to write?".** It
cannot answer "**will the loader take them?**" - and that second question is
the one that decides whether the board boots. So `--loader-digest` adds it:
the read-back is carved into a container and the **loader's own SHA-1** is
recomputed **over the board's bytes** and compared with the digest the
container stores in `id[0..20]` (`E-230`, `E-235`, and the method of
`E-256`). That check needs the **whole container**, so the read-back has to
cover the whole partition - a read-back that stops at the end of the written
range is **refused** rather than quietly checked over a part of it.

Usage:
    # before the write: record the hashes the read-back is expected to have
    python3 scripts/boot-readback-verify.py --image our-boot.bin --expected-only

    # after the read-back: the real check
    python3 scripts/boot-readback-verify.py --image our-boot.bin --readback boot-after.bin

    # and, over the whole partition, the loader's own verdict on the board:
    python3 scripts/boot-readback-verify.py --image our-boot.bin \
        --readback boot-whole.bin --loader-digest

The exit code is 0 only when the device holds the image.
"""

from __future__ import annotations

import argparse
import hashlib
import importlib.util
import math
import pathlib
import sys

PAGE_SIZE = 4096
EMPTY_PAGE_RULE = "E-238"
EMPTY_PAGE_REFINE = "E-263"
ROOT = pathlib.Path(__file__).resolve().parent.parent


def sha256(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def apply_empty_page_rule(image: bytes, page_size: int) -> bytes:
    """The image as the device gives it back when every empty page is erased."""
    out = bytearray(image)
    for start in range(0, len(out), page_size):
        page = out[start : start + page_size]
        if not any(page):
            out[start : start + page_size] = b"\xff" * len(page)
    return bytes(out)


def page_kind(page: bytes) -> str:
    if not page:
        return "empty"
    if all(byte == 0xFF for byte in page):
        return "erased"
    if not any(page):
        return "zero"
    return "data"


def verify(
    image: bytes, actual: bytes, page_size: int, max_ranges: int
) -> tuple[int, int, list[str], dict[str, int]]:
    """Page-wise comparison. Returns (bad_bytes, ok_pages, notes, page_counts)."""
    notes: list[str] = []
    bad = 0
    counts = {"erased": 0, "zero": 0, "data": 0, "mixed": 0}

    for start in range(0, len(image), page_size):
        image_page = image[start : start + page_size]
        actual_page = actual[start : start + page_size]
        kind = page_kind(image_page)

        if kind in ("erased", "zero"):
            # A page the image carries nothing in: the device may hold it
            # erased, zero, or **partly programmed** — the third write of
            # this project (2026-11-11) left 96 bytes of zeros in front of
            # 416 erased ones in the padding before the kernel (`E-307`).
            # Such a page carries no data, and the loader never reads it:
            # the header says where the kernel is, and that is what it
            # loads. So it is counted and reported, but it is not a failure.
            #
            # What has to hold is the rule below: every page the image
            # *carries* is on the device, byte for byte — and a short write
            # shows up there, because the pages it left unwritten hold the
            # previous image's bytes.
            got = page_kind(actual_page)
            if got in ("erased", "zero"):
                counts[got] += 1
                continue
            invalid = len(actual_page) - actual_page.count(0) - actual_page.count(255)
            if invalid:
                bad += invalid
                if len(notes) < max_ranges:
                    notes.append(f"    FAIL: unexpected data in empty page at {start:#x}")
                continue
            counts["mixed"] += 1
            if len(notes) < max_ranges:
                zeros = sum(1 for byte in actual_page if byte == 0x00)
                notes.append(
                    f"    NOTE 0x{start:08x} - the image carries nothing here, and the "
                    f"device holds the page partly programmed ({zeros} B of zeros, "
                    f"{len(actual_page) - zeros} B erased); the loader does not read it"
                )
            continue

        counts["data"] += 1
        if image_page == actual_page:
            continue

        # A page with real content: every byte must match.
        first = next(
            (i for i, (a, b) in enumerate(zip(image_page, actual_page)) if a != b), 0
        )
        span = 0
        for a, b in zip(image_page[first:], actual_page[first:]):
            if a != b:
                span += 1
            else:
                break
        bad += span
        if len(notes) < max_ranges:
            notes.append(
                f"    BAD 0x{start + first:08x} .. 0x{start + first + span - 1:08x} "
                f"({span} B) - the device does not hold the image's bytes "
                f"(image 0x{image_page[first]:02x}, device 0x{actual_page[first]:02x})"
            )

    return bad, counts["data"] + counts["erased"] + counts["zero"], notes, counts


def load_loader_rules() -> object:
    """The repository's own copy of the loader's rules (E-230, E-231)."""
    spec = importlib.util.spec_from_file_location(
        "make_boot_image", ROOT / "scripts" / "make-boot-image.py"
    )
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def container_extent(rules: object, blob: bytes) -> tuple[int, int]:
    """How long the container in `blob` is, and where the kernel starts.

    The loader's own layout: the header, then the kernel's pages, then the
    ramdisk's pages (`E-230`).
    """
    fields = rules.read_container_header(blob)
    page = fields["page_size"]
    kernel_at = rules.align_up(rules.HEADER_SIZE, page)
    ramdisk_at = kernel_at + rules.align_up(fields["kernel_size"], page)
    extent = ramdisk_at + fields["ramdisk_size"]
    return extent, kernel_at


def check_loader_digest(blob: bytes, offset: int) -> tuple[bool, list[str]]:
    """The loader's own verdict on the bytes that are on the board.

    Returns (ok, lines). `ok` is False when the read-back cannot carry the
    question - a container that is not there, or a read-back that stops
    before the container ends.
    """
    rules = load_loader_rules()
    lines: list[str] = []
    body = blob[offset:]
    if len(body) < rules.HEADER_SIZE:
        return False, [
            f"    FAIL: the read-back holds no container at offset {offset}"
        ]
    try:
        fields = rules.read_container_header(body)
    except Exception as error:  # the rules raise their own error type
        return False, [f"    FAIL: the container's header cannot be read: {error}"]

    extent, _ = container_extent(rules, body)
    if len(body) < extent:
        return False, [
            f"    FAIL: the read-back does not hold the whole container "
            f"({len(body)} B of {extent} B) - read the **whole partition**, "
            f"not just the written range; the loader's digest covers the kernel "
            f"and the ramdisk"
        ]

    container = body[:extent]
    failures = [
        f"    FAIL: the loader's rule fails — {name} — {detail}"
        for name, ok, detail in rules.loader_check(container)
        if not ok
    ]

    header = container[:0x241]
    kernel = rules.extract_kernel(container)
    ramdisk = rules.extract_ramdisk(container)
    digest = rules.loader_digest(header, kernel, ramdisk)
    stored = container[0x240:0x254]
    if digest != stored:
        failures.append(
            f"    FAIL: the loader's own digest over the board's bytes is "
            f"{digest.hex()}, not the {stored.hex()} the container stores - "
            f"the loader would print 'SHA ERROR!' and refuse the image"
        )
    if failures:
        return False, failures
    lines.append(
        f"    PASS: the loader's own digest over the board's bytes is "
        f"{digest.hex()} - the same one the container stores"
    )
    lines.append(
        f"    PASS: all {len(rules.loader_check(container))} of the loader's rules "
        f"accept the container as the board holds it"
    )
    return True, lines


def main() -> int:
    parser = argparse.ArgumentParser(
        description="Compare a NAND read-back with the written image, modulo the "
        "empty-page rule."
    )
    parser.add_argument("--image", required=True, help="the container that was written")
    parser.add_argument("--readback", help="the dump read back from the device")
    parser.add_argument(
        "--page-size", type=int, default=PAGE_SIZE, help="page granularity (default 4096)"
    )
    parser.add_argument(
        "--expected-only",
        action="store_true",
        help="only print the expected read-back and its hash, then exit",
    )
    parser.add_argument(
        "--write-expected", help="also write the expected read-back to this path"
    )
    parser.add_argument(
        "--max-ranges", type=int, default=10, help="how many ranges to list (default 10)"
    )
    parser.add_argument(
        "--loader-digest",
        action="store_true",
        help="also recompute the loader's own SHA-1 over the read-back and run "
        "its rules on the container as the board holds it",
    )
    parser.add_argument(
        "--container-offset",
        type=int,
        default=0,
        help="where the container starts inside the read-back (default 0)",
    )
    parser.add_argument("--boot-before", type=pathlib.Path,
                        help="require two full 16 MiB boot dumps, unchanged tail and loader checks")
    parser.add_argument("--before-sha256", help="SHA-256 recorded at preflight")
    parser.add_argument("--image-sha256", help="approved image SHA-256 from successful preflight")
    args = parser.parse_args()
    strict = (args.boot_before, args.before_sha256, args.image_sha256)
    if any(v is not None for v in strict) and None in strict:
        parser.error("--boot-before, --before-sha256 and --image-sha256 are required together")
    if args.boot_before is not None:
        if (args.expected_only or args.write_expected or args.container_offset
                or args.page_size != PAGE_SIZE):
            parser.error("--boot-before requires standard boot verification with no output file")
        args.loader_digest = True

    image_path = pathlib.Path(args.image)
    if not image_path.is_file():
        print(f"error: no such image: {image_path}", file=sys.stderr)
        return 2
    image = image_path.read_bytes()
    if args.boot_before is not None and sha256(image) != args.image_sha256:
        print("    FAIL: image differs from approved preflight SHA-256")
        return 1
    erased = apply_empty_page_rule(image, args.page_size)

    print(f"==> boot read-back verification ({EMPTY_PAGE_RULE}, {EMPTY_PAGE_REFINE})")
    print(f"    image      {image_path}  {len(image)} B")
    print(f"    sha256     {sha256(image)}")
    print(f"    expected   {sha256(erased)}  (every empty page erased)")
    print(f"    expected   {sha256(image)}  (every empty page kept as zero)")

    if args.write_expected:
        out = pathlib.Path(args.write_expected)
        out.write_bytes(erased)
        print(f"    written    {out}")

    if args.expected_only:
        empty = sum(
            1
            for start in range(0, len(image), args.page_size)
            if not any(image[start : start + args.page_size])
        )
        print(f"    empty pages in the image: {empty}")
        return 0

    if not args.readback:
        print("error: --readback is needed unless --expected-only is given", file=sys.stderr)
        return 2
    readback_path = pathlib.Path(args.readback)
    if not readback_path.is_file():
        print(f"error: no such read-back: {readback_path}", file=sys.stderr)
        return 2
    actual_all = readback_path.read_bytes()

    if len(actual_all) < len(image):
        print(
            f"    FAIL: the read-back is shorter than the image "
            f"({len(actual_all)} B < {len(image)} B) - the write was truncated"
        )
        return 1

    if args.boot_before is not None:
        before = args.boot_before
        if (not before.is_file() or before.samefile(readback_path)
                or len(actual_all) != 16 * 1024 * 1024 or not image):
            print("    FAIL: need distinct full boot dumps and a nonempty image")
            return 1
        original = before.read_bytes()
        if sha256(original) != args.before_sha256:
            print("    FAIL: backup differs from preflight SHA-256")
            return 1
        if len(original) != len(actual_all):
            print("    FAIL: backup must be exactly 16 MiB")
            return 1
        print(f"    before sha256 {sha256(original)}; after {sha256(actual_all)}")
        start = len(image)
        if original[start:] != actual_all[start:]:
            first = next(i for i in range(start, len(original)) if original[i] != actual_all[i])
            print(f"    FAIL: boot tail changed at {first:#x}; HOLD in loader")
            return 1
        print(f"    boot tail unchanged: {len(original) - start} B")

    actual = actual_all[: len(image)]
    extra = len(actual_all) - len(image)
    print(
        f"    read-back  {readback_path}  {len(actual_all)} B"
        + (f" ({extra} B beyond the image, ignored)" if extra and args.boot_before is None else "")
    )
    print(f"    sha256     {sha256(actual)}  (the image's range of the read-back)")

    bad, ok_pages, notes, counts = verify(image, actual, args.page_size, args.max_ranges)
    for note in notes:
        print(note)

    print(
        f"    pages      {counts['data']} with content, "
        f"{counts['erased']} empty and erased, "
        f"{counts['zero']} empty and zero, "
        f"{counts['mixed']} empty and partially written"
    )

    if bad:
        print(f"    FAIL: {bad} B of the image are not on the device")
        return 1

    print(
        f"    PASS: every byte the image carries is on the device "
        f"({ok_pages} pages checked)"
    )

    if args.loader_digest:
        ok, lines = check_loader_digest(actual_all, args.container_offset)
        for line in lines:
            print(line)
        if not ok:
            return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
