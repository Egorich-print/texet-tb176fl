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
    python3 scripts/sim-play.py tests/fixtures/tb176fl.epub
    python3 scripts/sim-play.py tests/fixtures/tb176fl.epub --html --open
    python3 scripts/sim-play.py --all --open
    python3 scripts/sim-play.py tests/fixtures/sample.fb2 --out ~/Desktop
    python3 scripts/sim-play.py tests/fixtures/tb176fl.epub --ascii --page 1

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
import json
import re
import shutil
import subprocess
import sys
import tempfile
import webbrowser
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

# The formats the simulator's parser knows.
FORMATS = ("txt", "md", "json", "csv", "epub", "fb2", "docx", "png", "jpg")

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
    """The simulator binary — **built from this tree**, not found lying about.

    A binary older than the sources would render the pages with a decoder the
    tree no longer has, and the owner would be looking at a picture the
    project cannot produce today. The build is the one the gate uses, so the
    gallery and the gate's checks are the same binary; cargo does nothing
    when it is already up to date.
    """
    cargo = shutil.which("cargo")
    if cargo is None:
        raise SystemExit("cargo is not on the PATH, so the simulator cannot be built")
    done = subprocess.run(
        [cargo, "build", "-q", "-p", "simulator-cli"],
        cwd=str(ROOT),
        capture_output=True,
        text=True,
    )
    if done.returncode != 0:
        raise SystemExit(
            "the simulator did not build:\n" + (done.stderr.strip() or done.stdout.strip())
        )
    candidate = ROOT / "target" / "debug" / "tb176fl-sim"
    if not (candidate.is_file() and candidate.stat().st_mode & 0o111):
        raise SystemExit(f"the simulator binary is missing after the build: {candidate}")
    return candidate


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


# The gallery: a book you can turn. It is one HTML file with no external
# asset — it opens from the disk, on a machine with no network.
GALLERY_TEMPLATE = """<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>__TITLE__</title>
<style>
  :root { color-scheme: dark; }
  * { box-sizing: border-box; }
  body {
    margin: 0; background: #0b0e13; color: #c8d2dc;
    font-family: ui-monospace, 'SF Mono', Menlo, Consolas, monospace;
    font-size: 12px; line-height: 1.5;
    display: flex; flex-direction: column; height: 100vh;
  }
  header {
    display: flex; align-items: baseline; gap: 12px; padding: 10px 16px;
    border-bottom: 1px solid #1d2530; background: #0a0e13;
  }
  h1 {
    margin: 0; font-size: 14px; letter-spacing: 0.12em;
    text-transform: uppercase; color: #e6edf3;
  }
  .meta { color: #5d6b7a; font-size: 11px; }
  main { flex: 1; display: flex; gap: 16px; padding: 16px; min-height: 0; }
  .stage {
    flex: 1; display: flex; align-items: center; justify-content: center;
    min-width: 0; position: relative;
  }
  .sheet {
    background: #fff; box-shadow: 0 8px 40px rgba(0, 0, 0, 0.6);
    max-height: 100%; max-width: 100%; display: block;
  }
  .sheet.flash { animation: flash 0.5s steps(6, end); }
  @keyframes flash { from { filter: invert(1); } to { filter: invert(0); } }
  .zone {
    position: absolute; top: 0; bottom: 0; width: 18%;
    border: 0; background: transparent; cursor: pointer;
  }
  .zone.left { left: 0; }
  .zone.right { right: 0; }
  aside {
    width: 330px; border-left: 1px solid #1d2530; padding-left: 16px;
    overflow: auto;
  }
  .counter { font-size: 22px; color: #37d67a; letter-spacing: 0.08em; }
  dl {
    display: grid; grid-template-columns: auto 1fr; gap: 2px 10px; margin: 10px 0 0;
  }
  dt { color: #5d6b7a; }
  dd { margin: 0; color: #e6edf3; }
  .note {
    color: #4c5a68; font-size: 11px; border-top: 1px solid #1d2530;
    padding-top: 10px; margin-top: 14px;
  }
  nav {
    display: flex; gap: 8px; align-items: center; padding: 10px 16px;
    border-top: 1px solid #1d2530; background: #0a0e13;
  }
  button {
    font: inherit; background: #11161d; color: #c8d2dc;
    border: 1px solid #223040; border-radius: 2px; padding: 4px 10px;
    cursor: pointer;
  }
  button:hover { color: #37d67a; border-color: #1f6b43; }
</style>
</head>
<body>
<header>
  <h1 id="title"></h1>
  <span class="meta" id="meta"></span>
</header>
<main>
  <div class="stage">
    <img class="sheet" id="sheet" alt="">
    <button class="zone left" id="zoneLeft" aria-label="previous page"></button>
    <button class="zone right" id="zoneRight" aria-label="next page"></button>
  </div>
  <aside>
    <div class="counter" id="counter"></div>
    <dl id="report"></dl>
    <p class="note" id="note"></p>
  </aside>
</main>
<nav>
  <button id="prevBtn">&#8592; previous</button>
  <button id="nextBtn">next &#8594;</button>
  <span class="meta">click the page's left or right half, or use the arrow keys</span>
</nav>
<script>
const DATA = __PAYLOAD__;
const sheet = document.getElementById('sheet');
let current = 0;

function show(n) {
  const pages = DATA.pages;
  if (!pages.length) return;
  current = Math.max(0, Math.min(pages.length - 1, n));
  const page = pages[current];
  sheet.src = page.file;
  sheet.alt = 'page ' + page.index + ' of ' + page.total;
  sheet.classList.remove('flash');
  void sheet.offsetWidth;
  sheet.classList.add('flash');
  const list = document.getElementById('report');
  list.textContent = '';
  for (const [key, value] of Object.entries(page.report)) {
    const term = document.createElement('dt');
    term.textContent = key;
    const detail = document.createElement('dd');
    detail.textContent = value;
    list.append(term, detail);
  }
  document.getElementById('counter').textContent = page.index + ' / ' + page.total;
}

document.getElementById('title').textContent = DATA.document;
document.getElementById('meta').textContent = DATA.header;
document.getElementById('note').textContent = DATA.note;
document.getElementById('zoneLeft').addEventListener('click', () => show(current - 1));
document.getElementById('zoneRight').addEventListener('click', () => show(current + 1));
document.getElementById('prevBtn').addEventListener('click', () => show(current - 1));
document.getElementById('nextBtn').addEventListener('click', () => show(current + 1));
document.addEventListener('keydown', (event) => {
  if (event.key === 'ArrowRight' || event.key === 'PageDown' || event.key === ' ') {
    show(current + 1); event.preventDefault();
  } else if (event.key === 'ArrowLeft' || event.key === 'PageUp') {
    show(current - 1); event.preventDefault();
  } else if (event.key === 'Home') {
    show(0); event.preventDefault();
  } else if (event.key === 'End') {
    show(DATA.pages.length - 1); event.preventDefault();
  }
});
show(0);
</script>
</body>
</html>
"""

