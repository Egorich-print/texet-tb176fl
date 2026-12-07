# Roadmap

> ⚠️ **SoC correction (2026-11-03, teardown):** the SoC on this board is a **Rockchip
> RK2906** — `VERIFIED`, from the chip's top mark `Rockchip RK2906 APSB284 1347` —
> **not** an RK2918. RK2906 and RK2918 are different dies, so every address mined
> from the public RK2918 tree is *RK2918-flavoured* and unconfirmed for this board.
> The NAND is a **Micron 4 GB x8 MLC TSOP-48**, the DRAM is **256 MiB**, and the
> board carries `TX/RX/3.3V/GND` serial-console pads. Full evidence:
> `research/device/TEARDOWN-EVIDENCE.md`; index rows `E-002b`, `E-008b`, `E-029b`,
> `E-090`–`E-095`.

Where the project goes from the first autonomous pass. Phases are not a
waterfall: items in different phases can proceed in parallel, and the
**hardware** column marks work that cannot start until the device is
available.

Legend: **✅** done · **▶** in progress · **○** not started · **🔒** blocked on hardware

---

## M0 — Workspace and environment · ✅ done

* ✅ Repository on the Netac SSD, following the vault's project template.
* ✅ `rustc 1.100.0` pinned; `armv7a-none-eabihf` and `armv7a-none-eabi` targets.
* ✅ Obsidian vault rules read (not modified).
* ✅ Heterion Router, REA, LSP and Exa MCP all exercised.

## M1 — Hardware and firmware intelligence · ✅ done

* ✅ Firmware recovered from the vendor archive (RAR5 → `unar`).
* ✅ RKFW container parsed; **RK2906 identified** (teardown, top mark); the Allwinner premise refuted.
* ✅ `PARMw` parameter block decoded; the **NAND partition map** recovered verbatim.
* ✅ 232 ARM ELF binaries carved; the E-Ink interface recovered.
* ✅ RK29 external peripheral blocks catalogued; **base addresses marked UNKNOWN**.
* ✅ Boot chain, RKFW format, official flashing procedure, recovery plan.
* ✅ **Analyse `AlReaderTexet_*.apk`** — done, and the answer is *no, and here is
  what is there instead*. The APK carries **no ioctl layer** at all (no `lib/`, no
  `.so`, no `ioctl`, no `/dev/`): the reader drives the panel through the
  **vendor-modified framework**, and the refresh contract crosses the Java boundary
  as an `int` (`E-216`). On 2026-11-12 (`E-328`) the last open item was closed
  **offline**: the modified framework **and the reader that actually ships on this
  board** are both in the factory image, so the six `View.EPD_*` numbers
  (`EPD_FULL = 1`, `EPD_A2 = 2`, `EPD_PART = 3`, …), the reader's own call
  (`requestEpdMode(1)` = **`EPD_FULL`**) and the native end of the chain
  (`epd.rk29board.so` → **`/dev/ebc`**) were read without the device.
