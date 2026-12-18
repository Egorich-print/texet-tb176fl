#!/usr/bin/env python3
"""Generate the anti-aliased overlay for the bitmap face.

The bitmap table in `crates/eink-raster/src/font_table.rs` owns the
**metrics**: the advance of every glyph and the line's height. This script
derives a second table from the same TTF at 12 x scale pixels, fits the
whole ink mask inside the bitmap advance with balanced side bearings,
and records its coverage as four bits per pixel (two pixels per byte).

It does **not** rewrite the bitmap table: that table is the metric source,
and re-deriving it with a different Pillow version would move the pagination.
The two tables therefore agree by construction: a glyph's coverage never
exceeds the cell the layout reserved.

Outputs:

    crates/eink-raster/src/font_aa.rs    the per-glyph offsets, widths, heights
    crates/eink-raster/src/font_aa.bin   the 4-bit coverage, row-major

The source TTF is not committed; the command that fetches it is in
`tools/gen-font.py`'s docstring. The hash is checked here too, so the
coverage cannot silently come from another face.

    python3 tools/gen-font-aa.py --font /tmp/texet-font/.../DejaVuSansMono.ttf
"""
from __future__ import annotations

import argparse
import hashlib
import pathlib
import sys

from PIL import Image, ImageDraw, ImageFont

REPO = pathlib.Path(__file__).resolve().parent.parent
BASE = REPO / "crates/eink-raster/src/font_table.rs"
OUT_RS = REPO / "crates/eink-raster/src/font_aa.rs"
OUT_BIN = REPO / "crates/eink-raster/src/font_aa.bin"

SOURCE_SIZE = 12
SOURCE_SHA256 = "b4a6c3e4faab8773f4ff761d56451646409f29abedd68f05d38c2df667d3c582"
# The body sizes are 1..=4; a heading is twice the body, so the scales the
# settings actually use are 1, 2, 3, 4, 6 and 8. 5 and 7 never occur.
SCALES = (1, 2, 3, 4, 6, 8)

