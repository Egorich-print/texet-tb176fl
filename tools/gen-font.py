#!/usr/bin/env python3
"""Generate the compact proportional bitmap font table for `eink-raster`.

Face
----
**DejaVu Sans Mono 12 px** — the direct descendant of Bitstream Vera Sans
Mono, the same lineage as the Menlo face this table used before it. It was
chosen for three reasons, in order:

1. **It has Cyrillic.** The reader's whole pipeline is Cyrillic-aware — the
   FB2 decoder reads `windows-1251`, the search is character-exact and
   Cyrillic-aware, the markdown and TXT readers take UTF-8 — and the face
   had ASCII only, so every Russian letter was drawn as the fallback box.
   A Russian-market e-reader that cannot draw Russian is not a reader.
2. **Its licence permits this.** Bitstream Vera / Arev allows the font to be
   modified and redistributed, including in bitmap form. The subset here is
   therefore a *modified* face, and the licence requires such a face not to
   be called "Bitstream" or "Vera" — so the derived face is named
   **"Texet Mono"** and that name is what this table records.
3. **Its metrics match the face it replaces.** Menlo is Vera-derived too, so
   the ASCII glyphs keep the same advance widths and the pagination does not
   move.

Coverage
--------
ASCII `0x20..=0x7E`, Latin-1 `0xA0..=0xFF`, Cyrillic `0x400..=0x45F`, and the
typographic marks the document formats actually emit (dashes, quotes, the
bullet, the ellipsis, the euro sign, the rouble sign, the numero sign).

Provenance
----------
    https://github.com/dejavu-fonts/dejavu-fonts/releases/download/version_2_37/dejavu-fonts-ttf-2.37.zip
    ttf/DejaVuSansMono.ttf
    sha256 b4a6c3e4faab8773f4ff761d56451646409f29abedd68f05d38c2df667d3c582

The TTF itself is **not committed** — only the derived bitmap table, which is
what the firmware needs. Fetch and regenerate with:

    curl -sSL -o /tmp/dejavu.zip \\
      https://github.com/dejavu-fonts/dejavu-fonts/releases/download/version_2_37/dejavu-fonts-ttf-2.37.zip
    unzip -qo /tmp/dejavu.zip -d /tmp/texet-font
    python3 tools/gen-font.py --font /tmp/texet-font/dejavu-fonts-ttf-2.37/ttf/DejaVuSansMono.ttf
"""
from __future__ import annotations

import argparse
import hashlib
import pathlib
import sys

from PIL import Image, ImageDraw, ImageFont

REPO = pathlib.Path(__file__).resolve().parent.parent
OUT = REPO / "crates/eink-raster/src/font_table.rs"

# The face's own name for the derived subset, as the licence requires.
DERIVED_NAME = "Texet Mono"
SOURCE_FACE = "DejaVu Sans Mono"
SOURCE_SIZE = 12
SOURCE_URL = ("https://github.com/dejavu-fonts/dejavu-fonts/releases/download/"
              "version_2_37/dejavu-fonts-ttf-2.37.zip")
SOURCE_SHA256 = "b4a6c3e4faab8773f4ff761d56451646409f29abedd68f05d38c2df667d3c582"

# The codepoint ranges the table covers, in order. Every range must be fully
# covered by the face; the generator asserts that each glyph has ink, so a
# gap in the face is caught here rather than as a blank letter on the panel.
RANGES = [
    (0x0020, 0x007E),  # ASCII
    (0x00A0, 0x00FF),  # Latin-1 Supplement (incl. « » ° §)
    (0x0400, 0x045F),  # Cyrillic
    (0x2010, 0x2015),  # hyphens and dashes
    (0x2018, 0x201F),  # quotes
    (0x2020, 0x2022),  # dagger, dagger double, bullet
    (0x2026, 0x2026),  # ellipsis
    (0x20AC, 0x20AC),  # euro
    (0x20BD, 0x20BD),  # rouble sign
    (0x2116, 0x2116),  # numero
    (0x2122, 0x2122),  # trademark
]

