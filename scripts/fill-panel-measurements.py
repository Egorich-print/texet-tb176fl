#!/usr/bin/env python3
"""Fill a panel measurement from a reading — the record **and** the constant.

Why this exists
---------------
The simulator's panel model waits for four numbers, and each of them has to
live in **two** places: a **record** (`research/simulator/panel-measurements.json`
— the value, the date, the artefact it was read from and that artefact's
SHA-256) and a **Rust constant** the model reads
(`MEASURED_PHASE_MS`, `MEASURED_RESIDUE_FULL`, `MEASURED_RESIDUE_PARTIAL`,
`MEASURED_RESIDUE_FAST_MONO`) with a **provenance string** beside it. The
checker (`scripts/check-panel-measurements.py`) refuses any state where the
two disagree — a number without a source is a guess.

That discipline is worth nothing if filling it in is fiddly: a hand-typed
hash prefix, a hand-typed evidence ID, a number rounded differently in the
two places. So the filling is **one command**, and the command **verifies
itself**: it writes the record, patches the constant and its provenance, and
runs the checker.

Usage
-----
    scripts/fill-panel-measurements.py --id residue_partial \
        --reading /tmp/tb176/c.json
    scripts/fill-panel-measurements.py --id phase_ms \
        --reading /tmp/tb176/timing.json
    scripts/fill-panel-measurements.py --id residue_full \
        --reading /tmp/tb176/b.json --dry-run
    scripts/fill-panel-measurements.py --self-test

`--reading` is what the reader wrote:

* `scripts/residue-from-photo.py --out <file>` for the three residues — its
  `summary.mean_residue` is the value and its `photo` is the artefact;
* `scripts/refresh-timing.py <capture> --json <file>` for the phase — its
  `phase_ms` is the value and its `capture` is the artefact.

The reading's own verdict is honoured: a reading the reader does not trust
is refused, because the number it carries is not a measurement.

Exit codes: 0 = filled and verified, 1 = refused, 2 = usage.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import pathlib
import re
import shutil
import subprocess
import sys
import tempfile

REPO = pathlib.Path(__file__).resolve().parent.parent
RECORD = REPO / "research" / "simulator" / "panel-measurements.json"

# The four measurements, and where each one's number comes out of a reading.
#
# `evidence` is the ID the record cites and the provenance has to name;
# `consumer` is the Rust constant that carries the number.
MEASUREMENTS = {
    "phase_ms": {
        "value": ("phase_ms",),
        "artefact": ("capture",),
        "evidence": "E-295",
        "consumer": "texet_platform_rk29::waveform::MEASURED_PHASE_MS",
        "constant": "MEASURED_PHASE_MS",
        "source": REPO / "crates" / "platform-rk29" / "src" / "waveform.rs",
        "type": "Option<u32>",
        "what": "the price of one phase of this board's GC16 waveform",
        "how": "the board's own console capture, read by scripts/refresh-timing.py "
               "— the interval between the `GO` word and the frame-done bit, "
               "divided by the number of phases the drive ran",
    },
    "residue_partial": {
        "value": ("summary", "mean_residue"),
        "artefact": ("photo",),
        "evidence": "E-298",
        "consumer": "texet_eink_simulator::MEASURED_RESIDUE_PARTIAL",
        "constant": "MEASURED_RESIDUE_PARTIAL",
        "source": REPO / "crates" / "eink-simulator" / "src" / "lib.rs",
        "type": "Option<f32>",
        "what": "the residue a differential (partial) refresh leaves",
        "how": "the photograph of this glass after the differential stage, read "
               "by scripts/residue-from-photo.py — the mean of the per-patch "
               "residues",
    },
    "residue_full": {
        "value": ("summary", "mean_residue"),
        "artefact": ("photo",),
        "evidence": "E-299",
        "consumer": "texet_eink_simulator::MEASURED_RESIDUE_FULL",
        "constant": "MEASURED_RESIDUE_FULL",
        "source": REPO / "crates" / "eink-simulator" / "src" / "lib.rs",
        "type": "Option<f32>",
        "what": "the residue a full refresh leaves",
        "how": "the photograph of this glass after the full stage, read by "
               "scripts/residue-from-photo.py — the mean of the per-patch "
               "residues",
    },
    "residue_fast_mono": {
        "value": ("summary", "mean_residue"),
        "artefact": ("photo",),
        "evidence": "E-299",
        "consumer": "texet_eink_simulator::MEASURED_RESIDUE_FAST_MONO",
        "constant": "MEASURED_RESIDUE_FAST_MONO",
        "source": REPO / "crates" / "eink-simulator" / "src" / "lib.rs",
        "type": "Option<f32>",
        "what": "the residue a fast monochrome refresh leaves",
        "how": "the photograph of this glass after the fast stage, read by "
               "scripts/residue-from-photo.py — the mean of the per-patch "
               "residues",
    },
}

# How many hex digits of the artefact's hash the provenance carries — the
# same number the checker looks for.
HASH_PREFIX = 16


class Refused(Exception):
    """The reading cannot become a measurement."""


def sha256_of(path: pathlib.Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for block in iter(lambda: handle.read(1 << 16), b""):
            digest.update(block)
    return digest.hexdigest()


def dig(reading: dict, path: tuple[str, ...]):
    """A value out of the reading, by a path of keys."""
    node = reading
    for key in path:
        if not isinstance(node, dict) or key not in node:
            return None
        node = node[key]
    return node


def rust_literal(value, kind: str) -> str:
    """The constant's value as Rust writes it."""
    if kind == "Option<u32>":
        return f"Some({int(round(float(value)))})"
    return f"Some({float(value):.5f})"