def sha256_of(path: pathlib.Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as fh:
        for chunk in iter(lambda: fh.read(1 << 16), b""):
            h.update(chunk)
    return h.hexdigest()


def base_table() -> tuple[list[int], list[tuple[int, int, int]], int]:
    """Reads WIDTHS, RANGES and GLYPH_HEIGHT out of the bitmap table."""
    text = BASE.read_text(encoding="utf-8")

    start = text.index("pub const WIDTHS")
    start = text.index("[", text.index("=", start)) + 1
    end = text.index("];", start)
    widths = [
        int(value)
        for value in text[start:end].replace(chr(10), " ").split(",")
        if value.strip()
    ]

    cell_height = 0
    for line in text.splitlines():
        if line.startswith("pub const GLYPH_HEIGHT"):
            cell_height = int(line.split("=")[1].strip(" ;"))
            break
    if not widths or not cell_height:
        raise SystemExit("font_table.rs does not hold WIDTHS and GLYPH_HEIGHT")

    ranges: list[tuple[int, int, int]] = []
    for line in text.splitlines():
        line = line.strip()
        if not line.startswith("Range {"):
            continue
        body = line.removeprefix("Range {").removesuffix("},")
        fields: dict[str, int] = {}
        for part in body.split(","):
            key, _, value = part.partition(":")
            fields[key.strip()] = int(value.strip(), 0)
        ranges.append((fields["first"], fields["last"], fields["first_glyph"]))
    if not ranges:
        raise SystemExit("font_table.rs does not hold RANGES")
    return widths, ranges, cell_height


def render(font: ImageFont.FreeTypeFont, ch: str) -> tuple[Image.Image, int]:
    # Give the TTF's negative bearings room instead of losing pixels at x=0.
    left, top, right, bottom = font.getbbox(ch)
    image = Image.new("L", (right - left, bottom - top))
    ImageDraw.Draw(image).text((-left, -top), ch, font=font, fill=255)
    return image, top


def main(argv: list[str]) -> int:
    ap = argparse.ArgumentParser(description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--font", default="/tmp/texet-font/dejavu-fonts-ttf-2.37/ttf/DejaVuSansMono.ttf")
    args = ap.parse_args(argv)
    font_path = pathlib.Path(args.font)
    if not font_path.exists():
        print(f"font not found: {font_path}", file=sys.stderr)
        return 2
    digest = sha256_of(font_path)
    if digest != SOURCE_SHA256:
        print(f"*** the font's sha256 is {digest}, expected {SOURCE_SHA256}", file=sys.stderr)
        return 3

    widths, ranges, cell_height = base_table()
    num_glyphs = len(widths)
    blob = bytearray()
    glyphs: list[list[tuple[int, int, int]]] = []

    for scale in SCALES:
        face = ImageFont.truetype(str(font_path), SOURCE_SIZE * scale)
        # Trim only ink-free edges. Retain the common vertical origin so
        # accents and descenders stay aligned with the rest of the line.
        masks = []
        for first, last, _ in ranges:
            for cp in range(first, last + 1):
                image, y = render(face, chr(cp))
                bbox = image.point(lambda level: (level + 8) // 17).getbbox()
                masks.append((image.crop(bbox), y + bbox[1]) if bbox else None)
        ink = [mask for mask in masks if mask is not None]
        top = min(y for _, y in ink)
        bottom = max(y + image.height for image, y in ink)
        height = bottom - top
        if height > cell_height * scale:
            print(
                f"*** scale {scale}: the ink band is {height}px, taller than the "
                f"{cell_height * scale}px cell the layout reserved",
                file=sys.stderr,
            )
            return 4
        rows: list[tuple[int, int, int]] = []
        for index, mask in enumerate(masks):
            if mask is None:
                rows.append((0, 0, 0))
                continue
            image, y = mask
            advance = (widths[index] + 1) * scale
            # Reserve at least one paper column. Fit wide masks by averaging
            # horizontally instead of discarding their rightmost strokes.
            if image.width >= advance:
                # An integer grid gives each input column its exact share
                # even at 1× (for example 7 columns into 5 for Й).
                width = advance - 1
                source = image.width
                image = image.resize((source * width, image.height), Image.Resampling.NEAREST)
                image = image.reduce((source, 1))
            inset = (advance - image.width) // 2
            width = inset + image.width
            cell = Image.new("L", (width, height))
            cell.paste(image, (inset, y - top))
            start = len(blob)
            for i, pixel in enumerate(cell.tobytes()):
                level = (pixel + 8) // 17
                # Two pixels per byte, high nibble first.
                if i % 2 == 0:
                    blob.append(level << 4)
                else:
                    blob[-1] |= level
            rows.append((start, width, height))
        if len(rows) != num_glyphs:
            print(f"*** scale {scale}: {len(rows)} glyphs, expected {num_glyphs}", file=sys.stderr)
            return 5
        glyphs.append(rows)

    OUT_BIN.write_bytes(bytes(blob))
    lines = [
        "// Generated by tools/gen-font-aa.py — do not edit by hand.",
        "// 4-bit coverage for the bitmap face in font_table.rs, two pixels per",
        "// byte, row-major, high nibble first. Scales: {}.".format(
            ", ".join(str(scale) for scale in SCALES)
        ),
        "// Source: DejaVu Sans Mono 12px (the same TTF as font_table.rs).",
        f"//   ttf/DejaVuSansMono.ttf  sha256 {digest}",
        "",
        "pub const AA_SCALES: [u32; {}] = [{}];".format(
            len(SCALES), ", ".join(str(scale) for scale in SCALES)
        ),
        f"pub static AA_GLYPHS: [[AaGlyph; {num_glyphs}]; {len(SCALES)}] = [",
    ]
    for rows in glyphs:
        lines.append("    [")
        for start, width, height in rows:
            lines.append(
                f"        AaGlyph {{ offset: {start}, width: {width}, height: {height} }},"
            )
        lines.append("    ],")
    lines.append("];")
    lines.append('pub static AA_BYTES: &[u8] = include_bytes!("font_aa.bin");')
    OUT_RS.write_text(chr(10).join(lines) + chr(10), encoding="utf-8")

    total = sum(width * height for rows in glyphs for _start, width, height in rows)
    print(
        f"wrote {OUT_RS.relative_to(REPO)} and {OUT_BIN.relative_to(REPO)}: "
        f"{num_glyphs} glyphs x {len(SCALES)} scales, {total} pixels -> {len(blob)} bytes"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
