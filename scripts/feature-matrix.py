#!/usr/bin/env python3
"""Generate and check the project's feature matrix.

The matrix is a *current-state* snapshot: every row names the file that
implements the feature and, where it is cheap and stable, a marker string that
must still occur in that file.  It is not the roadmap; the roadmap lives in
docs/PRODUCT-ROADMAP.md.

    python3 scripts/feature-matrix.py            # write docs/FEATURES.md
    python3 scripts/feature-matrix.py --check    # fail if the tree or the file drifted
"""

from __future__ import annotations

import argparse
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "docs" / "FEATURES.md"

STATUSES = {
    "working": "implemented and exercised on the host or in QEMU",
    "partial": "implemented in part, or not wired into the product path",
    "host-only": "implemented on the host; no device path",
    "blocked-hardware": "blocked on a physical measurement",
    "absent": "not implemented",
}

# (area, feature, status, evidence path, marker in that file or "")
FEATURES = [
    ("Boot", "Bare-metal entry and milestone protocol", "working", "firmware/kernel/src/main.rs", "rust_boot_main"),
    ("Boot", "QEMU smoke test (12 milestones)", "working", "scripts/run-qemu-smoke.sh", "TB176FL_BOOT_OK"),
    ("Kernel", "Boot diagnostics without allocation", "working", "crates/diagnostics/src/lib.rs", "BootLog"),
    ("Kernel", "Bump heap (no free yet)", "partial", "firmware/kernel/src/heap.rs", "HEAP_SIZE"),
    ("E-Ink", "Compositor and PanelBackend seam", "working", "crates/eink-compositor/src/lib.rs", "Compositor"),
    ("E-Ink", "Refresh scheduler and safe state", "working", "crates/eink-core/src/lib.rs", "RefreshScheduler"),
    ("E-Ink", "Panel driver (factory register sequence)", "partial", "firmware/drivers/src/lib.rs", "Rk29Panel"),
    ("E-Ink", "Waveform container parser", "working", "crates/platform-rk29/src/waveform.rs", "parse_window"),
    ("E-Ink", "Panel driven on the glass (one frame, 2026-11-10)", "partial", "docs/KNOWN-LIMITATIONS.md", "frame to completion"),
    ("Input", "CYTOPS touch protocol", "partial", "crates/platform-rk29/src/touch.rs", "CytopsTouch"),
    ("Input", "Touch wired into the product loop", "absent", "crates/platform-rk29/src/touch.rs", "CytopsTouch"),
    ("Input", "Touch report mapped to a panel tap (host, both turns)", "partial", "crates/platform-rk29/src/touch.rs", "pub struct TouchCalibration"),
    ("Power", "Battery gauge from the factory charge curve", "partial", "crates/platform-rk29/src/battery.rs", "pub fn remaining_mah"),
    ("Power", "Frontlight level model (the factory's 0..52 ceiling)", "partial", "crates/platform-rk29/src/frontlight.rs", "pub fn set_level"),
    ("Clock", "HYM8563 RTC driver (host, BCD block 0x02..0x08)", "partial", "crates/platform-rk29/src/rtc.rs", "pub struct Rtc"),
    ("Storage", "Read-only NAND driver", "partial", "crates/platform-rk29/src/nand_read.rs", "NandReader"),
    ("Storage", "Bounded RAM file store", "working", "crates/ram-fs/src/lib.rs", "pub struct FileSystem"),
    ("Storage", "Book imported from a FAT32 card image (QEMU)", "working", "firmware/kernel/src/reader.rs", "import_card"),
    ("Storage", "Reader state saved to two card slots, newest valid wins, only when changed", "host-only", "crates/reader-app/src/persist.rs", "pub fn save"),
    ("Storage", "State saved and read back off the remounted card (QEMU)", "working", "firmware/kernel/src/reader.rs", "state_read_back"),
    ("Files", "Card browser: directories, sizes, free space, a book opens from its row", "working", "crates/reader-app/src/lib.rs", "pub fn files_entries"),
    ("Storage", "Card absent or removed: NO CARD on screen, the shelf keeps its books", "working", "crates/reader-app/src/lib.rs", "pub fn eject_card"),
    ("Storage", "A hundred-book card image imports (host timing in the gate)", "host-only", "apps/product-bench/src/main.rs", "import-scan"),
    ("Library", "A book is listed under the title its own bytes declare", "working", "crates/reader-app/src/card.rs", "pub struct BookMeta"),
    ("Library", "A cover thumbnail (EPUB 2/3, FB2) drawn in the book's row", "working", "crates/reader-app/src/cover.rs", "pub fn thumbnail"),
    ("Storage", "FAT32 reader: BPB, FAT, chains, 8.3 and long names, paths", "host-only", "crates/fat32/src/lib.rs", "pub struct Fat32"),
    ("Storage", "FAT32 write: create, replace, rename, free (8.3 names, RAM image)", "host-only", "crates/fat32/src/write.rs", "pub fn write_file"),
    ("Storage", "VFS: a mounted card as a path tree", "absent", "crates/fat32/src/lib.rs", ""),
    ("Storage", "Books imported from a card image into the shelf", "host-only", "crates/reader-app/src/card.rs", "pub trait CardSource"),
    ("Documents", "TXT, Markdown and JSON", "working", "crates/document-formats/src/lib.rs", "pub enum Format"),
    ("Documents", "CSV table", "working", "crates/document-formats/src/csv.rs", ""),
    ("Documents", "EPUB (bounded ZIP + XML)", "working", "crates/document-formats/src/epub/reader.rs", ""),
    ("Documents", "FB2 (Windows-1251 aware)", "working", "crates/document-formats/src/fb2.rs", ""),
    ("Documents", "DOCX (zip + XML)", "working", "crates/document-formats/src/docx.rs", ""),
    ("Documents", "PNG and JPEG to 4-bit grey", "working", "crates/document-formats/src/png.rs", ""),
    ("Documents", "ODT (zip + XML)", "working", "crates/document-formats/src/odt.rs", "pub fn parse_odt"),
    ("Documents", "HTML (tolerant reader, cp1251)", "working", "crates/document-formats/src/html.rs", "pub fn parse_html"),
    ("Documents", "RTF (bounded control-word reader)", "working", "crates/document-formats/src/rtf.rs", "pub fn parse_rtf"),
    ("Documents", "PDF", "absent", "crates/document-formats/src/lib.rs", "pub enum Format"),
    ("Layout", "Reflowable pagination and TOC", "working", "crates/text-layout/src/lib.rs", "DocumentRenderer"),
    ("Layout", "Fixed-layout images fitted to the page", "working", "crates/text-layout/src/lib.rs", "fit_rect"),
    ("Layout", "Anti-aliased text atlases (every reader scale, 4-bit coverage)", "working", "crates/eink-raster/src/font.rs", "pub fn aa_glyph"),
    ("Layout", "Russian text draws with anti-aliased Cyrillic", "working", "crates/eink-raster/src/lib.rs", "a_russian_line_is_anti_aliased"),
    ("UI", "Thirteen screens, panels and zones", "working", "crates/ui-model/src/lib.rs", "pub enum Screen"),
    ("UI", "Hit test and navigation rules", "working", "crates/ui-model/src/navigation.rs", "pub struct Navigator"),
    ("UI", "Screen content: library rows, status line, settings", "partial", "crates/reader-app/src/lib.rs", "fn draw_library"),
    ("UI", "List rows use the widget kit and the 64-pixel touch minimum", "working", "crates/reader-app/src/lib.rs", "fn draw_list_screen"),
    ("UI", "A tap opens the row under the finger", "working", "crates/reader-app/src/lib.rs", "fn pointer_on_list"),
    ("UI", "Reader contents menu (the TOC and the way out) over the page", "working", "crates/reader-app/src/lib.rs", "fn draw_menu"),
    ("UI", "Home lists the recent books and reopens one", "working", "crates/reader-app/src/lib.rs", "fn recent_names"),
    ("UI", "Home clock and device state from the reported status", "working", "crates/reader-app/src/lib.rs", "fn draw_home_clock"),
    ("UI", "Reader menu toggles a bookmark on the current page", "working", "crates/reader-app/src/lib.rs", "fn activate_menu"),
    ("UI", "Russian search through the Cyrillic keyboard", "working", "crates/reader-app/src/lib.rs", "russian_search_uses_the_cyrillic_keyboard"),
    ("UI", "Notes screen lists bookmarks and jumps to them", "working", "crates/reader-app/src/lib.rs", "fn notes_entries"),
    ("UI", "Search screen with a Cyrillic/Latin on-screen keyboard", "working", "crates/reader-app/src/lib.rs", "fn search_keys"),
    ("UI", "Search results jump to the page they name", "working", "crates/reader-app/src/lib.rs", "fn handle_search"),
    ("UI", "Note editor saves text on the page it was written on", "working", "crates/reader-app/src/lib.rs", "fn save_note"),
    ("Reader", "Notes carry a quote anchor and re-anchor after a re-layout", "working", "crates/reader-app/src/lib.rs", "fn reanchor_notes"),
    ("Reader", "Page count recorded in the reader state", "working", "crates/reader-state/src/lib.rs", "pub fn set_total_pages"),
    ("UI", "Home and library show per-book progress", "working", "crates/reader-app/src/lib.rs", "fn book_progress"),
    ("Reader", "Library sorts by name, size and reading history", "working", "crates/reader-app/src/lib.rs", "fn shelf_entries"),
    ("Reader", "Library order is part of the reader state", "working", "crates/reader-state/src/lib.rs", "pub enum LibrarySort"),
    ("UI", "Reader status: page, total and percentage", "working", "crates/reader-app/src/lib.rs", "the_reader_status_reaches_one_hundred_percent_on_the_last_page"),
    ("UI", "The contents menu frame is pinned beside the screens", "working", "apps/ui-harness/src/main.rs", "fn menu_frame"),
    ("UI", "Screen harness with pinned frame hashes", "working", "apps/ui-harness/src/main.rs", "fn frame_for"),
    ("UI", "Widget kit: rows, status bar, dialog, progress", "partial", "crates/ui-kit/src/lib.rs", "pub enum Widget"),
    ("UI", "Panel titles in the model", "working", "crates/ui-model/src/lib.rs", "pub const fn title"),
    ("Reader", "Shelf, open, pages, search, TOC", "working", "crates/reader-app/src/lib.rs", "pub struct ReaderApp"),
    ("Reader", "Positions, bookmarks, history", "partial", "crates/reader-state/src/lib.rs", "pub struct ReaderState"),
    ("Reader", "State as text (positions, bookmarks, settings)", "working", "crates/reader-app/src/lib.rs", "pub fn state_text"),
    ("Reader", "State persisted on the device", "absent", "crates/reader-state/src/lib.rs", "pub struct ReaderState"),
    ("Reader", "Annotations, notes and dictionary", "absent", "crates/reader-state/src/lib.rs", "pub struct ReaderState"),
    ("Network", "Network device trait and loopback", "partial", "crates/network-core/src/lib.rs", ""),
    ("Network", "Streaming protocol", "working", "crates/streaming-protocol/src/lib.rs", ""),
    ("Network", "Remote-render sender and receiver", "working", "crates/remote-render/src/lib.rs", ""),
    ("Network", "TCP/IP and Wi-Fi", "absent", "crates/network-core/src/lib.rs", ""),
    ("Performance", "Host product benchmarks and their check", "working", "apps/product-bench/src/main.rs", "page-turn"),
    ("Companion", "Tauri/Svelte engineering console", "working", "apps/desktop-companion/src-tauri/src/lib.rs", ""),
    ("Simulator", "Persistent simulated glass", "working", "crates/eink-simulator/src/lib.rs", "SimulatedPanel"),
    ("Board", "Board image build (board linker)", "working", "scripts/build-board-image.sh", "board.ld"),
    ("Board", "Write preflight and read-back", "working", "scripts/board-write-preflight.py", "sha256"),
    ("Board", "A current probe drives the panel", "blocked-hardware", "docs/KNOWN-LIMITATIONS.md", "moved=0/480000"),
    ("Board", "Pre-transaction GPIO snapshot in the scan image", "partial", "firmware/kernel/src/i2c_scan.rs", "pub fn snapshot"),
    ("Board", "VCOM capture verdict (the session's branch)", "working", "scripts/vcom-verdict.py", "def classify"),
    ("Docs", "Documentation links and claims", "working", "scripts/check-docs.py", ""),
    ("Docs", "Claims registry with labels, evidence and a release-age check", "working", "docs/CLAIMS.md", "hardware-verified"),
    ("Docs", "Documentation index generated from the tree", "working", "scripts/index-docs.py", "def render"),
    ("Docs", "Feature matrix (this file)", "working", "scripts/feature-matrix.py", "def main"),
]