def escape(text: str) -> str:
    """A Rust string literal's body."""
    return text.replace("\\", "\\\\").replace('"', '\\"')


def patch_constant(path: pathlib.Path, name: str, literal: str, provenance: str) -> bool:
    """Put the number and its provenance into the Rust source.

    Returns `False` when the source does not look the way the checker reads
    it — in that case nothing is written, because a half-patched constant is
    worse than an unpatched one.
    """
    text = path.read_text()
    value_pattern = re.compile(
        rf"(pub const {re.escape(name)}\s*:\s*Option<[^>]+>\s*=\s*)(None|Some\([^)]*\))(\s*;)"
    )
    provenance_pattern = re.compile(
        rf'(pub const {re.escape(name)}_PROVENANCE\s*:\s*&str\s*=\s*")((?:[^"\\]|\\.)*)("\s*;)'
    )
    if not value_pattern.search(text) or not provenance_pattern.search(text):
        return False
    text = value_pattern.sub(lambda m: f"{m.group(1)}{literal}{m.group(3)}", text, count=1)
    text = provenance_pattern.sub(
        lambda m: f"{m.group(1)}{escape(provenance)}{m.group(3)}", text, count=1
    )
    path.write_text(text)
    return True


def entry_block(text: str, key: str) -> tuple[int, int]:
    """The span of one measurement's entry in the record's text.

    The record is **patched**, not re-serialised: it carries the same text in
    two styles (some strings escaped, some literal), and rewriting the whole
    file would turn a one-entry change into a diff of the whole document.
    So the entry's own text is found and only its fields are replaced.
    """
    marker = f'"{key}": {{'
    start = text.find(marker)
    if start < 0:
        raise Refused(f"the record has no {key!r} entry")
    depth = 0
    index = text.index("{", start)
    while index < len(text):
        if text[index] == "{":
            depth += 1
        elif text[index] == "}":
            depth -= 1
            if depth == 0:
                return start, index + 1
        index += 1
    raise Refused(f"the record's {key!r} entry is not closed")


def patch_record(path: pathlib.Path, key: str, value, measured_on: str,
                 artefact: pathlib.Path, digest: str) -> None:
    """Put the number, the date and the artefact into the record's entry."""
    text = path.read_text()
    start, end = entry_block(text, key)
    block = text[start:end]

    def replace(field: str, new: str) -> None:
        nonlocal block
        pattern = re.compile(rf'("{re.escape(field)}"\s*:\s*)(null|"[^"]*")')
        if not pattern.search(block):
            raise Refused(f"the record's entry has no {field!r} field")
        block = pattern.sub(lambda m: f"{m.group(1)}{new}", block, count=1)

    replace("value", json.dumps(value))
    replace("confidence", json.dumps("VERIFIED"))
    replace("measured_on", json.dumps(measured_on))
    replace("path", json.dumps(str(artefact)))
    replace("sha256", json.dumps(digest))

    path.write_text(text[:start] + block + text[end:])


