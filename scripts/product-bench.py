#!/usr/bin/env python3
"""Run the host product benchmarks and hold them to regression ceilings.

`apps/product-bench` times the four paths the reader lives by on the
**host**: a page turn (layout + the whole 600x800 frame), opening the fixture
book, searching every rendered page, and listing a 500-book store.

A host number is not a device number. The device's budgets are in
`docs/PERFORMANCE.md` and have not been measured on the glass; the ceilings
here are deliberately loose — an order of magnitude above what this machine
measures — so the gate catches a regression that changes the shape of the
work, not a noisy afternoon. The check is a floor, not a promise.

    python3 scripts/product-bench.py            # measure and print
    python3 scripts/product-bench.py --check    # fail on a ceiling or a missing scenario
    python3 scripts/product-bench.py --self-test
"""

from __future__ import annotations

import argparse
import os
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

# Regression ceilings in **milliseconds of host time**, not device budgets.
# Each is at least ten times the measurement of 2026-12-02 on the development
# machine, so a green check means "the shape of the work did not change".
CEILINGS_MS: dict[str, float] = {
    "page-turn": 100.0,
    "open-pages": 1000.0,
    "search": 500.0,
    "library-scan": 100.0,
    # The plan's own acceptance number for scanning a card ("100 books in
    # 10 seconds"), not ten times a host measurement: the scan mounts a
    # volume, walks it and parses each book for its title, and the device is
    # an order of magnitude slower than this machine.
    "import-scan": 10_000.0,
}

# The card the scan scenario is about. The gate builds it, so the number in
# the plan is the number the benchmark runs against.
CARD_BOOKS = 100

# The fixture must paginate to at least this many pages, or the page-turn and
# search scenarios would be measuring a pamphlet.
MIN_PAGES = 250

BENCH_LINE = "bench "


def parse(text: str) -> tuple[dict[str, int], dict[str, dict[str, int]]]:
    """Reads the benchmark's own output.

    Returns (fixture facts, scenario -> {iterations, micros}).
    """
    fixture: dict[str, int] = {}
    benches: dict[str, dict[str, int]] = {}
    for line in text.splitlines():
        line = line.strip()
        if line.startswith("fixture "):
            for part in line.split()[1:]:
                key, _, value = part.partition("=")
                try:
                    fixture[key] = int(value)
                except ValueError:
                    continue
        elif line.startswith(BENCH_LINE):
            parts = line.split()
            if len(parts) != 4:
                continue
            _, name, iterations, micros = parts
            try:
                benches[name] = {
                    "iterations": int(iterations),
                    "micros": int(micros),
                }
            except ValueError:
                continue
    return fixture, benches


def classify(
    fixture: dict[str, int],
    benches: dict[str, dict[str, int]],
    ceilings: dict[str, float] = CEILINGS_MS,
    min_pages: int = MIN_PAGES,
) -> list[str]:
    """The reasons the measurement does not pass. Empty means it does."""
    errors: list[str] = []
    pages = fixture.get("pages", 0)
    if "import-scan" in benches and fixture.get("card-books", 0) < CARD_BOOKS:
        errors.append(
            f"the card held {fixture.get('card-books', 0)} books, "
            f"under the {CARD_BOOKS} the scan is about"
        )
    if pages < min_pages:
        errors.append(
            f"the fixture paginated to {pages} pages, under the {min_pages} the benchmark needs"
        )
    for name, ceiling in ceilings.items():
        if name not in benches:
            errors.append(f"scenario {name!r} is missing from the benchmark")
            continue
        measured = benches[name]["micros"] / 1000.0
        if measured > ceiling:
            errors.append(
                f"{name}: {measured:.1f} ms is over the {ceiling:.0f} ms regression ceiling"
            )
    for name in benches:
        if name not in ceilings:
            errors.append(f"scenario {name!r} has no regression ceiling; add one deliberately")
    return errors


def card_image(directory: Path) -> Path:
    """Builds the hundred-book card the scan scenario imports."""
    path = directory / "card100.img"
    result = subprocess.run(
        [
            sys.executable,
            "scripts/make-card.py",
            "--books",
            str(CARD_BOOKS),
            "--out",
            str(path),
        ],
        cwd=ROOT,
        capture_output=True,
        text=True,
        timeout=300,
    )
    if result.returncode != 0:
        sys.stderr.write(result.stderr)
        raise SystemExit("product-bench: cannot build the card image")
    return path


