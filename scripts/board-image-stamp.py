#!/usr/bin/env python3
"""Write and check the stamp a prepared board image carries.

Why this exists
---------------

The image the owner writes is **one-shot** and owner-gated, and the file
alone does not say what it is. The fifth image (the VCOM probe) and the
eighth (the panel drive, with a *measured* VCOM baked in) differ by one
compile-time constant — and the file's SHA-256 cannot tell them apart
either, because it changes with the build path. The build *prints* the
constant, but the print is gone when the session is over and the file is
still on the disk.

So the build leaves a **stamp** next to the image: what it is, which VCOM it
carries and whether that voltage was **measured** or is the project's own
default, which source it was built from, and the hashes of the files it
describes.

`verify` re-hashes the files and refuses a stamp that does not match them —
so a stamp can never describe an image that is not the one on the disk, and
a stale stamp is caught before a write, not after it.

    python3 scripts/board-image-stamp.py write /tmp/ram-boot \\
        --variant probe --features "default,vcom-probe" \\
        --file our-boot.bin --file tb176fl-kernel.bin

    python3 scripts/board-image-stamp.py verify /tmp/ram-boot
    python3 scripts/board-image-stamp.py verify /tmp/ram-boot --image our-boot.bin

    python3 scripts/board-image-stamp.py record ~/backups/2026-11-10-board7-i2c-event \\
        --variant probe --vcom-mv 1500 --source-commit 8cb7b32

Exit code 0 = the stamp and the files agree; 1 = they do not (or there is no
stamp); 2 = usage error.

# Two kinds of stamp
#
# `write` is the **build's** own stamp: it is written at build time, so every
# field in it is machine truth (the variant the build chose, the voltage it
# compiled in, the commit it was built from). `record` is the stamp of an image
# that was built **before** stamps existed — it is written afterwards, from the
# project's own record, and it says so in its `kind`. A reader can therefore
# tell a fact of the build from a transcription of the record, and never has
# to guess which one it is looking at.
"""

from __future__ import annotations

import argparse
import datetime as dt
import hashlib
import json
import pathlib
import subprocess
import sys

REPO = pathlib.Path(__file__).resolve().parent.parent

STAMP_NAME = "board-image.stamp.json"
STAMP_SCHEMA = 1

# The files a stamp describes by default: the loader's container and the flat
# kernel it carries.
DEFAULT_FILES = ("our-boot.bin", "tb176fl-kernel.bin")


class Problem(Exception):
    """Something that makes the stamp untrustworthy."""


def sha256_of(path: pathlib.Path) -> str:
    """The file's SHA-256, read in blocks (the images are megabytes)."""
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for block in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(block)
    return digest.hexdigest()


def read_stamp(path: pathlib.Path) -> dict:
    """Read a stamp and refuse one that is not ours.

    A stamp is a statement about a file; a stamp that cannot be read is a
    statement nobody can check, so the readers refuse it rather than guess.
    """
    try:
        stamp = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as error:
        raise Problem(f"the stamp at {path} cannot be read: {error}") from error
    if not isinstance(stamp, dict):
        raise Problem(f"the stamp at {path} is not an object")
    if stamp.get("schema") != STAMP_SCHEMA:
        raise Problem(
            f"the stamp at {path} has schema {stamp.get('schema')}, not "
            f"{STAMP_SCHEMA} — it was written by another version"
        )
    return stamp


def git_state() -> dict:
    """The source the build came from — the commit and the branch."""
    state: dict = {}
    for key, args in (("commit", ["rev-parse", "HEAD"]), ("branch", ["rev-parse", "--abbrev-ref", "HEAD"])):
        try:
            out = subprocess.run(
                ["git", "-C", str(REPO), *args], capture_output=True, text=True, timeout=20
            )
        except (OSError, subprocess.SubprocessError):
            continue
        if out.returncode == 0:
            state[key] = out.stdout.strip()
    return state


