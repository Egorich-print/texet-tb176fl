# Mission Report 001 — teXet TB-176FL

**Mission:** autonomous firmware research and bare-metal development for the
teXet TB-176FL E-Ink reader.
**Date:** 30 October 2026.

> **CORRECTION (2026-11-03).** This report was written at the end of the first
> autonomous pass and three of its claims were later found to be too strong.
> They are corrected here rather than rewritten, so the record of what was
> believed when is preserved:
>
> | Claim here | Corrected to |
> |---|---|
> | "Rockchip **RK2918**" | **RK29xx generation** `VERIFIED`; RK2918 `INFERRED`. The loader's `emSupportChip` is `0x50` = `RK29_DEVICE`, the family, with no sub-chip selector. |
> | RAM "128 MB" | base `0x60000000` `VERIFIED`; size **≥ 192 MiB** (likely 256 MiB), exact total `UNKNOWN`. The `128` is the SDK *template's* value. |
> | `WAV_ADDR` listed as a plain fact | **RESOLVED** — the EBC waveform buffer at `0x6BE00000..0x6BEFFFFF`, a genuine device address. |
>
> See `research/EVIDENCE-INDEX.md` and `research/rk29-reference/`.

> **CONTINUATION (2026-11-04).** The work continued after that pass, and it
> closed the gap between "a kernel that boots in an emulator" and "a kernel
> that drives the panel the way the factory does". Six findings changed the
> code, three of them corrections of claims this report used to make:
>
> | # | Finding | Effect |
> |---|---|---|
> | 1 | The ARMv7-A **exception vector table holds branch instructions**, not handler addresses — the CPU executes what it finds at `VBAR+offset` (`E-134`) | the kernel's table was rewritten in assembly |
> | 2 | **`VBAR` must be written**; in A/R profile `SCTLR` bit 13 is `V` (high vectors), *not* `EEVO` (`E-135`) | the kernel installs and reads back `VBAR` |
> | 3 | The A-profile **FPU needs `FPEXC.EN`** as well as `CPACR` — with the access granted but the FP system off, the core does not decode float instructions at all (`E-136`) | the kernel enables both; this was the cause of a silent hang |
> | 4 | The factory **adds** `0xA0000000` to the EBC's image address rather than OR-ing it — so the address's two high bits must be clear, and the board's `win1 buf` (`0x6BF00000`) **cannot** be it (`E-139`) | the driver was corrected; the EBC reads the driver's own DSP buffer, in the low memory |
> | 5 | The **drive-code byte** is packed in the source's own pixel order (D, B, A, C from the low bits up); the published implementation packed A, B, C, D and had the second array's C/D fields swapped (`E-140`) | the published bytes were wrong for every pixel but one; fixed and pinned by tests that follow the instruction sequence |
> | 6 | The **second array is derived by the factory**, not panel data (`E-143`) | the last "unknown panel data" in the data path dissolved — the capture is *not* more valuable because of it |

> **CORRECTION (2026-11-04, later the same day).** This report had also
> accepted a change that read the panel as **800×600** and called the
> companion's original **600×800** a bug. That was **wrong**: the panel is
> **600×800, portrait**, and the owner's own device settles it. The
> factory's pair is `0x320` = 800 **scan lines** and `0x258` = 600 **pixels
> per line** — height first — and the scan timing is derived from the
> low half (`ebc_power_set`: `((ebc_info[0x94] + 3) >> 2) + …`), which is
> a per-line quantity, so 800 is the height. The change was reverted
> everywhere and the axis names fixed instead. What the mistake really
> showed is worth keeping: **a pair of numbers read out of a binary is not
> an orientation.** The panel's shape had to come from the device.
>
> The kernel now drives the **real** panel driver at the panel's real
> geometry, and the factory's register sequence is asserted by the gate:
>
> ```
> panel: 14 writes seq=factory offs=04,20,2c,30,34,38,40,44,48,4c,08,24,28,50
> panel: geometry=600x800 words=120000 irq=0x00000010 img=ok codes=1200000/10ph
> ```

