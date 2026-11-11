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
import subprocess
import sys

REPO = pathlib.Path(__file__).resolve().parent.parent
RECORD = REPO / "research" / "simulator" / "panel-measurements.json"

# The four measurements, and where each one's number comes out of a reading.
#
# `evidence` is the ID the record cites and the provenance has to name;
# `consumer` is the Rust constant that carries the number.
MEASUREMENTS = {
    "phase_ms": {
        "value": ("phase_ms", None),
        "artefact": ("capture",),
        "evidence": "E-295",
        "consumer": "texet_platform_rk29::waveform::MEASURED_PHASE_MS",
        "constant": "MEASURED_PHASE_MS",
        "provenance": "MEASURED_PHASE_PROVENANCE",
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
        "provenance": "MEASURED_RESIDUE_PARTIAL_PROVENANCE",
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
        "provenance": "MEASURED_RESIDUE_FULL_PROVENANCE",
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
        "provenance": "MEASURED_RESIDUE_FAST_MONO_PROVENANCE",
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
        ),
        formatter_class=argparse.RawDescriptionHelpFormatter,
    )
    parser.add_argument("--id", required=True, choices=sorted(MEASUREMENTS),
                        help="which measurement to fill")
    parser.add_argument("--reading", required=True,
                        help="the JSON the reader wrote")
    parser.add_argument("--artefact", default=None,
                        help="the file the number was read from "
                             "(default: the reading's own)")
    parser.add_argument("--date", default=None,
                        help="the day of the measurement (default: today)")
    parser.add_argument("--dry-run", action="store_true",
                        help="print what would be written and change nothing")
    args = parser.parse_args(argv)

    spec = MEASUREMENTS[args.id]
    reading_path = pathlib.Path(args.reading)
    if not reading_path.is_file():
        print(f"fill-panel-measurements: {reading_path} is not on this machine",
              file=sys.stderr)
        return 1
    reading = json.loads(reading_path.read_text())

    # --- the reading must be one we can trust -------------------------------
    verdict = reading.get("verdict")
    if verdict is not None and verdict != "trustworthy":
        print(f"fill-panel-measurements: the reading's own verdict is "
              f"{verdict!r} — a number the reader does not trust is not a "
              f"measurement", file=sys.stderr)
        for reason in reading.get("reasons", []):
            print(f"    - {reason}", file=sys.stderr)
        return 1

    # --- the number ---------------------------------------------------------
    value = dig(reading, spec["value"])
    if value is None:
        print(f"fill-panel-measurements: the reading carries no "
              f"{'.'.join(spec['value'])}", file=sys.stderr)
        return 1

    # --- the artefact and its hash ------------------------------------------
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
    if not artefact_path.is_file():
        print(f"fill-panel-measurements: the artefact {artefact_path} is not "
              f"on this machine — the record names it, and the hash has to be "
              f"of the real file", file=sys.stderr)
        return 1
    digest = sha256_of(artefact_path)

    measured_on = args.date or subprocess.run(
        ["date", "+%Y-%m-%d"], capture_output=True, text=True, check=True
    ).stdout.strip()

    provenance = (
        f"measured {measured_on} on {spec['what']}: {spec['how']} "
        f"(sha256 {digest[:HASH_PREFIX]}…); the artefact is {artefact_path}"
        f" — {spec['evidence']}"
    )
    literal = rust_literal(value, spec["type"])

    print(f"fill-panel-measurements: {args.id}")
    print(f"  value        : {value}")
    print(f"  artefact     : {artefact_path}")
    print(f"  sha256       : {digest}")
    print(f"  measured on  : {measured_on}")
    print(f"  evidence     : {spec['evidence']}")
    print(f"  constant     : {spec['constant']} = {literal}")

    if args.dry_run:
        print("  (dry run — nothing was written)")
        return 0

    # --- the record ---------------------------------------------------------
    record = json.loads(RECORD.read_text())
    entry = record["measurements"][args.id]
    entry["value"] = value
    entry["confidence"] = "VERIFIED"
    entry["measured_on"] = measured_on
    entry["consumer"] = spec["consumer"]
    entry["evidence"] = spec["evidence"]
    entry["source"] = {
        "artefact": entry.get("source", {}).get("artefact")
        or f"the artefact the reading names",
        "path": str(artefact_path),
        "sha256": digest,
        "reads": entry.get("source", {}).get("reads") or spec["how"],
    }
    RECORD.write_text(json.dumps(record, indent=2, ensure_ascii=False) + "\n")
    print(f"  record       : {RECORD}")

    # --- the constant -------------------------------------------------------
    if not patch_constant(spec["source"], spec["constant"], literal, provenance):
        print(f"fill-panel-measurements: {spec['source']} does not look the "
              f"way the checker reads it — the constant was NOT patched. "
              f"Fix the source by hand and run the checker.", file=sys.stderr)
        return 1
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