* ✅ **The mode id's own road, end to end** (`E-329`) — the last open item of that
  chain, and it closed **offline** too, because the whole Android userland is
  *inside* the factory image (`/lib` in `system.img`; the carve's 131 072-byte
  windows were the wrong source and had been leaking their neighbours' strings).
  The mode id is **never translated**: parcel `0x401` → the layer's mode field
  (`+0x08`) → the vendor callback → the EBC descriptor's **`+0x04`** → the
  driver's mode id. The framework's `packed-switch` covers **eleven** ids
  (`0..10`), the driver's dispatcher accepts **thirteen** (`0..12`) — the
  framework's space is a subset of the driver's. Two earlier claims were
  corrected by the same reading: the EPD **HAL stub opens `/dev/graphics/fb0`**
  (it is **gralloc** that opens `/dev/ebc`), and the working hypothesis *"the int
  is the raw ioctl command"* is **`REJECTED`**. See
  `research/eink/EPD-USERSPACE-MODE-CHAIN.md`.

## M2 — Build and boot infrastructure · ✅ done

* ✅ ARMv7 bare-metal kernel: vector table, `.bss`/`.data` init, 16 distinct
  vector handlers, panic handler, allocation-free boot log.
* ✅ Linker script, per-target cargo config, assembly reset trampoline.
* ✅ **QEMU smoke test passes** on `realview-pb-a8` (Cortex-A8) — 12/12
  milestones in order.
* ○ Timer / interrupt plumbing on the QEMU target (the milestone currently
  reports `pending`).
* 🔒 Real-board bring-up: UART discovery, RAM-boot, register map.

## M3 — E-Ink software stack · ✅ core done

* ✅ Framebuffer, dirty-region tracker, refresh scheduler with
  ghosting-pressure escalation.
* ✅ Compositor with the `PanelBackend` seam.
* ✅ Host simulator with an explicitly artificial ghosting model.
* ✅ Shared rasteriser used by both the CLI and the desktop app.
* ✅ **Golden-frame tests** — the renderer output is pinned so refactors
  cannot change it silently. The corpus covers all eight of the mission's
  §20.4 categories — text, book pages, **tables**, **Markdown**, **JSON**,
  documents, **UI components** and **partial updates** — each with a
  SHA-256 sidecar, and the partial update is pinned twice: as the panel's
  resulting image *and* as the scheduler's plan for it, because what the
  panel is asked to refresh is as much a part of the behaviour as how it
  is drawn. `python3 scripts/golden-to-png.py tests/golden/*.pgm` turns
  the corpus into images a human can look at.
* ✅ **Typographic hierarchy** — the corpus exposed that `size_pt` was
  dead: the layout measured every run at one size and the rasteriser drew
  every run at one size, so a heading was *laid out* for twice the glyphs
  and *drawn* at half — which also meant every line overflowed the column
  and was clipped at the frame's edge. The size is now the pixel scale of
  the text, the measurer and the drawing agree, and a heading is a
  heading.
* ✅ **Real table layout** — a table's cells used to be concatenated into
  one run, so a row read "regionbasesize". The columns now get widths of
  their own, a cell wraps inside its own share, and a row is as tall as
  its tallest cell.
* ✅ **Bold text is legible** — a bold span used to be drawn by inverting
  the *glyph* alone, which is white on a white page: the text was simply
  **invisible**. A bold run is now drawn as a **fake bold** — the same glyph
  with its strokes thickened by one base pixel, which is how the factory
  reader makes a face bold (`Paint.setFakeBoldText(true)`). It used to be a
  *knock-out* instead — the letters in white inside a filled black cell —
  which made a word one solid black band and a Russian word a blob at the
  body's scale (`E-334`).
* ✅ **The benchmark suite** (mission §10.5) — `apps/eink-bench`: ten
  scenarios, six quantities measured separately, over the **real** driver
  path. The host numbers are the host's, and the suite says so; what they
  are for is showing how much *work* there is.
  Its first finding is a design one: the drive-code generation is 6–11 ms in
  **every** scenario, including a cursor move that changed 52 pixels —
  because the factory's EBC reads the whole image buffer per phase, so a
  partial refresh still needs the whole buffer filled. Whether the driver
  could fill only the region it drives is a question about the controller,
  and the controller is `BLOCKED_HARDWARE` until the book is powered on.
* ▶ Real font: embed a small typeface subset, measure the size and shaping cost.
* ✅ **The panel driver itself** — the controller protocol, the waveform
  container and the failure path. The driver writes the factory's own
  28-register sequence, stages the board's 54-phase table, drives the frame and
  reports `frame=done` with the drive codes and the image address **read back**
  (`board56-frame`, `board62-status`).
* 🔒 **The panel's power: the TPS65185's rails.** This is the one blocker, and it
  is measured, not guessed. On 2026-12-07 the part answered
  `revid=0x65 enable=0x00 vcom1=0xAD vcom2=0x00 power_good=0x00`: it is there,
  it holds the VCOM code, and its rail-enable mask is **zero** — the glass was
  never given a voltage. The factory raises the rails with the same two writes
  we send (`ENABLE 0x20` → `0xAF`, `ACTIVE` = bit 7), so the question is whether
  the mask never lands or the part cancels its own power-up; `INT_STATUS1/2` at
  three moments answer it (`MISSION-STATE.md` §131).

## M4 — Document engine · ▶ in progress

* ✅ DocumentIR (reflowable) and `FixedDocument` (fixed layout).
* ✅ TXT, Markdown, JSON parsers with explicit limits.
* ✅ Line breaking, pagination, `TextMeasurer` seam.
* ✅ **EPUB** — a bounded pipeline in `crates/document-formats/src/epub/`:
  a ZIP reader (stored + real DEFLATE, pinned against zlib reference
  vectors), a minimal XML pull-parser, OPF (title/creator/language/manifest/
  spine) and an XHTML subset (headings, paragraphs, lists, quotes,
  em/strong/code, img/hr) → DocumentIR. Not supported: DRM, CSS, image
  rendering, NCX/nav page lists, exotic XHTML.
* ✅ **FB2** — the dominant Russian format, and this device's audience is
  likely Russian-speaking: an XML parser with `windows-1251` decoding, nested
  sections and the paragraph/emphasis model → DocumentIR.
* ✅ **The reader's typography** — `crates/text-layout/src/settings.rs`:
  the **text size**, the **margin** and the **leading**, and the layout
  they produce. The text is a bitmap face, so its size is a whole number
  of times the face — SMALL, NORMAL, LARGE, HUGE — and not a smooth
  scale; there is no glyph between. The settings live in the reader's
  store, so they survive between runs, and **every** command lays the page
  out with them, so the preview, the pagination and the contents all show
  the book at the same size.
* ✅ **The reader's memory** — `crates/reader-state`: the **position**,
  the **bookmarks** and the **history**, which is what turns a document
  viewer into a reader. It is its own crate because it is the
  *application's* knowledge of a document, not the document's contents and
  not the interface model. The store is a small hand-written text format —
  the firmware's dependency graph must stay empty — that is **bounded**
  (documents, bookmarks, history and path length are all capped) and
  **tolerant** (a line it does not understand is skipped, not fatal). The
  companion's READER view shows the position and the bookmarks.
* ✅ **The reader's own structures** — `crates/document-core/src/reader.rs`:
  a **table of contents** built from the document's headings, with the page
  each chapter starts on filled in by the paginator (the only thing that
  knows where a heading landed), and a **case-insensitive search** that
  works on characters rather than bytes, so it finds a Cyrillic word the
  way it finds an ASCII one and reports exact byte offsets. Both are
  exposed: the CLI prints the contents, and the companion's READER view
  shows them next to the document.
* ✅ **CSV** — RFC 4180's shape, bounded: a quoted field keeps its commas
  **and** its newlines, a doubled quote is one quote, a BOM is stripped,
  and a file is a **table** — which is what a spreadsheet is, not a list of
  paragraphs. The limits (rows, columns, cell length) are refused *before*
  the memory is taken, not after. The parser is in the adversarial-input
  suite with the shapes that make it work hardest.
* ✅ **PNG** — the first image format, and the one the device can
  actually show: the decoder produces the panel's **own four-bit grey**
  (two pixels per byte, low nibble first), so a picture goes straight
  into a `DrawOp::Image` and onto the screen without another pass.
  Every colour type PNG defines is supported and reduced to grey; alpha
  is composited over the **white paper**, because a transparent pixel is
  the paper showing through, not black. Interlaced (Adam7) images are
  *refused* with a clear error rather than decoded wrongly.
  The compressed data is the same inflate the EPUB path already uses, so
  no new decompressor was written — only the container, the filters and
  the colour handling. A real PNG file is decoded and drawn on the panel
  end-to-end and pinned by a golden frame.
* ✅ **JPEG** — the format every camera and every phone writes, and the
  one a reader that cannot show pictures cannot be called without. A
  hand-written **baseline** decoder (SOF0): Huffman, dequantisation, the
  inverse transform, the zig-zag, restart markers. Progressive,
  arithmetic-coded and 12-bit files are **refused** with a clear error
  rather than decoded wrongly. The panel is grey, so the chroma planes are
  decoded — the entropy stream needs them in step — and then dropped: on
  this panel the luma channel *is* the luminance. The decoder produces the
  panel's **own four-bit grey**, exactly as the PNG path does, so a
  photograph goes straight onto the screen without another pass. **And it
  is checked against the system's own decoder, constant by constant and
  pixel by pixel** (`E-342`) — because a hand-written decoder fails in the
  one way no test of our own can see: it produces a picture that is
  *almost* right, and three of the inverse transform's sixty-four cosine
  constants were.
* ✅ A picture **scaled to the page** — a fixed-layout document is kept out of
  the reflowable path (ADR 0003), so a PNG or a JPEG is drawn at its own
  size, in the corner of the glass. Filling the screen with a photograph is
  a step of its own: the picture's own size has to travel with its pixels,
  and the raster has to sample into the page rather than blit into it. **Done
  (2026-11-12):** the picture is **fitted** to the page — the whole page is
  used, the aspect ratio is kept, the picture is centred — and the raster
  **samples** it there with a triangle filter in integer arithmetic, so an
  enlargement interpolates between the neighbours and a reduction averages
  instead of aliasing (`E-344`). What it costs is written down in
  `docs/KNOWN-LIMITATIONS.md` §5.
* ✅ **HTML** — a tolerant reader, not the XML pull-parser (`crates/document-formats/src/html.rs`): real pages carry unclosed tags, boolean attributes and markup inside `script`, so the parser walks the text itself. Headings, paragraphs, lists, quotes, `pre`, rules, images, links, tables, inline emphasis; `windows-1251` sniff with a strict-UTF-8 fallback; named and numeric entities, unknown ones stay literal. CSS, frames and layout are out of scope by design.
* ✅ **RTF** — a control-word language, not a markup tree, so it gets its own bounded reader (`crates/document-formats/src/rtf.rs`): paragraphs, inline emphasis, the three encodings RTF carries, document properties; the font/colour/stylesheet tables and headers/footers are skipped, lists and tables are not read. The subset is written down in the module.
* ✅ **DOCX** — a zip + XML path, exactly as the roadmap said it would be:
  the *same* bounded ZIP reader and XML pull-parser the EPUB path already
  had, pointed at `word/document.xml`. Paragraphs, headings (resolved
  through `word/styles.xml` by style id *and* by outline level, so a
  Russian Word's `Заголовок 1` works too), bullet and numbered lists
  (distinguished through `word/numbering.xml`), tables and run emphasis.
  Not supported: tracked changes, text boxes, equations, and the old
  binary `.doc` — a different format, and not a ZIP. The fixture is a real
  OOXML package built by `tools/make-docx-fixture.py`, and the rendering
  is pinned by a golden frame.
* ✅ **ODT** — the same path as DOCX, pointed at `content.xml`
  (2026-12-07): paragraphs, headings (`text:outline-level`, or the number
  in a `Heading_N` style name), lists — ordered only when the style name
  says so, because the real numbering lives in `styles.xml`, which v1 does
  not read — tables and emphasis; `meta.xml` gives the title, the author
  and the language. Not supported yet: anything that needs `styles.xml`
  (images, links, footnotes, custom heading names), and the legacy binary
  formats, which are a different format entirely. The fixture is a
  real ODF package built by `tools/make-odt-fixture.py`, and a real
  word processor (LibreOffice) loads it.
* ○ The old binary DOC/XLS formats, only if there is a reason.
* ○ PDF — a **separate** renderer (ADR 0003), not another parser.
* ✅ **Property/fuzz tests over untrusted input** — a deterministic xorshift
  generator (no dependency, reproducible seeds) drives every parser that
  touches bytes the device did not produce: the document parsers, the
  hand-written DEFLATE decoder, the ZIP reader's central-directory walk, the
  vendor waveform container, the **wire format** (a network peer chooses every
  byte of it) and the remote-render receiver. All of them must report an
  error, never a panic, a runaway allocation or a frame built from tiles that
  do not cover it.

## M5 — Media and networking · ▶ research done, the remote-render transport implemented

* ✅ VPU question answered for the factory ROM; honest software-decode verdict.
* ✅ Media pipeline API with hardware / software / mock backends.
* ✅ Network device abstraction, loopback device, capability tiling.
* ✅ Streaming wire format with validation.
* ✅ Measured compression candidates for 1-bit and 4-bit content.
* ○ A real TCP/IP stack (`smoltcp` is the leading candidate) — only once the
  Wi-Fi part is known.
* ○ A Wi-Fi driver — needs the exact part number.
* ✅ **A remote-render sender/receiver pair that actually moves tiles**
  (`crates/remote-render`): the sender tiles a frame to the device's own
  budget and pushes the rectangles over a `NetworkDevice`; the receiver
  parses them off the wire and assembles them back into a frame. The
  round trip is byte-identical, an oversized tile is refused rather than
  truncated, and a half-covered frame is not a frame.
* 🔒 USB networking as a diagnostic alternative.

## M6 — UI and companion · ▶ mostly done

* ✅ Tauri v2 + Svelte 5 (runes) console with five views.
* ✅ The console calls the **same** domain crates as the firmware.
* ✅ The views' interaction is wired: page navigation works, and the refresh
  switcher **re-renders live** — the preview's `$effect` re-runs on any
  change of the document, the page, the pixel mode or the refresh intent, and
  re-asks the backend for both the page and the refresh report.
* ✅ **The native shell launches on macOS** — launched and screenshotted on
  2026-11-04: `BACKEND: LIVE`, `TARGET: ROCKCHIP RK2906`, `HARDWARE: NOT
  RUN`, and the 600×800 preview drawing a real page through the real
  paginator, rasteriser and scheduler (`Partial`, region `354x186+8+8`,
  3 772 changed px, 65 844 driven). Getting there meant adding the missing
  binary target, fixing the bundle identifier, adding the dev URL — and
  fixing the backend's repository-root resolution, which had left the native
  shell with no documents and a blank panel while the browser looked fine.
  The backend's behaviour is now covered by tests (9 of them).
* ✅ **The on-device UI's architecture** — `crates/ui-model`: the twelve
  screens the mission lists, the panels each is made of, where they sit on
  the real 600×800 portrait panel, and which of them may be refreshed on
  their own.
  The rules are in the model, not in the drawing: a touch target is never
  smaller than 64 px, the layout is computed from the panel's real size
  rather than a hard-coded one, and the system header is a status line
  rather than a control. The desktop companion reads the same model through a
  Tauri command, so what it shows is the device's own interface.
* ✅ **The interface view in the companion** (`INTERFACE`, a fifth view): the
  twelve screens drawn from that model, the update zones (solid = a partial
  update is possible, dashed = the panel belongs to the whole screen), and a
  **touch emulation** whose hit test is the model's own. The companion's
  fallback mock is *generated* from the model
  (`cargo run -p ui-layout-dump`), so it cannot drift.
* ✅ **What a touch *means* is the model's too** — `crates/ui-model/src/navigation.rs`.
  The hit test said which panel is under the finger; it did not say what the
  device would *do* about it, and the answer existed nowhere on the device
  and twice in the console. There is now one `Navigator` — the screen, the
  focus and a fixed-depth back stack — answering a point or a key with an
  action. The rules are the ordinary ones of an e-book reader: a tap on the
  **page** turns it (the left third goes back, the rest forward), a tap on a
  **list** opens the focused item, a tap on a **shortcut** goes to the screen
  it names, the **up/down keys** move the focus and **back** returns. The
  model decides *what*; the application applies it. The console asks the same
  model, so the console's touch emulation is the device's own navigation
  rather than a second set of rules — and a test asserts they agree at every
  panel of every screen.
* ✅ **The console's preview is the device's screen** — the companion used
  to paginate and raster the document itself, for the whole 600×800 panel,
  while the device lays the book out for the **page panel** — so the text
  column was 16 px wider in the preview than on the device and the line
  breaks were different. The console now asks the **reader application**,
  the same one the kernel uses, so the preview is the device's screen: the
  status bar, the panels and the book's own page, in the device's
  geometry. Four copies of the text measurer existed and only the
  *library's* was wrong — the corpus, the benchmark and the CLI each had
  their own, and theirs scaled while the library's did not, so the corpus
  pinned a behaviour the firmware never had (`E-156`). There is one
  measurer now.
* ✅ **The reader application on the device** — `crates/ram-fs` (the bounded,
  RAM-backed store) and `crates/reader-app` (the shelf, opening a book by its
  name → format, pagination at the **page panel's** geometry, next/previous/
  go-to-page, bookmarks, the position in `crates/reader-state`, a
  **page-aware find** that searches what is *on* the pages, and the drawing
  of the page into the model's page panel). The **kernel** opens the built-in
  book and drives the EBC with it: the boot trace reports 1 book, 3 pages, a
  4-entry outline, 3 find hits and 68 277 ink pixels, and the storage
  milestone says `ram-fs=ok,nand=absent` — the store is real, the NAND
  driver is not (`Q-002`).
* ✅ **The companion's fallback data is tied to its sources by the gate** — the
  browser path falls back to a **mock dataset**, and the mock of the prepared
  images had gone **nine images out of date**: it held 3 of the manifest's 11,
  and the image the owner had just approved was not among them. The native
  shell reads the manifest **live**, so the rot was invisible in the window
  and visible only in the browser — the path `pnpm build` ships. A dump is a
  **copy of a source**, and copies rot, so the gate now says so
  mechanically: `scripts/check-companion-mocks.py --images` requires the mock
  to be **the manifest projected the way the backend projects it** (and needs
  no cargo, so it runs everywhere), `--dumps` requires the other three mocks
  to be **byte-for-byte** what their dumpers print. The console also shows
  the **owner's approval** now — date, who gave it and the **hash it is bound
  to** (`E-271`) — because a status of `approved` without the approval is
  half the fact. *(Corrected 2026-11-12, `E-352`: the approval is no longer
  necessarily the **owner's** — since that day the write and its approval are
  the **agent's**, under the standing authorisation in
  `research/device/write-authorisation.json`.)* (`E-330`,
  `research/quality/COMPANION-MOCK-DRIFT.md`.)
* 🔒 On-device UI validation.

## M7 — Goose experiment · ✅ done

* ✅ Real build attempt on macOS ARM64, generated C inspected, ARM32
  cross-compilation attempted, licence verified (Apache-2.0).
* ✅ Verdict recorded. Isolated in `goose/`; never linked into the kernel.

## M8 — Independent audit · ▶ in progress

* ✅ Build, test and clippy gates are green and reproducible.
* ✅ Documentation rewritten to a measurable content bar after a first
  attempt produced stubs.
* ✅ A dedicated verifier pass over the claims — **`docs/audit/AUDIT-004.md`**
  (2026-11-04): an independent agent checked E-134…E-143, the boot-path
  research and the refresh-sequence section against the factory binary, QEMU's
  source, the linked kernel image and a live boot. **PASS** — no claim
  refuted — with 14 corrections to the wording, all applied in the same
  commit.
* ✅ **Licence audit of everything added since the register was written**
  (2026-11-12, `E-327`) — `research/audit/LICENCE-REGISTER-AUDIT.md`. The
  register had fallen behind the tree: the **public Rockchip RK2918 tree**
  (GPL-2.0-only) was quoted verbatim in a note, cited seventeen times by name
  and twice more by a bare commit SHA, and downloaded by two of our own tools
  — and was in **neither** licence document. Every one of the **27** cited
  repositories is now registered with its licence **read out of that
  repository's own licence file** and the commit actually used, and the
  **gate** now fails the build when a cited repository, a GPL row or a bare
  40-hex SHA is unregistered (rule 19.5, negatively tested). The audit also
  found a **false statement** in the register — 1912 bytes of the vendor
  waveform container *are* committed — which is now disclosed
  (`docs/THIRD-PARTY-LICENSES.md` §5a).

## MISSION-002 — RK2906 hardware reconstruction & EPD driver foundation · ✅ done (2026-11-03)

Full brief: [`docs/MISSION-002-BRIEF.md`](MISSION-002-BRIEF.md). The headline
of this phase is **not** the test count but the **quality of the hardware
reconstruction** — specifically a proven path from the source framebuffer to
the EPD controller.

* ✅ **P0 — hardware identification.** Done: the chip id is **RK2906** (teardown top mark,
  cross-checked by the Vivante GPU), the physical NAND is a **Micron 4 GB x8
  MLC TSOP-48**, the DRAM is **WINS 256 MiB DDR3**, `WAV_ADDR = 0x6be00000` is the
  **EBC waveform window** (confirmed by the board's own resource table), and the
  device's peripheral map is now **device-verified** for LCDC/EBC/GPU
  (`research/hardware/BOARD-DATA-RESOURCES.md`).
* ✅ **P1 — deep EPD reconstruction.** Done: the ioctl ABI, the 13 refresh modes
  (now named, corroborated against Rockchip's public `ebc-dev` header), the
  waveform/LUT container and codec, and the panel-side interface (8-bit parallel
  bus, 8-bit/4-bit payload, 16 grey levels).
  (`research/eink/EPD-ABI-AND-MODES.md`, `research/eink/EBC-PANEL-INTERFACE.md`,
  ADR-0012.)
* ✅ **P2 — typed RK2906 HAL.** `crates/platform-rk29/` ships a `no_std`,
  zero-dependency HAL with only verified addresses and a host simulation
  backend. The board package behind the `rk2918` feature stays compile-only and
  OFF by default (ADR-0009); its constants are now labelled *RK2918-tree*
  values pending an RK2906 re-derivation.
* ▶ **P3 — E-Ink compositor v2.** The hardware's 13 modes are **named** and
  **mapped** in `crates/platform-rk29` (`ModeId::vendor_name()` → `EPD_AUTO`…
  `EPD_A2`, `ModeId::kind()` → `ModeKind::{Auto, Overlay, Full, Partial,
  FastMono}`), `CORROBORATED` by the vendor ABI (`E-115`). The compositor keeps
  its own three-mode vocabulary; the bridge is the hardware crate's job.
  **The ghosting model's input is no longer a guess (2026-11-04):** the vendor
  waveform is in hand (the RK2906 OEM packet's `waveform.rkf`, validated by
  the kernel's own CRC and decoded record by record), so the **phase counts
  are measured** — the waveform tables hold between **10** and **145** phases
  and the count **changes with the panel temperature**
  (`texet_platform_rk29::waveform::VENDOR_PHASE_COUNTS`, `E-120`). Which
  refresh mode reads which table was recovered from the driver's own two
  dispatch tables (replayed under Unicorn; an earlier reading had mistaken
  the copy index for the mode id — corrected). The compositor's panel state
  now carries the counts (`PhaseCounts`, `PanelState::set_phase_counts`) and
  the plan's mechanism says whether its phase count is *measured* or
  structural — and the compositor now *plans* against them: the simulator's
  `vendor_phase_counts(temp)` feeds `Compositor::set_phase_counts`, so a partial
  refresh at 22 °C is planned as the **54** phases the panel really runs, not
  the structural guess of 2.
  **The waveform is now this board's own** (2026-11-09, `E-209`): the
  container was recovered from the device's NAND (38 680 bytes, the kernel's
  own CRC-32 verified), it names the panel (`ED060SCET1`, 600×800), and its
  phase counts replaced the reference file's in the code. **And it is already
  in RAM at run time** (`E-210`): the loader stages the complete container into
  the EBC window at `0x6BE00000` — twice — so a kernel booted by the same
  loader can parse the waveform **in place**, with no NAND reader and no
  vendor blob in the repository (`research/kernel/EBC-WINDOW-RUNTIME.md`).
  **And the kernel now takes it from there** (2026-11-09):
  `crates/platform-rk29::waveform::parse_window()` parses the container out of
  the window's bytes, `firmware/drivers` accepts a boxed waveform source, and
  `drive_panel_with()` drives the panel with the panel's **own** phase tables
  when the container is there — the synthetic table otherwise. The physical
  read sits in the boot binary behind the new `ebc-window` feature (the
  window's address is outside the QEMU model's memory), and a host test drives
  the real driver with the real container and checks the factory's register
  sequence.
  **And the panel's output is pinned** (2026-11-09): the rasterer's golden
  corpus freezes what the reader *sees*, and two new goldens freeze what the
  panel is *told* — the factory's 28-register sequence
  (`tests/golden/panel-sequence.txt`) and the packed 4 bpp frame with the
  EBC's 2-bit drive codes at the panel's real geometry
  (`tests/golden/panel-frame.txt`). The order of the writes, the pixel order
  inside a word and the grey→code mapping can all change without breaking a
  build; now they cannot change without breaking a test.
  **And the window path is executed, not just compiled** (2026-11-09,
  `E-212`): the QEMU model now boots the kernel that reads the EBC window,
  with **this board's real container** preloaded into it, and the trace reads
  `waveform=container` — the panel is driven with the panel's own phase
  tables and the driver's 31 writes, whose closing ending and acknowledge are
  the factory's own bytes (`E-269`, `E-270`). The one `unsafe` read in the
  kernel therefore has a test, and the whole "waveform → panel" chain is
  exercised on a real ARMv7-A core with the real bytes. The board's own
  window address (`0x6BE00000`) stays `E-210`'s measurement.
  The **EBC refresh sequence** is recovered as well
  (`research/eink/EBC-REFRESH-SEQUENCE.md`): the six op functions the driver
  installs, the order it calls them in (DSP control → image address → waveform
  table), and every register each one writes. Still open: the **physical**
  half of the model — what a phase does to the glass — which needs the panel
  module, the last hop from the phase table to the panel bus. (The panel's
  *identity* is settled: `ED060SCET1`; the device's own copy of the waveform
  is recovered and in RAM at run time — `E-209`, `E-210`.) The **driver** that ties it together now exists
  (`firmware/drivers`): it repacks the frame into the EBC's 4 bpp ×
  4-per-word format, programs the recovered register sequence, and refuses a
  mode whose waveform it does not have.
* ▶ **Document path — closed (2026-11-04).** `document-core` defined the
  `Renderer` trait and the `DrawOp` vocabulary but **nothing implemented it**:
  a parsed book could not become a page, and a page could not become pixels.
  `text_layout::DocumentRenderer` now renders reflowable *and* fixed-layout
  models into drawable pages, and `eink_raster::draw_page` executes those
  commands into a frame. The two paths are byte-identical by test
  (`the_executor_and_the_paginator_agree`), so the new seam cannot drift from
  the old one.
* ✅ **P4 — the VPU's silicon identity is closed (2026-11-12, `E-326`).** The
  board's **decoder is `0x6731`** (`HW ID = 0x67311148`) and its **encoder is
  `0x8270`** (`0x82701110`) — read out of the board's own factory boot log,
  which this repository already holds. The driver compares the **upper 16
  bits** of the register at **offset 0** of each window against `dec_hw_ids` /
  `enc_hw_ids`. ⇒ **and the "capability table keyed by the hardware ID" does
  not exist**: the factory kernel and the factory client both *decode* the
  capabilities from the fuse and configuration registers, and the ID is only a
  generation discriminator (three constants: `0x6731`, `0x818F`, `0x916F`).
  The user's own client was recovered whole (`/lib/libvpu.so`, 21 980 B,
  sha256 `d2f0db7f…`) with a new read-only ext3 reader
  (`tools/kernel-recover/ext3.py`), and `tools/media/vpu-caps.py` answers
  "what can this codec do?" by **running the factory's own decoder** on the
  registers — with a self-test that proves the field→bit map on the vendor's
  machine code. **Remaining: six register words** (six addresses, a run-time
  read) — **not** worth a board visit, an image, a new SHA-256 and a new
  owner approval while the simulator's missing numbers are the E-Ink ones
  (`E-261`, `E-295`, `E-321`). Record: `research/media/VPU-SILICON-IDENTITY.md`.

## M9 — Hardware bring-up · ▶ open, one physical step away

**Status 2026-11-04.** The device is in hand and a **data route is open**: the book
enumerates over USB as `teXet` (Rockchip VID `0x0BB4`) with a recovery adbd
(`0123456789ABCDEF  recovery`). Two measured traps: **a USB 2.0 hub breaks the
handshake** (plug it directly into the Mac), and the recovery window is only
**~10-20 s** (the gadget stays enumerated afterwards, but the transport dies with
`read failed` — "present on USB" is not "usable"). `scripts/adb-snapshot.py` is
armed for exactly this; it fires 40 read-only probes in one `adb shell`, escalates
with `adb root` if needed, and then hunts the `rkf:v` waveform container in the
device's NAND.

* ✅ **Corrected 2026-11-12 (`E-352`): the board holds the factory's own
  image, and the write is the agent's now.** The factory restore was written
  on 2026-11-12 (the factory's own first 2 MiB, sha256 `759b4e5e…5656f`); the
  read-back passed the loader's own digest over the board's bytes and all
  nine of the loader's rules, and the book booted the factory's own stack
  (it now enumerates as `teXet`, idVendor `2996` — it left loader mode). ⇒
  the board is **not** running one of our images, and images 13 and 14 remain
  approved and **not written**. ⇒ and the **owner-gate is gone**: since
  2026-11-12 the write and its approval are the **agent's**, under the
  standing authorisation (`research/device/write-authorisation.json`), with
  four machine-checked conditions in place of the owner's nod. Record:
  `docs/MISSION-STATE.md` §102, `docs/flashing/FACTORY-RESTORE.md`.
* ✅ The VCOM reading is still **not** a VCOM reading: the owner's 2026-11-12
  measurements were taken in **loader mode**, where the board does not drive
  the VCOM pin at all (`VCOM → GND = 0`, `3.3V → GND = 2.28 V`). The rail's
  voltage has to be read while the factory kernel runs, ~35 s after
  power-on, and it is what the panel image's `TEXET_VCOM_MV` +
  `TEXET_VCOM_MEASURED` must carry.

* 🔒 **Plug the book's USB cable out and back in** — the only remaining manual step.
* ▶ Partition dump, `/proc/iomem`, `/proc/mtd`, `/proc/cpuinfo` — the collector
  takes all of these in its first batch.
* ▶ Register map: LCDC/EBC/GPU are already **device-verified**; the rest is
  still *RK2918-flavoured* (`E-048`).
* ▶ Panel traffic: the interface is **not SPI** — it is the EBC's parallel bus
  on GPIO0 (ADR-0012); the kernel's own mux table says it is **16 bits wide**
  (`smcdata0..15`) over the SoC's SMC interface, with the EBC control lines
  multiplexed onto it (`E-172`) — a bus analyser is still wanted for the
  timings.
* ▶ **The EBC register model — 22 differences found, 13 closed**
  (`E-174`, `research/eink/EBC-FACTORY-DRIVER.md` §8). The factory's own
  driver is in the kernel; the comparison produced the list `C-1`…`C-22`,
  and the implementation pass closed 13 of them — the driver now writes the
  factory's 28-register sequence, and both the driver's test and the QEMU
  smoke assert it. **Still open**: the DSP RAM window's payload, the GRF
  pin-mux write, the TPS65185 handshake, the panel GPIO accesses, and the
  run-time count the factory's frame path ends with.
* 🔒 Real refresh-mode timings, frontlight control, touch geometry, battery —
  all one device session away.
* ✅ **Safe state on a failed refresh** — implemented: after `max_consecutive_failures` failed refreshes the panel is declared faulted and the compositor refuses to drive it (`BackendError::PanelFaulted`), because a partial refresh against an unknown residual image can bake artefacts into the glass.
* ✅ **No fast mode without a waveform** — the scheduler is told which waveforms the panel has (`WaveformAvailability`) and refuses (or degrades) any mode whose waveform is missing (`BackendError::NoWaveform`).
* 🔒 A first real E-Ink driver (hardware side).

---

## Cross-cutting principles

1. **Evidence or it is not a fact.** Every hardware claim carries a
   confidence label and an evidence ID.
2. **The hardware-independent core stays hardware-independent.** The
   compositor, the document engine and the media API must run unchanged on
   the host.
3. **Bounded untrusted input.** Size and nesting limits everywhere.
4. **Vertical slices before breadth.** EPUB and a real font matter more than
   a scheduler or a VFS.
5. **Reproducible.** Every claim in the documentation is backed by a command
   whose output is in the repository.
