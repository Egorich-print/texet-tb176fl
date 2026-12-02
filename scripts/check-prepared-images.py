#!/usr/bin/env python3
"""Checks the manifest of the prepared board images.

Why this exists
---------------

A prepared image is a **one-shot, owner-gated** artifact: the owner writes it
once, and the write is not repeatable. So the manifest that says which image
is which must not be able to drift away from the files — and it must not be
able to claim a voltage the image does not carry.

This script enforces that mechanically:

* every entry carries the fields the console shows (id, title, why, variant,
  status, archive, and the **stamp** itself);
* the ids are unique and the statuses come from the declared vocabulary;
* the stamp agrees with the entry: the same variant, the chip's code equal to
  the voltage in units of 10 mV, well-formed hashes, and the container among
  the files it describes;
* **a panel image carries a measured voltage** — the kernel refuses to build
  one without it (`firmware/kernel/src/vcom_hw.rs`), so a manifest that
  claims one is contradicting the build system;
* **that measurement says when it was taken** — the provenance of the one
  number that can hurt the glass must name the day it was read, so it can be
  traced back to a session. A string that only says "measured" is a claim
  without a witness (`E-335`);
* a `written` image names the day it was written, and an image that is not
  written does not;
* where the archive is on this machine, the files are **re-hashed** and
  compared with the stamp — so the manifest cannot describe an image that is
  not the one on the disk.

Usage: scripts/check-prepared-images.py
"""

from __future__ import annotations

import json
import os
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
MANIFEST = ROOT / "research/device/prepared-images.json"

SHA256 = re.compile(r"^[0-9a-f]{64}$")
STAMP_KINDS = {"build", "record"}
# The chip's code is the voltage in units of 10 mV.
CODE_STEP = 10
# The **panel's** own VCOM range — E Ink's ED060 datasheet, §6.2: VCOM is
# −2.5 … −0.3 V, i.e. a magnitude of 300 … 2500 mV (`E-304`). The TPS65185's
# amplifier is wider (10 … 5110 mV), and what the chip can hold is not what
# the glass may be driven with.
PANEL_VCOM_MV_MIN = 300
PANEL_VCOM_MV_MAX = 2500
# A measurement must **say when it was taken**: the provenance of the one
# number that can hurt the glass has to name the day it was read, so it can
# be traced back to a session with the owner and the meter. The build
# script refuses the same string (`scripts/build-board-image.sh`), and
# `scripts/vcom-from-meter.py` always writes a date first (`E-335`).
MEASUREMENT_DATE = re.compile(r"^\d{4}-\d{2}-\d{2}\b")
# And an approval must name its day for the same reason: a decision that
# cannot be traced back to the session it was taken in is a claim without a
# witness (`E-335`).
APPROVAL_DATE = re.compile(r"^\d{4}-\d{2}-\d{2}\b")


def sha256_of(path: pathlib.Path) -> str:
    import hashlib

    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for block in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(block)
    return digest.hexdigest()