> **CONTINUATION (2026-11-04, second pass).** The work continued again, and
> this time it was the *product code* that was wrong rather than the
> research: the kernel had been crashing in the allocator, the companion's
> native shell had never been launched at all, and three facts the console
> showed contradicted the evidence index. Four findings:
>
> | # | Finding | How it was found | Effect |
> |---|---|---|---|
> | 7 | **`DirtyRegions::add` allocated a fresh vector for every insert.** Inserting *n* rectangles allocated *n* vectors of growing size, so the last insert alone wanted *n* rectangles' worth of memory and the whole sequence wanted the sum of them — quadratic in *memory* as well as in time. On the kernel's bump allocator, where nothing is ever freed, that is fatal | the kernel panicked at `alloc.rs:665`; the heap's high-water mark was instrumented and the crash localised to `Compositor::plan` | the merge is now done **in place**: the same result, no copy, no allocation |
> | 8 | **`diff_regions` was quadratic as well.** It found the runs of changed pixels per scanline and added each one to the region set, rescanning the set every time. A 600×800 screen with the interface on it has **2 830 runs** | the same instrumentation; the run count was measured on the real home screen | the runs are now **banded**: a run that continues onto the next scanline with the same span becomes one taller rectangle. The home screen's 2 830 runs are now **202 bands**, and the changed-pixel count is **unchanged** (39 708) because the banding is exact — the union of the bands is the same set of pixels |
> | 9 | The **simulator milestone rendered the 600×800 interface into a 32×32 frame** — clipped to nothing — and the kernel's heap comment still carried the old 800×600 reading and a 54-phase estimate | reading the kernel's display path | both milestones now run at the panel's **real** geometry; the whole boot uses **5 086 984 bytes** of the 16 MiB heap |
> | 10 | The **Tauri native shell had never been launched**: `src-tauri/src/` had **no binary target** at all (only a library), the bundle identifier carried a space (`com.texet.desktop companion`), and the configuration had no `devUrl`. With those fixed, the shell opened — and then a second bug surfaced that the gate could not see: `repo_root()` climbed two levels out of `src-tauri` and landed in `apps/`, where there is no `tests/fixtures` and no `research/`, so the native shell offered **no documents** and drew a blank panel while the browser (which serves the mock) looked fine | launching the shell, and reading its own output | the path resolution is pinned by a test; the native shell now renders a real page through the real paginator, rasteriser and scheduler (`Partial` waveform, region `354x186+8+8`, 3 772 changed pixels, 65 844 driven) |
>
> The same pass found three **stale facts** in the native backend that
> contradicted the evidence index — the SoC was named **RK2918** (rejected:
> the teardown read RK2906, `E-002b`), the DRAM was given as **128 MB** (it
> is **256 MiB**, `E-092`), and the E-Ink controller and the waveform
> container were still listed as "not recovered" (both were recovered from
> the factory kernel). The browser's mock already carried the corrected SoC;
> both paths now carry the same rows, and a test keeps them there.
>
> **The lesson worth keeping:** every one of these four was invisible to the
> gate, because the gate checks that the code *compiles* and that the
> *tests* pass — and the crash was in a path the emulator never took, the
> shell was never launched, and the facts were plain strings. A green gate
> is not the same as a working system; the things that were wrong here were
> wrong **between** the checks.
>
> **CONTINUATION (2026-11-04, third pass).** The mission's §10.5
> benchmark suite is now implemented — `apps/eink-bench`: ten scenarios, six
> quantities measured **separately**, over the **real** driver path (the same
> `Rk29Panel::transform` the kernel drives, the same packing, the same phase
> table, the same drive codes; only the EBC is stood in for, exactly as
> under QEMU).
>
> Its first finding is a **design** one, and it is worth the whole suite:
> the drive-code generation costs 6–11 ms in **every** scenario — including
> `cursor-move`, where **52 pixels** differ. The driver applies the phase
> table to the *whole panel*: 120 000 source words × 10 phases = 1 200 000
> drive codes, every time. A cursor move and a full-screen redraw cost the
> same to generate.
>
> That is not a bug in the implementation — it is what the factory's EBC
> does: it reads the whole image buffer per phase, so a partial refresh
> still needs the whole buffer filled. Whether the driver could fill only
> the region it drives is a question about the **controller**, and the
> controller is `BLOCKED_HARDWARE` until the book is powered on. **Until
> then, the code follows the factory.**
>
> The suite's other finding is that the CPU path is **not** the bottleneck:
> 8–16 ms of host CPU against a modelled 90 ms (fast partial) to 1 200 ms
> (full) of physical refresh. The panel is the slow part, and it always will
> be — which is the whole reason the design is built around disturbing as
> little of it as possible.
>
> The host numbers are the host's, and the suite says so on every run: they
> are *work*, not a prediction of the device's speed, and the device's own
> remain `NOT RUN — HARDWARE REQUIRED`. To make the benchmark measure the
> firmware rather than a copy of it, `SyntheticWaveform`, `RecordingHal`,
> `Window` and `CodeBuffer` moved out of the kernel and into
> `firmware/drivers`, where the host benchmark and the kernel now share one
> implementation; the board's window/DSP geometry moved into
> `texet-platform-rk29` for the same reason. A test pins that the
> benchmark's separate steps produce byte-for-byte the codes the driver's
> own combined call produces.
>
> **CONTINUATION (2026-11-04, fourth pass).** The mission's §20.4 golden
> frames now exist for all eight of its categories — text, book pages,
> tables, Markdown, JSON, documents, UI components and partial updates —
> each with a SHA-256 sidecar so a golden edited on disk without
> re-blessing fails the test rather than silently passing it. The partial
> update is pinned **twice**: as the panel's resulting image and as the
> scheduler's *plan* for it, because what the panel is asked to refresh is
> as much a part of the behaviour as how it is drawn.
>
> Building the corpus paid for itself immediately, in the way a test is
> supposed to: it exposed a **typographic defect that had been there since
> the renderer was written**. `size_pt` — the size the layout gave every
> run — was dead. The measurers ignored it and the rasteriser ignored it,
> so every heading was *laid out* for twice the glyphs and *drawn* at half
> the size. Two things were wrong with the reader because of it: a heading
> looked exactly like a paragraph, and **every line overflowed the column
> and was clipped at the frame's edge** — visible in the repository's own
> committed EPUB golden, where the text ran off the right-hand edge.
>
> The size is now the **pixel scale** of the text: the measurer measures
> at it, the rasteriser draws at it, and the two agree. A heading is a
> heading, and nothing overflows.
>
> The corpus also exposed the **table layout**: a row's cells were
> concatenated into one run, so the table read "regionbasesize" on a
> single line. The columns now get widths of their own, a cell wraps
> inside its own share of the width, and a row is as tall as its tallest
> cell.
>
> And a third defect, found by *looking* at the corpus rather than by
> reading it: a **bold span was invisible**. Bold was drawn by inverting
> the glyph alone — white glyphs on a white page — so `**world**` simply
> did not appear. A bold run is now white on a black block, the glyph's
> own cell filled with the opposite tone. The test that had pinned the
> old behaviour asserted that no black was painted, which is why the bug
> survived: the test was written to match the code, not to say what the
> page should look like.
>
> The lesson, again: the corpus was written to *pin* behaviour, and the
> first thing it pinned was behaviour nobody had looked at. A test that
> only guards a change you already know about is a test that arrives too
> late.
>
> **CONTINUATION (2026-11-04, fifth pass).** Mission §20.5 asks for a
> **separate set of future hardware tests** — twelve categories that can only
> be run against the physical device — and for them to remain
> `NOT RUN — HARDWARE REQUIRED` until then. That set now exists:
> `research/device/HARDWARE-TESTS.md`, its machine-readable manifest
> `research/device/hardware-tests.json`, and
> `scripts/check-hardware-tests.py`, which the gate runs.
>
> The interesting part is not the list — it is that the *rule* is now
> enforced by a machine instead of by prose. The checker refuses a test
> that claims `PASS`, `FAIL` or `PARTIAL` without an evidence ID from the
> index, refuses a test that claims no result while carrying evidence, and
> refuses a manifest that names an evidence ID or a question the index does
> not have. All twelve are `NOT RUN — HARDWARE REQUIRED` today, and the
> checker says so out loud.
>
> The set doubles as the **capture session's checklist**, and it is ordered
> by cost: the console (`H-001`) settles `Q-001` and `Q-002` in one
> session and needs nothing but a 3.3 V USB-TTL adapter on the board's own
> `TX/RX/3.3V/GND` pads (`E-091`); the loader (`H-012`) needs a button and
> a direct cable and can produce the whole flash image; and the panel
> module (`H-007`) is the deepest question, because the E-Ink controller
> lives on the module rather than on the board (`E-095`) and it decides
> whether this reader can ever drive the panel for real.
>
> **CONTINUATION (2026-11-04, sixth pass).** The reader's own structures
> exist now: a **table of contents** and a **search**.
>
> The table of contents is built from the document's headings, and its
> **page numbers come from the paginator** — the only thing that knows
> where a heading actually landed. The pages and the contents therefore
> come from the *same* pagination and cannot disagree about where a
> chapter begins, which is why `DocumentRenderer::render_with_toc` exists
> rather than a second pass over the document. The CLI prints the
> contents; the companion's READER view shows them beside the document.
>
> The search is case-insensitive and works on **characters**, not bytes:
> it finds "Электронная" as readily as "panel", and the offsets it reports
> are exact. That is not free — lowercasing the whole string first would
> shift the byte offsets wherever the case mapping changes the length, so
> the comparison is per character and the offsets stay true.
>
> **CONTINUATION (2026-11-04, seventh pass).** **CSV** — the next
> format in the mission's priority list, after TXT, Markdown, JSON, EPUB and
> FB2 — is implemented, and it is the first format to use the table layout
> that was fixed earlier in the day.
>
> A CSV file is a **table**, not a list of paragraphs, so it becomes one:
> the first row is the header, the rest are its rows, and each column gets
> a width of its own. A cell that does not fit wraps inside its own share
> rather than running into its neighbour.
>
> The parser is RFC 4180's shape — a quoted field keeps its commas and its
> newlines, a doubled quote is one quote, a BOM is stripped — and it is
> **bounded**: too many rows, too many columns or too long a cell are
> refused *before* the memory is taken, not after. It is in the
> adversarial-input suite with the bytes that make it work hardest.
>
> One bug worth recording: the field accumulator **trimmed** the field but
> did not **empty** it, so every field inherited the previous one's text
> and the table read `["a", "ab", "ab"c"]`. Six of the parser's own tests
> caught it at once — which is what they are for.
>
> **CONTINUATION (2026-11-04, eighth pass).** The reader now **remembers**.
>
> `crates/reader-state` holds the position, the bookmarks and the history —
> the three things that turn a document viewer into a reader. It is its own
> crate because it is the *application's* knowledge of a document: not the
> document's contents (the engine's), and not where the panels go (the
> interface model's).
>
> The store is a small hand-written text format, because the firmware's
> dependency graph must stay empty (§19) and a serialisation format is not
> worth a dependency. It is **bounded** — the number of documents,
> bookmarks, history entries and the length of a path are all capped, and
> the caps are checked *before* the memory is taken — and **tolerant**: a
> line it does not understand is skipped rather than fatal, so a store
> written by a later version still loads the part that is understood.
>
> The test that mattered was the one that failed: **opening a book reset
> the page to zero**. The command that reads the state also records the
> open, and the open set the page. So there are now two operations —
> `open` (the reader moved to a page) and `touch` (the book was opened,
> keep the page it was left on) — and the second is what a reader actually
> does when it opens a book it has read before.
>
> **CONTINUATION (2026-11-04, ninth pass).** **PNG** — the first
> image format, and the one the device can actually show.
>
> The decoder produces the panel's **own four-bit grey** (two pixels per
> byte, low nibble first), so a picture goes straight into a `DrawOp::Image`
> and onto the screen without another pass. Every colour type PNG defines
> is supported and reduced to grey, and alpha is composited over the
> **white paper** — a transparent pixel is the paper showing through, not
> black.
>
> The compressed data is the **same inflate** the EPUB path already had, so
> no new decompressor was written: only the container, the five scanline
> filters and the colour handling. What is *not* supported is
> **interlacing** (Adam7), and that is refused with a clear error rather
> than decoded wrongly — a half-decoded image reads as a rendering bug,
> which is worse than an honest refusal.
>
> The end-to-end proof is a real PNG file in the repository, decoded and
> drawn on the panel and pinned by a golden frame.
>
> **CONTINUATION (2026-11-04, tenth pass).** The reader's
> **typography** is now the reader's to choose.
>
> Mission §11.2 lists the font settings, the text size and the margins
> among the reader's features, and the interface model has had a SETTINGS
> screen since the beginning — but nothing let you change any of them. The
> settings now exist as a model (`crates/text-layout/src/settings.rs`):
> the text size, the margin and the leading, and the layout they produce.
>
> The size is a **whole number of times the bitmap face** — SMALL, NORMAL,
> LARGE, HUGE — and not a smooth scale, because there is no glyph between
> one size and the next. That is a property of the display, not a
> simplification: a reader on a six-hundred-pixel-wide panel is read at
> arm's length, and the size is the difference between reading and
> squinting.
>
> The settings are **stored**, not just applied, and **every** command lays
> the page out with them — the preview, the pagination, the contents — so
> the console shows the book at the size the reader chose, and the choice
> survives between runs.
>
> The test that proved it measures the *pixels*, not the configuration: at
> a bigger size the same words occupy more of the panel's width. Its first
> two versions measured the wrong thing — the total ink, which gets
> *smaller* at a bigger size because less text fits on the page — and one
> of them read the frame's packed bytes as if a byte were a pixel.
>
> **CONTINUATION (2026-11-04, eleventh pass — the device answered).**
> The book went into the Rockchip **LOADER** mode and the capture ran
> automatically. It is the **first real capture of the device's own flash**:
> the earlier attempt (2026-11-03) produced empty files.
>
> Four things came out of it, and one of them is a negative result that
> redirects the hardware work:
>
> 1. **The kernel the book runs is byte-for-byte the kernel in the factory
>    update image** (`8d4c01a8…`), verified with the repository's own
>    recovery tool. Everything the mission concluded from the update package
>    is therefore a statement about the code this book actually runs.
> 2. **The device's own parameter block** agrees field for field with the
>    extracted one — and carries one field the update package's lacked:
>    `#COMBINATION_KEY: 0,6,A,1,0`. The full `mtdparts` layout and the
>    NAND's geometry (**page 4 KB, block 1 MiB, 24-bit ECC**) are now
>    `VERIFIED`, which **closes `Q-001`**.
> 3. The loader reports the chip family as **`290X`** — family-level, not a
>    part number, and **not** a contradiction of the teardown's RK2906 top
>    mark.
> 4. **The waveform container is not in the book's NAND.** The whole 4 GB
>    was searched by the kernel's *own* recognition rule, plus the 4 MiB
>    the MTD layout does not cover, and the factory update package does not
>    carry one either. The kernel has a second source — the SPI path — and
>    the E-Ink controller lives on the **panel module**, which has never been
>    opened. ⇒ **the next hardware target is a SPI NOR flash chip on the
>    panel module.**
>
> Two bugs in the first hunt were fixed on the way: it searched for the bare
> magic `OED` anywhere, which matches the kernel's own string
> `COOKIE_ECHOED` (the two "hits" in `boot` and `recovery` were that), and
> it read whole partitions in one call, which **stalled** on `system` with no
> error. The new `scripts/scan-flash-waveform.py` reads in bounded chunks
> with a timeout per chunk, and recognises the container the way the kernel
> does.
>
> **Executor:** MiniMax M3.1 Flash / MiniMax Code, with 8 parallel research
> subagents on the Heterion Router.

