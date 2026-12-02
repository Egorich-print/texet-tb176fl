#!/usr/bin/env python3
"""Checks the desktop companion's browser fallback data against its sources.

Why this exists
---------------

The companion answers the console from its **Rust backend** in the native
shell, and falls back to a **mock dataset** when it runs in a browser. The
mocks are dumps of the very sources the backend reads, so they cannot carry
a number the project does not have — **as long as they are regenerated when
the source moves**.

Nothing checked that, and the mock of the prepared images went **eight images
out of date**: the browser showed three images while the manifest held
eleven, and the image the owner had just approved was not among them. The
native shell reads the manifest live, so the rot was invisible in the window
and visible only in the browser — which is where a newcomer would look.

This script enforces the tie mechanically:

* `prepared-images.mock.json` must be **the manifest, projected exactly the
  way the backend's `PreparedImage` projects it** — the machine-independent
  fields only, because whether an archive sits on this machine is the
  machine's business and not the data's;
* the other mocks must be **byte-for-byte** what their dumper prints — the
  E-Ink facts, the register map, the interface's layout and the **sample
  documents** the browser offers to open.

Usage:
    scripts/check-companion-mocks.py --images   # no cargo needed
    scripts/check-companion-mocks.py --dumps    # needs the companion in scope
"""

from __future__ import annotations

import copy
import json
import pathlib
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
MOCKS = ROOT / "apps/desktop-companion/src/lib"
MANIFEST = ROOT / "research/device/prepared-images.json"

#: The dumper binary, the mock it fills, and the package it lives in.
DUMPERS = (
    ("desktop-companion", "dump-eink-facts", "eink-facts.mock.json"),
    ("desktop-companion", "dump-register-map", "register-map.mock.json"),
    ("ui-layout-dump", "ui-layout-dump", "ui-layout.mock.json"),
    # The sample documents: the browser's list of them was a hand-written
    # pair of names, and the documents the owner would have wanted to open
    # were in neither it nor any check (`E-336`).
    ("desktop-companion", "dump-fixtures", "fixtures.mock.json"),
)


def project(image: dict) -> dict:
    """The manifest's image as the backend's `PreparedImage` projects it.

    The backend flattens the stamp into the entry, renames the stamp's `kind`
    to `stamp_kind`, and adds two machine-dependent flags of its own
    (`archive_present`, and `present` on every file). Those two are dropped
    here — they describe the machine, not the data.

    The stamp's own `schema`, `note`, `recorded_at` and `built_at` are
    dropped **with** the stamp: the backend's entry does not carry them.
    The stamp's `container` is **not** dropped: it is the name of the file
    among the ones it describes that is the loader's container — the
    project's own images call it `our-boot.bin`, and the factory restore's
    payload names itself (`E-352`).

    The entry's `approval` block **is** carried — the backend has it as
    `Option<PreparedApproval>`, so it is `null` for an image nobody approved
    and an object with the four fields otherwise. A field the manifest does
    not mention becomes the empty string, because the backend's defaults are
    the empty string too.
    """
    stamp = image["stamp"]
    out = {key: value for key, value in image.items() if key != "stamp"}
    # The backend's optional fields are always present — `null` when the
    # manifest simply does not mention them. The projection says so, so a
    # missing key and a null are the same thing here.
    out["written"] = image.get("written")
    out["stamp_kind"] = stamp["kind"]
    out["container"] = stamp.get("container") or "our-boot.bin"
    out["features"] = stamp["features"]
    out["vcom"] = {
        "mv": stamp["vcom"].get("mv"),
        "code": stamp["vcom"].get("code"),
        "measured": stamp["vcom"].get("measured"),
        # Where a voltage that is **not** a meter reading came from — the
        # factory's own held register, for instance.
        "source": stamp["vcom"].get("source"),
        "state": stamp["vcom"]["state"],
    }
    out["source"] = {
        "commit": stamp["source"].get("commit"),
        "branch": stamp["source"].get("branch"),
        "state": stamp["source"]["state"],
    }
    out["files"] = [
        {key: value for key, value in file.items() if key != "present"}
        for file in stamp["files"]
    ]
    approval = image.get("approval")
    out["approval"] = (
        None
        if approval is None
        else {
            "date": approval.get("date", ""),
            "by": approval.get("by", ""),
            "sha256": approval.get("sha256", ""),
            "scope": approval.get("scope", ""),
        }
    )
    return out


def strip_machine_flags(image: dict) -> dict:
    """The mock's image without the two flags that describe this machine."""
    out = copy.deepcopy(image)
    out.pop("archive_present", None)
    for file in out.get("files", []):
        file.pop("present", None)
    return out


def check_images() -> list[str]:
    """The prepared-images mock against the manifest."""
    failures: list[str] = []
    mock = json.loads((MOCKS / "prepared-images.mock.json").read_text())
    manifest = json.loads(MANIFEST.read_text())

    mock_by_id = {image["id"]: image for image in mock}
    manifest_by_id = {image["id"]: image for image in manifest["images"]}

    for missing in sorted(set(manifest_by_id) - set(mock_by_id)):
        failures.append(
            f"{missing}: the manifest has it, the browser's mock does not "
            f"— regenerate it (the mock is what the browser shows)"
        )
    for extra in sorted(set(mock_by_id) - set(manifest_by_id)):
        failures.append(f"{extra}: the browser's mock has it, the manifest does not")

    for image_id in sorted(set(mock_by_id) & set(manifest_by_id)):
        expected = project(manifest_by_id[image_id])
        actual = strip_machine_flags(mock_by_id[image_id])
        if expected != actual:
            differing = sorted(
                key
                for key in set(expected) | set(actual)
                if expected.get(key) != actual.get(key)
            )
            failures.append(
                f"{image_id}: the mock and the manifest disagree about "
                f"{', '.join(differing)}"
            )
    return failures


def check_dumps() -> list[str]:
    """The other three mocks against the dumpers that fill them."""
    failures: list[str] = []
    for package, binary, mock_name in DUMPERS:
        mock_path = MOCKS / mock_name
        result = subprocess.run(
            ["cargo", "run", "-q", "-p", package, "--bin", binary],
            cwd=ROOT,
            capture_output=True,
            text=True,
        )
        if result.returncode != 0:
            tail = result.stderr.strip().splitlines()[-1:] or ["(no message)"]
            failures.append(
                f"{mock_name}: the dumper did not run ({tail[0]}) — the "
                f"companion has to be in the cargo scope for this check"
            )
            continue
        expected = result.stdout.encode()
        actual = mock_path.read_bytes()
        if expected != actual:
            failures.append(
                f"{mock_name}: the mock is not what `{binary}` prints today — "
                f"regenerate it "
                f"(cargo run -q -p {package} --bin {binary} > {mock_path.name})"
            )
    return failures


def main(argv: list[str]) -> int:
    mode = argv[0] if argv else ""
    if mode not in ("--images", "--dumps"):
        print(__doc__)
        return 2

    failures = check_images() if mode == "--images" else check_dumps()

    if mode == "--images":
        mock = json.loads((MOCKS / "prepared-images.mock.json").read_text())
        manifest = json.loads(MANIFEST.read_text())
        print(
            f"    the browser's mock of the prepared images: {len(mock)} of "
            f"{len(manifest['images'])} — the manifest's own count"
        )
    else:
        for _, _, mock_name in DUMPERS:
            print(f"    the browser's mock: {mock_name}")

    if failures:
        print("==> companion mocks: FAILED", file=sys.stderr)
        for failure in failures:
            print(f"    - {failure}", file=sys.stderr)
        return 1

    print("==> companion mocks: OK")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
