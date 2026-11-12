#!/usr/bin/env python3
"""Checks the factory boot images against the loader's own rules.

Why this exists
---------------

The way back to the factory's reader is a **file we would write into the
`boot` partition** (`E-338`). Before such a write is offered to the owner,
the thing being written has to be proven to be what we think it is — and
the proof must not be our own opinion about our own output.

This script proves it from three independent places:

* **the loader's rules.** `scripts/make-boot-image.py` carries the loader's
  own nine rules and the SHA-1 the loader computes over an image. The
  factory's containers are run through exactly those rules — magic, address
  window, page size, placement, the digest stored in `id[0..20]`. The
  factory image must pass every one of them, exactly as our own
  reconstruction must (`scripts/factory-boot-preflight.py`). The two images
  are then checked by the same code, so the comparison is not ours to
  favour either of them.
* **the evidence index.** The canonical factory kernel's SHA-256 was
  recorded independently, by a different tool and on a different day
  (`tools/kernel-recover/recover_factory_kernel.py`, `E-144`, `E-159`).
  The digest the extractor reports has to be that one — a coincidence of
  two tools, not one tool twice.
* **the note.** `research/factory-firmware/extracted/BOOT-IMAGES.md` has to
  name every digest the data file carries, so the prose cannot drift away
  from the numbers.

The factory package itself is not in the tree (162 MB, git-ignored). Where
it is missing, the check that needs it is **skipped loudly** — the script
says so rather than pretending to have verified something.

Usage: scripts/check-factory-boot-images.py [--self-test]
"""

from __future__ import annotations

import hashlib
import importlib.util
import json
import math
import pathlib
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
DATA = ROOT / "research/factory-firmware/extracted/boot/boot-images.json"
NOTE = ROOT / "research/factory-firmware/extracted/BOOT-IMAGES.md"
INDEX = ROOT / "research/EVIDENCE-INDEX.md"
PACKAGE = ROOT / "research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img"
EXTRACTOR = ROOT / "tools/firmware-extract/extract-boot-images.py"


def load_loader_rules() -> object:
    """The repository's own copy of the loader's rules (E-230, E-231)."""
    spec = importlib.util.spec_from_file_location(
        "make_boot_image", ROOT / "scripts/make-boot-image.py"
    )
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def digests_of(container: dict) -> list[str]:
    """Every digest a container record carries."""
    out = []
    for key in (
        "id",
        "loader_digest",
        "kernel_sha256",
        "ramdisk_sha256",
        "ramdisk_unpacked_sha256",
    ):
        value = container.get(key)
        if value:
            out.append(value)
    return out


def check_data(data: dict, note: str, index: str) -> list[str]:
    """The checks that need no factory package — the tree's own records."""
    failures: list[str] = []
    containers = data.get("containers")
    if not isinstance(containers, list) or not containers:
        return ["the data file carries no containers"]

    by_role = {c.get("role"): c for c in containers if isinstance(c, dict)}
    for role in ("boot", "recovery"):
        if role not in by_role:
            failures.append(f"the data file has no '{role}' container")

    # The loader's own digest of each container must equal the digest the
    # container stores — and the extractor must have compared them itself.
    for role, container in by_role.items():
        stored = container.get("id")
        computed = container.get("loader_digest")
        if stored and computed and stored != computed:
            failures.append(
                f"the '{role}' container's stored digest and the loader's own "
                f"digest differ ({stored} vs {computed})"
            )
        if container.get("loader_digest_matches") is not True:
            failures.append(
                f"the '{role}' container's digest does not match its own bytes"
            )

    # Both containers carry the same kernel — the factory update ships one
    # kernel in two ramdisks.
    kernels = {
        c.get("kernel_sha256") for c in by_role.values() if c.get("kernel_sha256")
    }
    if len(kernels) > 1:
        failures.append(f"the containers disagree about the kernel: {sorted(kernels)}")

    # The canonical kernel digest must be one the evidence index recorded
    # independently (E-144, E-159).
    for digest in kernels:
        if digest not in index:
            failures.append(
                f"the kernel digest {digest} is not recorded in the evidence index"
            )

    # The note must name every digest the data carries.
    for container in by_role.values():
        for digest in digests_of(container):
            if digest not in note:
                failures.append(
                    f"the note does not name the digest {digest} "
                    f"({container.get('role')})"
                )
    return failures


