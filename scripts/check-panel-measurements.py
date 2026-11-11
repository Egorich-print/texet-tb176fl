#!/usr/bin/env python3
"""Check that the panel measurements and the constants that consume them agree.

The simulator's panel model is waiting for four numbers, and each of them
lives in a Rust constant:

* what one phase of this board's GC16 waveform costs (`MEASURED_PHASE_MS`);
* what residual a full, a differential and a fast monochrome refresh leave on
  this board's own glass (`MEASURED_RESIDUE_FULL`, `MEASURED_RESIDUE_PARTIAL`,
  `MEASURED_RESIDUE_FAST_MONO`).

Those constants are `None` until the hardware supplies the numbers, and every
tool in the project has to say which kind of claim it is showing. That
discipline is worth nothing if the **number** and its **provenance** can drift
apart: a constant updated on Monday and a provenance string still reading
"not measured" on Friday is a number without a source, and it would be
printed as a measurement.

So the measurements live in **one** file —
`research/simulator/panel-measurements.json` — which carries the value, the
date, the artefact it was read from and that artefact's SHA-256, and this
script checks the Rust constants against it:

    scripts/check-panel-measurements.py

What it checks, per measurement:

1. the record's shape — the schema, the confidence vocabulary, the fields;
2. **a value means a `Some`**: a measured number and a `None` constant cannot
   both be true;
3. the constant carries **the record's number**, to the precision the record
   states;
4. the constant's **provenance names the evidence** the record cites;
5. the constant's provenance names the **artefact's hash** the record states —
   a number that does not say where it came from is a guess;
6. when the artefact is on this machine, **its hash is the recorded one**;
7. the number is **plausible** — a residue is a fraction, a phase costs time.

The record is a *record*: it is written after the measurement, from the
artefact it names, and a field it cannot know stays `null`.
"""

from __future__ import annotations

import hashlib
import json
import pathlib
import re
import sys

REPO = pathlib.Path(__file__).resolve().parent.parent
RECORD = REPO / "research/simulator/panel-measurements.json"

SCHEMA = "texet.panel-measurements/1"

# Where each constant lives, and the name its provenance carries — the two
# are not always spelled alike (`MEASURED_PHASE_MS` → `MEASURED_PHASE_PROVENANCE`).
# The record's `consumer` field must name one of these — the record may not
# point a number at a constant this script does not know about.
SOURCES = {
    "texet_platform_rk29::waveform::MEASURED_PHASE_MS": {
        "path": REPO / "crates/platform-rk29/src/waveform.rs",
        "provenance": "MEASURED_PHASE_PROVENANCE",
    },
    "texet_eink_simulator::MEASURED_RESIDUE_FULL": {
        "path": REPO / "crates/eink-simulator/src/lib.rs",
        "provenance": "MEASURED_RESIDUE_FULL_PROVENANCE",
    },
    "texet_eink_simulator::MEASURED_RESIDUE_PARTIAL": {
        "path": REPO / "crates/eink-simulator/src/lib.rs",
        "provenance": "MEASURED_RESIDUE_PARTIAL_PROVENANCE",
    },
    "texet_eink_simulator::MEASURED_RESIDUE_FAST_MONO": {
        "path": REPO / "crates/eink-simulator/src/lib.rs",
        "provenance": "MEASURED_RESIDUE_FAST_MONO_PROVENANCE",
    },
}

# How many hex digits of the artefact's hash the provenance must carry. The
# full hash lives in the record; the constant carries enough of it to be
# checked against that.
HASH_PREFIX = 16

# A residue is a fraction of the old tone that survived the drive.
RESIDUE_MIN = 0.0
RESIDUE_MAX = 1.0

FAILURES: list[str] = []
PASSES: list[str] = []


def fail(message: str) -> None:
    FAILURES.append(message)
    print(f"    FAIL: {message}")


def ok(message: str) -> None:
    PASSES.append(message)
    print(f"    PASS: {message}")


def read_constant(path: pathlib.Path, name: str, provenance_name: str) -> tuple[str | None, str | None]:
    """Returns (the value's source text, the provenance) of a constant.

    The value's source text is `None` for a `None` constant and `Some(...)`'s
    argument otherwise, so the caller can compare it with the record's number.
    """
    text = path.read_text()
    value = re.search(
        rf"pub const {re.escape(name)}\s*:\s*Option<[^>]+>\s*=\s*(None|Some\(([^)]*)\))\s*;",
        text,
    )
    provenance = re.search(
        rf'pub const {re.escape(provenance_name)}\s*:\s*&str\s*=\s*"((?:[^"\\]|\\.)*)"\s*;',
        text,
        re.DOTALL,
    )
    if value is None:
        return None, None
    return value.group(2), (provenance.group(1) if provenance else None)