GALLERY_NOTE = (
    "These are the simulator's own frames — what the glass would show, at the "
    "panel's geometry. The brief flash is a cue in this page, not the panel's "
    "waveform: the model has no per-phase frames. The numbers on the right are "
    "the model's decision for this page — its mode, its waveform, the region it "
    "drives and what that costs."
)

# The library: every sample document on one page, each card opening its own
# gallery. It renders thumbnails from the frames the tool already wrote.
LIBRARY_TEMPLATE = """<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>__TITLE__</title>
<style>
  :root { color-scheme: dark; }
  * { box-sizing: border-box; }
  body {
    margin: 0; background: #0b0e13; color: #c8d2dc;
    font-family: ui-monospace, 'SF Mono', Menlo, Consolas, monospace;
    font-size: 12px; line-height: 1.5; padding: 24px;
  }
  h1 {
    margin: 0 0 4px; font-size: 15px; letter-spacing: 0.12em;
    text-transform: uppercase; color: #e6edf3;
  }
  .lead { color: #5d6b7a; margin: 0 0 20px; max-width: 70ch; }
  .grid {
    display: grid; gap: 16px;
    grid-template-columns: repeat(auto-fill, minmax(150px, 1fr));
  }
  .card {
    display: block; text-decoration: none; color: inherit;
    background: #11161d; border: 1px solid #1d2530; border-radius: 3px;
    padding: 10px; transition: border-color 0.15s;
  }
  .card:hover { border-color: #1f6b43; }
  .card img {
    display: block; width: 100%; height: auto; background: #fff;
    box-shadow: 0 4px 18px rgba(0, 0, 0, 0.55);
  }
  .name { margin-top: 9px; color: #e6edf3; letter-spacing: 0.06em; }
  .meta { color: #5d6b7a; font-size: 11px; }
</style>
</head>
<body>
<h1 id="title"></h1>
<p class="lead" id="lead"></p>
<div class="grid" id="grid"></div>
<script>
const DATA = __PAYLOAD__;
const grid = document.getElementById('grid');
for (const doc of DATA.documents) {
  const card = document.createElement('a');
  card.className = 'card';
  card.href = doc.href;
  const shot = document.createElement('img');
  shot.src = doc.thumb;
  shot.alt = doc.name;
  const name = document.createElement('div');
  name.className = 'name';
  name.textContent = doc.name;
  const meta = document.createElement('div');
  meta.className = 'meta';
  meta.textContent = doc.meta;
  card.append(shot, name, meta);
  grid.append(card);
}
document.getElementById('title').textContent = DATA.title;
document.getElementById('lead').textContent = DATA.lead;
</script>
</body>
</html>
"""