def fill(key: str, reading: dict, artefact_path: pathlib.Path, measured_on: str,
         record_path: pathlib.Path, source_path: pathlib.Path,
         dry_run: bool) -> dict:
    """Fill one measurement, from a reading, into the record and the constant.

    Returns what it did, so the caller can say it out loud.
    """
    spec = MEASUREMENTS[key]

    # --- the reading must be one we can trust -------------------------------
    verdict = reading.get("verdict")
    if verdict is not None and verdict != "trustworthy":
        raise Refused(
            f"the reading's own verdict is {verdict!r} — a number the reader "
            f"does not trust is not a measurement"
        )

    # --- the number ---------------------------------------------------------
    value = dig(reading, spec["value"])
    if value is None:
        raise Refused(f"the reading carries no {'.'.join(spec['value'])}")

    # --- the artefact and its hash ------------------------------------------
    if not artefact_path.is_file():
        raise Refused(
            f"the artefact {artefact_path} is not on this machine — the record "
            f"names it, and the hash has to be of the real file"
        )
    digest = sha256_of(artefact_path)

    provenance = (
        f"measured {measured_on} on {spec['what']}: {spec['how']} "
        f"(sha256 {digest[:HASH_PREFIX]}…); the artefact is {artefact_path}"
        f" — {spec['evidence']}"
    )
    literal = rust_literal(value, spec["type"])

    if dry_run:
        return {"value": value, "digest": digest, "literal": literal,
                "provenance": provenance, "written": False}

    # --- the record ---------------------------------------------------------
    patch_record(record_path, key, value, measured_on, artefact_path, digest)

    # --- the constant -------------------------------------------------------
    if not patch_constant(source_path, spec["constant"], literal, provenance):
        raise Refused(
            f"{source_path} does not look the way the checker reads it — the "
            f"constant was NOT patched. Fix the source by hand and run the "
            f"checker."
        )

    return {"value": value, "digest": digest, "literal": literal,
            "provenance": provenance, "written": True}


