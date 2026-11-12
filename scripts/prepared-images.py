#!/usr/bin/env python3
"""The manifest of the board images this project has prepared.

Why this exists
---------------

The images this project writes are **one-shot and owner-gated**, and the file
alone does not say what it is: the probe image and the panel image differ by
one compile-time constant, and their SHA-256 cannot be compared by eye
either — it changes with the build path (`E-271`), so the approved image is
the archived *file*, not the recipe.

So each prepared image carries a **stamp** (`scripts/board-image-stamp.py`):
the variant, the VCOM it carries and whether that voltage was **measured**,
the source it was built from, and the hashes of the files it describes. This
script keeps the project's **index** of those images: which ones exist, what
each is for, where the file is, and whether it has been written.

The manifest is not a second copy of the facts — the stamp is **embedded** in
it, and the hashes come from the stamp, which the script has just checked
against the files on the disk. Nothing here is written by hand except the
prose (what an image is for, what its status is).

The **approval** is in the manifest too, bound to a hash: the write's
preflight (`scripts/board-write-preflight.py`) stands on exactly that binding
— the image must be in the register **and** carry an approval for these
bytes. So the approval is recorded by a command, not by hand-editing the
file: a hand edit is a habit, and the next `add` would replace it.

Since 2026-11-12 the write and its approval are the **agent's** — the owner
lifted the owner-gate (`research/device/write-authorisation.json`, `E-352`) —
so an approval by the agent records the standing authorisation it rests on,
copied from that file, and the preflight accepts it **only** when that
reference is there and the hash binding holds. The owner's own approval of a
specific image still stands.

    python3 scripts/prepared-images.py add \\
        --id board8-panel --archive ~/backups/2026-11-11-board8-panel \\
        --title "the eighth image — the panel drive with the measured VCOM" \\
        --status prepared

    python3 scripts/prepared-images.py approve --id board8-panel \\
        --sha256 <the image's own hash> --by "the owner" --date 2026-11-12 \\
        --scope "the write of this file into the boot partition"

    python3 scripts/prepared-images.py approve --id board8-panel \\
        --sha256 <the image's own hash> --by "the agent" --date 2026-11-12 \\
        --standing-authorisation \\
        --scope "the write of this file into the boot partition"

    python3 scripts/prepared-images.py list
    python3 scripts/prepared-images.py verify

Exit code 0 = the manifest is written / consistent; 1 = something is wrong.
"""

from __future__ import annotations

import argparse
import json
import os
import pathlib
import re
import sys

REPO = pathlib.Path(__file__).resolve().parent.parent
MANIFEST = REPO / "research/device/prepared-images.json"

#: The standing authorisation the **agent's** approval rests on (the owner
#: lifted the owner-gate on 2026-11-12, `E-352`).
AUTHORISATION = REPO / "research/device/write-authorisation.json"

# A day has to be named, so that a claim can be traced back to the session it
# was made in (`E-335` — the same rule the voltage's provenance obeys).
DATE = re.compile(r"^\d{4}-\d{2}-\d{2}\b")

# The status vocabulary. A prepared image is in exactly one of these states,
# and the console shows the word, so the word has to mean one thing.
STATUS_VOCABULARY = ["prepared", "approved", "written", "superseded"]


def load_sibling(name: str):
    """Import a sibling script by file name (they are not a package)."""
    import importlib.util

    path = pathlib.Path(__file__).resolve().parent / name
    spec = importlib.util.spec_from_file_location(path.stem.replace("-", "_"), path)
    module = importlib.util.module_from_spec(spec)
    assert spec.loader is not None
    spec.loader.exec_module(module)
    return module


STAMP = load_sibling("board-image-stamp.py")


class Problem(Exception):
    """Something that makes the manifest untrustworthy."""


