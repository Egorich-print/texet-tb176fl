#!/usr/bin/env python3
"""Check the two loader payloads a RAM boot needs — sizes, hashes, anchors.

Why this exists
---------------
The project's first RAM boot hands the board its own kernel, and the mask-ROM
tool needs two payloads pushed into device RAM before it will accept one: the
DDR initialiser (Rockchip's "TPL") and the USB loader ("SPL").  Both are
proprietary Rockchip blobs, deliberately kept out of git, so the *recipe* is
the artefact (`research/boot/RAM-BOOT-PAYLOADS.md`) and the hashes below are
the evidence.

This script is the mechanical half of that recipe.  It looks at files that
already exist on this host and answers one question: "are these the two
payloads, decrypted, byte for byte?"  It needs no network, no device and no
proprietary input — it never runs the mask-ROM tool and never touches flash.

Usage
-----
    scripts/check-loader-payloads.py [PAYLOAD-DIR]

`PAYLOAD-DIR` defaults to `/tmp/loader-out`, the scratch directory
`tools/kernel-recover/recover_loader.py` writes to.

Exit status
-----------
* **0** — every payload that was present is correct; **or** nothing was
  present at all (the skip case below);
* **1** — at least one payload is wrong: wrong size, wrong SHA-256, a missing
  anchor string, or missing while its sibling is present.

The "nothing present" case deliberately exits **0** and says so on stdout.
The payloads are proprietary and are *not* expected to be in the tree or in
CI, so their absence is a skip, not a failure — the same convention the
kernel's real-blob tests use (`research/eink/artifacts/README.md`).  A
*partial* extraction (one payload present, the other missing) is **not** a
skip: that is a broken extraction, and it exits 1.
"""

from __future__ import annotations

import argparse
import hashlib
import sys
from pathlib import Path
from typing import NamedTuple

REPO = Path(__file__).resolve().parent.parent

DEFAULT_PAYLOAD_DIR = "/tmp/loader-out"

# The recipe the reader is pointed at when the payloads are missing.
RECIPE = "research/boot/RAM-BOOT-PAYLOADS.md"
RECIPE_SECTION = "§2"


class Payload(NamedTuple):
    """One payload the mask-ROM tool takes."""

    blob: str
    filename: str
    size: int
    sha256: str
    anchors: tuple[str, ...]
    verb: str


# The two payloads, verbatim from the carve (`research/kernel/LOADER-NAND-
# RECOVERY.md` §1.2) and the recipe.  Sizes and hashes were recomputed on
# this host from the blobs themselves.
PAYLOADS = (
    Payload(
        blob="DDR initialiser (TPL)",
        filename="RK29XX_DDR_USB_V2.0.dec.bin",
        size=3840,
        sha256="da2a4aa38eb909ed2d31d8d372d3528350dc9ebad1e662c35d388689d32b09af",
        anchors=("Loader DDR Init Version 2.06",),
        verb="l",
    ),
    Payload(
        blob="USB loader (SPL)",
        filename="rk29usbplug.dec.bin",
        size=56204,
        sha256="4eb4e884ca4d9aceaa25fdf77a169e96d6887444d3c5793eff4d63cdc84884ce",
        anchors=(
            "Micron row=%lx,count %ld,status=%d",
            "AccessTime = %d ns , CycleTiming = %d ns FMWAIT @0x%x",
        ),
        verb="L",
    ),
)

# The file that must NOT be handed to the `L` verb: the container-level carve
# of the still-encrypted BOOT section (`E-218`).
CARVED_NAME = "rockchip_usbplug_loader.bin"
CARVED_SIZE = 131072
CARVED_SHA256 = "669809e1751c803ae847aae7bb9fcd09ea7117bcc17874bfdf800f4fb336dd8a"
CARVED_MARKER = b"BOOTf"
# Anchors that are present in the *decrypted* loader and absent from the
# encrypted container.
CARVED_ANCHORS = ("Micron row", "AccessTime", "rk29usbplug")

# Where the container dump normally lives, relative to the repository root.
CARVED_REPO_PATH = Path("research/factory-firmware/extracted/carved") / CARVED_NAME

FAILURES: list[str] = []
PASSES: list[str] = []


def fail(message: str) -> None:
    FAILURES.append(message)
    print(f"    FAIL: {message}")