def voltage_failures(image_id: str, variant: str, vcom: dict) -> list[str]:
    """The rules about the voltage an image puts on the rail.

    They are in their own function so that the self-test can ask the same
    questions the manifest check asks — a rule that is only exercised by the
    real manifest is a rule that has never been seen to fire.
    """
    failures: list[str] = []
    millivolts = vcom.get("mv")
    if millivolts is None:
        return failures

    if vcom.get("code") != millivolts // CODE_STEP:
        failures.append(
            f"{image_id} says {millivolts} mV is the code {vcom.get('code')}, but the "
            f"chip's code is the voltage in units of {CODE_STEP} mV"
        )

    # The kernel's own rule: a panel-driving image cannot be built with a
    # voltage nobody can trace. There are **two** kinds of provenance — a
    # meter reading (`measured`) and a **source** (a value read out of a
    # register, e.g. the factory's own held VCOM code) — and one of them has
    # to be there.
    if variant == "panel" and not vcom.get("measured") and not vcom.get("source"):
        failures.append(
            f"{image_id} is a panel image with an unconfirmed voltage "
            f"({millivolts} mV) — the kernel refuses to build such an image: a "
            f"voltage with neither a measurement nor a source cannot be traced"
        )

    # And the provenance must say **when** it was taken. The voltage is the
    # one number that can hurt the glass, and a provenance that does not name
    # a day cannot be traced back to the session it came from — it is a claim
    # without a witness (`E-335`).
    if variant == "panel":
        for field, label in (("measured", "measurement"), ("source", "source")):
            value = vcom.get(field)
            if value and not MEASUREMENT_DATE.match(str(value)):
                failures.append(
                    f"{image_id} is a panel image whose {label} does not say "
                    f"when it was taken: '{value}' — the {label} must begin "
                    f"with the date (YYYY-MM-DD), then the note"
                )

    # The second rule: the **panel's** own range. The chip's amplifier
    # reaches 5110 mV; the glass takes 300 … 2500 mV (E Ink's ED060
    # datasheet: VCOM −2.5 … −0.3 V, `E-304`). A voltage the chip can hold
    # is not a voltage the panel may be driven with.
    if variant == "panel" and not (PANEL_VCOM_MV_MIN <= millivolts <= PANEL_VCOM_MV_MAX):
        failures.append(
            f"{image_id} is a panel image with {millivolts} mV — the panel's own range "
            f"is {PANEL_VCOM_MV_MIN} … {PANEL_VCOM_MV_MAX} mV (E Ink's ED060 datasheet: "
            f"VCOM −2.5 … −0.3 V); the chip could hold it, the glass could not"
        )

    return failures


def approval_failures(image_id: str, entry: dict) -> list[str]:
    """The rules about the **owner's approval** of an image.

    The write is owner-gated, and the preflight stands on one thing: the image
    must be in the register **and** carry the owner's approval for exactly
    these bytes (`scripts/board-write-preflight.py`). So the manifest has to
    say the same thing, or the two disagree and nobody can tell which one the
    write actually followed.

    * an entry that says `approved` **must** carry an approval — the word is
      what the preflight reads, and a word nobody can back is a word that
      means nothing;
    * the approval must name a day, like the voltage's provenance (`E-335`);
    * the approval's hash must be **one of the files the image's own stamp
      describes** — the approval is bound to the bytes, not to the recipe
      (`E-271`), and a hash that belongs to another build says nothing about
      this one.
    """
    failures: list[str] = []
    status = entry.get("status")
    approval = entry.get("approval")

    if status == "approved" and not approval:
        failures.append(
            f"{image_id} is approved but carries no approval — the word the preflight "
            "reads has to be backed by the owner's decision"
        )
        return failures

    if not approval:
        return failures

    if not isinstance(approval, dict):
        failures.append(f"{image_id} has an approval that is not a record of one")
        return failures

    for field in ("date", "by", "sha256"):
        if not approval.get(field):
            failures.append(f"{image_id} has an approval with no {field}")

    digest = str(approval.get("sha256", ""))
    if digest and not SHA256.match(digest):
        failures.append(f"{image_id} has an approval with a malformed hash")
    elif digest:
        stamp = entry.get("stamp") or {}
        hashes = {
            str(file.get("sha256"))
            for file in (stamp.get("files") or [])
            if isinstance(file, dict)
        }
        if digest not in hashes:
            failures.append(
                f"{image_id} has an approval bound to {digest}, which is not one of the "
                "files the image describes — the approval is bound to the bytes, not to "
                "the recipe (E-271)"
            )

    day = str(approval.get("date", ""))
    if day and not APPROVAL_DATE.match(day):
        failures.append(
            f"{image_id} has an approval whose day is not a day: '{day}' — the "
            "approval must begin with the date (YYYY-MM-DD), so that it can be traced "
            "back to the session it was given in (E-335)"
        )

    return failures