LIBRARY_LEAD = (
    "Every sample document in the repository, rendered by the project's own "
    "simulator — the frames it would put on the glass. Click a document to open "
    "its pages and turn them. These are the model's frames, not a photograph of "
    "this panel: the glass has never been driven with the calibration pattern "
    "(E-298)."
)


def write_gallery(
    out_dir: Path, document: Path, result: dict, title: str
) -> Path:
    """Writes the gallery: the pages as a book you can turn.

    It shows the PNGs the tool already wrote and the numbers the tool already
    printed — the gallery renders nothing of its own, so what the owner looks
    at is the model's frame and not a second, prettier copy of it.
    """
    payload = {
        "document": document.name,
        "header": result["header"],
        "pages": result["pages"],
        "note": GALLERY_NOTE,
    }
    html = GALLERY_TEMPLATE.replace("__TITLE__", title).replace(
        "__PAYLOAD__", json.dumps(payload, ensure_ascii=False)
    )
    target = out_dir / "index.html"
    target.write_text(html, encoding="utf-8")
    return target


def write_library(out_dir: Path, documents: list[dict]) -> Path:
    """Writes the library page: one card per document, each with its pages."""
    payload = {
        "title": "the glass's pages — the sample documents",
        "lead": LIBRARY_LEAD,
        "documents": documents,
    }
    html = LIBRARY_TEMPLATE.replace("__TITLE__", payload["title"]).replace(
        "__PAYLOAD__", json.dumps(payload, ensure_ascii=False)
    )
    target = out_dir / "index.html"
    target.write_text(html, encoding="utf-8")
    return target


def play_all(args) -> int:
    """Renders every sample document and writes the library page.

    One command, the whole shelf: each document gets its own folder and its
    own gallery, and the library page links them all.
    """
    out_root = (
        Path(args.out).expanduser() if args.out else DEFAULT_OUT_ROOT / "library"
    )
    entries: list[dict] = []
    for name, fmt, size in fixture_list():
        if fmt not in FORMATS:
            continue
        document = ROOT / "tests" / "fixtures" / name
        stem = Path(name).stem
        # The folder carries the **whole** name: six sample documents share the
        # stem "sample" (epub, fb2, docx, md, csv, json, txt), and a folder per
        # stem would have them overwrite each other's pages.
        folder = out_root / name
        result = render(
            document,
            folder,
            None,
            args.intent,
            args.size,
            args.temp,
            None,
            False,
            quiet=True,
        )
        write_gallery(folder, document, result, f"{stem} — the glass's pages")
        pages = result["pages"]
        entries.append(
            {
                "name": name,
                "href": f"{name}/index.html",
                "thumb": f"{name}/{pages[0]['file']}",
                "meta": f"{fmt} · {size} B · {len(pages)} page(s)",
            }
        )
    if not entries:
        print("no sample document the simulator can parse")
        return 1
    library = write_library(out_root, entries)
    print(f"{len(entries)} document(s) in {out_root}")
    print(f"library        : {library}")
    if args.open:
        webbrowser.open(library.as_uri())
    return 0


