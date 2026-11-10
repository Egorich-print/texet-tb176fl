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

    python3 scripts/prepared-images.py add \\
        --id board8-panel --archive ~/backups/2026-11-11-board8-panel \\
        --title "the eighth image — the panel drive with the measured VCOM" \\
        --status prepared

    python3 scripts/prepared-images.py list
    python3 scripts/prepared-images.py verify

Exit code 0 = the manifest is written / consistent; 1 = something is wrong.
"""

from __future__ import annotations

import argparse
import json
import os
import pathlib
import sys

REPO = pathlib.Path(__file__).resolve().parent.parent
MANIFEST = REPO / "research/device/prepared-images.json"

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

    args = ap.parse_args()
    try:
        if args.command == "add":
            return add_entry(args)
        if args.command == "verify":
            return verify_manifest()
        return list_manifest()
    except Problem as error:
        print(f"prepared-images: {error}")
        return 1


if __name__ == "__main__":
    sys.exit(main())
