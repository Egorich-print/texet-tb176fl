#!/usr/bin/env python3
"""Build the ODT test fixture.

The fixture is a **real** ODF package: a ZIP written by Python's
zipfile module (the standard library), mimetype stored first as the ODF
specification requires, so the fixture is produced by a tool rather
than hand-rolled bytes — the parser is exercised against the same kind
of archive LibreOffice writes, not against something the project
invented.

It exercises the parts of ODT the parser claims to read:

* a heading, as a text:h carrying both its style name and its outline
  level;
* a paragraph with a Heading_20_2 style *name* on a text:p — the
  heading-by-name path;
* a paragraph split into runs, with bold and italic in the middle and
  the whitespace *between* the runs — which is where a naive parser
  loses a space or gains one;
* a bullet list and a numbered list, distinguished by the style name
  (the real numbering lives in styles.xml, which the v1 parser does
  not read);
* a table;
* Russian text, because the reader's audience is Russian-speaking and
  the face covers Cyrillic.

Run it from the repository root:

    python3 tools/make-odt-fixture.py

It writes tests/fixtures/sample.odt and prints its SHA-256. The result
is also checked against a real word processor (LibreOffice) by hand
after generation; the script itself stays dependency-free.
"""

import hashlib
import pathlib
import sys
import zipfile

ROOT = pathlib.Path(__file__).resolve().parent.parent
OUT = ROOT / "tests" / "fixtures" / "sample.odt"

MIMETYPE = "application/vnd.oasis.opendocument.text"

MANIFEST = """<?xml version="1.0" encoding="UTF-8"?>
<manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" manifest:version="1.2">
  <manifest:file-entry manifest:full-path="/" manifest:media-type="application/vnd.oasis.opendocument.text"/>
  <manifest:file-entry manifest:full-path="content.xml" manifest:media-type="text/xml"/>
  <manifest:file-entry manifest:full-path="styles.xml" manifest:media-type="text/xml"/>
  <manifest:file-entry manifest:full-path="meta.xml" manifest:media-type="text/xml"/>
</manifest:manifest>
"""

STYLES = """<?xml version="1.0" encoding="UTF-8"?>
<office:document-styles xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" office:version="1.2">
  <office:styles>
    <style:default-style style:family="paragraph">
      <style:paragraph-properties fo:margin-top="0mm" fo:margin-bottom="2.5mm"/>
    </style:default-style>
  </office:styles>
</office:document-styles>
"""

CONTENT = """<?xml version="1.0" encoding="UTF-8"?>
<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" office:version="1.2">
  <office:automatic-styles>
    <style:style style:name="Heading_20_1" style:family="paragraph"/>
    <style:style style:name="Heading_20_2" style:family="paragraph"/>
    <style:style style:name="Bold" style:family="text"/>
    <style:style style:name="Italic" style:family="text"/>
    <style:list-style style:name="BulletList">
      <style:l-level style:bullet-char="•"/>
    </style:list-style>
    <style:list-style style:name="NumberedList">
      <style:l-level style:num-format="decimal"/>
    </style:list-style>
  </office:automatic-styles>
  <office:body>
    <office:text>
      <text:h text:style-name="Heading_20_1" text:outline-level="1">Заголовок первого уровня</text:h>
      <text:p>Это <text:span text:style-name="Bold">жирный</text:span> и <text:span text:style-name="Italic">курсив</text:span> в одном абзаце.</text:p>
      <text:p text:style-name="Heading_20_2">Подзаголовок</text:p>
      <text:list text:list-style-name="BulletList">
        <text:list-item><text:p>Первый пункт списка</text:p></text:list-item>
        <text:list-item><text:p>Второй пункт списка</text:p></text:list-item>
      </text:list>
      <text:list text:list-style-name="NumberedList">
        <text:list-item><text:p>Первый нумерованный пункт</text:p></text:list-item>
        <text:list-item><text:p>Второй нумерованный пункт</text:p></text:list-item>
      </text:list>
      <text:p>Обычный абзац после списка.</text:p>
      <table:table>
        <table:table-row>
          <table:table-cell><text:p>Область</text:p></table:table-cell>
          <table:table-cell><text:p>Адрес</text:p></table:table-cell>
        </table:table-row>
        <table:table-row>
          <table:table-cell><text:p>DRAM</text:p></table:table-cell>
          <table:table-cell><text:p>0x60000000</text:p></table:table-cell>
        </table:table-row>
      </table:table>
      <text:p>Конец документа.</text:p>
    </office:text>
  </office:body>
</office:document-content>
"""

META = """<?xml version="1.0" encoding="UTF-8"?>
<office:document-meta xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:meta="urn:oasis:names:tc:opendocument:xmlns:meta:1.0" xmlns:dc="http://purl.org/dc/elements/1.1/" office:version="1.2" office:mimetype="application/vnd.oasis.opendocument.text">
  <meta:generator>make-odt-fixture.py</meta:generator>
  <dc:title>Пример ODT</dc:title>
  <dc:creator>TeXet TB-176FL fixtures</dc:creator>
  <dc:language>ru-RU</dc:language>
</office:document-meta>
"""


def main() -> int:
    OUT.parent.mkdir(parents=True, exist_ok=True)
    # The mimetype must be the first entry and stored uncompressed (the
    # ODF specification); everything else is deflated, so the reader's
    # inflate path is exercised, not only the "stored" one.
    with zipfile.ZipFile(OUT, "w") as z:
        z.writestr("mimetype", MIMETYPE, compress_type=zipfile.ZIP_STORED)
        for name, text in (
            ("META-INF/manifest.xml", MANIFEST),
            ("content.xml", CONTENT),
            ("styles.xml", STYLES),
            ("meta.xml", META),
        ):
            z.writestr(name, text.encode("utf-8"), compress_type=zipfile.ZIP_DEFLATED)
    data = OUT.read_bytes()
    print(f"{OUT.relative_to(ROOT)}: {len(data)} bytes")
    print(f"sha256: {hashlib.sha256(data).hexdigest()}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