---

## Executive Summary

The headline finding is a **correction of the mission's own premise**.

The brief assumed an **Allwinner A13 (sun5i)** E-Ink reader. The factory
firmware says otherwise: the image is a **Rockchip RKFW** package whose
parameter block identifies the machine as **`rk29sdk` / `2929`** — a
**Rockchip RK29xx** (most likely RK2918), single-core ARM Cortex-A8, ARMv7-A,
≥ 192 MiB of RAM and
**NAND** flash. Everything downstream was re-based on that finding, and the
`research/` tree explicitly separates teXet facts from PocketBook A13 facts
so the two can never be silently mixed.

From that foundation the mission produced a working software system rather
than a plan:

* a **bare-metal ARMv7 Rust kernel** that boots under QEMU's Cortex-A8
  machine and emits all twelve boot milestones in order, ending
  `TB176FL_BOOT_OK` — and, since 2026-11-04, one that **drives the real
  E-Ink panel driver** at the panel's real geometry (600×800, portrait, 4 bpp),
  computing the host-side drive codes phase by phase and writing the
  factory's own register sequence;
* an **E-Ink engine** — framebuffer, dirty-region tracker, refresh
  scheduler with ghosting-pressure escalation, and a host panel simulator;
* a **document engine** — DocumentIR, TXT/Markdown/JSON/EPUB/FB2 parsers
  (the EPUB path is a bounded ZIP + DEFLATE + XML pipeline, the FB2 path
  decodes `windows-1251`), line breaking and pagination;
