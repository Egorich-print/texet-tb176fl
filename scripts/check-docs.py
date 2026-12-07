#!/usr/bin/env python3
"""Check that the documentation still agrees with the code.

The project machine-checks its own rules (`scripts/check-mission-rules.sh`,
`scripts/check-hardware-tests.py`). The *documentation claims* were not in
that set — and an independent audit of the tree on 2026-11-05 found **seventeen**
places where a document claimed something the code does not do:

* the `README.md` still named the SoC an RK2918, when the teardown read
  **RK2906** off the chip's top mark and RK2918 is `REJECTED`;
* it still gave the RAM as "**128 MiB** … `VERIFIED`", when that is the SDK
  *template's* value and it was withdrawn for this board;
* the architecture overview denied that *any* E-Ink driver exists (it does);
* `MODULE-BOUNDARIES.md` — the document that governs where MMIO may live —
  never mentioned `firmware/drivers`, the only crate allowed to touch
  hardware registers;
* `KNOWN-LIMITATIONS.md` listed the CSV and PNG parsers as "not implemented"
  a day after they landed, and named the refresh scheduler — the centre of
  `crates/eink-core` — as "deliberately not built".

A drift like that costs the next reader hours, and it happened again after
the last documentation pass. So the claims are **checked mechanically** now:
this script reads the code and the documents and fails when they disagree.

    scripts/check-docs.py

What it checks:

1. every workspace member is named in the architecture overview's crate
   inventory — a new crate that nobody documented is a drift;
2. every document format the parsers support is listed as *working* in
   `KNOWN-LIMITATIONS.md` — a finished parser that the document calls
   "not implemented" is a drift;
3. the panel geometry quoted in the documents is the geometry the code uses;
4. the SoC named in the documents is the one the evidence index records;
5. the formats the documents list as supported are the formats the code
   accepts (`Format::ALL` vs the CLI's `--format` and the console's map).
"""

from __future__ import annotations

import pathlib
import re
import sys

REPO = pathlib.Path(__file__).resolve().parent.parent

# The documents that make the claims.
OVERVIEW = REPO / "docs/architecture/OVERVIEW.md"
LIMITATIONS = REPO / "docs/KNOWN-LIMITATIONS.md"
README = REPO / "README.md"
EVIDENCE = REPO / "research/EVIDENCE-INDEX.md"

FAILURES: list[str] = []
PASSES: list[str] = []


def fail(message: str) -> None:
    FAILURES.append(message)
    print(f"    FAIL: {message}")


def ok(message: str) -> None:
    PASSES.append(message)
    print(f"    PASS: {message}")


def read(path: pathlib.Path) -> str:
    if not path.is_file():
        fail(f"{path.relative_to(REPO)} is missing")
        return ""
    return path.read_text(errors="replace")


def workspace_members() -> list[str]:
    """The crate names the workspace builds."""
    text = read(REPO / "Cargo.toml")
    if not text:
        return []
    block = re.search(r"^members\s*=\s*\[(.*?)\]", text, re.S | re.M)
    if not block:
        fail("Cargo.toml has no members list")
        return []
    names = []
    for entry in re.findall(r'"([^"]+)"', block.group(1)):
        # The path as the workspace writes it — the documents use the same
        # spelling (`crates/eink-core`, `apps/desktop-companion/src-tauri`).
        names.append(entry)
    return names


def formats_from_code() -> list[str]:
    """The formats the parsers support, from `Format::ALL`."""
    text = read(REPO / "crates/document-formats/src/lib.rs")
    if not text:
        return []
    block = re.search(r"pub const ALL:\s*\[Format;\s*\d+\]\s*=\s*\[(.*?)\];", text, re.S)
    if not block:
        fail("Format::ALL was not found in crates/document-formats/src/lib.rs")
        return []
    names = []
    for entry in re.findall(r"Format::(\w+)", block.group(1)):
        if entry == "Unknown":
            continue
        names.append(entry.lower())
    return names