def load_manifest() -> dict:
    if not MANIFEST.is_file():
        return {"schema": 1, "status_vocabulary": list(STATUS_VOCABULARY), "images": []}
    try:
        manifest = json.loads(MANIFEST.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as error:
        raise Problem(f"the manifest at {MANIFEST} cannot be read: {error}") from error
    manifest.setdefault("images", [])
    manifest.setdefault("status_vocabulary", list(STATUS_VOCABULARY))
    return manifest


def save_manifest(manifest: dict) -> None:
    MANIFEST.parent.mkdir(parents=True, exist_ok=True)
    MANIFEST.write_text(json.dumps(manifest, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")


def archive_path(stored: str) -> pathlib.Path:
    """The archive directory, as it is on this machine."""
    return pathlib.Path(os.path.expanduser(stored))


def stamp_of(archive: pathlib.Path) -> dict:
    """The stamp in the archive — read and checked against the files."""
    stamp_path = archive / STAMP.STAMP_NAME
    if not stamp_path.is_file():
        raise Problem(
            f"there is no stamp in {archive} — write one first:\n"
            f"    python3 scripts/board-image-stamp.py record {archive} --variant …"
        )
    try:
        stamp = STAMP.read_stamp(stamp_path)
    except STAMP.Problem as error:
        raise Problem(str(error)) from error
    for entry in stamp.get("files", []):
        target = archive / entry["name"]
        if not target.is_file():
            raise Problem(f"the stamp names {entry['name']}, which is not in {archive}")
        digest = STAMP.sha256_of(target)
        if digest != entry["sha256"]:
            raise Problem(
                f"{entry['name']} is {digest} on the disk, but the stamp says "
                f"{entry['sha256']} — the stamp does not describe this file"
            )
    return stamp


def entry_by_id(manifest: dict, image_id: str) -> dict | None:
    for entry in manifest.get("images") or []:
        if entry.get("id") == image_id:
            return entry
    return None


def stamp_hashes(stamp: dict) -> set[str]:
    """The hashes the stamp describes — the image's own bytes."""
    return {
        str(file.get("sha256"))
        for file in ((stamp or {}).get("files") or [])
        if isinstance(file, dict)
    }


def add_entry(args: argparse.Namespace) -> int:
    """Put an image into the manifest — with its stamp, checked."""
    manifest = load_manifest()
    archive = archive_path(args.archive)
    if not archive.is_dir():
        print(f"prepared-images: the archive {archive} does not exist")
        return 1

    try:
        stamp = stamp_of(archive)
    except Problem as error:
        print(f"prepared-images: {error}")
        return 1

    if args.status not in manifest["status_vocabulary"]:
        print(
            f"prepared-images: the status {args.status!r} is not in the vocabulary "
            f"{manifest['status_vocabulary']}"
        )
        return 1

    variant = args.variant or stamp.get("variant")
    if variant != stamp.get("variant"):
        print(
            f"prepared-images: the stamp says the variant is {stamp.get('variant')!r}, "
            f"not {variant!r} — the stamp decides"
        )
        return 1

    entry = {
        "id": args.id,
        "title": args.title,
        "why": args.why,
        "variant": stamp.get("variant"),
        "status": args.status,
        "status_note": args.status_note,
        "written": args.written,
        "archive": args.archive,
        "record": args.record,
        "stamp": stamp,
    }

    # The owner's approval is bound to the **bytes** (`E-271`), and it is the
    # one thing the write's preflight stands on. So it is carried over only
    # when the bytes are the same ones it was given for — and it is never
    # dropped silently: a rebuilt image hashes differently, and the approval
    # for the old bytes says nothing about the new ones.
    previous = entry_by_id(manifest, args.id)
    approval = (previous or {}).get("approval")
    if approval:
        approved_hash = str(approval.get("sha256", ""))
        if approved_hash not in stamp_hashes(stamp):
            print(
                f"prepared-images: {args.id} carries an approval bound to sha256 "
                f"{approved_hash}, and the image in {archive} is not those bytes "
                f"(it describes {sorted(stamp_hashes(stamp))}) — an approval is bound to "
                "the file, not to the recipe (E-271), so it cannot be carried over. "
                "Register the image as 'prepared' and have it approved again."
            )
            return 1
        entry["approval"] = approval
        print(f"==> the approval of {args.id} is carried over (same bytes)")

    # And an entry cannot **say** it is approved without the owner's approval
    # on it: the word is what the preflight reads, and a word nobody can back
    # is a word that means nothing.
    if args.status == "approved" and not entry.get("approval"):
        print(
            f"prepared-images: {args.id} cannot be registered as approved without the "
            "owner's approval on it — use `prepared-images.py approve --id "
            f"{args.id} --sha256 <the image's hash>`"
        )
        return 1

    images = manifest["images"]
    for index, existing in enumerate(images):
        if existing.get("id") == args.id:
            images[index] = entry
            break
    else:
        images.append(entry)

    save_manifest(manifest)
    print(f"==> manifest: {MANIFEST}")
    print(f"==> {entry['id']}: {entry['title']}")
    print(f"==> status: {entry['status']} — {entry['status_note'] or '(no note)'}")
    print(f"==> vcom: {stamp['vcom']['state']}")
    for file_entry in stamp.get("files", []):
        print(f"==> {file_entry['name']}: {file_entry['bytes']} B  sha256 {file_entry['sha256']}")
    return 0


def approve_entry(args: argparse.Namespace) -> int:
    """Record the approval of an image — bound to its hash.

    The write's preflight (`scripts/board-write-preflight.py`) stands on
    exactly that binding: the image must be in the register **and** carry an
    approval for exactly these bytes. So the approval is recorded here, by one
    command, rather than by hand-editing the manifest — a hand edit is a
    habit, and the next `add` would have replaced it.

    Three things are checked, because all three have been wrong before:

    * the hash the approval names must be **one of the files the image's own
      stamp describes** — the approval is bound to the bytes, not to the
      recipe (`E-271`);
    * the day must be named — a date that says only "approved" cannot be
      traced back to the session it was given in (`E-335`, the same rule the
      voltage's provenance obeys);
    * an approval by the **agent** must name the standing authorisation it
      rests on — the owner lifted the owner-gate on 2026-11-12, and the
      agent's approval is accepted only under it (`E-352`).
    """
    manifest = load_manifest()
    entry = entry_by_id(manifest, args.id)
    if entry is None:
        print(
            f"prepared-images: there is no image with the id {args.id!r} — the manifest "
            f"holds {sorted(e.get('id') for e in manifest.get('images') or [])}"
        )
        return 1

    stamp = entry.get("stamp") or {}
    hashes = stamp_hashes(stamp)
    if args.sha256 not in hashes:
        print(
            f"prepared-images: the approval would name sha256 {args.sha256}, which is not "
            f"one of the files {args.id} describes ({sorted(hashes)}) — the approval is "
            "bound to the bytes that were checked, not to the recipe (E-271)"
        )
        return 1

    if not DATE.match(args.date):
        print(
            f"prepared-images: the day {args.date!r} is not a day — it must begin with "
            "YYYY-MM-DD, so that the approval can be traced back to the session it was "
            "given in (E-335)"
        )
        return 1

    if not args.by.strip():
        print("prepared-images: the approval must say who gave it")
        return 1

    # The **agent's** approval rests on the standing authorisation of
    # 2026-11-12 — the owner's words, made a file. The reference is copied
    # from that file rather than typed in, so the id and the day in the
    # register cannot drift away from the authorisation itself (`E-352`).
    standing: dict | None = None
    if getattr(args, "standing_authorisation", False):
        if not AUTHORISATION.is_file():
            print(
                f"prepared-images: the standing authorisation is not in the repository "
                f"({AUTHORISATION}) — the agent's approval rests on it, and it cannot be "
                "recorded against a file that is not there"
            )
            return 1
        try:
            with AUTHORISATION.open(encoding="utf-8") as handle:
                record = json.load(handle)
        except (OSError, ValueError) as error:
            print(f"prepared-images: the standing authorisation cannot be read: {error}")
            return 1
        standing = {"id": record.get("id"), "date": record.get("date")}
        if not standing["id"] or not standing["date"]:
            print(
                "prepared-images: the standing authorisation names no id and no day — "
                "it cannot carry an approval"
            )
            return 1
    elif args.by.strip().lower() == "the agent":
        print(
            "prepared-images: an approval by the agent needs the standing authorisation "
            "it rests on — add --standing-authorisation (the owner lifted the owner-gate "
            "on 2026-11-12, E-352)"
        )
        return 1

    entry["approval"] = {
        "date": args.date,
        "by": args.by,
        "sha256": args.sha256,
        "scope": args.scope,
    }
    if standing:
        entry["approval"]["standing_authorisation"] = standing
    entry["status"] = "approved"
    # An image that is approved is one that has not been written yet.
    entry["written"] = None
    if args.status_note:
        entry["status_note"] = args.status_note

    save_manifest(manifest)
    print(f"==> manifest: {MANIFEST}")
    print(f"==> {args.id}: approved {args.date} by {args.by}")
    print(f"==> sha256 {args.sha256} — the approval is bound to this hash (E-271)")
    print(f"==> scope: {args.scope}")
    return 0


def verify_entry(entry: dict) -> list[str]:
    """Check one entry against the files on the disk. Empty list = it agrees."""
    problems: list[str] = []
    stamp = entry.get("stamp") or {}
    archive = archive_path(entry.get("archive", ""))
    if not archive.is_dir():
        return [f"the archive {entry.get('archive')} is not on this machine"]
    for file_entry in stamp.get("files", []):
        target = archive / file_entry["name"]
        if not target.is_file():
            problems.append(f"{file_entry['name']} is in the stamp but not in {archive}")
            continue
        digest = STAMP.sha256_of(target)
        if digest != file_entry["sha256"]:
            problems.append(
                f"{file_entry['name']} is {digest} on the disk, but the stamp says "
                f"{file_entry['sha256']}"
            )
    return problems


def verify_manifest() -> int:
    manifest = load_manifest()
    print("prepared-images:")
    failures = 0
    for entry in manifest["images"]:
        problems = verify_entry(entry)
        if problems:
            failures += 1
            print(f"  FAIL  {entry.get('id')} — {entry.get('archive')}")
            for problem in problems:
                print(f"        - {problem}")
        else:
            print(f"  PASS  {entry.get('id')} — {entry.get('archive')} ({entry.get('status')})")
    if failures:
        print()
        print(f"prepared-images: FAILED — {failures} of {len(manifest['images'])} do not agree")
        return 1
    print()
    print(f"prepared-images: OK — {len(manifest['images'])} prepared images agree with their stamps")
    return 0


def list_manifest() -> int:
    manifest = load_manifest()
    print(f"prepared images ({len(manifest['images'])}):")
    for entry in manifest["images"]:
        stamp = entry.get("stamp") or {}
        vcom = stamp.get("vcom") or {}
        source = stamp.get("source") or {}
        print()
        print(f"  {entry.get('id')} — {entry.get('title')}")
        print(f"    status:    {entry.get('status')} — {entry.get('status_note') or ''}")
        print(f"    variant:   {entry.get('variant')}  (stamp kind: {stamp.get('kind', '?')})")
        print(f"    vcom:      {vcom.get('state')}")
        print(f"    source:    {source.get('commit') or '?'} — {source.get('state', '')}")
        print(f"    archive:   {entry.get('archive')}")
        for file_entry in stamp.get("files", []):
            print(f"    {file_entry['name']}: {file_entry['bytes']} B  {file_entry['sha256']}")
    return 0


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    sub = ap.add_subparsers(dest="command", required=True)

    add = sub.add_parser("add", help="put a prepared image into the manifest")
    add.add_argument("--id", required=True, help="the image's short name")
    add.add_argument("--archive", required=True,
                     help="where the image's files are (a path, ~ is allowed)")
    add.add_argument("--title", required=True, help="what the image is")
    add.add_argument("--why", default="", help="what the image is for")
    add.add_argument("--status", required=True,
                     help=f"one of: {', '.join(STATUS_VOCABULARY)}")
    add.add_argument("--status-note", default="", help="what that status means, in words")
    add.add_argument("--written", default=None, help="the day the image was written, if it was")
    add.add_argument("--record", default="", help="where the project's record for it is")
    add.add_argument("--variant", default=None,
                     help="the variant — the stamp decides, so this only has to agree")

    sub.add_parser("list", help="print the manifest")
    sub.add_parser("verify", help="check every entry against the files on the disk")

    approve = sub.add_parser(
        "approve",
        help="record the owner's approval of an image, bound to its hash",
    )
    approve.add_argument("--id", required=True, help="the image's short name")
    approve.add_argument("--sha256", required=True,
                         help="the hash the approval is bound to — the image's own bytes")
    approve.add_argument("--by", required=True, help="who gave the approval")
    approve.add_argument("--date", required=True, help="the day it was given (YYYY-MM-DD)")
    approve.add_argument("--scope", default="",
                         help="what the approval covers, in words")
    approve.add_argument("--standing-authorisation", action="store_true",
                         help=("this approval is the AGENT's own: record it against the "
                               "standing authorisation on file (the owner lifted the "
                               "owner-gate on 2026-11-12, E-352)"))
    approve.add_argument("--status-note", default="",
                         help="what the status now means, in words")

    args = ap.parse_args()
    try:
        if args.command == "add":
            return add_entry(args)
        if args.command == "approve":
            return approve_entry(args)
        if args.command == "verify":
            return verify_manifest()
        return list_manifest()
    except Problem as error:
        print(f"prepared-images: {error}")
        return 1


if __name__ == "__main__":
    sys.exit(main())