def ok(message: str) -> None:
    PASSES.append(message)
    print(f"    PASS: {message}")


def warn(message: str) -> None:
    print(f"    WARN: {message}")


def check_payload(payload: Payload, path: Path) -> None:
    """Verify one payload: exact size, exact SHA-256, anchors present."""
    data = path.read_bytes()
    problems: list[str] = []

    if len(data) != payload.size:
        problems.append(f"size is {len(data)} B, expected {payload.size} B")

    measured = hashlib.sha256(data).hexdigest()
    if measured != payload.sha256:
        problems.append(f"SHA-256 is {measured}, expected {payload.sha256}")

    for anchor in payload.anchors:
        if anchor.encode() not in data:
            problems.append(f"anchor string not found: {anchor!r}")

    if problems:
        for problem in problems:
            fail(f"{payload.filename}: {problem}")
        return

    ok(f"{payload.filename}: {payload.size} B, SHA-256 {measured}, "
       f"{len(payload.anchors)}/{len(payload.anchors)} anchors "
       f"— the {payload.verb} payload ({payload.blob})")


def report_carved(path: Path, label: str) -> None:
    """Report the encrypted container dump, which must not be used for `L`."""
    data = path.read_bytes()
    measured = hashlib.sha256(data).hexdigest()
    hits = {anchor: data.count(anchor.encode()) for anchor in CARVED_ANCHORS}

    warn(f"{label} is the ENCRYPTED container dump — do NOT hand this file "
         f"to the `L` verb: it is the raw ciphertext of the BOOT section, "
         f"not the decrypted loader")
    if len(data) == CARVED_SIZE and measured == CARVED_SHA256:
        state = f"matches the recorded container hash ({CARVED_SHA256})"
    else:
        state = (f"differs from the recorded container hash "
                 f"({CARVED_SHA256}, {CARVED_SIZE} B) — a different file")
    marker = "yes" if data.startswith(CARVED_MARKER) else "no"
    warn(f"{label}: {len(data)} B, SHA-256 {measured}, {state}")
    warn(f"{label}: RKFW `{CARVED_MARKER.decode()}` header at offset 0: "
         f"{marker}; anchor hits {hits} — 0 for every one of them means "
         f"encrypted, as expected")


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(
        description="Verify the two RAM-boot loader payloads (sizes, "
                    "SHA-256, anchor strings).")
    parser.add_argument(
        "payload_dir",
        nargs="?",
        default=DEFAULT_PAYLOAD_DIR,
        help=f"directory the payloads were extracted into "
             f"(default: {DEFAULT_PAYLOAD_DIR})",
    )
    args = parser.parse_args(argv)

    payload_dir = Path(args.payload_dir)
    print(f"=== loader payloads in {payload_dir} ===")

    present: list[Payload] = []
    absent: list[Payload] = []
    for payload in PAYLOADS:
        path = payload_dir / payload.filename
        if path.is_file():
            present.append(payload)
        else:
            absent.append(payload)

    # --- nothing to check: the payloads have not been extracted yet ---------
    if not present:
        print(f"    SKIP: the payloads have not been extracted yet — run the "
              f"command in {RECIPE_SECTION} of {RECIPE}")
        print(f"    SKIP: nothing was verified (exit 0 by design — the "
              f"payloads are proprietary and are not expected to be present)")
        return 0

    # --- a partial extraction is a broken extraction ------------------------
    if absent:
        for payload in absent:
            fail(f"{payload.filename}: missing from {payload_dir} while "
                 f"{present[0].filename} is present — the extraction is "
                 f"incomplete")
        for payload in present:
            check_payload(payload, payload_dir / payload.filename)
    else:
        for payload in present:
            check_payload(payload, payload_dir / payload.filename)

    # --- the file that must not be used for `L` ------------------------------
    carved_candidates = (
        (payload_dir / CARVED_NAME, str(payload_dir / CARVED_NAME)),
        (REPO / CARVED_REPO_PATH, str(CARVED_REPO_PATH)),
    )
    for candidate, label in carved_candidates:
        if candidate.is_file():
            report_carved(candidate, label)

    print(f"=== {len(PASSES)} passed, {len(FAILURES)} failed ===")
    if FAILURES:
        print("=== FAIL: the payloads are not what the RAM boot needs ===")
        return 1
    print("=== PASS: both payloads are the decrypted ones, byte for byte ===")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
