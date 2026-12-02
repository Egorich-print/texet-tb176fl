#!/usr/bin/env python3
"""Check the project's claims: label, evidence and date.

`docs/CLAIMS.md` is the short list of what this project asserts — the facts a
reader is asked to rely on. Each row carries a **label** (how it is known), the
**evidence** (the file or the evidence-entry that carries it) and the day it
was last checked. The labels are the vocabulary `docs/MISSION-STATE.md` uses:

* `hardware-verified` — observed on the board; the row must cite an
  `E-` entry that `research/EVIDENCE-INDEX.md` records;
* `qemu-verified` — observed in the QEMU model;
* `host-verified` — observed on the host (a test, a gate stage, a tool);
* `model` — a design decision or a projection, not a measurement;
* `UNKNOWN` — not established; the row says what is missing.

The check fails when a label is unknown, a cited path does not exist, a
hardware claim has no evidence entry, an id is duplicated, or a claim is
**older than the newest release tag** — a claim that was not checked since the
release is a claim about another tree.

    python3 scripts/check-claims.py
    python3 scripts/check-claims.py --self-test
"""

from __future__ import annotations

import argparse
import datetime as dt
import re
import subprocess
import sys
from dataclasses import dataclass
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CLAIMS = ROOT / "docs" / "CLAIMS.md"
EVIDENCE_INDEX = ROOT / "research" / "EVIDENCE-INDEX.md"

LABELS = {
    "hardware-verified": "observed on the board",
    "qemu-verified": "observed in the QEMU model",
    "host-verified": "observed on the host",
    "model": "a design decision or a projection",
    "UNKNOWN": "not established",
}

PATH_RE = re.compile(r"`([^`]+)`")
EID_RE = re.compile(r"E-[0-9]{3}[a-z]?(?![0-9A-Za-z])")
DATE_RE = re.compile(r"[0-9]{4}-[0-9]{2}-[0-9]{2}")


@dataclass(frozen=True)
class Claim:
    id: str
    text: str
    label: str
    evidence: str
    checked: str


def parse(text: str) -> list[Claim]:
    claims: list[Claim] = []
    for line in text.splitlines():
        line = line.strip()
        if not line.startswith("|"):
            continue
        cells = [cell.strip() for cell in line.strip("|").split("|")]
        if len(cells) != 5:
            continue
        ident, claim, label, evidence, checked = cells
        if not re.fullmatch(r"C-[0-9]{2}", ident):
            continue
        claims.append(Claim(ident, claim, label, evidence, checked))
    return claims


def newest_tag_date() -> dt.date | None:
    """The date of the newest tag, or None when there is no tag to compare."""
    try:
        result = subprocess.run(
            [
                "git",
                "for-each-ref",
                "--sort=-creatordate",
                "--count=1",
                "--format=%(creatordate:short)",
                "refs/tags",
            ],
            cwd=ROOT,
            capture_output=True,
            text=True,
            timeout=20,
        )
    except (OSError, subprocess.TimeoutExpired):
        return None
    if result.returncode != 0:
        return None
    text = result.stdout.strip()
    if not text:
        return None
    try:
        return dt.date.fromisoformat(text)
    except ValueError:
        return None


