#!/usr/bin/env python3
"""Regression test for the manifest's own commands — the approval in particular.

Why this exists
---------------

The write is **owner-gated**, and the owner's approval is the one thing the
write's preflight stands on: the image must be in the register **and** carry
the owner's approval for exactly these bytes (`scripts/board-write-preflight.py`,
`E-271`). Two holes were open in that chain, and this test closes them by
watching the commands refuse:

1. **The approval could be erased by a routine command.** `prepared-images.py
   add` built every entry from scratch, so re-registering an image dropped the
   approval block with it — a habit, not a mechanism. Now the approval is
   carried over when the bytes are the same ones it was given for, and the
   command **refuses** when they are not: an approval is bound to the file,
   not to the recipe (`E-271`).

2. **The approval could only be recorded by hand.** It was written by editing
   the manifest's JSON — which is exactly what (1) then threw away. Now
   `prepared-images.py approve` records it, and refuses an approval whose hash
   is not one of the files the image describes, or whose day is not a day
   (`E-335`).

No device, no flash, no write: the manifest is a temporary file here, and the
image is a synthetic one.

Exit codes: 0 = all checks passed, 1 = a check failed.
"""

from __future__ import annotations

import argparse
import contextlib
import hashlib
import importlib.util
import io
import json
import pathlib
import shutil
import sys
import tempfile

ROOT = pathlib.Path(__file__).resolve().parents[2]

FAILURES: list[str] = []


def load(path: pathlib.Path, name: str):
    spec = importlib.util.spec_from_file_location(name, path)
    if spec is None or spec.loader is None:  # pragma: no cover - a broken tree
        print(f"FAIL: cannot load {path}", file=sys.stderr)
        sys.exit(1)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


pi = load(ROOT / "scripts" / "prepared-images.py", "prepared_images")
stamp_mod = load(ROOT / "scripts" / "board-image-stamp.py", "board_image_stamp")


def check(ok: bool, message: str) -> None:
    if ok:
        print(f"  PASS  {message}")
    else:
        print(f"  FAIL  {message}")
        FAILURES.append(message)


def refuses(function, needle: str, message: str) -> None:
    """The command must refuse, and say why.

    The commands print their refusal and return a non-zero code (they are
    meant to be run from a shell), so the refusal is read from what they say
    and from the code they return — not from an exception.
    """
    buffer = io.StringIO()
    with contextlib.redirect_stdout(buffer):
        code = function()
    said = buffer.getvalue()
    if code == 0:
        check(False, message + " (the command returned success)")
        return
    check(needle in said, f"{message} (it said: {said.strip()[:160]})")


def make_archive(root: pathlib.Path, name: str, payload: bytes) -> tuple[pathlib.Path, str]:
    """A synthetic archive: the loader's container and a stamp that describes it."""
    archive = root / name
    archive.mkdir(parents=True)
    image = archive / "our-boot.bin"
    image.write_bytes(payload)
    digest = hashlib.sha256(payload).hexdigest()
    stamp = {
        "schema": 1,
        "kind": "build",
        "variant": "probe",
        "features": "rk2918,vcom-probe",
        "vcom": {
            "mv": 1500,
            "code": 150,
            "measured": None,
            "state": "UNCONFIRMED — the project's own default, not a measured voltage",
        },
        "source": {"commit": "0" * 40, "branch": "feature/seventh-image", "state": "a test"},
        "files": [{"name": "our-boot.bin", "bytes": len(payload), "sha256": digest}],
    }
    (archive / stamp_mod.STAMP_NAME).write_text(json.dumps(stamp, indent=2), encoding="utf-8")
    return archive, digest


def args_for(**kwargs) -> argparse.Namespace:
    return argparse.Namespace(**kwargs)


