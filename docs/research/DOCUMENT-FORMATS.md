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

## Deliberately not supported
SVG, MathML, EPUB3 media overlays, DRM, font embedding, TOC navigation beyond spine,
ZIP encryption, XML external entities, arbitrary HTML, CSS styling.