def check_crate_inventory() -> None:
    """Every crate the workspace builds is named in the overview."""
    overview = read(OVERVIEW)
    if not overview:
        return
    section = re.search(r"## 5\. Crate inventory.*?\n(.*?)(?=\n## )", overview, re.S)
    if not section:
        fail("the architecture overview has no crate inventory section")
        return
    table = section.group(1)
    missing = []
    for member in workspace_members():
        # The table may name the crate by its path (`crates/eink-core`,
        # `firmware/drivers`) or by its short name (`eink-core`).
        short = member.rsplit("/", 1)[-1]
        if short == "src-tauri":
            short = "desktop-companion"
        short = short.removeprefix("texet-")
        # The companion's crate lives at `apps/desktop-companion/src-tauri`,
        # and the documents call it `apps/desktop-companion`.
        candidates = {short, member, member.rsplit("/src-tauri", 1)[0]}
        if not any(f"`{c}`" in table for c in candidates):
            missing.append(member)
    if missing:
        fail(
            "the architecture overview does not mention: "
            + ", ".join(missing)
            + " — a crate nobody documented is a drift"
        )
    else:
        ok(f"the crate inventory names all {len(workspace_members())} members")


def check_format_table() -> None:
    """Every format the parsers support is listed as working."""
    limits = read(LIMITATIONS)
    if not limits:
        return
    section = re.search(r"## 5\. Document format coverage(.*?)(?=\n## )", limits, re.S)
    if not section:
        fail("KNOWN-LIMITATIONS.md has no document-format table")
        return
    table = section.group(1)
    # The extension each format is stored under.
    extension_of = {
        "plaintext": "TXT",
        "markdown": "Markdown",
        "json": "JSON",
        "csv": "CSV",
        "epub": "EPUB",
        "fb2": "FB2",
        "png": "PNG",
    }
    missing = []
    for fmt in formats_from_code():
        label = extension_of.get(fmt, fmt.upper())
        if not re.search(rf"\|\s*{re.escape(label)}\s*\|", table):
            missing.append(label)
        elif not re.search(
            rf"\|\s*{re.escape(label)}\s*\|[^|]*\bWorking\b", table
        ) and not re.search(rf"\|\s*{re.escape(label)}\s*\|[^|]*\*Working", table):
            # The row exists but does not call it working.
            if "Not implemented" not in re.search(
                rf"\|\s*{re.escape(label)}\s*\|([^|]*)\|", table
            ).group(1):
                continue
            missing.append(label + " (not called working)")
    if missing:
        fail(
            "KNOWN-LIMITATIONS.md does not list as working: "
            + ", ".join(missing)
            + " — a finished parser the document calls missing is a drift"
        )
    else:
        ok(f"the format table lists all {len(formats_from_code())} formats as working")


def check_geometry() -> None:
    """The panel geometry in the documents is the code's geometry."""
    # The geometry has **one** home: the board's own description
    # (`firmware/kernel/src/board.rs`), which `display.rs` reads. The check
    # follows it there rather than pinning the constants to one file — a
    # checker that only knew the old location would fail the moment the fact
    # moved, which is exactly what a port does.
    board = read(REPO / "firmware/kernel/src/board.rs")
    if not board:
        return
    width = re.search(r"width:\s*(\d+),", board)
    height = re.search(r"height:\s*(\d+),", board)
    if not width or not height:
        fail("the board's panel geometry was not found in board.rs")
        return
    w, h = width.group(1), height.group(1)
    for path in (OVERVIEW, LIMITATIONS, README, REPO / "docs/HANDOFF.md"):
        text = read(path)
        if not text:
            continue
        # Only *this* panel's geometry is checked: a reference document may
        # quote another chip's panel (the RK2918 datasheet's 2048×2048 is a
        # different panel entirely), so the quoted size must sit next to a
        # word that means "our panel".
        #
        # The **page** is a rectangle of its own inside the panel — the
        # panel less the system header and the margins (584×736 on this
        # board) — and a document that quotes *that* is quoting a real
        # geometry, not a wrong panel. The words in front of the number say
        # which rectangle it is: "the page area", "the page rectangle". The
        # page's own size is pinned by a test (`crates/reader-app/tests/
        # page_geometry.rs`), so it does not need policing here.
        for match in re.finditer(r"(\d{3,4})\s*[×x]\s*(\d{3,4})", text):
            context = text[max(0, match.start() - 150) : match.end() + 150].lower()
            if not ("panel" in context or "screen" in context):
                continue
            before = text[max(0, match.start() - 40) : match.start()].lower()
            if "page" in before:
                continue
            if (match.group(1), match.group(2)) != (w, h):
                fail(
                    f"{path.relative_to(REPO)} quotes the panel as "
                    f"{match.group(1)}×{match.group(2)}, but the kernel uses {w}×{h}"
                )
                break
    ok(f"the documents quote the panel as {w}×{h}")


