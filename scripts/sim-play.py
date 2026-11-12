#!/usr/bin/env python3
"""Plays the simulator: a document in, the glass's pages out.

The simulator (`tb176fl-sim`) is the project's own E-Ink model: it parses a
document, paginates it, rasterises it and drives the *simulated* panel
through the same crates the firmware uses. Its report is the scheduler's
decision — mode, region, phases, cost.

What it could not do alone was show the result. The rasteriser writes a PGM
(the panel's own framebuffer format), and the reader had to be read as text.
This script is the missing half: it renders **every page** of a document,
converts each frame to PNG (the format a human can look at) and prints the
model's own numbers per page.

    python3 scripts/sim-play.py --list
    python3 scripts/sim-play.py tests/fixtures/sample.epub
    python3 scripts/sim-play.py tests/fixtures/sample.fb2 --out ~/Desktop
    python3 scripts/sim-play.py tests/fixtures/sample.epub --ascii --page 1

The pages it writes are what the glass **would** show: the model's frame, at
the panel's own geometry (600x800, 1 bpp). They are **not** a photograph of
this glass — the panel has never been driven with the calibration pattern, so
the residue in the model is the project's own calibration and not a
measurement (`E-298`).

No third-party package: the PGM reader and the PNG writer are the project's
own (`scripts/golden-to-png.py`).
"""

from __future__ import annotations

import argparse
import importlib.util
import re
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

# The formats the simulator's parser knows.
FORMATS = ("txt", "md", "json", "csv", "epub", "fb2", "docx", "png")

# Where the frames land when the caller names no directory. The book's own
# namespace under /tmp — this machine's /tmp is shared with other projects.
DEFAULT_OUT_ROOT = Path("/tmp/tb176/sim-play")


def load_png_tools():
    """The project's own PGM reader and PNG writer.

    `golden-to-png.py` is a script, not a module, and its name has a dash —
    so it is loaded by path rather than imported by name.
    """
    path = ROOT / "scripts" / "golden-to-png.py"
    spec = importlib.util.spec_from_file_location("golden_to_png", path)
    if spec is None or spec.loader is None:  # pragma: no cover - a broken tree
        raise RuntimeError(f"cannot load the project's PNG writer: {path}")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def simulator_path() -> Path:
    """The simulator binary, release first — the release is the fast one."""
    for profile in ("release", "debug"):
        candidate = ROOT / "target" / profile / "tb176fl-sim"
        if candidate.is_file() and candidate.stat().st_mode & 0o111:
            return candidate
    raise SystemExit(
        "the simulator binary is not built yet.\n"
        "  cargo build --release -p simulator-cli"
    )


def fixture_list() -> list[tuple[str, str, int]]:
    """The sample documents in the repository: name, format, size."""
    rows: list[tuple[str, str, int]] = []
    fixtures = ROOT / "tests" / "fixtures"
    if not fixtures.is_dir():
        return rows
    for path in sorted(fixtures.iterdir()):
        if not path.is_file():
            continue
        suffix = path.suffix.lstrip(".").lower()
        rows.append((path.name, suffix, path.stat().st_size))
    return rows


def run_simulator(
    binary: Path,
    document: Path,
    page: int | None,
    pgm: Path | None,
    fmt: str | None,
    intent: str | None,
    size: str | None,
    temp: int | None,
) -> str:
    """Runs the simulator and returns its report."""
    command = [str(binary), str(document)]
    if fmt:
        command += ["--format", fmt]
    if page is not None:
        command += ["--page", str(page)]
    if pgm is not None:
        command += ["--pgm", str(pgm)]
    if intent:
        command += ["--intent", intent]
    if size:
        command += ["--size", size]
    if temp is not None:
        command += ["--temp", str(temp)]

    done = subprocess.run(command, capture_output=True, text=True, check=False)
    if done.returncode != 0:
        raise SystemExit(
            f"the simulator failed on {document} (exit {done.returncode})\n{done.stderr.strip()}"
        )
    return done.stdout


def field(report: str, label: str) -> str:
    """One labelled field of the report, without the rest of its line."""
    match = re.search(rf"^{re.escape(label)}\s*:\s*(.+)$", report, re.MULTILINE)
    return match.group(1).strip() if match else ""


def number(report: str, label: str) -> float | None:
    """The leading number of a labelled field."""
    text = field(report, label)
    match = re.match(r"-?[\d.]+", text)
    if not match:
        return None
    try:
        return float(match.group(0))
    except ValueError:
        return None


def page_count(report: str) -> int:
    """How many pages the document has."""
    pages = number(report, "pages")
    return int(pages) if pages and pages > 0 else 1