def run() -> tuple[dict[str, int], dict[str, dict[str, int]], str]:
    try:
        with tempfile.TemporaryDirectory() as directory:
            card = card_image(Path(directory))
            result = subprocess.run(
                ["cargo", "run", "--release", "-q", "-p", "product-bench"],
                cwd=ROOT,
                capture_output=True,
                text=True,
                timeout=900,
                env=dict(os.environ, TEXET_CARD_IMAGE=str(card)),
            )
    except (OSError, subprocess.TimeoutExpired) as exc:
        raise SystemExit(f"product-bench: cannot run the benchmark: {exc}")
    except (OSError, subprocess.TimeoutExpired) as exc:
        raise SystemExit(f"product-bench: cannot run the benchmark: {exc}")
    if result.returncode != 0:
        sys.stderr.write(result.stderr)
        raise SystemExit(f"product-bench: the benchmark exited {result.returncode}")
    fixture, benches = parse(result.stdout)
    return fixture, benches, result.stdout


def print_table(
    fixture: dict[str, int], benches: dict[str, dict[str, int]], ceilings: dict[str, float]
) -> None:
    print(
        f"fixture: {fixture.get('pages', '?')} pages, "
        f"{fixture.get('bytes', '?')} bytes"
    )
    if fixture.get("card-books"):
        print(
            f"card: {fixture['card-books']} books, "
            f"{fixture.get('card-bytes', '?')} bytes, imported by the benchmark"
        )
    print()
    print("| Scenario | Iterations | Host average | Regression ceiling |")
    print("|---|---:|---:|---:|")
    for name in ceilings:
        bench = benches.get(name)
        if bench is None:
            print(f"| `{name}` | — | — | missing |")
            continue
        print(
            f"| `{name}` | {bench['iterations']} | "
            f"{bench['micros'] / 1000.0:.2f} ms | {ceilings[name]:.0f} ms |"
        )
    print()
    print("Host numbers, not device numbers: the device budgets live in")
    print("docs/PERFORMANCE.md and have not been measured on the glass.")


def self_test() -> int:
    good = {
        "page-turn": {"iterations": 50, "micros": 5_000},
        "open-pages": {"iterations": 3, "micros": 60_000},
        "search": {"iterations": 20, "micros": 10_000},
        "library-scan": {"iterations": 50, "micros": 10},
        "import-scan": {"iterations": 3, "micros": 4_652},
    }
    fixture = {"pages": 1919, "bytes": 1_500_000, "card-books": 100, "card-bytes": 553_984}

    checks: list[tuple[str, list[str]]] = []
    checks.append(("a good measurement passes", classify(fixture, good)))

    missing = dict(good)
    del missing["search"]
    checks.append(
        ("a missing scenario fails", classify(fixture, missing))
    )

    slow = dict(good)
    slow["page-turn"] = {"iterations": 1, "micros": 250_000}
    checks.append(("a measured ceiling breach fails", classify(fixture, slow)))

    small = {"pages": 12, "bytes": 1000}
    checks.append(("a pamphlet fails", classify(small, good)))

    unknown = dict(good)
    unknown["new-scenario"] = {"iterations": 1, "micros": 1}
    checks.append(("a scenario with no ceiling fails", classify(fixture, unknown)))

    empty: dict[str, dict[str, int]] = {}
    checks.append(("an empty measurement fails", classify(fixture, empty)))

    few = dict(fixture)
    few["card-books"] = 37
    checks.append(("a card with too few books fails", classify(few, good)))

    failures = 0
    for description, errors in checks:
        should_pass = description.startswith("a good")
        passed = not errors
        if passed != should_pass:
            failures += 1
            print(f"FAIL: {description}: {errors}", file=sys.stderr)
        else:
            print(f"ok: {description}")
    if failures:
        print(f"product-bench: self-test FAILED ({failures})", file=sys.stderr)
        return 1
    print(f"product-bench: self-test ok ({len(checks)} cases)")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="fail on a ceiling or a missing scenario")
    parser.add_argument("--self-test", action="store_true", help="rehearse the rules on synthetic numbers")
    args = parser.parse_args()

    if args.self_test:
        return self_test()

    fixture, benches, _ = run()
    print_table(fixture, benches, CEILINGS_MS)
    errors = classify(fixture, benches)
    if args.check:
        if errors:
            print("product-bench: FAIL", file=sys.stderr)
            for error in errors:
                print(f"  - {error}", file=sys.stderr)
            return 1
        print(f"product-bench: ok ({len(benches)} scenarios under their ceilings)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