* a **host simulator CLI** that renders a real page through the real
  pipeline and reports the refresh decision;
* a **desktop companion** (Tauri v2 + Svelte 5 runes) wired to the same
  domain crates;
* **114 documents / ~13 700 lines** of research and engineering
  documentation, every hardware claim anchored to an evidence ID
  (**113 entries** in `research/EVIDENCE-INDEX.md`);
* ~**15 500 lines** of Rust across 14 library crates, the bare-metal kernel,
  two host applications and the analysis tooling.

**156 host tests pass, 0 fail, 1 ignored. Clippy: 0 errors, 0 warnings.**
The ten-step verification gate (`scripts/gate.sh`) is green, and it now
asserts the panel driver's register sequence and the size of the drive
codes — not only that the kernel boots.

The central honesty constraint held: **no part of this has run on a physical
teXet**, and nothing in the repository claims otherwise. The RK2918 register
map is still unknown, so the board-support package is **compile-only and
off by default** — no MMIO address in this repository is written without
being verified on the device first.

---

## Hardware Intelligence

### Confirmed

| Item | Value | Confidence |
|---|---|---|
| SoC | Rockchip RK2918 (`rk29sdk`, machine `2929`, `MACHINE_ID: 007`) | `CORROBORATED` |
| CPU | Single ARM Cortex-A8, ARMv7-A, ~1 GHz | `CORROBORATED` |
| RAM | base `0x60000000` `VERIFIED`; size **≥ 192 MiB** (likely 256 MiB), exact total `UNKNOWN` | `INFERRED` (strong) |
| Storage | **NAND**, 10 `mtdparts` partitions | `VERIFIED` |
| Kernel (factory) | Linux 2.6.32.27 + Android, `init=/init` | `VERIFIED` |
| Console | `ttyS1`, 115200 8N1 | `VERIFIED` |
| Firmware version | `1.0.1` internally (the file is named `v1.0`) | `VERIFIED` |
| Wi-Fi | RTL8188EU (USB dongle) | `CORROBORATED` |
| Touch | CYTTSP | `CORROBORATED` |
| PMIC | TPS65185 | `CORROBORATED` |
| E-Ink interface | `/dev/graphics/fb0` + `requestEpdMode(int)` ioctl | `VERIFIED` |
| Frontlight | `/sys/class/leds/lcd-backlight/brightness` | `VERIFIED` |
| Panel partial write | `"write partial (%d of %d)"` in the ROM | `VERIFIED` |
| Video engine | A Rockchip **VPU service** (`VPU_SERVICE`, `vpu_mem`) exists in the ROM | `CORROBORATED` |

