# Document formats deep survey — PDF, EPUB, TXT, CBZ, DJVU

**Status:** design research. No code, no edits to crates.  
**Scope:** formats implied by an e-reader UI and by the teXet TB-176FL rendering pipeline, and the libraries that could carry them.  
**Date:** 2026-11-06 audit.  
**Related:** `docs/adr/0003-two-document-models-reflowable-ir-and-fixed-layout.md`, `docs/KNOWN-LIMITATIONS.md` §5, `docs/research/DOCUMENT-FORMATS.md`, `research/references/EINK-READER-LANDSCAPE.md`, `research/audit/SOFTWARE-GAP-AUDIT.md`.

---

## 0. Why this survey exists

The device is a 600×800, 4-bits-per-pixel greyscale E-Ink reader with ~192–256 MiB RAM, one Cortex-A8 core, no FPU/NEON assumptions, and a permissive (Apache-2.0 OR MIT) firmware image. Users expect to open what a mature reader (KOReader, AlReader-class stacks) opens; the factory ROM itself links an E-Ink SDK `empdf` PDF engine (`research/eink/EBC-PANEL-INTERFACE.md` §11), so PDF is not speculative. CBZ (comic archives) and DJVU (scanned books) are the two fixed-layout inputs a library UI implies even though no code mentions them today.

This document maps the five named formats onto:

1. the existing two-model IR (`Document` reflowable vs `FixedDocument` fixed),
2. the actual rendering pipeline stages, and
3. concrete Rust library candidates, with licence and `no_std` fit.

It deliberately does **not** add formats to `Format::ALL`. That is a future, decision-gated change (`docs/DECISIONS-REQUIRED.md`).

---

## 1. Baseline: where the document engine is today

### 1.1 Formats already parsed

`crates/document-formats/src/lib.rs::Format` owns the only canonical list. As of this audit:

| `Format` variant | Extension | IR produced | State |
|---|---|---|---|
| `PlainText` | `txt` | `Document` | working |
| `Markdown` | `md` | `Document` | CommonMark subset |
| `Json` | `json` | `Document` | simple parser, nesting cap |
| `Csv` | `csv` | `Document` | RFC 4180, tables |
| `Epub` | `epub` | `Document` | bounded ZIP + XML + OPF + XHTML subset |
| `Fb2` | `fb2` | `Document` | FictionBook 2, cp1251 |
| `Docx` | `docx` | `Document` | bounded ZIP + OOXML |
| `Png` | `png` | `FixedDocument` | the only fixed-format today |
| `Unknown` | `bin` | — | refused |

Parsing is bounded everywhere (`MAX_INPUT = 16 MiB`, `MAX_BLOCKS = 200 000`, `MAX_NESTING = 64`), accepts untrusted input, and runs under `no_std + alloc`.

### 1.2 The two IRs

`crates/document-core/src/lib.rs`:

* `Document` — reflowable block/span tree. Input to `text-layout`.
* `FixedDocument` / `FixedPage` / `FixedContent` — already-paginated output. `FixedContent::Image(Vec<u8>)` is used by PNG; `FixedContent::Text(Vec<PositionedRun>)` exists but has no producer and no renderer today.
* `DocumentModel` — `Reflowable(Document)` or `Fixed(FixedDocument)`.
* `parse_model()` is the single entry point that knows all formats.

`crates/text-layout/src/lib.rs`:

* `paginate()` reflows a `Document` into `Page`s (lines + positions).
* `paginate_fixed()` converts `FixedDocument` pages to `Page`s but sets `lines: Vec::new()` — i.e. fixed layout is plumbing only; nothing is painted.

### 1.3 Firmware dependency rule

`docs/THIRD-PARTY-LICENSES.md` §6 and `AGENTS.md` are explicit:

* kernel/firmware crates (`crates/*`, `firmware/kernel`) have **zero** third-party dependencies and must stay dependency-free (`scripts/check-firmware-portability.sh`).
* nothing GPL enters the kernel.
* every external dependency is recorded with licence at adoption time.

Consequence the survey keeps returning to: **on-device** format support must either be clean-room Rust written into the project's own crates, or routed through the existing **remote rendering** path (`crates/remote-render`, `crates/streaming-protocol`) instead of being linked on the device. The desktop companion (`apps/desktop-companion`) is a normal Rust binary and may use crates, provided licences are recorded.