def sha256_of(path: pathlib.Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for block in iter(lambda: handle.read(1 << 16), b""):
            digest.update(block)
    return digest.hexdigest()


def check_measurement(key: str, entry: dict) -> None:
    for field in ("value", "confidence", "measured_on", "consumer", "source", "evidence"):
        if field not in entry:
            fail(f"{key}: the record has no '{field}'")
            return
    source = entry["source"]
    for field in ("artefact", "path", "sha256", "reads"):
        if field not in source:
            fail(f"{key}: the record's source has no '{field}'")
            return

    consumer = entry["consumer"]
    if consumer not in SOURCES:
        fail(f"{key}: the record names a constant this check does not know: {consumer}")
        return
    path = SOURCES[consumer]["path"]
    name = consumer.rsplit("::", 1)[1]

    value_text, provenance = read_constant(path, name, SOURCES[consumer]["provenance"])
    if provenance is None:
        fail(f"{key}: {name} has no provenance string — a number without a source is a guess")
        return

    value = entry["value"]
    measured = value is not None

    # 2. a value means a Some, and no value means a None.
    if measured and value_text is None:
        fail(f"{key}: the record says {value} but {name} is still None")
        return
    if not measured and value_text is not None:
        fail(f"{key}: {name} carries {value_text} but the record has no value for it")
        return

    if not measured:
        if entry["confidence"] != "BLOCKED_HARDWARE":
            fail(f"{key}: no value, but the confidence is {entry['confidence']!r}")
            return
        if "not measured" not in provenance:
            fail(f"{key}: {name} has no value, so its provenance must say 'not measured'")
            return
        ok(f"{key}: no measurement yet, and the constant says so")
        return

    # 3. the constant carries the record's number.
    try:
        actual = float(value_text) if value_text is not None else None
    except ValueError:
        fail(f"{key}: {name} carries {value_text!r}, which is not a number")
        return
    expected = float(value)
    if abs(actual - expected) > 1e-6:
        fail(f"{key}: {name} carries {actual}, but the record says {expected}")
        return

    # 4. the provenance names the evidence the record cites.
    if entry["evidence"] not in provenance:
        fail(f"{key}: {name}'s provenance does not cite {entry['evidence']}")
        return

    # 5. the provenance names the artefact's hash.
    digest = source["sha256"]
    if not digest:
        fail(f"{key}: the record has a value but no artefact hash")
        return
    if digest[:HASH_PREFIX] not in provenance:
        fail(f"{key}: {name}'s provenance does not carry the artefact's hash "
             f"({digest[:HASH_PREFIX]}…)")
        return

    if not entry["measured_on"]:
        fail(f"{key}: the record has a value but no date")
        return

    # 6. the artefact on this machine is the one the record names.
    artefact = source["path"]
    if artefact:
        artefact_path = REPO / artefact
        if artefact_path.is_file():
            actual_digest = sha256_of(artefact_path)
            if actual_digest != digest:
                fail(f"{key}: {artefact} hashes to {actual_digest[:16]}…, "
                     f"but the record says {digest[:16]}…")
                return
        else:
            print(f"    note: {artefact} is not on this machine — its hash is a "
                  f"record, not a check")

    # 7. the number is plausible.
    if "RESIDUE" in name and not (RESIDUE_MIN <= expected <= RESIDUE_MAX):
        fail(f"{key}: a residue is a fraction of the old tone, and {expected} is not")
        return
    if "PHASE" in name and expected <= 0:
        fail(f"{key}: a phase costs time, and {expected} ms is not time")
        return

    ok(f"{key}: {name} = {value_text} and its provenance names "
       f"{entry['evidence']} and the artefact")


def main() -> int:
    if not RECORD.is_file():
        print(f"    FAIL: the record is missing: {RECORD}")
        return 1
    try:
        record = json.loads(RECORD.read_text())
    except json.JSONDecodeError as error:
        print(f"    FAIL: the record is not valid JSON: {error}")
        return 1

    if record.get("schema") != SCHEMA:
        print(f"    FAIL: the record's schema is {record.get('schema')!r}, "
              f"not {SCHEMA!r}")
        return 1
    ok(f"the record declares its schema ({SCHEMA})")

    vocabulary = record.get("confidence_vocabulary", {})
    measurements = record.get("measurements", {})
    if not measurements:
        print("    FAIL: the record lists no measurements")
        return 1

    for key, entry in measurements.items():
        check_measurement(key, entry)

        confidence = entry.get("confidence")
        if confidence and confidence not in vocabulary:
            fail(f"{key}: the confidence {confidence!r} is not in the vocabulary")

    print(f"==> {len(PASSES)} checks passed, {len(FAILURES)} failed")
    if FAILURES:
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