def self_test() -> int:
    """The rules, asked of states they must refuse.

    Every case is a state the manifest could be in: a voltage with no
    measurement, a measurement with no day, a voltage the glass could not
    take, a code that does not match the voltage — and the one state that
    must be **accepted**, so that the rule cannot be satisfied by refusing
    everything.
    """
    good = {"mv": 1490, "code": 149, "measured": "2026-11-12, the owner's multimeter"}
    cases: list[tuple[str, dict, bool, str]] = [
        ("a measured voltage with a date", good, False, ""),
        (
            "a measurement without a day",
            {"mv": 1490, "code": 149, "measured": "the owner's multimeter"},
            True,
            "does not say when it was taken",
        ),
        (
            "a measurement that says 'rehearsal'",
            {"mv": 1490, "code": 149, "measured": "rehearsal"},
            True,
            "does not say when it was taken",
        ),
        (
            "a measurement with no day at all",
            {"mv": 1490, "code": 149, "measured": ""},
            True,
            "unconfirmed voltage",
        ),
        (
            "a traced voltage with a date",
            {
                "mv": 1730,
                "code": 173,
                "measured": None,
                "source": "2026-11-30 the factory's own held VCOM register",
            },
            False,
            "",
        ),
        (
            "a source without a day",
            {
                "mv": 1730,
                "code": 173,
                "measured": None,
                "source": "the factory's own held VCOM register",
            },
            True,
            "does not say when it was taken",
        ),
        (
            "a voltage the glass could not take",
            {"mv": 4700, "code": 470, "measured": "2026-11-12, the owner's multimeter"},
            True,
            "the panel's own range",
        ),
        (
            "a code that does not match the voltage",
            {"mv": 1490, "code": 470, "measured": "2026-11-12, the owner's multimeter"},
            True,
            "the chip's code is the voltage",
        ),
    ]

    failures: list[str] = []
    for name, vcom, must_fail, needle in cases:
        found = voltage_failures("the image", "panel", vcom)
        if must_fail:
            if not found:
                failures.append(f"{name}: the check accepted it")
                print(f"    FAIL: {name} — the check accepted it")
                continue
            if not any(needle in text for text in found):
                failures.append(f"{name}: refused, but not for the right reason: {found}")
                print(f"    FAIL: {name} — refused, but not for the right reason")
                continue
            print(f"    PASS: {name} is refused")
        else:
            if found:
                failures.append(f"{name}: the check refused a good image: {found}")
                print(f"    FAIL: {name} — the check refused a good image")
                continue
            print(f"    PASS: {name} is accepted")

    # And the same for the **owner's approval**: the word `approved` is what
    # the write's preflight reads, so it has to be backed by a record — and
    # the record has to be about *these* bytes.
    good_hash = "b" * 64
    approval_cases: list[tuple[str, dict, bool, str]] = [
        (
            "an approved image with the owner's approval on its own bytes",
            {
                "status": "approved",
                "stamp": {"files": [{"name": "our-boot.bin", "sha256": good_hash}]},
                "approval": {
                    "date": "2026-11-12",
                    "by": "the owner",
                    "sha256": good_hash,
                    "scope": "the write of this file",
                },
            },
            False,
            "",
        ),
        (
            "an approved image with no approval at all",
            {
                "status": "approved",
                "stamp": {"files": [{"name": "our-boot.bin", "sha256": good_hash}]},
            },
            True,
            "carries no approval",
        ),
        (
            "an approval bound to another build's hash",
            {
                "status": "approved",
                "stamp": {"files": [{"name": "our-boot.bin", "sha256": good_hash}]},
                "approval": {
                    "date": "2026-11-12",
                    "by": "the owner",
                    "sha256": "c" * 64,
                    "scope": "the write of that file",
                },
            },
            True,
            "not one of the files the image describes",
        ),
        (
            "an approval with no day",
            {
                "status": "approved",
                "stamp": {"files": [{"name": "our-boot.bin", "sha256": good_hash}]},
                "approval": {"by": "the owner", "sha256": good_hash, "scope": "the write"},
            },
            True,
            "with no date",
        ),
        (
            "an approval whose day is not a day",
            {
                "status": "approved",
                "stamp": {"files": [{"name": "our-boot.bin", "sha256": good_hash}]},
                "approval": {
                    "date": "yesterday",
                    "by": "the owner",
                    "sha256": good_hash,
                    "scope": "the write",
                },
            },
            True,
            "not a day",
        ),
        (
            "an image that is only prepared, with no approval",
            {
                "status": "prepared",
                "stamp": {"files": [{"name": "our-boot.bin", "sha256": good_hash}]},
            },
            False,
            "",
        ),
    ]
    for name, entry, must_fail, needle in approval_cases:
        found = approval_failures("the image", entry)
        if must_fail:
            if not found:
                failures.append(f"{name}: the check accepted it")
                print(f"    FAIL: {name} — the check accepted it")
                continue
            if not any(needle in text for text in found):
                failures.append(f"{name}: refused, but not for the right reason: {found}")
                print(f"    FAIL: {name} — refused, but not for the right reason")
                continue
            print(f"    PASS: {name} is refused")
        else:
            if found:
                failures.append(f"{name}: the check refused a good image: {found}")
                print(f"    FAIL: {name} — the check refused a good image")
                continue
            print(f"    PASS: {name} is accepted")

    if failures:
        print(f"prepared-images self-test: FAILED — {len(failures)} check(s) failed",
              file=sys.stderr)
        return 1
    print("prepared-images self-test: all checks passed")
    return 0