---

## 2. Rendering layers (same for every format)

The pipeline below is the only rendering stack the device has. A new format must land on one of the two branches at layer 4.

| Layer | Name | Crate / seam | Notes |
|---|---|---|---|
| 1 | Intake & detection | `Format::from_name` / `from_extension` | single source of truth |
| 2 | Container & limits | `zipfile`, XML pull-parser, ad-hoc format code | bounded; rejects bombs/traversal |
| 3 | Content extraction | per-format parser | text runs, vectors, images, metadata |
| 4 | IR bridge | `Document` (reflow) or `FixedDocument` (fixed) | ADR-0003 split; no third model |
| 5 | Layout / pagination | `text-layout::paginate` or `paginate_fixed` | fixed branch is a stub today |
| 6 | Raster / compositor | `eink-raster` (`DrawOp`, `RenderedPage`), `eink-compositor` | 4bpp grey, dirty rects |
| 7 | Refresh scheduling | `eink-core` scheduler | full/partial/fast, ghosting model |
| 8 | Panel I/O | `platform-rk29` | hardware-bound, RK2906 only |
| 9 | Reader UI state | `reader-app`, `reader-state`, `ui-model`, `ui-render` | TOC, search, history |

**Reflowable branch** (`Document` → `paginate` → `RenderedPage`): EPUB, TXT, Markdown, FB2, CSV, DOCX, JSON. Text can be re-flowed on rotation/font change.  
**Fixed branch** (`FixedDocument` → `paginate_fixed` → panel raster): PNG today; PDF/CBZ/DJVU must join here. Their pages are already laid out — the device only needs to raster or, for PDF text, optionally extract text runs.

Two rendering *strategies* exist for the fixed branch:

* **A. Page raster.** Produce a 600×800 4bpp (or 8bpp staging) bitmap and paint it through `DrawOp::Image` / `FillRect`. Robust, format-agnostic, expensive in CPU and RAM, especially for vector PDF.
* **B. Text-run extraction.** Emit `FixedContent::Text(PositionedRun)` and render runs with the existing bitmap font pipeline. Smaller and faster, but requires a content interpreter per format and per-font metric data. PDF needs this to be useful on a 192–256 MiB board; DJVU/CBZ do not (they are scans).

---

## 3. Format-by-format

### 3.1 PDF

**Why it is on the list.** Factory ROM carries `xpath` and `empdf` — the E-Ink SDK's text-layout and PDF engines — *linked into the kernel image* (`research/eink/EBC-PANEL-INTERFACE.md` §11). PDF is therefore a first-class factory capability, not an add-on. A bare-metal reader that cannot open PDFs fails the "real e-reader" test.

**Nature of the format.** PDF is fixed-layout: page geometry, fonts, encodings and positioned text/graphic operators all live in the file. Real-world PDFs also carry JavaScript, forms, embedded media and encryption — none of which a reader wants to execute.

**IR branch.** Fixed. A PDF is a sequence of pages; route to `FixedDocument`. Text extraction into reflowable `Document` is a *different* product decision and would lose layout. ADR-0003 is correct here.

**Implementation options.**

* On-device, vector path: a clean-room PDF parser/content interpreter that emits `PositionedRun`s and lets `eink-raster` draw them. This is the highest-value option but the largest single parser in the project.
* On-device, raster path: render each PDF page to a greyscale bitmap once and store it (240 KiB/page at 4bpp). CPU cost is paid at open time; memory is bounded by one page.
* Remote: render PDF pages on the companion/host and stream tiled frames over `remote-render` + `streaming-protocol`. This is the honest first step on hardware that has a working network and avoids both the parser size and the licence question.

**Candidate libraries (host/companion evaluation; kernel still dependency-free):**