def vcom_state(millivolts: int | None, measured: str | None, source: str | None = None) -> dict:
    """What the image says about its VCOM — and whether that is a fact.

    A voltage without a measurement is not a measurement: the kernel's own
    default (1500 mV) is the project's own candidate, not a factory value
    (`E-252`, `E-261`, `E-304`), so an image built without
    `TEXET_VCOM_MEASURED` says so — in the file, where the person deciding
    can see it.
    """
    if millivolts is None:
        return {
            "mv": None,
            "code": None,
            "measured": None,
            # ⚠ The wording matters here: the **probe** image does bring the
            # rail up (it holds it for the owner's meter) — what it never does
            # is put the bias on the **glass**. So this state says what the
            # image does not do, and does not claim the rail is untouched.
            "state": "not the panel's bias — this image holds the rail up for a "
            "measurement and never touches the glass",
        }
    if measured:
        return {
            "mv": millivolts,
            "code": millivolts // 10,
            "measured": measured,
            "source": None,
            "state": f"measured — {measured}",
        }
    if source:
        # ⚠ The wording matters here as much as in the measured case: this
        # number is **not** a meter reading of the rail. It is a value read
        # out of a register (the factory's own held VCOM code, read through
        # the factory's working I2C stack) — traceable, and the voltage the
        # factory itself programs on this board, but a register read.
        return {
            "mv": millivolts,
            "code": millivolts // 10,
            "measured": None,
            "source": source,
            "state": f"a traced value, NOT a measurement of the rail — {source}",
        }
    return {
        "mv": millivolts,
        "code": millivolts // 10,
        "measured": None,
        "state": "UNCONFIRMED — the project's own default, not a measured voltage",
    }