def main() -> int:
    root = pathlib.Path(tempfile.mkdtemp(prefix="prepared-images-test-"))
    try:
        manifest = root / "prepared-images.json"
        manifest.write_text(
            json.dumps({"schema": 1, "status_vocabulary": list(pi.STATUS_VOCABULARY), "images": []}),
            encoding="utf-8",
        )
        # The module writes to its own MANIFEST constant — point it at ours.
        pi.MANIFEST = manifest

        archive, digest = make_archive(root, "archive-one", b"the image's bytes")
        other, other_digest = make_archive(root, "archive-two", b"other bytes")

        print("the approval can only be recorded by a command")
        refuses(
            lambda: pi.approve_entry(args_for(id="nobody", sha256=digest, by="the owner",
                                              date="2026-11-12", scope="the write",
                                              status_note="")),
            "no image with the id",
            "an approval for an image the manifest does not hold is refused",
        )
        refuses(
            lambda: pi.approve_entry(args_for(id="", sha256=digest, by="the owner",
                                              date="2026-11-12", scope="the write",
                                              status_note="")),
            "no image with the id",
            "an approval for no image at all is refused",
        )

        # Register the image first — it can only be approved once it is in.
        pi.add_entry(args_for(id="image-one", archive=str(archive),
                              title="the first test image", why="to test the rules",
                              status="prepared", status_note="built by a test",
                              written=None, record="scripts/tests/test-prepared-images.py",
                              variant=None))
        entry = pi.entry_by_id(pi.load_manifest(), "image-one")
        check(entry is not None, "the image is in the manifest")
        check(not entry.get("approval"), "a prepared image carries no approval")

        refuses(
            lambda: pi.approve_entry(args_for(id="image-one", sha256=other_digest,
                                              by="the owner", date="2026-11-12",
                                              scope="the write", status_note="")),
            "not one of the files",
            "an approval for a hash the image does not have is refused",
        )
        refuses(
            lambda: pi.approve_entry(args_for(id="image-one", sha256=digest, by="the owner",
                                              date="yesterday", scope="the write",
                                              status_note="")),
            "not a day",
            "an approval whose day is not a day is refused",
        )
        refuses(
            lambda: pi.approve_entry(args_for(id="image-one", sha256=digest, by="  ",
                                              date="2026-11-12", scope="the write",
                                              status_note="")),
            "must say who gave it",
            "an approval that says nobody gave it is refused",
        )
        refuses(
            lambda: pi.approve_entry(args_for(id="image-one", sha256=digest, by="the agent",
                                              date="2026-11-12", scope="the write",
                                              status_note="", standing_authorisation=False)),
            "needs the standing authorisation",
            "the agent's approval without the standing authorisation is refused",
        )
        check(
            not pi.entry_by_id(pi.load_manifest(), "image-one").get("approval"),
            "none of the refusals wrote an approval",
        )

        pi.approve_entry(args_for(id="image-one", sha256=digest, by="the owner",
                                  date="2026-11-12",
                                  scope="the write of this file into the boot partition",
                                  status_note="approved by the owner on 2026-11-12"))
        entry = pi.entry_by_id(pi.load_manifest(), "image-one")
        check(entry.get("status") == "approved", "the approved image says so")
        check(
            (entry.get("approval") or {}).get("sha256") == digest,
            "the approval is bound to the image's own hash",
        )
        check(
            (entry.get("approval") or {}).get("date") == "2026-11-12",
            "the approval names the day it was given",
        )
        check(entry.get("written") is None, "an approved image does not claim to be written")

        print("and the agent's own approval names the standing authorisation")
        pi.approve_entry(args_for(id="image-one", sha256=digest, by="the agent",
                                  date="2026-11-12",
                                  scope="the write of this file into the boot partition",
                                  status_note="approved by the agent on 2026-11-12",
                                  standing_authorisation=True))
        entry = pi.entry_by_id(pi.load_manifest(), "image-one")
        standing = (entry.get("approval") or {}).get("standing_authorisation") or {}
        check(
            standing.get("id") == "write-authorisation-2026-11-12",
            "the agent's approval names the standing authorisation on file",
        )
        check(
            standing.get("date") == "2026-11-12",
            "and the day that authorisation was given on",
        )

        print("a routine command cannot take the approval away")
        pi.add_entry(args_for(id="image-one", archive=str(archive),
                              title="the first test image", why="to test the rules",
                              status="prepared", status_note="built by a test",
                              written=None, record="scripts/tests/test-prepared-images.py",
                              variant=None))
        entry = pi.entry_by_id(pi.load_manifest(), "image-one")
        check(
            (entry.get("approval") or {}).get("sha256") == digest,
            "re-registering the same bytes carries the approval over",
        )

        print("and it cannot be carried over to other bytes")
        before = json.dumps(pi.load_manifest(), sort_keys=True)
        refuses(
            lambda: pi.add_entry(args_for(id="image-one", archive=str(other),
                                          title="the first test image", why="to test the rules",
                                          status="prepared", status_note="built by a test",
                                          written=None, record="scripts/tests/test-prepared-images.py",
                                          variant=None)),
            "cannot be carried over",
            "re-registering an image whose bytes changed is refused",
        )
        after = json.dumps(pi.load_manifest(), sort_keys=True)
        check(before == after, "the refused command left the manifest untouched")

        print("and an image cannot say it is approved with nobody's approval")
        refuses(
            lambda: pi.add_entry(args_for(id="image-two", archive=str(other),
                                          title="the second test image", why="to test the rules",
                                          status="approved", status_note="",
                                          written=None, record="scripts/tests/test-prepared-images.py",
                                          variant=None)),
            "without the owner's approval",
            "an image cannot be registered as approved with no approval on it",
        )
        check(
            pi.entry_by_id(pi.load_manifest(), "image-two") is None,
            "the refused command registered nothing",
        )
    finally:
        shutil.rmtree(root, ignore_errors=True)

    print()
    if FAILURES:
        print(f"test-prepared-images: FAILED — {len(FAILURES)} check(s) failed")
        return 1
    print("test-prepared-images: all checks passed")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