def render(
    document: Path,
    out_dir: Path,
    fmt: str | None,
    intent: str | None,
    size: str | None,
    temp: int | None,
    only_page: int | None,
    show_ascii: bool,
) -> list[Path]:
    """Renders the document's pages as PNGs and prints the model's numbers."""
    binary = simulator_path()
    tools = load_png_tools()

    report = run_simulator(binary, document, None, None, fmt, intent, size, temp)
    total = page_count(report)
    pages = range(total) if only_page is None else [only_page]

    out_dir.mkdir(parents=True, exist_ok=True)
    written: list[Path] = []

    print(f"document      : {document}")
    print(f"pages         : {total}")
    print(f"page size     : {field(report, 'page size')}")
    print(f"text size     : {field(report, 'text size')}")
    print(f"margin        : {field(report, 'margin')}")
    print()

    for index in pages:
        with tempfile.TemporaryDirectory() as scratch:
            pgm = Path(scratch) / "frame.pgm"
            page_report = run_simulator(
                binary, document, index, pgm, fmt, intent, size, temp
            )
            if not pgm.is_file():
                raise SystemExit(f"the simulator wrote no frame for page {index}")
            width, height, pixels = tools.read_pgm(pgm)
            target = out_dir / f"{document.stem}-p{index + 1}.png"
            tools.write_png(target, width, height, pixels)
            written.append(target)

        print(f"page {index + 1}/{total}  ->  {target}")
        print(f"  mode           : {field(page_report, 'refresh mode')}")
        print(f"  waveform       : {field(page_report, 'waveform')}")
        print(f"  region         : {field(page_report, 'region')}")
        print(f"  changed pixels : {field(page_report, 'changed pixels')}")
        print(f"  ghost pixels   : {field(page_report, 'ghost pixels')}")
        print(f"  phases         : {field(page_report, 'phases')}")
        print(f"  estimated time : {field(page_report, 'estimated time')}")
        if show_ascii:
            print()
            print(page_report[page_report.find("--- page") :])
        print()

    return written


def main() -> int:
    parser = argparse.ArgumentParser(
        description="Renders a document through the simulator and writes the pages as PNGs."
    )
    parser.add_argument("document", nargs="?", help="the document to render")
    parser.add_argument("--list", action="store_true", help="list the sample documents")
    parser.add_argument("--out", help="the directory the pages are written to")
    parser.add_argument("--format", choices=FORMATS, help="the format to parse the document as")
    parser.add_argument("--page", type=int, help="render only this page (1-based)")
    parser.add_argument("--intent", help="the refresh intent (fast, interactive, quality, full)")
    parser.add_argument("--size", help="the reader's text size (SMALL, NORMAL, LARGE, HUGE)")
    parser.add_argument("--temp", type=int, help="the panel temperature, in °C")
    parser.add_argument("--ascii", action="store_true", help="print the page as ASCII art")
    parser.add_argument(
        "--self-test",
        action="store_true",
        help="render a known document and check the result",
    )
    args = parser.parse_args()

    if args.self_test:
        return self_test()

    if args.list:
        rows = fixture_list()
        if not rows:
            print("no sample documents found")
            return 1
        print("the sample documents (tests/fixtures):")
        for name, fmt, size in rows:
            known = "simulator" if fmt in FORMATS else "not parsed by the simulator"
            print(f"  {name:<20} {fmt:<6} {size:>7} B   {known}")
        return 0

    if not args.document:
        parser.print_help()
        return 2

    document = Path(args.document)
    if not document.is_file():
        raise SystemExit(f"no such document: {document}")

    out_dir = (
        Path(args.out).expanduser()
        if args.out
        else DEFAULT_OUT_ROOT / document.stem
    )
    written = render(
        document,
        out_dir,
        args.format,
        args.intent,
        args.size,
        args.temp,
        None if args.page is None else args.page - 1,
        args.ascii,
    )
    print(f"{len(written)} page(s) in {out_dir}")
    return 0


def self_test() -> int:
    """Renders a known document and checks what came out.

    The frames are what a human looks at, so a frame that is the wrong size,
    or a page that was not written at all, is a silent failure — this check
    asks the questions a look at the PNG would ask.
    """
    document = ROOT / "tests" / "fixtures" / "sample.epub"
    if not document.is_file():
        print("FAIL: the sample document is missing")
        return 1

    with tempfile.TemporaryDirectory() as scratch:
        out_dir = Path(scratch) / "pages"
        written = render(
            document,
            out_dir,
            None,
            None,
            None,
            None,
            None,
            False,
        )
        tools = load_png_tools()
        if not written:
            print("FAIL: no page was written")
            return 1
        for page in written:
            if not page.is_file() or page.stat().st_size < 100:
                print(f"FAIL: {page} is missing or empty")
                return 1
            data = page.read_bytes()
            if not data.startswith(b"\x89PNG\r\n\x1a\n"):
                print(f"FAIL: {page} is not a PNG")
                return 1

        # The page must be the panel's own geometry: 600x800, portrait.
        pgm_report = run_simulator(
            simulator_path(),
            document,
            0,
            Path(scratch) / "frame.pgm",
            None,
            None,
            None,
            None,
        )
        del pgm_report
        width, height, _ = tools.read_pgm(Path(scratch) / "frame.pgm")
        if (width, height) != (600, 800):
            print(f"FAIL: the frame is {width}x{height}, not the panel's 600x800")
            return 1

    print("PASS: the simulator's pages are PNGs at the panel's own geometry")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
