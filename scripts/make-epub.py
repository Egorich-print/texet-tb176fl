#!/usr/bin/env python3
"""Builds the sample EPUB the card carries — with a cover.

The card's other book is markdown, and markdown has no cover; this one is an
EPUB whose package names its cover image the EPUB 3 way, so the library's
cover path runs on a real book rather than only in unit tests.

    python3 scripts/make-epub.py            # write the fixture
    python3 scripts/make-epub.py --check    # fail if it would change

Every byte is deterministic: the zip is **stored** (no compression), the
timestamps are fixed, the entries are written in one order, and the PNG's
deflate stream is hand-written in stored blocks so no zlib version can move
the bytes.
"""

from __future__ import annotations

import argparse
import hashlib
import sys
import zlib
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from card_image import png  # noqa: E402  (the path has to be set first)

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "assets" / "card" / "Books" / "Книга с обложкой.epub"

COVER_WIDTH = 90
COVER_HEIGHT = 120

CONTAINER = """<?xml version="1.0"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles>
</container>"""

OPF = """<?xml version="1.0"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:title>Книга с обложкой</dc:title>
    <dc:creator>Тестовая полка</dc:creator>
    <dc:language>ru</dc:language>
  </metadata>
  <manifest>
    <item id="cover" href="images/cover.png" media-type="image/png" properties="cover-image"/>
    <item id="chapter" href="text/chapter.xhtml" media-type="application/xhtml+xml"/>
  </manifest>
  <spine><itemref idref="chapter"/></spine>
</package>"""

CHAPTER = """<?xml version="1.0"?>
<html xmlns="http://www.w3.org/1999/xhtml">
<head><title>Глава первая</title></head>
<body>
  <h1>Глава первая</h1>
  <p>Эта книга лежит на карте и несёт свою обложку. Библиотека показывает
  её в строке, а название берёт из самого документа.</p>
  <p>Обложка — картинка PNG внутри архива EPUB. Читалка её не рисует в
  книге; она уменьшает её до размера строки и показывает на полке.</p>
</body>
</html>"""


def zip_bytes(entries: list[tuple[str, bytes]]) -> bytes:
    """A stored zip with fixed timestamps: the same bytes on every run."""
    out = bytearray()
    central: list[tuple[str, int, int]] = []
    for name, content in entries:
        offset = len(out)
        encoded = name.encode("utf-8")
        crc = zlib.crc32(content)
        out += b"\x50\x4b\x03\x04"
        out += (20).to_bytes(2, "little")  # version needed
        out += (0).to_bytes(2, "little")  # flags
        out += (0).to_bytes(2, "little")  # stored
        out += (0).to_bytes(2, "little")  # time
        out += (0x21).to_bytes(2, "little")  # date: 1980-01-01
        out += crc.to_bytes(4, "little")
        out += len(content).to_bytes(4, "little")
        out += len(content).to_bytes(4, "little")
        out += len(encoded).to_bytes(2, "little")
        out += (0).to_bytes(2, "little")
        out += encoded
        out += content
        central.append((name, len(content), offset))
    directory = len(out)
    for name, size, offset in central:
        encoded = name.encode("utf-8")
        out += b"\x50\x4b\x01\x02"
        out += (20).to_bytes(2, "little")
        out += (20).to_bytes(2, "little")
        out += (0).to_bytes(2, "little")
        out += (0).to_bytes(2, "little")
        out += (0).to_bytes(2, "little")
        out += (0x21).to_bytes(2, "little")
        out += zlib.crc32(next(c for n, c in entries if n == name)).to_bytes(4, "little")
        out += size.to_bytes(4, "little")
        out += size.to_bytes(4, "little")
        out += len(encoded).to_bytes(2, "little")
        out += (0).to_bytes(2, "little")
        out += (0).to_bytes(2, "little")
        out += (0).to_bytes(2, "little")
        out += (0).to_bytes(2, "little")
        out += (0).to_bytes(4, "little")
        out += offset.to_bytes(4, "little")
        out += encoded
    size = len(out) - directory
    out += b"\x50\x4b\x05\x06"
    out += (0).to_bytes(2, "little")
    out += (0).to_bytes(2, "little")
    out += len(central).to_bytes(2, "little")
    out += len(central).to_bytes(2, "little")
    out += size.to_bytes(4, "little")
    out += directory.to_bytes(4, "little")
    out += (0).to_bytes(2, "little")
    return bytes(out)


def build() -> bytes:
    return zip_bytes(
        [
            ("mimetype", b"application/epub+zip"),
            ("META-INF/container.xml", CONTAINER.encode("utf-8")),
            ("OEBPS/content.opf", OPF.encode("utf-8")),
            ("OEBPS/text/chapter.xhtml", CHAPTER.encode("utf-8")),
            ("OEBPS/images/cover.png", png()),
        ]
    )


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="fail if the fixture would change")
    arguments = parser.parse_args()

    data = build()
    digest = hashlib.sha256(data).hexdigest()
    if arguments.check:
        if not OUT.exists():
            print(f"make-epub: {OUT} is missing", file=sys.stderr)
            return 1
        if OUT.read_bytes() != data:
            print(
                f"make-epub: {OUT} does not match (sha256 {hashlib.sha256(OUT.read_bytes()).hexdigest()[:12]}, "
                f"built {digest[:12]})",
                file=sys.stderr,
            )
            return 1
        print(f"make-epub: ok ({len(data)} bytes, sha256 {digest[:12]})")
        return 0

    OUT.parent.mkdir(parents=True, exist_ok=True)
    OUT.write_bytes(data)
    print(f"wrote {OUT.relative_to(ROOT)} ({len(data)} bytes, sha256 {digest[:12]})")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