| Candidate | Type | Licence | `no_std`/`alloc` | Notes |
|---|---|---|---|---|
| `pdf-toolkit` (pathscale) | pure Rust layered reader (core/text/render/raster) | verify at import | **yes** — core/text are `no_std + alloc` | best architectural match: explicit limits, zero-copy, positional glyphs, tiny-skia raster (std side) |
| `hayro` (LaurenzV) | pure Rust PDF interpreter + rasteriser | MIT/Apache-style (verify) | std via `vello_cpu` | most complete single-crate rasteriser; no unsafe; >1000 regression PDFs; performance not yet a focus |
| `pdfboss` | clean-room pure Rust (ISO 32000) | verify | std-heavy | strong lenient recovery; font tiering (`all-embedded` etc.) |
| `zpdf` | pure Rust parse + render (tiny-skia / wgpu) | verify | std | GPU path irrelevant for Cortex-A8 |
| `oxidize-pdf` | pure Rust AI/RAG-oriented | verify | std | extraction profiles, huge dependency footprint |
| `pdfrs` | pure Rust MD↔PDF + surgery | verify | std + WASM | more authoring than reading |
| MuPDF | C library + bindings | **AGPL-3.0 or commercial** | n/a | **trap**: cannot link into a permissive firmware without relicensing or buying a commercial licence |
| Poppler | C++ | GPL | n/a | **trap** |
| PDFium | C (Google) | BSD-3-Clause | n/a | permissive but large native dependency; poor fit for `no_std`/bare-metal builds |

**Recommendation.** For the companion and for host tests, `pdf-toolkit` is the only candidate whose *core/text* layers are already `no_std + alloc` and which emits positional glyphs that can feed `FixedContent::Text`. For on-device/remote paths, the first honest implementation is a page raster via the rendering service; `FixedContent::Text` stays the fast path once fonts and metrics are stable. Any C library (MuPDF, PDFium, Poppler) is ruled out by licence or by the dependency-free firmware rule unless it is run out-of-process on a host.

**Risks / unknowns.** Encrypted PDFs, non-embedded CID fonts (hayro limitation), memory for full page rasters, JPEG2000/JBIG2 image filters, and the absence of any font scaler (bitmap face only, §6 of `KNOWN-LIMITATIONS.md`).

---

### 3.2 EPUB

**Why it is on the list.** Fiction delivery format of choice; already implemented and host-tested (`M4`).

**Nature.** Reflowable: a ZIP holding an OPF package (metadata/manifest/spine) plus XHTML content documents. EPUB 3 also adds navigation documents, media overlays and scripting.

**IR branch.** Reflowable — `Document`. EPUB content maps block-by-block into the IR. A separate model (ADR-0003 alternative 4) was rejected.

**Already supported.** ZIP stored + raw DEFLATE, bounded XML pull-parser, OPF metadata (title/creator/language/manifest/spine), XHTML subset (headings, paragraphs, lists, quotes, em/strong/code, img/hr, hr), path-traversal rejection, compression-ratio caps, zip-bomb rejection. `windows-1251` not needed here (EPUB is UTF-8/UTF-16).

**Still missing (documented):** DRM, CSS, image *rendering*, NCX/nav page lists, EPUB 3 media overlays, exotic XHTML. Rendering is text-only today; a book with heavy styling will lose presentation, which is acceptable on this panel.

**Candidate libraries if the project ever stops owning the parser:**

| Candidate | Licence | `no_std` | Notes |
|---|---|---|---|
| project's own (`epub/*`) | project licence | yes | chosen deliberately for no deps and explicit limits |
| `rbook` | verify (Rust) | largely std | richer EPUB 2/3 reader; adds a dependency the firmware cannot carry |
| `epub` crate | verify | std | simpler, fewer features |
| `foliate`-style (JS) | GPL | n/a | **trap** |

**Recommendation.** Keep the owned parser; extend it (images as `Block::Image` references, nav doc, maybe a minimal CSS subset) rather than import a library. Difficult parts (real DEFLATE, XML) are already written and pinned against reference vectors.

---

### 3.3 TXT (plain text, and its close relatives)

**Why it is on the list.** The base case and the fallback for unknown text; factory AlReader-class stacks and KOReader both start here.

**Nature.** Unstructured text stream. Problems are encoding, line ending and paragraph detection, not container parsing.

**IR branch.** Reflowable — `Document`.

**Current gaps worth recording.**

* `parse_plain_text` insists on valid UTF-8. Russian books in the wild arrive as cp1251 or cp866 as often as UTF-8. FB2 handles cp1251 (the whole table, `E-347`); DOCX does not and does not need to — OOXML is UTF-8; TXT does not. Add encoding detection/sniffing (BOM, heuristic, explicit override) before any library work.
* No soft-hyphen or language-specific line-break hints (none needed for the current naive layout, but relevant for long words on a 600 px wide panel).
* Hard wraps vs. paragraphs: current code splits on blank lines; that is the right default for a reader.