def render(
    document: Path,
    out_dir: Path,
    fmt: str | None,
    intent: str | None,
    size: str | None,
    temp: int | None,
    only_page: int | None,
    show_ascii: bool,
    quiet: bool = False,
) -> dict:
    """Renders the document's pages as PNGs and prints the model's numbers.

    Returns one record per page: the file that was written and the model's
    own numbers for it. The gallery reads the same records — there is no
    second source of truth for what a page cost.
    """
    binary = simulator_path()
    tools = load_png_tools()

    report = run_simulator(binary, document, None, None, fmt, intent, size, temp)
    total = page_count(report)
    pages = range(total) if only_page is None else [only_page]

    out_dir.mkdir(parents=True, exist_ok=True)
    written: list[dict] = []
    lines: list[str] = []

    header = (
        f"{field(report, 'page size')} · 1 bpp · {field(report, 'text size')}"
        f" · margin {field(report, 'margin')}"
    )

    lines.append(f"document      : {document}")
    lines.append(f"pages         : {total}")
    lines.append(f"page size     : {field(report, 'page size')}")
    lines.append(f"text size     : {field(report, 'text size')}")
    lines.append(f"margin        : {field(report, 'margin')}")
    lines.append("")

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

        record = {
            "file": target.name,
            "index": index + 1,
            "total": total,
            "report": {
                "mode": field(page_report, "refresh mode"),
                "waveform": field(page_report, "waveform"),
                "region": field(page_report, "region"),
                "changed pixels": field(page_report, "changed pixels"),
                "ghost pixels": field(page_report, "ghost pixels"),
                "phases": field(page_report, "phases"),
                "estimated time": field(page_report, "estimated time"),
            },
        }
        written.append(record)

        lines.append(f"page {index + 1}/{total}  ->  {target}")
        lines.append(f"  mode           : {record['report']['mode']}")
        lines.append(f"  waveform       : {record['report']['waveform']}")
        lines.append(f"  region         : {record['report']['region']}")
        lines.append(f"  changed pixels : {record['report']['changed pixels']}")
        lines.append(f"  ghost pixels   : {record['report']['ghost pixels']}")
        lines.append(f"  phases         : {record['report']['phases']}")
        lines.append(f"  estimated time : {record['report']['estimated time']}")
        if show_ascii:
            lines.append("")
            lines.append(page_report[page_report.find("--- page") :])
        lines.append("")

    if not quiet:
        print("\n".join(lines))

    return {"header": header, "pages": written}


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
        "--html",
        action="store_true",
        help="write a browser gallery (index.html) beside the pages",
    )
    parser.add_argument(
        "--open",
        action="store_true",
        help="write the gallery and open it in the default browser",
    )
    parser.add_argument(
        "--all",
        action="store_true",
        help="render every sample document and write the library page",
    )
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

    if args.all:
        return play_all(args)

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
    result = render(
        document,
        out_dir,
        args.format,
        args.intent,
        args.size,
        args.temp,
        None if args.page is None else args.page - 1,
        args.ascii,
    )
    pages = result["pages"]
    print(f"{len(pages)} page(s) in {out_dir}")
    if args.html or args.open:
        gallery = write_gallery(
            out_dir, document, result, f"{document.stem} — the glass's pages"
        )
        print(f"gallery        : {gallery}")
        if args.open:
            webbrowser.open(gallery.as_uri())
    return 0


def self_test() -> int:
    """Renders a known document and checks what came out.

    The frames are what a human looks at, so a frame that is the wrong size,
    or a page that was not written at all, is a silent failure — this check
    asks the questions a look at the PNG would ask.
    """
    document = ROOT / "tests" / "fixtures" / "tb176fl.epub"
    if not document.is_file():
        print("FAIL: the sample document is missing")
        return 1

    with tempfile.TemporaryDirectory() as scratch:
        out_dir = Path(scratch) / "pages"
        result = render(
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
        pages = result["pages"]
        if not pages:
            print("FAIL: no page was written")
            return 1
        for page in pages:
            path = out_dir / page["file"]
            if not path.is_file() or path.stat().st_size < 100:
                print(f"FAIL: {path} is missing or empty")
                return 1
            data = path.read_bytes()
            if not data.startswith(b"\x89PNG\r\n\x1a\n"):
                print(f"FAIL: {path} is not a PNG")
                return 1

        # The gallery must show the pages the tool wrote and the model's own
        # numbers — a gallery that points at nothing is worse than no gallery.
        gallery = write_gallery(out_dir, document, result, "the glass's pages")
        if not gallery.is_file():
            print("FAIL: the gallery was not written")
            return 1
        html = gallery.read_text(encoding="utf-8")
        for page in pages:
            if page["file"] not in html:
                print(f"FAIL: the gallery does not name {page['file']}")
                return 1
            if not page["report"]["ghost pixels"]:
                print("FAIL: a page carries no ghost figure for the gallery")
                return 1
        if "ghost pixels" not in html or "waveform" not in html:
            print("FAIL: the gallery does not carry the panel's report")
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
    print("PASS: the gallery shows those pages and the model's own numbers")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