def render() -> str:
    lines = [
        "# Feature matrix — current state",
        "",
        "Generated by `scripts/feature-matrix.py`; do not edit by hand.",
        "The matrix records what the tree implements **now**, not what the roadmap",
        "intends. Each row names the implementing file and a marker that must still",
        "occur in it.",
        "",
        "| Area | Feature | Status | Evidence |",
        "|---|---|---|---|",
    ]
    for area, feature, status, path, _marker in FEATURES:
        lines.append(f"| {area} | {feature} | `{status}` | `{path}` |")
    lines += [
        "",
        "## Status vocabulary",
        "",
    ]
    for key, text in STATUSES.items():
        lines.append(f"- `{key}` — {text}.")
    lines += [
        "",
        "## How this is checked",
        "",
        "```bash",
        "python3 scripts/feature-matrix.py --check",
        "```",
        "",
        "The check fails when an evidence path is missing, a marker no longer",
        "occurs in its file, or `docs/FEATURES.md` is older than the script's",
        "table. A feature that moves on must update this table in the same change.",
        "",
    ]
    return "\n".join(lines)


def check() -> int:
    failures: list[str] = []
    for area, feature, status, path, marker in FEATURES:
        if status not in STATUSES:
            failures.append(f"{area}/{feature}: unknown status {status!r}")
        target = ROOT / path
        if not target.is_file():
            failures.append(f"{area}/{feature}: evidence path missing: {path}")
            continue
        if marker:
            try:
                text = target.read_text(encoding="utf-8", errors="replace")
            except OSError as exc:
                failures.append(f"{area}/{feature}: cannot read {path}: {exc}")
                continue
            if marker not in text:
                failures.append(f"{area}/{feature}: marker {marker!r} not found in {path}")
    expected = render()
    if not OUT.is_file():
        failures.append(f"{OUT.relative_to(ROOT)} is missing; run without --check")
    else:
        actual = OUT.read_text(encoding="utf-8")
        if actual != expected:
            failures.append(
                f"{OUT.relative_to(ROOT)} differs from the script; run "
                "python3 scripts/feature-matrix.py"
            )
    if failures:
        print("feature matrix: FAIL", file=sys.stderr)
        for item in failures:
            print(f"  - {item}", file=sys.stderr)
        return 1
    print(f"feature matrix: ok ({len(FEATURES)} rows)")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="verify the tree and docs/FEATURES.md")
    args = parser.parse_args()
    if args.check:
        return check()
    OUT.write_text(render(), encoding="utf-8")
    print(f"wrote {OUT.relative_to(ROOT)} ({len(FEATURES)} rows)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