**Candidate libraries.** None recommended: TXT is 100 lines of code. `encoding_rs` (MIT/Apache, but std-ish and heavy) could be a companion-side helper for the encoding question; on-device, a tiny in-house cp1251/cp866 table is smaller and keeps the firmware dependency-free. `chardetng` is another candidate for sniffing, host side only.

**Rendering.** Reflow through `paginate`. Already works.

---

### 3.4 CBZ (comic book ZIP)

**Why it is on the list.** A library/files UI for "books" implies picture books and manga: KOReader and most e-reader UIs treat `.cbz` as a document type. The factory device lists it nowhere verifiable, but it is the natural fixed-layout sibling of PDF/DJVU on the panel.

**Nature.** CBZ is a ZIP of page images (PNG/JPEG/WebP/GIF, sometimes TIFF), ordered by filename, optionally with `ComicInfo.xml` metadata. No text layer. `.cbr` (RAR) is intentionally unsupported because RAR has no permissively licensed Rust decoder (`rasterrocket-comic` documents this clearly); `.cbt`/`.cb7` are tar/7z variants with the same shape.

**IR branch.** Fixed — `FixedDocument`. Each entry becomes a `FixedPage { dims, FixedContent::Image(...) }` at the panel or native size.

**Implementation requirements.**

1. ZIP enumeration with the existing bounded reader (`epub/zipfile.rs`) — stored and possibly DEFLATE entries only; the project already has both.
2. Natural (numeric-aware) filename ordering.
3. Image decoding and **downscaling to 600×800 4bpp** without holding a full RGB page in memory. This is the hard part on a 256 MiB board.
4. Decompression/Image dimension bombs: per-entry decompressed size cap and pixel-count cap, as `rasterrocket-comic` does.
5. Optional `ComicInfo.xml` for title/series/volume (parse with the existing bounded XML parser).
6. Skip unsupported entries with a warning, never fail the whole archive.

**Candidate libraries:**

| Candidate | Licence | `no_std` | Notes |
|---|---|---|---|
| project's own ZIP + XML | project licence | yes | enumeration/metadata already covered |
| `cbz` crate (read/write, ComicInfo) | verify | std | convenience; adds dependency |
| `rasterrocket-comic` | verify (pure Rust) | std | CBZ/CBT/CB7 → grayscale pages, per-entry caps, natural sort, skips unsupported |
| `zune-jpeg` | verify | (likely alloc-friendly) | fast JPEG decode, useful building block |
| `jpeg-decoder` | MIT/Apache | verify | simpler, slower |
| `image` crate | MIT/Apache | std | comprehensive but heavy and pull-heavy; companion only |
| WebP/AVIF decoders | various | n/a | deferred; convert at ingest time |

**Recommendation.** Implement CBZ as fixed-layout images in-house: the ZIP and XML halves already exist. Add a JPEG decoder only if CBZ becomes a hard feature; otherwise treat JPEG-containing CBZ as "needs conversion" (documented). The heavy image crate belongs to the companion, which can pre-render CBZ pages to panel frames and stream them (remote rendering).

---

### 3.5 DJVU

**Why it is on the list.** Scanned books are the other large real-world document class on E-Ink (academic papers, out-of-print books). DJVU was built for exactly this. The factory does not advertise DJVU, but reader UIs do.

**Nature.** DjVu page = IFF container; layers include:

* background IW44 wavelet (colour/grey),
* foreground mask JB2 (bilevel text/line art),
* optional colour
* text/annotation layer (OCR output),
* thumbnails (TH44),
* navigation/bookmarks (NAVM).

It is fixed-layout and resolution-dependent (each page has DPI).

**IR branch.** Fixed — `FixedDocument`. Render to a panel-sized bitmap. The text layer, if present, can separately populate search/TOC data even if the page is shown as an image.

**Why not DjVuLibre.** DjVuLibre is the reference implementation and is **GPL-2.0+**. Linking it into a permissive firmware is exactly the licence trap `THIRD-PARTY-LICENSES.md` §6 forbids. It may be used as a *reference* (studied, not copied), as KOReader's was.