### Unknown — and it matters

* **RK2918 peripheral base addresses.** Not in the image, no device to read
  them from. Every numeric address in the register-map document is labelled
  `PROVISIONAL`, and the `rk2918` cargo feature is off by default.
* **E-Ink panel part number, controller type, register map, waveform/LUT
  format**, and which refresh modes the panel really implements.
* **Temperature compensation** — no evidence either way.
* **NAND size**, and therefore the real size of the `user` partition.
* Battery capacity, charger behaviour, power rails.

### Hardware risks

| Risk | Likelihood | Consequence |
|---|---|---|
| E-Ink controller is driven by a **separate MCU** rather than the SoC | Medium | The whole panel driver has to target that MCU's protocol instead of a SoC peripheral. |
| The panel is 4-bit greyscale with a **proprietary waveform format** | High | Waveforms must be reverse-engineered from traffic capture before any custom mode is possible. |
| The device has **no accessible UART header** | Medium | The entire bring-up plan shifts to blind USB/loader-based recovery. |
| The **NAND is not standard** (proprietary command set) | Low–Medium | A third-party NAND driver would be needed; no public RK2918 reference exists. |

---

## Firmware Reverse Engineering

### Recovery

The vendor archive is RAR5 with compression methods `m3:22` / `m3:17`.
**Neither p7zip 17.05 nor 7-Zip 26.05 can extract it**; both reported
`Unsupported Method` and produced zero-byte files. `unar` 1.10.8 succeeded.

| Artefact | SHA-256 |
|---|---|
| `teXet_TB-176FL_firmware_v1.0.img` | `1804e8b441945b903fc1889c8f8076f98cf1f247647746cf773b7976b884665c` |
| vendor `.rar` | `8678f98b1400f05d5f42f7dd85e42f17ec234f8bbfba8ad1e797a317ebab663a` |
| `AlReaderTexet_*.apk` | `0039d18060f56b02cc2bfad9ea9dde5705afbe11120a857a9568edbf3504e5b2` |

### What the image contains

* Rockchip **RKFW** container, `BOOT` (USB-plug loader) entry at `0x66`.
* A **`PARMw` parameter block at `0x57640`** carrying the machine identity,
  `ATAG = 0x60000800`, `KERNEL_IMG = 0x60408000`,
  **`WAV_ADDR = 0x6be00000`** (the E-Ink waveform address),
  `COMBINATION_KEY = 0,6,A,1,0`, the console settings and the verbatim
  `mtdparts=rk29xxnand:…` table.
* Two kernel copies (banners at `0x408B90` and `0x9C8B90`), two gzip
  initramds, two cpio archives, and **232 carved 32-bit ARM ELF binaries**.

### Partition map (verbatim from the factory image)

| Name | Size | Offset |
|---|---|---|
| `misc` | `0x2000` | `0x2000` |
| `kernel` | `0x4000` | `0x4000` |
| `boot` | `0x8000` | `0x8000` |
| `recovery` | `0x8000` | `0x10000` |
| `backup` | `0x78000` | `0x18000` |
| `cache` | `0x3a000` | `0x90000` |
| `userdata` | `0x100000` | `0xca000` |
| `kpanic` | `0x2000` | `0x1ca000` |
| `system` | `0x80000` | `0x1cc000` |
| `user` | rest of device | `0x24c000` |

### Boot chain

`BootROM → MASKROM (USB) → LOADER / usbplug → kernel (ATAG 0x60000800,
image 0x60408000) → initramfs (0x62000000, 8 MiB) → init=/init → Android
services → SurfaceFlinger → `/dev/graphics/fb0` → E-Ink`.

The vendor updater is the **stock Rockchip Upgrade Tool v1.5**, and the
bundled USB drivers are the `rockusb` family — so the flashing path is
Rockchip MASKROM/LOADER, **not** Allwinner FEL. The official Russian
manual was extracted and translated; every write-to-flash step is flagged
`DESTRUCTIVE / NOT VERIFIED ON DEVICE` in
`docs/flashing/FACTORY-FLASHING-RESEARCH.md`, and `docs/flashing/RECOVERY-PLAN.md`
puts **RAM-boot first**.

### Tooling

`tools/firmware-extract/extract_firmware.py` — a **signature-driven**
extractor. It locates every artefact by its own magic bytes rather than
trusting an entry table, because this RKFW variant does not expose a stable
one. It never executes anything it extracts, and it emits
`MANIFEST.json` (offsets + SHA-256) and `PARTITION-MAP.md`.

---

## Reference Research

| Area | Outcome |
|---|---|
| PocketBook 515 / Platform A13 / Touch Lux 3 | Studied as **architecture** references only — different SoC, different flash protocol. The Touch Lux 3 driver informed the E-Ink control-frame model; it is GPL-2.0 and **no code was copied**. |
| PocketMage, Penkesu, Micro Journal, KOReader, CrossPoint | Comparative table with licences, memory footprints and an explicit applicable/not-applicable split (`research/references/EINK-READER-LANDSCAPE.md`). |
| `fread-ink/inkwave` | The wave-table container format was documented structurally (`research/references/WAVETABLE-FORMAT.md`) so it can be **reimplemented**, not copied. |
| Rockchip BSP / `rkdeveloptool` / `rkbin` | The RKFW/RKPACK format and the MASKROM/LOADER USB protocol. |

---

## Implementation