def self_test() -> int:
    """The filling is rehearsed on **copies** — the tree is not touched.

    The risky parts are the two rewrites: the record's entry and the Rust
    constant with its provenance. Both are exercised here on copies of the
    real files, and the result is read back and checked the way the checker
    checks it.
    """
    print("fill-panel-measurements: self-test — the filling, on copies")
    failures: list[str] = []

    with tempfile.TemporaryDirectory(prefix="fill-measurements-") as temporary:
        workdir = pathlib.Path(temporary)
        record_copy = workdir / "panel-measurements.json"
        shutil.copy(RECORD, record_copy)
        source_copy = workdir / "lib.rs"
        shutil.copy(MEASUREMENTS["residue_partial"]["source"], source_copy)

        artefact = workdir / "glass.png"
        artefact.write_bytes(b"\x89PNG\r\n\x1a\nsynthetic glass")
        digest = sha256_of(artefact)

        reading = {
            "verdict": "trustworthy",
            "photo": str(artefact),
            "summary": {"mean_residue": 0.12345},
        }
        try:
            result = fill("residue_partial", reading, artefact, "2026-11-11",
                          record_copy, source_copy, dry_run=False)
        except Refused as error:
            failures.append(f"the filling refused its own good reading: {error}")
            result = None

        if result is not None:
            # The record carries the number, the date and the hash.
            record = json.loads(record_copy.read_text())
            entry = record["measurements"]["residue_partial"]
            if entry["value"] != 0.12345:
                failures.append(f"the record carries {entry['value']}, not 0.12345")
            if entry["confidence"] != "VERIFIED":
                failures.append(f"the record's confidence is {entry['confidence']!r}")
            if entry["measured_on"] != "2026-11-11":
                failures.append(f"the record's date is {entry['measured_on']!r}")
            if entry["source"]["sha256"] != digest:
                failures.append("the record's hash is not the artefact's")
            if entry["evidence"] != "E-298":
                failures.append(f"the record cites {entry['evidence']!r}")

            # The constant carries the number and the provenance.
            text = source_copy.read_text()
            if "MEASURED_RESIDUE_PARTIAL: Option<f32> = Some(0.12345);" not in text:
                failures.append("the constant does not carry the number")
            if "E-298" not in text:
                failures.append("the provenance does not cite the evidence")
            if digest[:HASH_PREFIX] not in text:
                failures.append("the provenance does not carry the hash prefix")
            # And nothing else in the file was disturbed: the provenance is
            # defined once, and the *other* two residues are untouched.
            if text.count("pub const MEASURED_RESIDUE_PARTIAL_PROVENANCE") != 1:
                failures.append("the provenance constant is not defined exactly once")
            if "MEASURED_RESIDUE_FULL: Option<f32> = None;" not in text:
                failures.append("another residue's constant was disturbed")

            # A reading the reader does not trust is refused.
            try:
                fill("residue_partial", {"verdict": "not-trustworthy"},
                     artefact, "2026-11-11", record_copy, source_copy, dry_run=True)
                failures.append("an untrusted reading was not refused")
            except Refused:
                pass

    if failures:
        print("fill-panel-measurements: self-test FAILED", file=sys.stderr)
        for failure in failures:
            print(f"    - {failure}", file=sys.stderr)
        return 1
    print("fill-panel-measurements: self-test passed", file=sys.stderr)
    return 0


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(
        prog="fill-panel-measurements.py",
        description="Fill a panel measurement from a reading — the record and the constant.",
        epilog=(
            "examples:\n"
            "  scripts/fill-panel-measurements.py --id residue_partial "
            "--reading /tmp/tb176/c.json\n"
            "  scripts/fill-panel-measurements.py --id phase_ms "
            "--reading /tmp/tb176/timing.json\n"
            "  scripts/fill-panel-measurements.py --self-test\n"
        ),
        formatter_class=argparse.RawDescriptionHelpFormatter,
    )
    parser.add_argument("--id", choices=sorted(MEASUREMENTS),
                        help="which measurement to fill")
    parser.add_argument("--reading",
                        help="the JSON the reader wrote")
    parser.add_argument("--artefact", default=None,
                        help="the file the number was read from "
                             "(default: the reading's own)")
    parser.add_argument("--date", default=None,
                        help="the day of the measurement (default: today)")
    parser.add_argument("--dry-run", action="store_true",
                        help="print what would be written and change nothing")
    parser.add_argument("--self-test", action="store_true",
                        help="run the built-in test and exit")
    args = parser.parse_args(argv)

    if args.self_test:
        return self_test()
    if not args.id or not args.reading:
        parser.error("--id and --reading are required (or use --self-test)")

    spec = MEASUREMENTS[args.id]
    reading_path = pathlib.Path(args.reading)
    if not reading_path.is_file():
        print(f"fill-panel-measurements: {reading_path} is not on this machine",
              file=sys.stderr)
        return 1
    reading = json.loads(reading_path.read_text())

    # --- the artefact: the reading's own, or the one that was named --------
    artefact = args.artefact
    if artefact is None:
        for key in spec["artefact"]:
            candidate = dig(reading, (key,))
            if candidate:
                artefact = candidate
                break
    if artefact is None:
        print("fill-panel-measurements: the reading names no artefact — say "
              "which file with --artefact", file=sys.stderr)
        return 1
    artefact_path = pathlib.Path(artefact)
    if not artefact_path.is_absolute():
        artefact_path = REPO / artefact_path

    measured_on = args.date or subprocess.run(
        ["date", "+%Y-%m-%d"], capture_output=True, text=True, check=True
    ).stdout.strip()

    try:
        result = fill(args.id, reading, artefact_path, measured_on, RECORD,
                       spec["source"], args.dry_run)
    except Refused as error:
        print(f"fill-panel-measurements: {error}", file=sys.stderr)
        for reason in reading.get("reasons", []):
            print(f"    - {reason}", file=sys.stderr)
        return 1

    print(f"fill-panel-measurements: {args.id}")
    print(f"  value        : {result['value']}")
    print(f"  artefact     : {artefact_path}")
    print(f"  sha256       : {result['digest']}")
    print(f"  measured on  : {measured_on}")
    print(f"  evidence     : {spec['evidence']}")
    print(f"  constant     : {spec['constant']} = {result['literal']}")
    if args.dry_run:
        print("  (dry run — nothing was written)")
        return 0
    print(f"  record       : {RECORD}")
    print(f"  constant     : {spec['source']}")

    # --- and the check ------------------------------------------------------
    done = subprocess.run(
        [sys.executable, str(REPO / "scripts" / "check-panel-measurements.py")],
        capture_output=True, text=True,
    )
    print(done.stdout.rstrip())
    if done.returncode != 0:
        print(done.stderr.rstrip(), file=sys.stderr)
        print("fill-panel-measurements: the check did not pass", file=sys.stderr)
        return 1
    print("fill-panel-measurements: filled, and the check passes")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
