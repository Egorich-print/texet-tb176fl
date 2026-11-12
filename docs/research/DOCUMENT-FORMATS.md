# Document formats support (texet-document-formats)

Supported parsers: PlainText, Markdown, JSON, EPUB, FB2. All are `no_std` + `alloc`,
zero third-party deps, no `unsafe`.

## EPUB
Pipeline: ZIP (stored + deflate) → `META-INF/container.xml` → OPF → spine XHTML → DocumentIR.
Supports metadata (dc:title, dc:creator, dc:language), headings, paragraphs, lists,
block quotes, code, images, horizontal rules, inline emphasis/strong/code/links.
Limits: `MAX_INPUT` 16 MiB container; `MAX_BLOCKS` 200 000; `MAX_NESTING` 64 XML;
per-item decompression ceiling 4 MiB; max entries as in ZIP reader; compression-ratio
cap rejects zip bombs. Path traversal / absolute entry names rejected. Ignores CSS,
images payload (referenced only), NCX/nav, DRM, media overlays, EPUB3 nav.

## FB2
FictionBook 2 XML. Supports description/title-info (book-title, author, lang),
nested sections, title, subtitle, p, empty-line, poem/stanza/v, text-author,
epigraph, cite, image (reference), emphasis/strong/code/a. `<binary>` payloads skipped.
UTF-8 and windows-1251 decoded — the **whole** 256-entry table (the letters,
`Ё`/`ё` and the punctuation block: « » „ “ ” – — … №), checked against
Python's own `cp1251` codec (`E-347`).
Limits: `MAX_INPUT` 16 MiB; `MAX_BLOCKS` 200 000; `MAX_NESTING` 64; 200 000 elements.
Rationale: prevent stack overflow/XXE/entity expansion; untrusted input.

## The XML pull-parser

The one XML parser (`src/epub/xml.rs`) serves the EPUB, the FB2 and the DOCX
paths. It is bounded (depth 64, token 64 KiB, 256 attributes per element)
and it does **not** resolve namespaces: a prefix stays part of the name
(`dc:title` is one name), which is all the OPF and XHTML subsets need.

It is checked against an **outside** implementation — **expat**, the XML
parser inside Python, reached through `xml.etree.ElementTree` — by
`scripts/check-xml-reference.py`, which compares the two event streams over a
corpus of 32 documents (`tests/fixtures/xml/`): one per feature the parser
claims, one per rejection rule, and the EPUB's own `container.xml`,
`content.opf` and XHTML chapters. The comparison reads the **real** parser —
the example `examples/xml_dump.rs` prints the events of
`XmlParser::next_event()` and the script runs *that* binary. It is a gate
stage.

Two defects came out of it (`E-351`):

* **CDATA content is literal.** `<![CDATA[&amp;]]>` is the five characters
  `&amp;` and not `&` (XML 1.0 §2.4) — and a CDATA section with a bare `&`
  is valid, not a reason to refuse the document.
* **The prolog is not content.** The whitespace between the XML declaration
  and the root element is "misc"; it is not handed out as a text run.

Eight divergences of **acceptance policy** are measured and named in the
script's allowlist — five where the parser is more lenient than the
specification (a name may start with a digit; an end tag need not match the
open start tag; the same attribute twice; an undeclared prefix; character
data after the root) and three where it is stricter (its own bounds on
untrusted input). An unapproved divergence fails the check.

## Deliberately not supported
SVG, MathML, EPUB3 media overlays, DRM, font embedding, TOC navigation beyond spine,
ZIP encryption, XML external entities, arbitrary HTML, CSS styling.
