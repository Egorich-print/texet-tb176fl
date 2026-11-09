#!/usr/bin/env python3
"""Checks the hardware-test suite's manifest (mission §20.5).

The mission's rule is that a hardware check which has not run on the
physical device must say so — `NOT RUN — HARDWARE REQUIRED` — and must not
claim a result. This script enforces that mechanically, so the rule cannot
quietly stop being true as the manifest is edited.

It checks that:

* the twelve categories mission §20.5 names are all present;
* every test's status is in the declared vocabulary;
* a test that claims a result (**PASS**, **FAIL**, **PARTIAL**) carries at
  least one evidence ID — a result without evidence is not a result;
* a test that claims no result carries none;
* every evidence ID the manifest refers to exists in the evidence index;
* every question the manifest claims to settle is one the index lists.

Usage: scripts/check-hardware-tests.py
"""

from __future__ import annotations

import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
MANIFEST = ROOT / "research/device/hardware-tests.json"
EVIDENCE = ROOT / "research/EVIDENCE-INDEX.md"

# The categories mission §20.5 names.
REQUIRED_CATEGORIES = {
    "uart",
    "timer",
    "ram",
    "storage",
    "wifi",
    "touch",
    "display",
    "frontlight",
    "vpu",
    "suspend-resume",
    "battery",
    "usb-fel",
}

NO_RESULT = "NOT RUN — HARDWARE REQUIRED"
RESULTS = {"PASS", "FAIL", "PARTIAL"}

EVIDENCE_ID = re.compile(r"E-\d+[a-z]?")


def main() -> int:
    failures: list[str] = []

    def check(ok: bool, message: str) -> None:
        if ok:
            print(f"    PASS: {message}")
        else:
            print(f"    FAIL: {message}", file=sys.stderr)
            failures.append(message)

    print("==> hardware test suite (section 20.5)")

    if not MANIFEST.is_file():
        print(f"    FAIL: the manifest {MANIFEST} is missing", file=sys.stderr)
        return 1

    manifest = json.loads(MANIFEST.read_text())
    tests = manifest.get("tests", [])
    check(bool(tests), "the manifest lists tests")

    # The categories the mission names.
    categories = {t.get("category") for t in tests}
    missing = REQUIRED_CATEGORIES - categories
    check(not missing, f"all twelve categories are present (missing: {sorted(missing)})")

    # Every test has the fields the suite needs.
    for test in tests:
        for field in ("id", "category", "title", "status", "probes", "how"):
            if not test.get(field):
                failures.append(f"{test.get('id', '?')} has no {field}")
    check(
        not [f for f in failures if "has no" in f],
        "every test states what it probes and how it is run",
    )

    # The vocabulary.
    vocabulary = set(manifest.get("status_vocabulary", []))
    check(bool(vocabulary), "the manifest declares its status vocabulary")
    for test in tests:
        status = test.get("status")
        if status not in vocabulary:
            failures.append(f"{test.get('id')} has the unknown status {status!r}")

    # The rule: a result needs evidence, and no evidence means no result.
    for test in tests:
        status = test.get("status")
        evidence = test.get("evidence", [])
        if status in RESULTS:
            if not evidence:
                failures.append(f"{test.get('id')} claims {status} with no evidence")
        else:
            if evidence:
                failures.append(
                    f"{test.get('id')} is {status!r} but carries evidence — "
                    "it has no result to carry"
                )
    check(
        not [f for f in failures if "claims" in f or "carries evidence" in f],
        "a test claims a result only with evidence, and never the other way round",
    )

    # The evidence IDs exist, and the questions are ones the index lists.
    index = EVIDENCE.read_text()
    known_evidence = set(EVIDENCE_ID.findall(index))
    known_questions = set(re.findall(r"`(Q-\d+)`", index))
    for test in tests:
        for entry in test.get("related_evidence", []) + test.get("evidence", []):
            if entry not in known_evidence:
                failures.append(f"{test.get('id')} refers to the unknown {entry}")
        for question in test.get("settles", []):
            if question not in known_questions:
                failures.append(f"{test.get('id')} settles the unknown {question}")
    check(
        not [f for f in failures if "unknown" in f],
        "every evidence ID and question the manifest names exists in the index",
    )

    # The human-readable table must not drift from the manifest: it is the
    # form a reader meets first, and a table that says "NOT RUN" about a test
    # that has run is a false statement about the hardware.
    table = ROOT / "research/device/HARDWARE-TESTS.md"
    if table.is_file():
        rows = re.findall(
            r"^\| `(H-\d+)` \|[^|]*\|[^|]*\|[^|]*\|([^|]*)\|([^|]*)\|",
            table.read_text(),
            re.M,
        )
        seen: set[str] = set()
        for hid, status, evidence_cell in rows:
            test = next((t for t in tests if t.get("id") == hid), None)
            if test is None:
                failures.append(f"{hid} is in the table but not in the manifest")
                continue
            seen.add(hid)
            table_status = status.strip().split()[0] if status.strip() else ""
            if table_status != test["status"].split()[0]:
                failures.append(
                    f"{hid}: the table says {table_status!r}, the manifest says {test['status']!r}"
                )
            table_evidence = set(EVIDENCE_ID.findall(evidence_cell))
            manifest_evidence = set(test.get("evidence", []))
            if not table_evidence <= manifest_evidence:
                failures.append(f"{hid}: the table claims evidence the manifest does not have")
            if test["status"] in RESULTS and not table_evidence:
                failures.append(f"{hid} claims {test['status']} but the table shows no evidence")
        for test in tests:
            if test.get("id") not in seen:
                failures.append(f"{test.get('id')} is in the manifest but not in the table")
    check(
        not [f for f in failures if "table" in f or "manifest" in f],
        "the human-readable table agrees with the manifest",
    )

    # While the device is absent, nothing may claim to have run — the rule
    # above already enforces that a claim needs evidence, so what is left is
    # to report the state of the suite.
    ran = [t for t in tests if t.get("status") in RESULTS]
    print(
        f"    {len(tests)} hardware tests: {len(tests) - len(ran)} "
        f"{NO_RESULT}, {len(ran)} with a result"
    )

    if failures:
        print("==> hardware test suite: FAILED", file=sys.stderr)
        for failure in failures:
            print(f"    - {failure}", file=sys.stderr)
        return 1

    print("==> hardware test suite: OK")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