def make_stamp(args: argparse.Namespace, kind: str) -> dict:
    """The stamp itself — the same shape, whether the build or the record wrote it."""
    out_dir: pathlib.Path = args.out_dir
    if not out_dir.is_dir():
        print(f"board-image-stamp: {out_dir} is not a directory")
        return {}

    # `action="append"` with a non-empty default makes argparse **add** the
    # default to whatever was passed — so every file was listed twice, once
    # from the default and once from the command line. The default is applied
    # here instead, where "no --file at all" is still a decision.
    names = list(args.file) if args.file else list(DEFAULT_FILES)

    files = []
    for name in names:
        path = out_dir / name
        if not path.is_file():
            print(f"board-image-stamp: {path} does not exist")
            return {}
        files.append(
            {
                "name": name,
                "bytes": path.stat().st_size,
                "sha256": sha256_of(path),
            }
        )

    now = dt.datetime.now(dt.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    stamp = {
        "schema": STAMP_SCHEMA,
        "kind": kind,
        "variant": args.variant,
        "features": args.features,
        "vcom": vcom_state(args.vcom_mv, args.vcom_measured, args.vcom_source),
        "source": source_state(args, kind),
        "files": files,
    }
    if kind == "build":
        stamp["built_at"] = now
    else:
        stamp["recorded_at"] = now
        stamp["note"] = args.note
    return stamp


def source_state(args: argparse.Namespace, kind: str) -> dict:
    """Where the image came from — the build's own answer, or the record's.

    The build knows its own tree, so it says so itself. A record stamp has no
    such luxury: it names the commit the project's record gives, and leaves
    the field empty and named as UNKNOWN when the record does not name one.
    """
    if kind == "build":
        state = git_state()
        state["state"] = "the tree the build ran in"
        return state
    commit = getattr(args, "source_commit", None)
    branch = getattr(args, "source_branch", None)
    if commit:
        return {"commit": commit, "branch": branch, "state": "the project's record"}
    return {
        "commit": None,
        "branch": None,
        "state": "UNKNOWN — the image was built before the stamp existed and the "
        "record does not name a commit",
    }


def write_stamp(args: argparse.Namespace) -> int:
    """The build's own stamp."""
    stamp = make_stamp(args, "build")
    if not stamp:
        return 1
    return emit(args.out_dir, stamp)


def record_stamp(args: argparse.Namespace) -> int:
    """A stamp for an image that was built before stamps existed.

    It is a **transcription of the project's record**, not a fact of the
    build: the hashes are of the files as they are on the disk now, and the
    stamp says in its `kind` that it was written after the build. The fields
    it cannot know — the build's own commit, when it was built — are left
    empty and named as UNKNOWN rather than filled with a guess.
    """
    stamp = make_stamp(args, "record")
    if not stamp:
        return 1
    return emit(args.out_dir, stamp)


def emit(out_dir: pathlib.Path, stamp: dict) -> int:
    """Write the stamp out and say what it says."""
    path = out_dir / STAMP_NAME
    path.write_text(json.dumps(stamp, indent=2) + "\n", encoding="utf-8")

    print(f"==> stamp: {path}")
    print(f"==> kind: {stamp['kind']}")
    print(f"==> variant: {stamp['variant']}  features: {stamp['features']}")
    print(f"==> vcom: {stamp['vcom']['state']}")
    source = stamp["source"]
    if source.get("commit"):
        print(f"==> source: {source['commit']} ({source.get('branch')}) — {source['state']}")
    else:
        print(f"==> source: {source['state']}")
    for entry in stamp["files"]:
        print(f"==> {entry['name']}: {entry['bytes']} B  sha256 {entry['sha256']}")
    return 0


def verify_stamp(args: argparse.Namespace) -> int:
    out_dir: pathlib.Path = args.out_dir
    path = out_dir / STAMP_NAME
    if not path.is_file():
        print(f"board-image-stamp: no stamp at {path}")
        return 1
    try:
        stamp = read_stamp(path)
    except Problem as error:
        print(f"board-image-stamp: {error}")
        return 1

    wanted = args.image
    problems: list[str] = []
    checked = 0
    for entry in stamp.get("files", []):
        if wanted and entry["name"] != wanted:
            continue
        checked += 1
        target = out_dir / entry["name"]
        if not target.is_file():
            problems.append(f"{entry['name']} is in the stamp but not on the disk")
            continue
        digest = sha256_of(target)
        if digest != entry["sha256"]:
            problems.append(
                f"{entry['name']} is {digest} on the disk, but the stamp says "
                f"{entry['sha256']} — the stamp does not describe this file"
            )
            continue
        print(f"  PASS  {entry['name']}: {digest}")

    if wanted and checked == 0:
        print(f"board-image-stamp: the stamp does not describe {wanted}")
        return 1

    vcom = stamp.get("vcom", {})
    print(f"  ----  kind: {stamp.get('kind', 'build (before the stamp said so)')}"
          f"  variant: {stamp.get('variant')}  features: {stamp.get('features')}")
    print(f"  ----  vcom: {vcom.get('state')}")
    source = stamp.get("source", {})
    if source:
        print(f"  ----  source: {source.get('commit') or '?'} ({source.get('branch') or '?'})"
              f" — {source.get('state', '')}")
    when = stamp.get("built_at") or stamp.get("recorded_at")
    print(f"  ----  {'built' if stamp.get('built_at') else 'recorded'}: {when}")

    if problems:
        print()
        print("board-image-stamp: FAILED — the stamp does not describe these files:")
        for problem in problems:
            print(f"  - {problem}")
        return 1

    print()
    print("board-image-stamp: OK — the stamp and the files agree")
    return 0


def add_common(sub: argparse.ArgumentParser, kind: str) -> None:
    """The arguments both kinds of stamp take."""
    sub.add_argument("out_dir", type=pathlib.Path, help="the directory holding the images")
    sub.add_argument("--variant", default="probe", help="the board variant the image was built for")
    sub.add_argument("--features", default="", help="the cargo features the image was built with")
    sub.add_argument("--vcom-mv", type=int, default=None,
                     help="the VCOM voltage in millivolts, if the image programs one")
    sub.add_argument("--vcom-measured", default=None,
                     help="when the voltage was measured — a voltage without a measurement is not one")
    sub.add_argument("--vcom-source", default=None,
                     help="where a voltage that is not a measurement came from — a date, a note")
    sub.add_argument("--file", action="append", default=None,
                     help="a file in the directory the stamp describes (repeatable; "
                          "default: " + ", ".join(DEFAULT_FILES) + ")")
    if kind == "record":
        sub.add_argument("--source-commit", default=None,
                         help="the commit the project's record names for the build")
        sub.add_argument("--source-branch", default=None,
                         help="the branch the project's record names for the build")
        sub.add_argument("--note", default="",
                         help="where the record for this image is (a document and a section)")


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    sub = ap.add_subparsers(dest="command", required=True)

    write = sub.add_parser("write", help="write the build's stamp for the files in a directory")
    add_common(write, "build")

    record = sub.add_parser("record", help="write a stamp from the record, for an image "
                                           "that was built before stamps existed")
    add_common(record, "record")

    verify = sub.add_parser("verify", help="check a stamp against the files it describes")
    verify.add_argument("out_dir", type=pathlib.Path, help="the directory holding the images")
    verify.add_argument("--image", default=None, help="check only this file of the stamp")

    args = ap.parse_args()
    if args.command == "write":
        return write_stamp(args)
    if args.command == "record":
        return record_stamp(args)
    return verify_stamp(args)


if __name__ == "__main__":
    sys.exit(main())