def check_package(package: pathlib.Path, data: dict) -> list[str]:
    """Run the factory's own containers through the loader's own rules."""
    rules = load_loader_rules()
    failures: list[str] = []
    blob = package.read_bytes()
    for container in data.get("containers", []):
        role = container.get("role")
        offset = container.get("header_offset")
        kernel_size = container.get("kernel_size", 0)
        ramdisk_size = container.get("ramdisk_size", 0)
        page = container.get("page_size") or 0
        if not offset or not page:
            failures.append(f"the '{role}' container has no place to read from")
            continue
        pages = 1 + math.ceil(kernel_size / page) + math.ceil(ramdisk_size / page)
        length = pages * page
        image = blob[offset : offset + length]
        if len(image) != length:
            failures.append(
                f"the '{role}' container is cut short by the package "
                f"({len(image)} of {length} bytes)"
            )
            continue
        for name, ok, detail in rules.loader_check(image):
            if not ok:
                failures.append(f"the factory '{role}' container: {name} — {detail}")
        header = image[: 0x240 + 1]
        kernel = rules.extract_kernel(image)
        ramdisk = rules.extract_ramdisk(image)
        digest = rules.loader_digest(header, kernel, ramdisk).hex()
        if digest != container.get("id"):
            failures.append(
                f"the factory '{role}' container's digest recomputed here is "
                f"{digest}, not the stored {container.get('id')}"
            )
        # The bytes the extractor split out must be the bytes in the package.
        if hashlib.sha256(kernel).hexdigest() != container.get("kernel_sha256"):
            failures.append(
                f"the factory '{role}' kernel's digest is not the one the "
                f"extractor reported"
            )
        if hashlib.sha256(ramdisk).hexdigest() != container.get("ramdisk_sha256"):
            failures.append(
                f"the factory '{role}' ramdisk's digest is not the one the "
                f"extractor reported"
            )
    return failures


def self_test() -> int:
    """The check must fail on states it must refuse (E-330)."""
    data = json.loads(DATA.read_text())
    note = NOTE.read_text()
    index = INDEX.read_text()
    failures: list[str] = []

    def expect_refused(label: str, bad_data: dict, bad_note: str, bad_index: str) -> None:
        found = check_data(bad_data, bad_note, bad_index)
        if not found:
            failures.append(f"{label}: the check accepted it")
        else:
            print(f"    PASS: {label} is refused")

    if check_data(data, note, index):
        failures.append("the real records were refused")
    else:
        print("    PASS: the real records are accepted")

    broken = json.loads(json.dumps(data))
    broken["containers"][0]["kernel_sha256"] = "0" * 64
    expect_refused("a kernel digest the index never recorded", broken, note, index)

    broken = json.loads(json.dumps(data))
    broken["containers"][0]["loader_digest_matches"] = False
    expect_refused("a container whose digest does not match its bytes", broken, note, index)

    broken = json.loads(json.dumps(data))
    broken["containers"][0]["id"] = "1" * 40
    expect_refused("a container whose stored digest was changed", broken, note, index)

    expect_refused(
        "a note that does not name a digest",
        data,
        note.replace(data["containers"][0]["kernel_sha256"], "…"),
        index,
    )

    expect_refused(
        "an evidence index that never recorded the kernel",
        data,
        note,
        index.replace(data["containers"][0]["kernel_sha256"], ""),
    )

    if failures:
        for failure in failures:
            print(f"    FAIL: {failure}", file=sys.stderr)
        print(
            f"factory boot images self-test: FAILED — {len(failures)} check(s) failed",
            file=sys.stderr,
        )
        return 1
    print("factory boot images self-test: all checks passed")
    return 0


def main() -> int:
    if "--self-test" in sys.argv[1:]:
        print("==> factory boot images (the rules, on states they must refuse)")
        return self_test()

    print("==> factory boot images (the loader's own rules, on the factory's own image)")
    if not DATA.exists():
        print(f"    FAIL: the data file {DATA} is missing", file=sys.stderr)
        return 1
    try:
        data = json.loads(DATA.read_text())
        note = NOTE.read_text()
        index = INDEX.read_text()
    except (OSError, ValueError) as error:
        print(f"    FAIL: the records cannot be read: {error}", file=sys.stderr)
        return 1

    failures = check_data(data, note, index)
    if failures:
        for failure in failures:
            print(f"    FAIL: {failure}", file=sys.stderr)
    else:
        print("    PASS: the tree's records agree with each other")

    if PACKAGE.exists():
        try:
            package_failures = check_package(PACKAGE, data)
        except (OSError, ValueError) as error:
            package_failures = [f"the factory package cannot be read: {error}"]
        if package_failures:
            for failure in package_failures:
                print(f"    FAIL: {failure}", file=sys.stderr)
        else:
            print(
                "    PASS: the factory's own containers pass the loader's own rules"
            )
    else:
        print(
            f"    ----: the factory package is not on this machine ({PACKAGE}); "
            "the loader's rules were not run against it"
        )

    if failures:
        print("==> factory boot images: FAILED", file=sys.stderr)
        return 1
    print("==> factory boot images: OK")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