**Candidate libraries:**

| Candidate | Licence | `no_std` | Notes |
|---|---|---|---|
| `djvu-rs` (matyushkin) | **MIT**, "no GPL dependencies", written from the v3 spec | **yes** — IFF/BZZ/JB2/IW44 codecs work with `alloc` only (`std` feature for `Document`/render) | best match: MIT, clean-room, no_std codecs, text extraction, thumbnails, renders faster than DjVuLibre |
| `djvu` crate (Rust) | verify | std | algorithm details studied from GPL sources — licence provenance risk; treat as studied-for-design-only |
| DjVuLibre | GPL-2.0+ | native | **trap**: reference only, do not link |
| `djvu.js` | GPL | JS | reference only |

**Recommendation.** `djvu-rs` is the only candidate that satisfies both the licence policy and the `no_std + alloc` constraint. Use its codec crates (`djvu-iff`, `djvu-bzz`, `djvu-jb2`, `djvu-iw44`, `djvu-pixmap`) for in-house integration and render to a panel-sized bitmap, extracting the text layer into search data. The `std`-gated `Document` API stays on the companion side; the device consumes decoded bytes.

**Risks / unknowns.** Memory for wavelet reconstruction at full page DPI; the IW44/JB2 decoders were written under clean-room rules but should be audited for any accidental GPL-derived code before import (project policy §6.1). Also need define maximum page pixel dimensions and per-decode allocation caps to match the 256 MiB board.

---

## 4. Format selection rationale summary

| Format | User need | IR branch | On-device feasibility first step | Blocking unknown |
|---|---|---|---|---|
| PDF | factory capability; universal | Fixed | remote raster → then text-run extraction | font metric/embedding; parser size |
| EPUB | fiction, already in project | Reflowable | works today (text) | images/CSS polish |
| TXT | base + fallback | Reflowable | works today; fix encodings | encoding detection |
| CBZ | comics/manga | Fixed | in-house ZIP+JPEG (or companion pre-render) | JPEG decoder choice; memory |
| DJVU | scanned books | Fixed | `djvu-rs` codec integration → panel raster | decode memory caps; clean-room audit |

A principled selection (not breadth for its own sake):

1. **Two branches, not two engines.** Reflowable handled already; the gap is the fixed branch. PDF/CBZ/DJVU are all fixed-layout, so one well-designed fixed pipeline (image raster + optional text-run layer) serves all three.
2. **Dependency-free firmware.** On-device work is restricted to code written into the project's own crates. Heavy parsing (PDF especially) should be prototyped in the companion first; promotion to firmware requires a size and memory argument.
3. **Remote rendering is a first-class path.** `remote-render` + `streaming-protocol` already tile full frames; a fixed-page image (PDF/DJVU/CBZ page) is just a larger tile source. Hardware without network or before network drivers exist gets companion-host conversion.
4. **Permissively licensed candidates only.** MuPDF, Poppler, DjVuLibre and GPL readers are design references, never linked.

---

## 5. Library candidate matrix (chosen vs rejected)

| Candidate | Licence (verify at import) | Target fit | Verdict |
|---|---|---|---|
| project's own `epub/*`, `inflate`, `xml`, `zipfile` | project licence | bare-metal | **chosen** (existing) |
| `pdf-toolkit` | verify | bare-metal core/text | recommended eval first |
| `hayro` | verify | host/companion | recommended for visual fidelity checks |
| `djvu-rs` | MIT (self-claimed) | codec `no_std` | recommended for DJVU |
| `cbz` crate | verify | host/companion | optional convenience |
| `rasterrocket-comic` | verify | host/companion | reference for image caps/sorting |
| `zune-jpeg` | verify | maybe bare-metal | JPEG building block if CBZ lands |
| `encoding_rs` | MIT/Apache | host | encoding question, not firmware |
| `chardetng` | verify | host | TXT encoding sniffing |
| MuPDF / PDFium / Poppler | AGPL/GPL/BSD-but-native | rejected for firmware | licence/dependency wall |
| DjVuLibre | GPL | reference only | **trap** |