# The ink band is computed from the face itself rather than guessed: the
# tallest accent and the deepest descender in the covered set decide it.
BAND_SAMPLE = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz"
BAND_SAMPLE += "0123456789.,:;!?()[]{}<>/\\|@#$%&*+-=_~"
BAND_SAMPLE += "АБВГДЕЁЖЗИЙКЛМНОПРСТУФХЦЧШЩЪЫЬЭЮЯабвгдеёжзийклмнопрстуфхцчшщъыьэюя"
BAND_SAMPLE += "«»—–…•°§№€₽"

CANVAS_W, CANVAS_H = 32, 24
FALLBACK_WIDTH = 5

# Codepoints that are legitimately invisible. The no-break space and the
# soft hyphen have no ink by design; every *other* blank is a gap in the
# face and is an error, because a silent gap is a blank letter on the panel.
BLANK_OK = {0x00A0, 0x00AD}


def sha256_of(path: pathlib.Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as fh:
        for chunk in iter(lambda: fh.read(1 << 16), b""):
            h.update(chunk)
    return h.hexdigest()


def main(argv: list[str]) -> int:
    ap = argparse.ArgumentParser(description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--font", default="/tmp/texet-font/dejavu-fonts-ttf-2.37/ttf/DejaVuSansMono.ttf",
                    help="path to the source TTF (not committed)")
    args = ap.parse_args(argv)

    font_path = pathlib.Path(args.font)
    if not font_path.exists():
        print(f"font not found: {font_path}\n"
              f"fetch it with the command in this script's docstring", file=sys.stderr)
        return 2
    digest = sha256_of(font_path)
    if digest != SOURCE_SHA256:
        print(f"*** the font's sha256 does not match the recorded one.\n"
              f"    file    : {digest}\n"
              f"    expected: {SOURCE_SHA256}\n"
              f"    the table would not be the one the documentation describes.",
              file=sys.stderr)
        return 3

    font = ImageFont.truetype(str(font_path), SOURCE_SIZE)

    def render(ch: str):
        im = Image.new("L", (CANVAS_W, CANVAS_H), 255)
        ImageDraw.Draw(im).text((0, 0), ch, font=font, fill=0)
        return im

    # The ink band: the union of every sampled character's ink rows.
    # Both ends are **inclusive** — the underscore lives on the bottom row,
    # and a band that excludes its last row turns it into a blank.
    top, bottom = CANVAS_H, -1
    for ch in BAND_SAMPLE:
        im = render(ch)
        for y in range(CANVAS_H):
            if any(im.getpixel((x, y)) < 128 for x in range(CANVAS_W)):
                top = min(top, y)
                bottom = max(bottom, y)
    height = bottom - top + 1
    if height > 16:
        print(f"*** the ink band is {height} px tall; a u16 column holds 16 rows.",
              file=sys.stderr)
        return 4

    # The fallback box: a border on all sides.
    fallback_cols = []
    for x in range(FALLBACK_WIDTH):
        bits = 0
        for row in range(height):
            if row == 0 or row == height - 1 or x == 0 or x == FALLBACK_WIDTH - 1:
                bits |= 1 << row
        fallback_cols.append(bits)

    widths: list[int] = []
    cols_all: list[int] = []
    offsets: list[int] = [0]
    codepoints: list[int] = []
    blank: list[int] = []

    for first, last in RANGES:
        for cp in range(first, last + 1):
            ch = chr(cp)
            im = render(ch)
            has_ink = [any(im.getpixel((x, y)) < 128 for y in range(top, bottom + 1))
                       for x in range(CANVAS_W)]
            if any(has_ink):
                left = next(i for i, v in enumerate(has_ink) if v)
                right = CANVAS_W - next(i for i, v in enumerate(reversed(has_ink)) if v)
                width = max(2, right - left)
            else:
                # A blank glyph: the space, or a codepoint the face renders as
                # nothing. A blank is recorded with a width of 4 and no ink.
                left = 0
                width = 4
                if ch != " " and cp not in BLANK_OK:
                    blank.append(cp)
            widths.append(width)
            codepoints.append(cp)
            for x in range(left, left + width):
                bits = 0
                for row in range(height):
                    if im.getpixel((x, top + row)) < 128:
                        bits |= 1 << row
                cols_all.append(bits)
            offsets.append(offsets[-1] + width)

    if blank:
        print(f"*** {len(blank)} codepoints render as nothing: "
              + ", ".join(f"U+{cp:04X}" for cp in blank), file=sys.stderr)
        print("    Narrow the ranges so the table has no silent gaps.",
              file=sys.stderr)
        return 5

    maxw = max(widths)

    lines: list[str] = []
    lines.append("// Generated by tools/gen-font.py — do not edit by hand.")
    lines.append(f"// Derived face: {DERIVED_NAME} — a bitmap subset of {SOURCE_FACE} "
                 f"{SOURCE_SIZE}px.")
    lines.append("// The Bitstream Vera / Arev licence requires a modified face not to be")
    lines.append("// called \"Bitstream\" or \"Vera\"; this subset is therefore named")
    lines.append(f"// \"{DERIVED_NAME}\". Attribution: docs/THIRD-PARTY-LICENSES.md.")
    lines.append(f"// Source: {SOURCE_URL}")
    lines.append(f"//   ttf/DejaVuSansMono.ttf  sha256 {digest}")
    lines.append("")
    lines.append("/// Cell height in pixels.")
    lines.append(f"pub const GLYPH_HEIGHT: u32 = {height};")
    lines.append("/// Widest glyph cell in pixels.")
    lines.append(f"pub const MAX_GLYPH_WIDTH: u32 = {maxw};")
    lines.append("")
    lines.append("/// A covered codepoint range and where its glyphs start in the table.")
    lines.append("#[derive(Debug, Clone, Copy, PartialEq, Eq)]")
    lines.append("pub struct Range {")
    lines.append("    /// The first codepoint of the range (inclusive).")
    lines.append("    pub first: u32,")
    lines.append("    /// The last codepoint of the range (inclusive).")
    lines.append("    pub last: u32,")
    lines.append("    /// The index of the range's first glyph in `WIDTHS`/`OFFSETS`.")
    lines.append("    pub first_glyph: u32,")
    lines.append("}")
    lines.append("")
    lines.append("/// The covered codepoint ranges.")
    lines.append(f"pub const RANGES: [Range; {len(RANGES)}] = [")
    for (first, last), _ in zip(RANGES, range(len(RANGES))):
        pass
    glyph_base = 0
    for (first, last) in RANGES:
        lines.append(f"    Range {{ first: 0x{first:04X}, last: 0x{last:04X}, "
                     f"first_glyph: {glyph_base} }},")
        glyph_base += last - first + 1
    lines.append("];")
    lines.append("")
    lines.append(f"pub const NUM_GLYPHS: usize = {len(widths)};")
    lines.append(f"pub const WIDTHS: [u8; {len(widths)}] = [")
    for i in range(0, len(widths), 16):
        lines.append("    " + ", ".join(str(w) for w in widths[i:i + 16]) + ",")
    lines.append("];")
    lines.append("")
    lines.append(f"pub const OFFSETS: [u16; {len(widths) + 1}] = [")
    for i in range(0, len(widths), 16):
        lines.append("    " + ", ".join(str(o) for o in offsets[i:i + 16]) + ",")
    lines.append("];")
    lines.append("")
    lines.append(f"pub const COLS: [u16; {len(cols_all)}] = [")
    for i in range(0, len(cols_all), 8):
        chunk = cols_all[i:i + 8]
        lines.append("    " + ", ".join(f"0x{c:04X}" for c in chunk) + ",")
    lines.append("];")
    lines.append("")
    lines.append(f"pub const FALLBACK_WIDTH: u32 = {FALLBACK_WIDTH};")
    lines.append(f"pub const FALLBACK_COLS: [u16; {FALLBACK_WIDTH}] = [")
    lines.append("    " + ", ".join(f"0x{c:04X}" for c in fallback_cols) + ",")
    lines.append("];")
    OUT.write_text("\n".join(lines) + "\n")
    print(f"wrote {OUT}")
    print(f"  face      : {DERIVED_NAME} (from {SOURCE_FACE} {SOURCE_SIZE}px)")
    print(f"  ink band  : rows {top}..{bottom} -> height {height}")
    print(f"  glyphs    : {len(widths)} over {len(RANGES)} ranges, max width {maxw}")
    print(f"  columns   : {len(cols_all)}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