def check_claims(
    claims: list[Claim],
    evidence_text: str,
    tag_date: dt.date | None,
    today: dt.date | None = None,
) -> list[str]:
    errors: list[str] = []
    seen: set[str] = set()
    for claim in claims:
        if claim.id in seen:
            errors.append(f"{claim.id}: the id is used twice")
        seen.add(claim.id)

        if claim.label not in LABELS:
            errors.append(f"{claim.id}: unknown label {claim.label!r}")

        # The date has to be readable and real. A date in the future is a
        # typo that would defeat the release check below.
        if not DATE_RE.fullmatch(claim.checked):
            errors.append(f"{claim.id}: checked date {claim.checked!r} is not YYYY-MM-DD")
        else:
            try:
                checked = dt.date.fromisoformat(claim.checked)
            except ValueError:
                errors.append(f"{claim.id}: checked date {claim.checked!r} is not a real date")
                checked = None
            if checked is not None:
                if today is not None and checked > today:
                    errors.append(f"{claim.id}: checked date {checked} is in the future")
                if tag_date is not None and checked < tag_date:
                    errors.append(
                        f"{claim.id}: checked {checked}, older than the newest tag {tag_date} — "
                        "re-check it against this tree or move it to UNKNOWN"
                    )

        # Every cited path has to exist. A path in backticks is a path; an
        # E-id is not.
        paths = [
            match
            for match in PATH_RE.findall(claim.evidence)
            if not EID_RE.fullmatch(match)
        ]
        if claim.label != "UNKNOWN" and not paths:
            errors.append(f"{claim.id}: no evidence path is cited")
        for path in paths:
            # A reference may carry an anchor: the path is what has to exist.
            target = path.split("#", 1)[0].strip()
            if not target:
                continue
            if not (ROOT / target).exists():
                errors.append(f"{claim.id}: cited path does not exist: {target}")

        if claim.label == "hardware-verified":
            cited = EID_RE.findall(claim.evidence)
            if not cited:
                errors.append(
                    f"{claim.id}: hardware-verified without an E- entry in the evidence index"
                )
            for eid in cited:
                # The index's own table starts a row with the id in backticks.
                if not re.search(rf"^\|\s*`{re.escape(eid)}`", evidence_text, re.M):
                    errors.append(
                        f"{claim.id}: evidence entry {eid} is not in research/EVIDENCE-INDEX.md"
                    )
    return errors


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--self-test", action="store_true", help="rehearse the rules on synthetic claims")
    args = parser.parse_args(argv)

    if args.self_test:
        return self_test()

    if not CLAIMS.is_file():
        print(f"claims: {CLAIMS.relative_to(ROOT)} is missing", file=sys.stderr)
        return 1
    evidence_text = EVIDENCE_INDEX.read_text(encoding="utf-8", errors="replace") if EVIDENCE_INDEX.is_file() else ""
    claims = parse(CLAIMS.read_text(encoding="utf-8"))
    if not claims:
        print("claims: docs/CLAIMS.md has no C- rows", file=sys.stderr)
        return 1
    tag_date = newest_tag_date()
    errors = check_claims(claims, evidence_text, tag_date)
    if errors:
        print("claims: FAIL", file=sys.stderr)
        for error in errors:
            print(f"  - {error}", file=sys.stderr)
        return 1
    tag = f", newest tag {tag_date}" if tag_date else ""
    print(f"claims: ok ({len(claims)} claims{tag})")
    return 0


def self_test() -> int:
    evidence_text = "```\n| `E-043b` | a fact |\n| `E-183` | another |\n```"
    tag = dt.date(2026, 11, 24)
    good = Claim("C-01", "a claim", "hardware-verified", "`README.md`; E-043b", "2026-12-02")
    unknown = Claim("C-02", "not known", "UNKNOWN", "—", "2026-12-02")

    cases: list[tuple[str, bool, list[Claim]]] = [
        ("a good claim passes", True, [good, unknown]),
        ("an unknown label fails", False, [Claim("C-01", "x", "probably", "`README.md`", "2026-12-02")]),
        ("a missing path fails", False, [Claim("C-01", "x", "host-verified", "`docs/nope.md`", "2026-12-02")]),
        ("hardware without an E-id fails", False, [Claim("C-01", "x", "hardware-verified", "`README.md`", "2026-12-02")]),
        ("an E-id not in the index fails", False, [Claim("C-01", "x", "hardware-verified", "`README.md`; E-999", "2026-12-02")]),
        ("a duplicate id fails", False, [good, good]),
        ("a claim older than the tag fails", False, [Claim("C-01", "x", "host-verified", "`README.md`", "2026-11-01")]),
        ("a bad date fails", False, [Claim("C-01", "x", "host-verified", "`README.md`", "02.12.2026")]),
        ("an UNKNOWN with no path passes", True, [unknown]),
    ]

    failures = 0
    for description, should_pass, claims in cases:
        errors = check_claims(claims, evidence_text, tag, today=dt.date(2026, 12, 2))
        passed = not errors
        if passed != should_pass:
            failures += 1
            print(f"FAIL: {description}: {errors}", file=sys.stderr)
        else:
            print(f"ok: {description}")
    if failures:
        print(f"claims: self-test FAILED ({failures})", file=sys.stderr)
        return 1
    print(f"claims: self-test ok ({len(cases)} cases)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
