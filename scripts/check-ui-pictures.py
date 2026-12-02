#!/usr/bin/env python3
"""Holds the committed pictures of the interface screens to their frames.

`tests/golden/ui-<screen>.pgm` is a picture of a screen, committed so a person
can look at what the tests compare. The manifest (`ui/screens.fnv`) pins the
frame's hash; nothing pinned the **picture** — so a screen could change, the
manifest be re-blessed, and the picture quietly stay from an older run. Three
of them had (2026-12-02).

    python3 scripts/check-ui-pictures.py            # render and compare
    python3 scripts/check-ui-pictures.py --self-test

The check renders the screens again with `apps/ui-harness --out` and compares
every picture byte for byte. A picture that differs from its frame, or a
picture whose screen no longer exists, is a failure. A screen without a
picture is a **note**, not a failure: the pictures are a readable subset of
the manifest (seven of fourteen on 2026-12-02), and this check exists to keep
the ones that exist from going stale — not to insist on a size for the tree.
"""

from __future__ import annotations

import argparse
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
GOLDEN = ROOT / "tests" / "golden"
PREFIX = "ui-"


def render(directory: Path) -> int:
    """Renders every screen into the directory; returns how many were written."""
    result = subprocess.run(
        ["cargo", "run", "-q", "-p", "ui-harness", "--", "--out", str(directory)],
        cwd=ROOT,
        capture_output=True,
        text=True,
        timeout=900,
    )
    if result.returncode != 0:
        sys.stderr.write(result.stderr)
        raise SystemExit("ui-pictures: the harness could not render the screens")
    return len(list(directory.glob("*.pgm")))


def compare(pictures: dict[str, bytes], frames: dict[str, bytes]) -> list[str]:
    """The problems found, empty when the pictures are the frames."""
    problems: list[str] = []
    for name, picture in sorted(pictures.items()):
        frame = frames.get(name)
        if frame is None:
            problems.append(f"{PREFIX}{name}.pgm has no screen of that name")
            continue
        if picture == frame:
            continue
        differing = sum(1 for a, b in zip(picture, frame) if a != b)
        problems.append(
            f"{PREFIX}{name}.pgm differs from its frame "
            f"({differing} bytes, {len(picture)} vs {len(frame)})"
        )
    return problems


def self_test() -> int:
    same = {"reader": b"abc"}
    checks = [
        ("identical pictures pass", compare(same, dict(same)), False),
        ("a changed byte fails", compare({"reader": b"abd"}, dict(same)), True),
        ("a picture without a screen fails", compare({"gone": b"abc"}, dict(same)), True),
        ("a screen without a picture is not a failure", compare({}, dict(same)), False),
    ]
    failures = 0
    for description, problems, should_fail in checks:
        failed = bool(problems)
        if failed != should_fail:
            failures += 1
            print(f"FAIL: {description}: {problems}", file=sys.stderr)
        else:
            print(f"ok: {description}")
    if failures:
        print(f"ui-pictures: self-test FAILED ({failures})", file=sys.stderr)
        return 1
    print(f"ui-pictures: self-test ok ({len(checks)} cases)")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--self-test", action="store_true", help="rehearse the comparison")
    arguments = parser.parse_args()
    if arguments.self_test:
        return self_test()

    pictures: dict[str, bytes] = {}
    for path in sorted(GOLDEN.glob(f"{PREFIX}*.pgm")):
        pictures[path.name[len(PREFIX) : -len(".pgm")]] = path.read_bytes()

    with tempfile.TemporaryDirectory() as directory:
        work = Path(directory)
        count = render(work)
        frames = {path.stem: path.read_bytes() for path in sorted(work.glob("*.pgm"))}

    problems = compare(pictures, frames)
    missing = sorted(set(frames) - set(pictures))
    if problems:
        print(f"==> ui-pictures: {len(problems)} problem(s) of {count} screens")
        for problem in problems:
            print(f"    {problem}")
        print("    Re-render and copy the picture over: a picture that is not the")
        print("    frame misleads the next reader (E-341).")
        return 1
    print(
        f"==> ui-pictures: {len(pictures)} pictures are the frames"
        + (f"; {len(missing)} screens have none: {', '.join(missing)}" if missing else "")
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