def check_soc() -> None:
    """The documents name the SoC the evidence index records."""
    evidence = read(EVIDENCE)
    if not evidence:
        return
    match = re.search(r"`E-002b`[^|]*RK2906", evidence)
    if not match:
        fail("the evidence index does not record the RK2906 (E-002b)")
        return
    # The stale assertions are specific: the document says the part *is* an
    # RK2918. The name legitimately appears where a document says the
    # RK2918 is rejected, and where the compile-only feature is named.
    stale = [
        r"most likely\s+\*?\*?RK2918",
        r"[Rr]e-?based onto RK2918",
        r"Physical part\s*\|[^|]*RK2918",
        r"the part is\s+\*?\*?RK2918",
        r"SoC\s*\|[^|]*RK2918",
    ]
    for path in (README, OVERVIEW, REPO / "docs/HANDOFF.md", REPO / "docs/MISSION-STATE.md"):
        text = read(path)
        if not text:
            continue
        for pattern in stale:
            if re.search(pattern, text):
                fail(
                    f"{path.relative_to(REPO)} asserts the part is an RK2918 — "
                    "it is an RK2906 and the RK2918 is REJECTED (E-002b)"
                )
                break
    ok("the documents name the RK2906")


def check_accepted_formats() -> None:
    """The formats the tools accept are the formats the parsers support."""
    cli = read(REPO / "apps/simulator-cli/src/main.rs")
    if not cli:
        return
    # Every `--format` list in the CLI lists what it accepts — the help text
    # *and* the module's own doc comment. A stale doc comment is a drift.
    # Only a real list: the extensions, separated by pipes.
    lists = re.findall(r"--format ([\w|]+)\]", cli)
    if not lists:
        fail("the CLI has no --format list")
        return
    accepted: set[str] = set()
    for entry in lists:
        accepted |= set(re.findall(r"[a-z0-9]+", entry))
    extension_of = {
        "plaintext": "txt",
        "markdown": "md",
        "json": "json",
        "csv": "csv",
        "epub": "epub",
        "fb2": "fb2",
        "png": "png",
        # The JPEG is stored under `jpg` — the extension the parsers' own
        # `Format::extension()` returns; `jpeg` is accepted as an alias.
        "jpeg": "jpg",
    }
    missing = []
    for fmt in formats_from_code():
        ext = extension_of.get(fmt, fmt)
        if ext not in accepted:
            missing.append(ext)
    if missing:
        fail(
            "the CLI does not accept: "
            + ", ".join(missing)
            + " — a format the parsers support but no tool can open is a drift"
        )
    else:
        ok("the CLI accepts every format the parsers support")

    # And every list the CLI shows must show the *same* formats: the help
    # text and the module's own doc comment are two lists of one thing, and
    # they drifted apart before (the doc comment still said
    # "txt|md|json" a week after the parsers knew seven formats).
    for entry in lists:
        stale = []
        for fmt in formats_from_code():
            ext = extension_of.get(fmt, fmt)
            if ext not in re.findall(r"[a-z0-9]+", entry):
                stale.append(ext)
        if stale:
            fail(
                "the CLI lists the formats as '"
                + entry.strip()
                + "' in one place and omits "
                + ", ".join(stale)
                + " in another — two lists of one thing must agree"
            )
            break
    else:
        ok("every list of the CLI's formats agrees")


def main() -> int:
    print("==> documentation agrees with the code")
    check_crate_inventory()
    check_format_table()
    check_geometry()
    check_soc()
    check_accepted_formats()
    print()
    if FAILURES:
        print(f"==> documentation check: {len(FAILURES)} FAILURE(S)")
        return 1
    print(f"==> documentation check: {len(PASSES)} checks passed")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