Licence claims here are taken from publicly visible crate metadata during this survey and are **not** verified against source `LICENSE` files. The project rule (`THIRD-PARTY-LICENSES.md` §6.2) requires recording the licence at adoption time, from the file, not from a README — so any adopted candidate must be re-checked at that moment.

---

## 6. Fixed-layout raster constraints (applies to PDF/CBZ/DJVU)

* Panel: 600×800 px, 4 bpp → 240 000 bytes/frame.
* Prefer 8 bpp staging (480 000 bytes) then down-quantise; never hold a 24-bit RGB full page (1.44 MB) on the device if it can be avoided.
* One page in flight for render; no full-book raster cache (no VFS yet anyway).
* Image decoders must expose dimensions before allocation and enforce pixel caps (memory safety on a 256 MiB board, see `research/audit/SOFTWARE-GAP-AUDIT.md`).
* Rotation: fixed pages carry their own `dims`; the renderer scales to the physical panel. No reflow needed.
* Refresh: a new page image triggers a full refresh (scheduler policy).

---

## 7. Suggested slices (decision-gated, no code yet)

1. **TXT encoding** — cp1251/cp866 sniffing for `PlainText`; small, high value.
2. **Fixed raster plumbing** — make `paginate_fixed` produce `DrawOp::Image` pages, and give `FixedContent::Text` a renderer; prerequisite for every fixed format.
3. **CBZ images** — in-house ZIP + natural sort + panel-scaled JPEG/PNG; start companion-only, consider firmware if size allows.
4. **DJVU** — adopt `djvu-rs` codec crates under the clean-room audit; panel raster + text-layer search.
5. **PDF** — companion-side rendering fidelity study (`pdf-toolkit` vs `hayro`); decide on-device strategy after memory measurement; never link MuPDF.
6. **EPUB polish** — images as blocks, nav document; only after fixed raster plumbing exists (shared code path).

---

## 8. Open questions / blockers

* Can the proprietary `empdf`/`xpath` kernel ABI be used at all from bare-metal, or is it inseparable from the Android 2.6 kernel? If usable it would short-circuit PDF work, but it is unredistributable and undocumented (`UNVERIFIED`).
* The bitmap face is one size ("Texet Mono" DejaVu subset); PDF `PositionedRun` rendering at arbitrary sizes is blocked on a scalable font or multi-size bitmap face (`KNOWN-LIMITATIONS.md` §6).
* No hardware timing; any "fast enough" claim is a QEMU/host claim only.
* `check-firmware-portability.sh` forbids new deps in kernel crates — any adopted Rust crate must be host- or companion-side unless vendored into a dependency-free form.
* Image decoder selection (JPEG cost on Cortex-A8) is undecided.

---

## 9. References

* Project: `crates/document-core/src/lib.rs`, `crates/document-formats/src/lib.rs`, `crates/text-layout/src/lib.rs`, `docs/adr/0003-two-document-models-reflowable-ir-and-fixed-layout.md`, `docs/research/DOCUMENT-FORMATS.md`, `docs/KNOWN-LIMITATIONS.md`, `docs/THIRD-PARTY-LICENSES.md`, `research/references/EINK-READER-LANDSCAPE.md`.
* KOReader supported formats + MuPDF note: https://github.com/koreader/koreader (reference only, GPL).
* CrossPoint Reader (MIT, ESP32 reference): referenced via `research/references/EINK-READER-LANDSCAPE.md`.
* `pdf-toolkit` (no_std core/text): https://github.com/pathscale/pdf-toolkit and https://crates.io/crates/pdf-toolkit-text
* `hayro` (pure Rust PDF rasteriser): https://github.com/LaurenzV/hayro and https://crates.io/crates/hayro
* `pdfboss`: https://github.com/4thel00z/pdfboss and https://crates.io/crates/pdfboss-core
* `djvu-rs` (MIT, no GPL): https://crates.io/crates/djvu-rs and https://github.com/matyushkin/djvu-rs
* `cbz` crate: https://github.com/special-eureka/cbz
* `rasterrocket-comic` (CBZ/CBT/CB7 → grayscale): referenced via crates.io result for "rasterrocket" (pure Rust).
* DjVuLibre (GPL, reference only): not adopted.
* MuPDF (AGPL/commercial): https://mupdf.com — licence trap, not linked.

---

*End of survey.*
