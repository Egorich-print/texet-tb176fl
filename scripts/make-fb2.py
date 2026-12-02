#!/usr/bin/env python3
"""Builds the sample FB2 the card carries — with a cover.

The card's other book with a cover is an EPUB; FB2 is the format a Russian
reader's own card actually holds, and it carries its cover differently: a
<coverpage> that names a <binary>, whose bytes are base64 inside the XML.
This fixture is what makes that path run on a file, not only in unit tests.

    python3 scripts/make-fb2.py            # write the fixture
    python3 scripts/make-fb2.py --check    # fail if it would change
"""

from __future__ import annotations

import argparse
import base64
import hashlib
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from card_image import png  # noqa: E402  (the path has to be set first)

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "assets" / "card" / "Books" / "Повесть с обложкой.fb2"

HEAD = """<?xml version="1.0" encoding="utf-8"?>
<FictionBook xmlns="http://www.gribuser.ru/xml/fictionbook/2.0" xmlns:l="http://www.w3.org/1999/xlink">
  <description>
    <title-info>
      <book-title>Повесть с обложкой</book-title>
      <author><first-name>Тестовая</first-name><last-name>Полка</last-name></author>
      <lang>ru</lang>
      <coverpage><image l:href="#cover.png"/></coverpage>
    </title-info>
    <document-info><program-used>make-fb2.py</program-used></document-info>
  </description>
  <body>
    <section>
      <title><p>Первая глава</p></title>
      <p>Эта повесть лежит на карте в формате FB2 и приносит свою обложку
      отдельным двоичным блоком в самом файле.</p>
      <p>Читалка берёт картинку из блока, уменьшает её до размера строки и
      показывает на полке рядом с названием.</p>
    </section>
  </body>
"""


def build() -> bytes:
    encoded = base64.b64encode(png()).decode("ascii")
    wrapped = "\n".join(encoded[i : i + 76] for i in range(0, len(encoded), 76))
    tail = (
        '  <binary id="cover.png" content-type="image/png">'
        + "\n"
        + wrapped
        + "\n"
        + "</binary>\n</FictionBook>\n"
    )
    return (HEAD + tail).encode("utf-8")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="fail if the fixture would change")
    arguments = parser.parse_args()

    data = build()
    digest = hashlib.sha256(data).hexdigest()
    if arguments.check:
        if not OUT.exists():
            print(f"make-fb2: {OUT} is missing", file=sys.stderr)
            return 1
        if OUT.read_bytes() != data:
            print(f"make-fb2: {OUT} does not match (built sha256 {digest[:12]})", file=sys.stderr)
            return 1
        print(f"make-fb2: ok ({len(data)} bytes, sha256 {digest[:12]})")
        return 0

    OUT.parent.mkdir(parents=True, exist_ok=True)
    OUT.write_bytes(data)
    print(f"wrote {OUT.relative_to(ROOT)} ({len(data)} bytes, sha256 {digest[:12]})")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