### Crates (16, zero third-party dependencies in the firmware path)

| Crate | Responsibility |
|---|---|
| `texet-common` | Geometry, 4-bit grey. |
| `texet-eink-core` | Framebuffer (Mono1/Gray4/Gray8), dirty-region merging, refresh scheduler with ghosting-pressure escalation. |
| `texet-eink-compositor` | The compositor and the **`PanelBackend`** seam that makes the simulator and the future real driver interchangeable. |
| `texet-eink-simulator` | Host panel with an explicitly **artificial** ghosting model; PGM and ASCII output. |
| `texet-eink-raster` | Shared bitmap font + page→framebuffer + PGM encoder, used by **both** the CLI and the desktop app. |
| `texet-document-core` | **DocumentIR** (reflowable) and `FixedDocument` (fixed layout) — two models on purpose. |
| `texet-document-formats` | TXT / Markdown / JSON parsers with explicit size and nesting limits. |
| `texet-text-layout` | Line breaking and pagination behind a `TextMeasurer` trait. |
| `texet-diagnostics` | The boot milestone protocol — **allocation-free**, fixed-size sink. |
| `texet-media-core` | The media pipeline API with hardware / software / mock decoder backends. |
| `texet-network-core` | Network device trait, loopback device, capability tiling. |
| `streaming-protocol` | The remote-rendering wire format with validation. |
| `texet-kernel` | The bare-metal ARMv7 kernel. |

### Host tools

* `apps/simulator-cli` — `tb176fl-sim`: parse → paginate → raster → diff →
  schedule → simulated panel, with PGM/ASCII output and the scheduler's
  decision reported.
* `tools/firmware-extract/extract_firmware.py` — the extraction pipeline.
* `tools/stream-bench`, `tools/media-bench` — the measured benchmarks.
* `apps/desktop-companion` — Tauri v2 + Svelte 5 (runes) + TypeScript
  console with four views (E-Ink preview with dirty overlay, reader,
  system information with confidence badges, boot milestones).

### Total code

~5 300 lines of Rust, ~1 200 lines of Svelte/TypeScript.

---

## Build Status

| Command | Exit | Result |
|---|---|---|
| `cargo build` | 0 | Clean, no warnings |
| `cargo test --workspace` | 0 | **156 passed, 0 failed, 1 ignored** |
| `cargo clippy --workspace --all-targets` | 0 | **0 warnings, 0 errors** |
| `cd firmware/kernel && cargo build --release --target armv7a-none-eabihf` | 0 | ARM ELF, **185 992 bytes** |
| `scripts/run-qemu-smoke.sh` | 0 | **PASS** — 12/12 milestones in order, `TB176FL_BOOT_OK`, **plus** the factory's panel register sequence and the drive-code size |
| `scripts/gate.sh` | 0 | **PASS 10/10** — fmt, build, test, clippy, portability, QEMU smoke, companion build, companion check, capture path, mission rules |
| `cargo run -p simulator-cli -- tests/fixtures/sample.md --format md --ascii --scale 2` | 0 | Renders; partial refresh, 12 700 changed px, 180 ms modelled |
| `tools/firmware-extract/extract_firmware.py` | 0 | 2 kernels, 2 ramdisks, 2 cpio, 232 ELF, 10 partitions |
| `pnpm build` (desktop companion) | 0 | 118 modules, `dist/` produced |
| `scripts/check-firmware-portability.sh` | 0 | **PASS** — every firmware crate and the kernel build `no_std` for ARMv7-A |
| adversarial (untrusted input) tests | 0 | 0 failures — the document parsers, the DEFLATE decoder, the ZIP reader, the waveform container, the wire format and the remote-render receiver all survive arbitrary bytes |
| `cargo check -p desktop-companion` | 0 | Backend compiles against the domain crates |

### Six bugs found by actually running the kernel

1. **QEMU's ELF loader jumps to the entry point without setting SP** — so
   the kernel sets SP in an assembly trampoline, not in Rust (whose prologue
   would already have used the stack).
2. The ARM926EJ-S QEMU machine cannot execute ARMv7 `movw` — the
   verification target was moved to **`realview-pb-a8`**, a Cortex-A8, which
   is the same core family as the RK2918's. This made the verification
   target *more* representative, not less.
3. **The exception vector table held addresses instead of branches**
   (`E-134`). The CPU executes what it finds at `VBAR + offset`, so the
   kernel was executing handler addresses as opcodes — and faulting again,
   forever, inside its own vector table.
4. **`VBAR` was never written** (`E-135`), and `SCTLR` bit 13 turns out to
   be `V` (high vectors), not `EEVO`.
5. **The FPU was only half enabled** (`E-136`): `CPACR` grants access to
   CP10/CP11, but the FP system itself stays off until `FPEXC.EN` is set —
   and while it is off the core does not decode float instructions at all.
   The kernel's compositor is written in `f32`, so the first float opcode
   raised an undefined instruction and the board hung with no output.
6. **The compositor had no way to draw into its own framebuffer**
   (`frame()` but no `frame_mut()`), so every refresh plan reported
   "nothing changed".

Bugs 3–5 are architectural, not emulator quirks: the same kernel would have
failed the same way on the board. The full story, with the measurements and
the traps hit along the way, is in `research/kernel/ARMV7-BOOT-PATH.md`.

---

## Test Status

