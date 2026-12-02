#!/usr/bin/env python3
"""Generate the anti-aliased overlay for the bitmap face.

The bitmap table in `crates/eink-raster/src/font_table.rs` owns the
**metrics**: the advance of every glyph and the line's height. This script
derives a second table from the same TTF at 12 x scale pixels, crops each
glyph to its ink, clips it to the advance the bitmap table already reserved,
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

# The same sample `tools/gen-font.py` uses to find the face's ink band.
BAND_SAMPLE = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz"
BAND_SAMPLE += "0123456789.,:;!?()[]{}<>/" + chr(92) + "|@#$%&*+-=_~"
BAND_SAMPLE += "АБВГДЕЁЖЗИЙКЛМНОПРСТУФХЦЧШЩЪЫЬЭЮЯабвгдеёжзийклмнопрстуфхцчшщъыьэюя"
BAND_SAMPLE += "«»—–…•°§№€₽"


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


def render(font: ImageFont.FreeTypeFont, ch: str, canvas: tuple[int, int]) -> Image.Image:
    image = Image.new("L", canvas, 255)
    ImageDraw.Draw(image).text((0, 0), ch, font=font, fill=0)
    return image


def band_of(font: ImageFont.FreeTypeFont, canvas: tuple[int, int]) -> tuple[int, int]:
    top, bottom = canvas[1], -1
    for ch in BAND_SAMPLE:
        image = render(font, ch, canvas)
        for y in range(canvas[1]):
            if any(image.getpixel((x, y)) < 255 for x in range(canvas[0])):
                top = min(top, y)
                bottom = max(bottom, y)
    return top, bottom


def coverage(image: Image.Image, x: int, y: int) -> int:
    pixel = image.getpixel((x, y))
    # 0..255 ink -> 0..15 ink, rounded to the nearest level.
    return max(0, min(15, (255 - pixel + 8) // 17))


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
        canvas = (20 * scale, 26 * scale)
        top, bottom = band_of(face, canvas)
        height = bottom - top + 1
        if height > cell_height * scale:
            print(
                f"*** scale {scale}: the ink band is {height}px, taller than the "
                f"{cell_height * scale}px cell the layout reserved",
                file=sys.stderr,
            )
            return 4
        rows: list[tuple[int, int, int]] = []
        for first, last, first_glyph in ranges:
            for offset, cp in enumerate(range(first, last + 1)):
                index = first_glyph + offset
                image = render(face, chr(cp), canvas)
                columns = [
                    x
                    for x in range(canvas[0])
                    if any(image.getpixel((x, top + y)) > 0 for y in range(height))
                ]
                if not columns:
                    rows.append((0, 0, 0))
                    continue
                left = columns[0]
                right = columns[-1] + 1
                # The layout reserved (width + 1) * scale; coverage that
                # reaches past it would paint into the next glyph's cell.
                limit = (widths[index] + 1) * scale
                width = min(right - left, limit)
                start = len(blob)
                for y in range(height):
                    for x in range(left, left + width):
                        level = coverage(image, x, top + y)
                        # Two pixels per byte, high nibble first.
                        if (y * width + (x - left)) % 2 == 0:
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