def main() -> int:
    failures: list[str] = []
    notes: list[str] = []

    def check(ok: bool, message: str) -> None:
        if ok:
            print(f"    PASS: {message}")
        else:
            print(f"    FAIL: {message}", file=sys.stderr)
            failures.append(message)

    if "--self-test" in sys.argv[1:]:
        print("==> prepared images (the rules, on states they must refuse)")
        return self_test()

    print("==> prepared images (the manifest)")

    if not MANIFEST.is_file():
        print(f"    FAIL: the manifest {MANIFEST} is missing", file=sys.stderr)
        return 1

    try:
        manifest = json.loads(MANIFEST.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as error:
        print(f"    FAIL: the manifest cannot be read: {error}", file=sys.stderr)
        return 1

    check(manifest.get("schema") == 1, "the manifest declares its schema")

    vocabulary = set(manifest.get("status_vocabulary") or [])
    check(bool(vocabulary), "the manifest declares its status vocabulary")

    images = manifest.get("images") or []
    check(bool(images), "the manifest lists prepared images")

    seen: set[str] = set()
    for entry in images:
        image_id = entry.get("id", "?")
        for field in ("id", "title", "why", "variant", "status", "status_note",
                      "archive", "record", "stamp"):
            if not entry.get(field):
                failures.append(f"{image_id} has no {field}")
        if image_id in seen:
            failures.append(f"{image_id} is listed twice")
        seen.add(image_id)

        if entry.get("status") not in vocabulary:
            failures.append(f"{image_id} has the unknown status {entry.get('status')!r}")

        # A written image names the day; an image that is not written does not.
        written = entry.get("written")
        if entry.get("status") == "written" and not written:
            failures.append(f"{image_id} is written but names no day")
        if entry.get("status") != "written" and written:
            failures.append(
                f"{image_id} is {entry.get('status')!r} but claims to have been written on {written}"
            )

        stamp = entry.get("stamp") or {}
        if stamp.get("schema") != 1:
            failures.append(f"{image_id} has a stamp with the schema {stamp.get('schema')}")
        if stamp.get("kind") not in STAMP_KINDS:
            failures.append(
                f"{image_id} has a stamp of the kind {stamp.get('kind')!r}, not one of {sorted(STAMP_KINDS)}"
            )
        if stamp.get("variant") != entry.get("variant"):
            failures.append(
                f"{image_id} says its variant is {entry.get('variant')!r}, the stamp says "
                f"{stamp.get('variant')!r}"
            )

        vcom = stamp.get("vcom") or {}
        millivolts = vcom.get("mv")

        # An image the owner is about to write must **say** what it puts on
        # the rail. A probe programs the kernel's own default when the chip
        # holds nothing it may keep — so the image carries a voltage even
        # though that voltage is **not** a measurement. An approved image
        # that says nothing about its voltage cannot be described to the
        # owner before it goes on the device, so it is refused here.
        if entry.get("status") == "approved" and millivolts is None:
            failures.append(
                f"{image_id} is approved but says no voltage — an image about to go "
                f"on the device must say what it puts on the rail"
            )

        if millivolts is not None:
            failures.extend(voltage_failures(image_id, entry.get("variant", ""), vcom))

        failures.extend(approval_failures(image_id, entry))

        files = stamp.get("files") or []
        names = [f.get("name") for f in files]
        if len(names) != len(set(names)):
            failures.append(f"{image_id} names the same file twice")
        # The stamp must describe **the container** — the file the loader takes.
        # For the project's own images that is `our-boot.bin`; a stamp may name
        # its own container (`stamp.container`), because the factory restore's
        # payload is the **factory's** file, and calling it `our-boot.bin`
        # would be a lie in the record (E-352).
        container = stamp.get("container") or "our-boot.bin"
        if container not in names:
            failures.append(
                f"{image_id} does not describe the loader's container ({container})"
            )
        for file_entry in files:
            if not SHA256.match(str(file_entry.get("sha256", ""))):
                failures.append(f"{image_id} has a malformed hash for {file_entry.get('name')}")

        # The files on the disk, where the archive is on this machine.
        archive = pathlib.Path(os.path.expanduser(entry.get("archive", "")))
        if not archive.is_dir():
            notes.append(f"{image_id}: the archive {entry.get('archive')} is not on this machine")
            continue
        for file_entry in files:
            target = archive / str(file_entry.get("name"))
            if not target.is_file():
                failures.append(f"{image_id}: {file_entry.get('name')} is not in {archive}")
                continue
            digest = sha256_of(target)
            if digest != file_entry.get("sha256"):
                failures.append(
                    f"{image_id}: {file_entry.get('name')} is {digest} on the disk, the stamp says "
                    f"{file_entry.get('sha256')}"
                )

    check(
        not [f for f in failures if "has no" in f],
        "every image says what it is, where it is and what it carries",
    )
    check(
        not [f for f in failures if "listed twice" in f or "unknown status" in f],
        "the ids are unique and the statuses are from the vocabulary",
    )
    check(
        not [f for f in failures if "stamp" in f or "code" in f or "variant" in f],
        "every image's stamp agrees with the manifest and with the chip's own arithmetic",
    )
    check(
        not [f for f in failures if "panel image" in f],
        "a panel image carries a measured voltage — the kernel's own rule",
    )
    check(
        not [f for f in failures if "approval" in f],
        "every approved image carries an approval, bound to its own bytes",
    )
    check(
        not [f for f in failures if "written" in f],
        "an image that was written says when, and one that was not does not claim it",
    )
    check(
        not [f for f in failures if "on the disk" in f or "is not in" in f],
        "the files on the disk are the ones the stamps describe",
    )

    for note in notes:
        print(f"    ----: {note}")

    written = sum(1 for e in images if e.get("status") == "written")
    print(
        f"    {len(images)} prepared images: {written} written, "
        f"{len(images) - written} not written yet"
    )

    if failures:
        print("==> prepared images: FAILED", file=sys.stderr)
        for failure in failures:
            print(f"    - {failure}", file=sys.stderr)
        return 1

    print("==> prepared images: OK")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