| Layer | Count | Result |
|---|---|---|
| Host unit tests | **157** | 156 passed, 0 failed, 1 ignored |
| Doc tests | 0 | — |
| Kernel QEMU smoke | 1 script | PASS (asserts 12 milestones in order, the sentinel, the factory's panel register sequence and the drive-code size) |
| Clippy | — | 0 warnings, 0 errors |
| **Hardware tests** | 0 run | **NOT RUN — HARDWARE REQUIRED** |

Covered: geometry and rectangle algebra, framebuffer packing (Mono1/Gray4),
dirty-region merging, diff detection, scheduler mode selection and
ghosting escalation, residual-image commitment, compositor statistics,
ghosting residue and full-refresh clearing, PGM output, DocumentIR and plain
text extraction, Markdown headings/lists/fences, inline emphasis/strong/
code/link parsing, JSON parsing **including the nesting-depth limit**, line
breaking with a width invariant, pagination, boot milestone ordering and
out-of-order reporting, media mock backend, frame scaling and Gray4
packing, playback-rate policy, network loopback, frame-size limits,
capability validation and tiling coverage, streaming protocol framing, and
the bitmap font — plus, since 2026-11-04, the **vendor waveform container**
(70 records decoded, the CRC-32 re-implemented and measured against the
factory's own code), the **phase-table expansion** (byte-for-byte against
the emulated kernel), the **host-side drive-code transformation** (two
cases pinned to the factory's instruction sequence) and the **EBC register
sequence** (the factory's own order, asserted end to end).

Not covered (and honestly absent): everything that needs the device.

---

## Hardware Blockers

The following **cannot** be completed without the physical teXet:

1. Any RK29xx driver (E-Ink, touch, NAND, Wi-Fi, I2C, SPI, GPIO, PWM).
2. The register map.
3. The E-Ink controller protocol and waveform handling.
4. Any refresh-rate, latency, ghosting or power claim.
5. Frontlight control, battery and charging behaviour.
6. The `user` partition's real size.
7. Any end-to-end boot on the device.

**What is *not* blocked, and used to be.** The host-side data path used to
carry one unknown that only the device could supply — the per-source-word
"lane" array of the pixel transformation, which was called panel data. It is
**derived by the factory** (`E-143`), and the expanded waveform table is a
broadcast, so the substituted values cannot change the resulting codes
either (`E-141`). The transformation can therefore be computed from the frame
alone, and the kernel computes it. The capture is worth a lot — the panel's
own waveform copy, the real timings, `/proc/iomem` — but it is **not** worth
more because of this array.

**The one owner action that is left.** The device enumerates on USB as the
Rockchip ADB gadget (`0bb4:0c02`, serial `0123456789ABCDEF`) but **adbd is
dead**: the host's ADB client finds it and the handshake never completes, and
a raw bulk-OUT write to the gadget **times out** (measured 2026-11-04).
Recovery adbd only lives ~10–20 s after a *real* power cycle — a replug and
a fresh adb server do not reopen it. The runbook is
`research/device/BRING-UP-RUNBOOK.md`: route A is HOLD "enter main menu"
and plug the micro-USB straight into the Mac (no hub) to reach Rockchip
LOADER mode (`0x2207`); route B is a 15–20 s power hold and then an
immediate plug. No writes to NAND, never accept "Erase IDB".

The plan for each is in `docs/development/HARDWARE-BRINGUP.md`, with
RAM-boot first and every destructive step flagged.

---

## Media / Browser Findings

**Video.** The factory ROM contains a Rockchip **VPU service**
(`VPU_SERVICE`, `vpu_mem`) but **no verifiable H.264 or AV1 codec
component**. Software decoding on one Cortex-A8 is **not plausible** at
600×800 in real time — the arithmetic is in `research/media/AV1-FEASIBILITY.md`
(600×800 = 480 k px; even at 2 fps that is ~1 M px/s, and software decoders
cost hundreds of cycles per pixel against a ~10⁹ cycle budget). The `rav1d`
cross-compile was attempted and **failed** (exit 101, missing
`arm-linux-gnueabihf-gcc`); it is permissively licensed but the toolchain is
the obstacle, not the licence. Measured conversion costs at 600×800:
gray8→gray4 **102 µs**, scale **273 µs**, dither **711 µs**, dirty compare
**60 µs**; framebuffer memory 60 KiB / 240 KiB / 480 KiB at 1/4/8 bpp.
The design consequence is the `PlaybackPolicy` in `crates/media-core`:
reduced resolution, reduced frame rate, frame skipping, 1-bit output, or
server-side transcoding.

**Browser.** **Remote rendering first**, a light local engine deferred,
native Gecko **rejected**. Gecko needs a thread model, sockets, TLS, a JS
engine, a graphics backend and fontconfig — none of which a bare-metal
system has — and Mozilla dropped 32-bit Android in Firefox 119. The
recommended stack of reusable crates is `cosmic-text` (has a `no_std`
feature), `ttf-parser` (`no_std` by default) and `tiny-skia`; the main
blocker is unproven device-side TLS, so the recommendation is to keep the
rendering server on a LAN/VPN or terminate TLS at a gateway.

**Goose.** It **builds** on macOS ARM64 and is **Apache-2.0**. Its generated
C was inspected and its ARM32 cross-compilation was attempted. The verdict
is recorded in `research/goose/GOOSE-FEASIBILITY.md`; the experiment is
isolated in `goose/` and Rust remains the kernel language (ADR 0008).

---

## Risks

| Risk | Probability | Impact | Mitigation |
|---|---|---|---|
| The E-Ink panel needs a **proprietary MCU protocol** | Medium | High | Capture SPI/I²C traffic on the device; reverse the command set; reimplement the waveform format from the inkwave documentation |
| The **RK2918 register map** differs from public documentation | Medium | High | Read `/proc/iomem` on the running device; keep the board package compile-only until then (ADR 0009) |
| The `backup` partition scheme is **not** an A/B update system | Medium | Medium | Treat it as a data partition until proven otherwise; RAM-boot before any write |
| The **NAND command set** is non-standard | Low–Medium | High | Identify the NAND part from the device's bootloader strings and the MTD partition list |
| The DRAM total is still not exact | High | Medium | Read the real size from the device's `/proc/meminfo`; only the *lower bound* (≥ 192 MiB) is proven today |
| Software AV1/H.264 becomes a **user expectation** | Medium | Medium | Keep the honest verdict visible in the product UI; offer server-side transcoding |
| `unrar`/`unar` availability for reproducing the extraction | Low | Low | `tools/firmware-extract` is reproducible from the image; the archive extraction is documented |
| Scope creep into a full OS before a vertical slice works | Medium | Medium | The roadmap keeps EPUB, fonts and tests ahead of any scheduler, VFS or IPC |

---

## Architecture Decisions

Ten ADRs in `docs/adr/`, each with the alternatives that were rejected:

| ADR | Decision |
|---|---|
| 0001 | Bare-metal Rust 2024 is the product runtime. |
| 0002 | The E-Ink compositor is hardware-independent behind a `PanelBackend` trait. |
| 0003 | Two document models — reflowable DocumentIR and fixed layout — instead of one universal IR. |
| 0004 | The media API is separated from the decoder backends (hardware / software / mock). |
| 0005 | Boot diagnostics never allocate. |
| 0006 | Tauri + Svelte is a desktop companion only, never the firmware UI. |
| 0007 | QEMU `realview-pb-a8` (Cortex-A8) is the verification target. |
| 0008 | Goose stays an isolated experiment; Rust remains the kernel language. |
| 0009 | No RK2918 MMIO address is fabricated — compile-only until verified. |
| 0010 | Buildroot is an optional research/diagnostic environment, not the product. |

---

## Owner Decisions

Seven items in `docs/DECISIONS-REQUIRED.md`. Only two are worth an
immediate answer: the **licence** (`Apache-2.0 OR MIT` is the
recommendation) and **when the physical device becomes available** — the
latter changes the order of work but does not block the current queue.
Product naming, distribution intent, first-release format scope, companion
placement and the Goose experiment can all be deferred.

Two more items became owner actions during the continuation:

* **the capture session** (see *Hardware Blockers*) — the only remaining
  piece of hardware evidence, and it needs a power cycle no agent can make;
* **the push**: 78 local commits are ahead of `origin/main`. The mission
  brief says not to push without a separate permission, and none has been
  given.

---

## Next Mission

The software side of the mission is closed as far as it can be without the
device: the kernel boots, plans against the panel's **measured** phase
counts, computes the host-side drive codes phase by phase, and writes the
factory's own register sequence to the EBC driver. What remains is the
hardware half.

The next mission is **M9 — hardware bring-up**, and it starts the moment the
device is reachable. The exact sequence is in
`docs/development/HARDWARE-BRINGUP.md`; the short version:

0. **The capture session** (`research/device/BRING-UP-RUNBOOK.md`): power
   cycle (or HOLD "enter main menu" + USB) so the recovery adbd lives its
   10–20 s, and let the collectors take `/proc/iomem`, `/proc/mtd`,
   `/proc/cpuinfo`, the panel's sysfs tree and **the device's own copy of
   the waveform**. The last one is worth more than anything else the capture
   can give: it is the file this repository can only *reference* (third-party
   licence, so it is never committed).
1. **Do not write flash.** Open the device, find the console (`ttyS1`,
   115200 8N1) and capture a boot log from the running Android system. The
   kernel's exception handler is written for exactly this: it names the
   vector slot, the faulting address, the interrupted CPSR and the opcode.
2. RAM-boot via MASKROM/LOADER with `rkdeveloptool` and confirm our own
   kernel starts on the real board. This is the moment "qemu-verified"
   becomes "hardware-verified". The kernel's load address is known from the
   factory's own ATAG block (`KERNEL_IMG: 0x60408000`), which also pins the
   DRAM base at `0x60000000`.
3. Read `/proc/iomem`, `/proc/mtd`, `/proc/cpuinfo` and the E-Ink sysfs
   tree; resolve the register map and close `E-048`.
4. Capture the panel's SPI/I²C traffic during a full and a partial update;
   recover the controller protocol, the waveform format and the real
   refresh timings. This closes `E-043` and `E-044`.
5. Only then write the E-Ink driver — with a safe state on failure and no
   arbitrary waveforms.

Work that can proceed in parallel, without the device: a real
embedded font, golden-frame tests, fuzzing the parsers and the streaming
protocol, and analysing the `AlReaderTexet` APK — which is a teXet-specific
reader and may document the E-Ink ioctl interface in far more detail than
the system image does.

---

## Appendix — artefact map

| Path | Contents |
|---|---|
| `research/EVIDENCE-INDEX.md` | Every hardware fact with source, location and confidence. |
| `research/factory-firmware/extracted/PARTITION-MAP.md` | The partition map, straight from the factory image. |
| `research/factory-firmware/extracted/MANIFEST.json` | Every carved artefact with offset and SHA-256. |
| `research/hardware/` | Hardware inventory, register map, memory map, GPIO, power tree, unknowns. |
| `research/boot/`, `docs/flashing/` | Boot chain, RKFW format, flashing procedure, recovery plan. |
| `research/eink/` | Panel interface, registers, waveform, driver findings — and the refresh sequence, whose §3b/§3c carry the 2026-11-04 corrections. |
| `research/kernel/ARMV7-BOOT-PATH.md` | The three ARMv7-A boot-path requirements, how they were measured, and the traps hit on the way. |
| `research/device/BRING-UP-RUNBOOK.md` | The capture session on one page — the one remaining owner action. |
| `research/media/`, `research/browser/`, `research/network/`, `research/goose/`, `research/references/` | The feasibility studies. |
| `crates/remote-render/` | The remote-render sender/receiver pair: it tiles a frame to the device's budget, moves it over a network device and assembles it back. |
| `crates/ui-model/` | The on-device interface's architecture: the twelve screens, their panels and the layout rules (touch-target size, partial-update zones). |
| `docs/adr/` | The ten decisions, with rejected alternatives. |
| `docs/MISSION-STATE.md` | The handover point for the next session. |
| `docs/KNOWN-LIMITATIONS.md` | What does not work, stated plainly. |
| `docs/THIRD-PARTY-LICENSES.md`, `docs/LICENSE-DECISION.md` | Licence surface and the licence decision. |
