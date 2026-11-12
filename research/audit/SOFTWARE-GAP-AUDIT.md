# Software Gap Audit — teXet TB-176FL

**Date:** 2026-11-05 · **Scope:** the *software-side* work that is still missing — what a
developer could implement **without the physical device in hand**. No hardware action is
proposed here; a separate report covers that. Items that need the device appear only to
mark a boundary.

**Method.** The documents were used as the *claim set* and the code as the *oracle*:
`docs/MISSION-STATE.md`, `docs/ROADMAP.md`, `docs/KNOWN-LIMITATIONS.md`,
`docs/DECISIONS-REQUIRED.md`, `docs/HANDOFF.md`, `docs/MISSION-002-BRIEF.md`,
`docs/architecture/*` and `research/EVIDENCE-INDEX.md` were read, then every claim was
traced to a module, a symbol or a file that either exists or does not.
`scripts/gate.sh` was **not** executed (slow, and forbidden by the brief); it was read
instead (`scripts/gate.sh:70-127`), and every "does the gate run it?" answer is a reading
of that file plus `scripts/check-firmware-portability.sh` and `scripts/check-mission-rules.sh`.

**Repository state at audit time.** Branch `main`, HEAD **`627ba79`** ("feat: the reader
can read Russian"), **101 commits ahead of `origin/main`**. Two commits landed *during*
this audit (`5e50ba8`, `627ba79`) — see §5a, *Concurrency*. Scale of the tree: **17**
host-buildable crates + the bare-metal kernel (`Cargo.toml:3-26`), **4** host
applications, **279** `#[test]` functions
(`grep -rn "#\[test\]" --include=*.rs crates apps firmware | wc -l`).

**Summary of findings.** **35 software gaps** are open (§1). **Every one of them is
closable without the physical device** — 26 outright, 9 in part. The nine "in part"
gaps (#11 touch, #13 storage/VFS, #16 Wi-Fi/USB, #17 frontlight, #18 battery policy,
#19 the on-device application, #25 the waveform's licence, #33 the register map, #35
the scheduler's absolute timings) each have a buildable remainder; what they need is
a USB or flash subsystem, a policy above a fake gauge, or a licence clearance —
**not** the panel. The two items that genuinely need the glass (the physical half of
the ghosting model and the panel's absolute refresh timings) are recorded as
*boundaries* in §5b, not as gaps to work on.

The project's *engine* is in far better shape than its *documentation*. The E-Ink
driver, the 13-mode dispatch, the vendor waveform codec, the compositor, the
scheduler, the reader's memory and the 12-screen UI model all exist, are tested and
are run by the gate (§2) — while `docs/architecture/OVERVIEW.md:81` and
`docs/architecture/SYSTEM-DESIGN.md:16-18` still deny that any driver exists.
§3 catalogues **17 doc/code disagreements** (plus 7 more that a concurrent pass fixed
during the audit, §3d) and **7 holes in the gate itself** (§3c) — the most costly being
that `KNOWN-LIMITATIONS.md` listed CSV as unimplemented while the roadmap marked it ✅,
that it called the remote-render sender unwritten, that it listed "a scheduler" as
deliberately not built, and that the handover's active-task table still says the device
"does not enumerate on USB" after it streamed its own flash. §4 ranks the five gaps
that matter most.

---

## 0. Addendum — what has been closed since (2026-11-05, later the same day)

This report is a **snapshot** of the tree at `627ba79`. The gaps below are not all
still open; the ones that have been closed are listed here, so the report is not read
as a live to-do list. The table's own "Being closed in flight" notes (§5a) were
written while the work was still happening.

| Gap(s) | Status | Closed by |
|---|---|---|
| #5, #6, #7 — PNG unreachable, CSV/FB2 unreachable, format dispatch in three places | **closed** — `Format::Png` added; `Format::from_name`/`ALL`/`extension`/`is_reflowable` are the single source of truth; the CLI and the companion both ask the library | `6f6191d` |
| #8 — `search()` had no surface | **closed** — the CLI has `--search`, the companion has a `search_document` command and a search box, and the reader application has a **page-aware** find (it searches what is on the pages) | `6f6191d`, this session |
| #10 — the EPUB golden outside the corpus | **closed** — it is in the shared corpus with a SHA-256 sidecar | `6f6191d` |
| #4 — the remaining parsers | **partly closed** — **DOCX** is done: a zip + XML path over the *same* bounded ZIP reader and XML pull-parser the EPUB path already had, so the device can open a Word document. JPEG, HTML, RTF, ODT and the binary office formats are still open | this session (`E-157`) |
| #9 — the CLI ignored the reader's typography settings | **closed** — the CLI lays the page out with `ReaderSettings` and speaks the model's own vocabulary (`--size small|normal|large|huge`) instead of a raw `--scale`, so the preview and the device show the book at the same size | this session |
| The console's preview was not the device's screen | **closed** — the console now asks the **reader application**, the same one the kernel uses, so the preview is laid out for the page panel exactly as the device lays it out. Doing that exposed a real defect: the rasteriser's own text measurer ignored the pixel scale, so a heading was measured a quarter of its real width and painted across the margin (`E-156`) | this session |
| #11, #12, #19 (the input half) — the model's hit test | **closed** — `ui-model` owns `Layout::panel_at`; the console asks the model; the frontend's TypeScript copy is gone | `285b7ed` |
| #13, #19, #20 — **no storage layer and no reader application** (§3, ranked gap #3) | **closed** — `crates/ram-fs` (the bounded store) and `crates/reader-app` (the shelf, opening a book, pagination at the panel's geometry, paging, bookmarks, find, drawing) exist, and the **kernel** opens the built-in book and drives the EBC with the page. The boot trace reports the numbers: 1 book, 3 pages, a 4-entry outline, 3 find hits, 68 277 ink pixels | this session (`E-154`) |
| The gate holes (§3c) — a skipped stage could still report "ALL CHECKS PASSED" | **closed** — a skipped stage now fails the gate; `--allow-skips` downgrades it. A new `scripts/check-docs.py` makes the documentation's claims machine-checked | `6f6191d`, `151cb1c` |
| **G-05** — the gate never ran `cargo test` for the *kernel*; the kernel had **zero** `#[test]` functions, so the code that runs before anything else was the only code in the tree with no way to be checked | **closed** — the kernel is now a **library** (`src/lib.rs`, the checkable parts) plus a **binary** (`src/main.rs`, the entry point and the boot path). The library carries `std` under `cfg(test)`, so the host can check the panel driver's register sequence, the reader's numbers, the shape of the boot trace and the heap's allocator. A new gate stage (`scripts/check-kernel-tests.sh`) runs them. The same facts are then checked from **both** ends: on the host and on the booted kernel under QEMU | this session (`E-158`) |
| The doc disagreements (§3, D-01…D-17) | **closed** — all 17 swept | `96692b8`, `151cb1c` |
| The decoders that were checked against **themselves** — no outside oracle at all | **partly closed** — the **XML pull-parser** has one now. Until 2026-11-12 it was checked only by its own unit tests, and a test that compares our parser with our own parser cannot see a wrong constant (the JPEG decoder's cosine table carried **two** of them for a whole release, `E-342`). `scripts/check-xml-reference.py` now compares its event stream with **expat** — Python's own XML, through `xml.etree.ElementTree` — over a corpus of 32 documents, and the comparison found two real defects: **CDATA was decoded** (the specification says CDATA content is literal) and **the prolog's whitespace was handed out as text**. Both are fixed, pinned by tests, and the check is a gate stage (`E-351`). The JPEG decoder (`E-342`) and the Windows-1251 table (`E-347`) had an outside oracle already; **PNG, FB2, DOCX, EPUB, CSV, JSON and Markdown still have none** — that half stays **open** | this session (`E-351`) |

**Still open**, and unchanged by this addendum: the scalable face (#1), shaping and
kerning (#2), a PDF renderer (#3), the remaining parsers (#4), the touch driver and
the event loop (§4), the input and power policies, and the two items that need the
glass (the physical half of the ghosting model and the panel's absolute timings).

**Not closed by the reader work**: the **NAND driver**. The store is RAM and the book
is a constant in the image — a sample, not a library. The storage milestone says so
(`ram-fs=ok,nand=absent`), and `Q-002` is still open.

### Correction (2026-11-12) — the write's approval is no longer the owner's, and the gate says so

This audit has no row about **who may write**: the write was the owner's alone
until 2026-11-12, and the owner's nod was the checkpoint the project's own
rules rested on. The owner lifted it that day — *«Отмени правило о том что
запись и её одобрение доступно только мне, делай сам автоматически»* — so
**the write and its per-image approval are the agent's** from then on.

⇒ **what replaced the human checkpoint is a set of machine-checked
conditions**, and the rule that carries them is in the tree, not in anyone's
attention: the standing authorisation is a file
(`research/device/write-authorisation.json` — the owner's words, the day, the
scope, and the four conditions), the agent's approval is accepted **only**
when the register entry carries that authorisation and the approval is bound
to the exact sha256 (`E-271`), and `scripts/board-write-preflight.py
--self-test` shows every way of *not* having one being refused.
`scripts/check-mission-rules.sh` asserts that the authorisation exists and is
dated, so the new path cannot be used silently.

⇒ **the row this audit would have written, if the write had been a software
gap, was already closed** by `E-343`: the preflight reads the project's own
register (`research/device/prepared-images.json`), and an image that is not
registered — or whose approval binds another hash — is refused. The
delegation changed *who* approves; it did not weaken *what* is checked. The
owner's own approval of a specific image still stands. Record: `E-352`,
`docs/MISSION-STATE.md` §102.

---


## 1. Gap table

"Closable without the device?" means: *can a developer produce the missing software
artefact using only the factory image, the recovered research and the host toolchain?*
`partly` means a real part can be built, but a measured remainder needs the panel.

### 1.1 Typography and the document engine

| # | Gap | Where it belongs (path + file:line) | Why it is still open (cited evidence) | Closable without the device? | Blocking dependency |
|---|---|---|---|---|---|
| 1 | **The face is a bitmap at one size, so the text size is an integer scale (1×, 2×, 3×, 4×) — there is no glyph between the steps.** | `crates/eink-raster/src/font.rs:1-22`; `crates/eink-raster/src/font_table.rs:12-14` (`GLYPH_HEIGHT = 15`, `MAX_GLYPH_WIDTH = 7`) | `docs/KNOWN-LIMITATIONS.md` §6 (rewritten in the working tree) now says exactly this: "It is a bitmap at one size. The text size is therefore an *integer scale* of the face … there is no glyph between the steps." `font.rs:20-22` still says "There is no shaping, no kerning, and no complex-script support". `docs/ROADMAP.md:93` still marks "▶ Real font: embed a small typeface subset, measure the size and shaping cost" as in progress | **yes** — rasterise several sizes in `tools/gen-font.py`, or embed a scalable face behind the existing `TextMeasurer` seam | none |
| 2 | **No shaping and no kerning**, so mixed-script Latin/Cyrillic text uses one naive advance. | `crates/eink-raster/src/font.rs:20-22`; the seam is `crates/eink-raster/src/font.rs` `TextMeasurer` usage | Same doc bullet: "**No shaping and no kerning**, so Latin, Cyrillic and mixed-script text all use the same naive advance." Nothing in the tree implements shaping; `docs/THIRD-PARTY-LICENSES.md` §1b lists `cosmic-text` and `ttf-parser` as `RESEARCHED` candidates that were not taken | **yes** (a shaping engine is `no_std`-capable); **no** if complex scripts are wanted | none |
| 3 | **No PDF / fixed-layout renderer.** ADR 0003 routes fixed-layout formats away from `DocumentIR`. | `crates/text-layout/src/lib.rs:553-575` (`paginate_fixed`) | `paginate_fixed` builds `Page`s with `lines: Vec::new()` — the pages carry **no content**, so the fixed-layout path is a stub. `docs/KNOWN-LIMITATIONS.md` §5: "Fixed-layout formats (PDF) are deliberately *not* routed through the reflowable DocumentIR — see ADR 0003. Their renderer does not exist yet." `docs/ROADMAP.md:157` still lists ○ PDF. `crates/document-formats/src/` contains no PDF module. **Partly being closed in flight** (04:25–04:28): the fixed-layout *plumbing* is being added for a picture — `parse_model` → `DocumentModel::Fixed` → `Paginator::paginate_model_with_toc` (`crates/text-layout/src/lib.rs`) — but a PDF parser and a fixed-layout *text* renderer still do not exist, and `paginate_fixed` still returns pages with `lines: Vec::new()` | **yes** — the largest remaining pure-software item | none (ADR 0003 already scopes it) |
| 4 | **No JPEG, HTML, RTF, DOCX or ODT parser.** | `crates/document-formats/src/` = `csv.rs`, `epub/`, `fb2.rs`, `png.rs`, `lib.rs` only | `docs/KNOWN-LIMITATIONS.md` §5 table (working-tree version): "PDF, HTML, RTF, DOC, DOCX, ODT, XLS, XLSX \| Not implemented. The IR and renderer interfaces exist for them; the parsers do not." `docs/ROADMAP.md:154-156` agrees | **yes** | none for HTML/RTF; the XLS/XLSX family is the expensive one |
| 5 | **PNG cannot be opened by any application** — there is no `Format::Png`. | `crates/document-formats/src/lib.rs:47-56` (the `Format` enum), `:58-70` (`from_extension`) | `decode_png` (`crates/document-formats/src/png.rs:80`) is called from exactly two places, both tests: `crates/document-formats/tests/png_junk.rs:15` and `crates/eink-raster/tests/golden_corpus.rs:206`. `grep -rn "png\|decode_png" --include=*.rs apps/` returns **nothing**. **Being closed in flight** — see §5a, 04:25–04:28 | **yes** — the decoder is done; this is a one-variant enum plus two dispatch arms | none |
| 6 | **CSV and FB2 are unreachable from the CLI's `--format` flag and from the companion.** | `apps/simulator-cli/src/main.rs:86-92`; `apps/desktop-companion/src-tauri/src/lib.rs:204-211`; `apps/desktop-companion/src/App.svelte:35-38` | The CLI's switch accepts `txt\|text\|md\|markdown\|json\|epub` only. The companion's `format_from_str` accepts `md\|markdown\|json\|epub` and falls back to `Format::PlainText` for **everything else**, and the frontend's `formatOf` does the same (`md`, `json`, `epub`, else `txt`). Meanwhile `Format::from_extension` (`crates/document-formats/src/lib.rs:58-70`) *does* map `csv` and `fb2`, so the extension path partly works in the CLI but the explicit flag does not. Consequence: the companion lists `tests/fixtures/sample.csv` and `tests/fixtures/picture.png` in its own dropdown (`apps/desktop-companion/src-tauri/src/lib.rs:361-376`) and then parses them as plain text | **yes** — the parsers are done; this is wiring. **Being closed in flight** (the CLI and the companion now call `Format::from_name`) — see §5a, 04:25–04:28; the TypeScript `formatOf` was still un-updated at 04:28 | none |
| 7 | **Format dispatch exists in three places and they disagree.** | `crates/document-formats/src/lib.rs:58-70`; `apps/desktop-companion/src-tauri/src/lib.rs:204-211`; `apps/desktop-companion/src/App.svelte:35-38` | The library knows `csv`/`fb2`; the Rust backend knows `md`/`json`/`epub`; the TypeScript frontend knows `md`/`json`/`epub`. No single source of truth, so any new format needs three edits and a silent-mismatch failure mode | **yes** — one `Format::from_extension` exposed to the bridge, plus the frontend asking the backend instead of re-deriving. **Being closed in flight** on the Rust side (`Format::from_name` + `Format::ALL`); the TypeScript copy at `apps/desktop-companion/src/App.svelte:35-38` was still un-updated at 04:28 | none |
| 8 | **`search()` has no surface.** The function is correct, Cyrillic-aware and tested, but nothing calls it. | `crates/document-core/src/reader.rs:115` (`pub fn search`) | Callers exist **only inside `reader.rs`'s own `#[test]` block** (`reader.rs:287-328`). `docs/ROADMAP.md:133-135` claims "Both are exposed: the CLI prints the contents, and the companion's READER view shows them" — the *contents* are exposed (`apps/simulator-cli/src/main.rs:211-225`; `apps/desktop-companion/src-tauri/src/lib.rs:459` (`contents`)), the **search** is not | **yes** — a CLI flag and a companion view over an existing function. **Being closed in flight** — a `--search` flag was added to the CLI at 04:26; the companion view was still to come | none |
| 9 | **The reader's typography settings are stored but the CLI ignores them.** | `crates/text-layout/src/settings.rs:79-130` (`ReaderSettings`); `crates/reader-state/src/lib.rs:85` | The store holds them and the **companion** reads them (`apps/desktop-companion/src-tauri/src/lib.rs:264`), but the **CLI** builds its `LayoutConfig` from `--scale` and hard-coded margins (`apps/simulator-cli/src/main.rs:181-191`); `grep -rn "ReaderSettings" --include=*.rs apps/simulator-cli` finds nothing. `docs/ROADMAP.md:116-118` claims "**every** command lays the page out with them, so the preview, the pagination and the contents all show the book at the same size" | **yes** — the type, the store and the `to_layout_config` bridge all exist | none |
| 10 | **The EPUB golden lives outside the shared corpus and has no SHA-256 sidecar.** | `crates/eink-raster/tests/document_golden.rs:16` (`const GOLDEN: &str = "tests/golden/epub-sample-scale1.pgm"`) | That path is relative to the **crate** directory, so it resolves under `crates/eink-raster/tests/golden; the corpus machinery resolves `golden_dir()` to the repository's `tests/golden` (`crates/eink-raster/tests/common/mod.rs:29-35`) and requires a `.sha256` sidecar next to every frame (`:38-42`, `:60-80`). `ls crates/eink-raster/tests/golden/` shows **one file and no sidecar**. `crates/eink-raster/tests/golden_corpus.rs:10` still lists `epub-sample` as a row of "the corpus" | **yes** — move it into `tests/golden/` and add the sidecar, or document why it is separate | none |

### 1.2 The firmware and the runtime

| # | Gap | Where it belongs (path + file:line) | Why it is still open (cited evidence) | Closable without the device? | Blocking dependency |
|---|---|---|---|---|---|
| 11 | **No touch input path at all** — and the milestone that claims to probe it does not. | `firmware/drivers/src/` = `hal.rs`, `lib.rs`, `mode_map.rs` only; `firmware/kernel/src/main.rs:322-328` | `boot.mark(Milestone::InputProbe, …)` reports the **EBC sequence**, not an input device (`"ebc-seq=factory"`). No touch controller driver exists; the factory uses a **CYTTSP** (`docs/architecture/OVERVIEW.md:57`). `docs/KNOWN-LIMITATIONS.md:21` — "Touch works → No touch driver" | **partly** — an event queue and a hit-test dispatcher over `ui-model` are buildable and host-testable; the controller driver needs the part | the CYTTSP geometry (`Q-006`) |
| 12 | **The model's hit test does not exist**, although two documents and a source comment say it does. | `crates/ui-model/src/lib.rs:203, 213, 232, 364` — the model exposes `partial_zones`, `is_sound`, `layout`, `panel_layout` and **no hit-test function** | `docs/MISSION-STATE.md:205-206` claims "a **touch emulation** whose hit test is the model's own, so the companion cannot disagree with the firmware about what is under the finger". `apps/desktop-companion/src/lib/Interface.svelte:10-11` says the same in a comment. The hit test is in fact re-implemented in TypeScript at `Interface.svelte:28-33` (`panelAt()`), walking the panels in reverse. There is no firmware hit test to disagree with, and the two implementations can drift | **yes** — move the hit test into `ui-model` and have both the companion and the firmware call it | none |
| 13 | **No storage, no VFS, no filesystem, no NAND driver** — nothing on the device can be read or written by the firmware. | `firmware/kernel/src/main.rs:265` (`Milestone::StorageProbe → "skipped"`); no filesystem crate exists | `docs/KNOWN-LIMITATIONS.md:23` — "Storage works → No NAND driver". The *parameters* are now known from the device itself: 4 GB, page 4 KB, block 1 MiB, 24-bit ECC (`research/EVIDENCE-INDEX.md:291`, `E-146`) and the full MTD layout `VERIFIED` (`:292`, `E-147`) | **partly** — a host-side VFS over a RAM store is buildable and testable; the NAND driver proper needs the RK2906 controller's command set | the RK2906 NAND controller registers (`Q-002`) |
| 14 | **No timer or interrupt plumbing.** | `firmware/kernel/src/main.rs:246-249` | `boot.mark(Milestone::TimerReady, Some("pending"))` — "the QEMU platform's generic timer is not wired up yet". `docs/ROADMAP.md:46-47` still lists "○ Timer / interrupt plumbing on the QEMU target (the milestone currently reports `pending`)" — this doc row is **accurate** | **yes** for the QEMU target; the RK2906's own timer is `PROVISIONAL` | the RK2906 timer base address |
| 15 | **No network stack.** | `crates/network-core/src/lib.rs:3` ("The runtime does not own a TCP stack yet"), `:100` (`NetworkDevice`), `:118` (`LoopbackDevice`) | `crates/network-core/Cargo.toml` has exactly one dependency (`texet-common`). `grep -rn "smoltcp" --include=*.toml --include=*.rs .` returns **nothing** — the candidate named in `docs/ROADMAP.md:174-175` was never even added to the manifest | **yes** — `smoltcp` is `no_std` and `NetworkDevice` is the seam it plugs into | none for the stack; a NIC for the transport |
| 16 | **The Wi-Fi part is a USB device, and there is no USB host stack.** | no `usb` module exists anywhere in `crates/` or `firmware/`; the part is **Realtek RTL8188EUS on USB** (`docs/MISSION-STATE.md:264-265`, `E-045`) | `docs/ROADMAP.md:176` still says "○ A Wi-Fi driver — needs the exact part number", but the teardown already settled the part number; the real blocker is the missing USB host stack plus the vendor blob | **partly** — the USB host stack is buildable; the RTL8188EUS driver is a large subsystem | the USB host stack; the blob's licence |
| 17 | **No frontlight driver.** | — | `docs/KNOWN-LIMITATIONS.md` §3 lists the frontlight among the un-recovered items; the factory exposes `/sys/class/leds/lcd-backlight/brightness`, but the PWM channel is unknown (`Q-005`). The *abstraction* (a `Backlight` trait over a fake backend) does not exist either | **partly** — the trait and a host backend are buildable; the PWM channel is not | the PWM channel (`Q-005`) |
| 18 | **No battery / charger management, and no policy that uses the one the compositor already has.** | `crates/eink-core/src/lib.rs` `set_conditions(battery_ok, temperature_c)` | The compositor exposes a battery/temperature guard but nothing in `firmware/` ever calls it, because no gauge driver exists. The EBC driver's own ADC battery guard is factory behaviour, not ours | **partly** — the *policy* (refuse a refresh on low battery) is buildable over a fake gauge; the gauge is not | the gauge's register map |
| 19 | **The on-device UI is a model and a renderer, not an application.** | `crates/ui-render/src/lib.rs:55` (`pub fn render`), `:98` (`render_overlay`), `:230` (`partial_zones`); `firmware/kernel/src/display.rs` | The kernel imports `panel_layout` and `render` (`firmware/kernel/src/display.rs:31-32`), so the *drawing* path is real, and the companion's mock is generated from the same model (`apps/ui-layout-dump/src/main.rs`). What is missing is the **application**: no screen-to-screen navigation, no event loop, no document list on the device, no way to open a file (that is gap #13) | **partly** — a state machine over `ui-model` is buildable and host-testable; it cannot open files without a VFS | depends on #13 |
| 20 | **`texet-reader-state` is not in the firmware** — only the desktop console uses it. | `crates/reader-state/Cargo.toml`; `apps/desktop-companion/src-tauri/Cargo.toml:25` is the **only** dependent in the repo; `firmware/kernel/Cargo.toml` does not list it | The reader's memory (position, bookmarks, history) is `VERIFIED`-complete and tested (`crates/reader-state/src/lib.rs`, 22 `#[test]`s) but exists only in the console. A device that cannot read or write a file cannot use it either | **yes** — the crate is `no_std` and already in the firmware portability list (`scripts/check-firmware-portability.sh:26-44`); it needs a persistence backend (gap #13) | depends on #13 |
| 21 | **`texet-remote-render` is an orphan crate** — nothing in the repository consumes it. | `crates/remote-render/Cargo.toml`; `grep -rn "texet-remote-render" --include=Cargo.toml .` returns only the workspace member declaration (`Cargo.toml:16`) | The crate implements `TileSender`/`TileReceiver` and is exercised by its own tests (`crates/remote-render/tests/adversarial.rs`), but it is in **no** product path: not the kernel, not the companion, not the CLI. `docs/ROADMAP.md:177-182` marks the pair ✅, which is true of the code and false of the product | **yes** — wire it into the companion's REMOTE view and the kernel's network path | gap #15 |
| 22 | **The `qemu` feature's own comment names the wrong machine.** | `firmware/kernel/Cargo.toml:23-24` | The comment says the `qemu` feature is "The QEMU Versatile/AB platform (ARM926EJ-S). This is the configuration that is actually executed and verified in CI." But `scripts/run-qemu-smoke.sh:27` runs `-M realview-pb-a8` (Cortex-A8), and `docs/HANDOFF.md:272-275` explicitly says **not** to use `versatileab` for ARMv7 code. A reader of the manifest is sent to a machine the project deliberately rejected | **yes** — a comment fix | none |
| 23 | **The `INPUT_PROBE` milestone is a misnomer and the gate only checks presence and order.** | `firmware/kernel/src/main.rs:322-328`; `scripts/run-qemu-smoke.sh:69-87` | The milestone reports the EBC sequence verdict, not input. The smoke script asserts the milestone names and their order, not their payloads — so a future change could report anything at all under that name | **yes** — rename the milestone or give it a real probe | none |
| 24 | **The kernel has zero unit tests and is built, never tested, by the gate.** | `firmware/kernel/src/` — `grep -rn "#\[test\]" firmware/kernel/src/` returns **nothing**; `scripts/check-firmware-portability.sh:57-63` only builds; `firmware/kernel/Cargo.toml:16-18` sets `test = false` on the binary | The only kernel behavioural check is the QEMU smoke (`scripts/gate.sh:100`), which is **skipped** when `qemu-system-arm` is absent (`gate.sh:99-103`), and `skip()` (`gate.sh:47-49`) lets the gate print **ALL CHECKS PASSED** anyway (`gate.sh:131`). The pure logic in `vectors.rs`, `heap.rs` and `display.rs` is host-testable today | **yes** — move the pure parts behind `#[cfg(test)]` host tests | none |

### 1.3 Research, gate and tooling

| # | Gap | Where it belongs (path + file:line) | Why it is still open (cited evidence) | Closable without the device? | Blocking dependency |
|---|---|---|---|---|---|
| 25 | **The waveform in hand is a third-party OEM file, not this board's — and the board's copy is absent.** | `crates/platform-rk29/src/waveform.rs` (`WaveformBlob`, `VENDOR_PHASE_COUNTS`); `research/eink/artifacts/README.md` | `research/EVIDENCE-INDEX.md` `E-150` (`:295`): the container "is **NOT** in the book's NAND" — the entire 4 GB plus the first 4 MiB outside the MTD layout was searched by the kernel's own recognition rule — "nor the update package", so it "must live on a **SPI NOR flash on the panel module**". `research/eink/artifacts/README.md` records the blob's licence as **unknown**; it is git-ignored and the crate's real-blob test **skips itself** when the artefact is absent | **partly** — the parser and codec are done and tested; what is missing is a *licensed, redistributable* waveform source and a decision about shipping an OEM blob of unknown licence at all | licence clearance for `waveform-rk2906-oem.rkf`; proof of provenance (the panel module's SPI flash) |
| 26 | **The gate's strongest waveform assertion is inert on any machine without the artefact.** | `crates/platform-rk29/src/waveform.rs:61-62`; `.gitignore` (the artefact is excluded); `research/eink/artifacts/README.md` | The test "pins every cell against the blob itself" but skips when the blob is absent. On CI nothing checks the vendor phase table against the real file | **yes** — commit a *synthetic* blob with the same structure so the parser stays honest in CI, and keep the real one out of git | none |
| 27 | **`texet-remote-render` is the only `no_std` crate outside the bare-metal build gate.** | `scripts/check-firmware-portability.sh:26-44` lists 17 crates; `texet-remote-render` is not among them | It is `no_std` (`crates/remote-render/src/lib.rs:31`) and a workspace member (`Cargo.toml:16`), and its dependencies are all firmware crates — but a `std` creep into it would not be caught. Corroboration that it has never been built for the target: `ls target/armv7a-none-eabihf/debug/deps/ \| grep remote_render` returns **nothing**, while `reader_state` and `ui_render` are present | **yes** — one line in the list | none |
| 28 | **The mission's "no listening socket" rule is not checked where it matters.** | `scripts/check-mission-rules.sh:70` greps `crates/ apps/desktop-companion/src-tauri/ scripts/ tools/` | The grep path set **does not include `firmware/`** — the product itself. A listening socket opened in the kernel would pass the rule check. The rule is otherwise real and machine-checked (`check-mission-rules.sh:40-80`) | **yes** — add `firmware/` to the path set | none |
| 29 | **The gate never checks that the licence register is current** — only that the two licence *documents* exist. | `scripts/check-mission-rules.sh:76-80`; `docs/ROADMAP.md:236` ("▶ Licence audit of anything added since the register was written") | The register now has the new bitmap-face entry (`docs/THIRD-PARTY-LICENSES.md` §1b, working tree), but the OEM waveform blob (`research/eink/artifacts/README.md`: licence **unknown**) and the derived `VENDOR_PHASE_COUNTS` shipped in a crate still have no register entry | **✅ CLOSED 2026-11-12 (`E-327`)** — the census found **27** cited repositories (the manifest held 9, none of them the SoC's vendor trees); the GPL ones are now registered with their licences read out of each repository's own licence file, and gate rule **19.5** fails the build if a cited repository, a GPL row or a bare 40-hex SHA is unregistered. It also found a **false statement** in the register: 1912 bytes of the vendor waveform container *are* committed (`crates/platform-rk29/src/waveform_vectors.rs`), now disclosed. See `research/audit/LICENCE-REGISTER-AUDIT.md` | none |
| 30 | **`scripts/gate.sh` can print "ALL CHECKS PASSED" with its strongest stages unrun.** | `scripts/gate.sh:47-49` (`skip()`), `:99-113`, `:131` | `skip()` prints a line and continues. On a machine without `qemu-system-arm`, `pnpm` or WebKit, the kernel smoke and both companion stages are skipped and the gate still reports success. `docs/MISSION-STATE.md:462-466` records that this exact macOS path once aborted the gate entirely | **✅ CLOSED** — `scripts/gate.sh:362-373` now counts the skipped stages, **names them on stderr** and **fails** unless `--allow-skips` is passed explicitly. The row was stale | none |
| 31 | **The `AlReaderTexet_*.apk` analysis is partial.** | `docs/ROADMAP.md:36-37` (▶ "Analyse `AlReaderTexet_*.apk`"); `docs/MISSION-STATE.md:651-653` | `research/eink/ALREADER-EINK-STACK.md` is real and detailed — the Onyx EPD SDK stack, the `EINK_TEXET176` profile, `setA2Region`/`setUpdateRegion` — but its own §3 is titled "What could NOT be recovered from the image (and why)", and the DEX was analysed by string-table inspection only ("Nothing executed", `:7`). The APK is in the tree (`research/factory-firmware/original/`) | **✅ CLOSED — the row is stale.** The structural pass was done on 2026-11-09 (`E-216`: the DEX disassembled, the Onyx SDK's **Java source** read out of the RAR the APK ships, and the negatives — no `lib/`, no `.so`, no `ioctl`, no `/dev/` — exhaustive). On 2026-11-12 (`E-328`) the last item marked `BLOCKED_HARDWARE` was closed: the modified framework **and the reader that ships on this board** are both in the factory image, so the six `View.EPD_*` numbers, the reader's own call (`requestEpdMode(1)` = `EPD_FULL`) and the native end of the chain (`epd.rk29board.so` → `/dev/ebc`) were read **offline**. *(Corrected 2026-11-12, `E-329`: it is **`gralloc.rk29board.so`**, not the HAL stub, that opens `/dev/ebc` — the HAL stub `epd.rk29board.so` opens `/dev/graphics/fb0`; the chain still ends at the device our kernel drives, but through gralloc. And the mode id itself is now traced end to end and is **never translated**.)* The row's own claim that "the APK is in the tree (`research/factory-firmware/original/`)" was **wrong** — it is on the owner's machine, and the licence document correctly says it is not committed | none |
| 32 | **The VPU's codec register semantics are not decoded** — the transport is, the codec is not. | `research/media/RK29-VPU-REVERSE.md`; `crates/media-core/src/lib.rs:153` (`DecoderBackend`), `:173` (`MockDecoder`) | The reverse-engineering record decodes the VPU's register block, the four ioctls and the done-interrupt protocol (`E-123`), but states the registers' bit meanings are not decoded. `docs/ROADMAP.md:301-305` keeps "▶ **P4 — hardware H.264**" open. `crates/media-core` has no codec — only a mock | **yes** for the blob analysis (the blob is in the factory image and `tools/media/fetch-vpu-blobs.py` re-fetches it); the *software* decode is a separate, larger project (`research/media/AV1-FEASIBILITY.md`) | none |
| 33 | **The `rk2918` feature still gates the board path, and the rest of the register map is still RK2918-flavoured.** | `firmware/kernel/Cargo.toml` (the `rk2918` feature, with its own warning comment); `crates/platform-rk29/src/regs.rs:6-13` | The `regs.rs` header states every constant is "**factory**" or "**tree**" evidence and that offsets the factory driver never touches are deliberately absent. The **EBC** block is device-verified; the rest of the map is not (`research/EVIDENCE-INDEX.md` `Q-002`). `docs/ROADMAP.md:322-323` keeps "▶ Register map" open | **partly** — the EBC half can be settled and the feature renamed `rk2906`; the other peripherals need `/proc/iomem` | `Q-002` (the console pads) |
| 34 | **Five empty directories in the firmware tree.** | `firmware/arch-armv7/`, `firmware/boot/`, `firmware/linker/`, `firmware/targets/`, `firmware/platform-a13/` — all 0 entries | They are untracked by git (git does not track empty directories), so they are local scaffolding residue. `docs/architecture/OVERVIEW.md:28-29` describes the firmware as "`firmware/kernel` (ARMv7 bare-metal) plus the hardware-independent crates" and never mentions the real driver crate `firmware/drivers` | **yes** — delete them, or fill them with the per-target structure `docs/ROADMAP.md:43` implies | none |
| 35 | **The scheduler's wall-clock timings are still typed-in numbers, not measurements.** | `crates/eink-core/src/lib.rs:835-880` (`SchedulerPolicy`) | `docs/KNOWN-LIMITATIONS.md:116-118` says the values (`full_refresh_ms = 1200`, `partial_refresh_ms = 180`, `fast_refresh_ms = 90`) "are placeholders with the right order of magnitude for this panel class, **not** measurements. Do not quote them as panel characteristics." The *phase counts* are now real (read out of the recovered OEM waveform — `crates/platform-rk29/src/waveform.rs`, `VENDOR_PHASE_COUNTS`), but the milliseconds per phase remain constants a developer typed | **partly** — the model can be parameterised per-panel and driven from the recovered phase counts now; only the absolute milliseconds need the device | the panel's real timings (`Q-004`) — **updated 2026-11-11 (`E-303`): the *shape* is now the board's** (the estimate is the plan's own phase count times the price of a phase, and the placeholder that stands in for the price is one anchor shaped by the same counts; the two per-mode constants that were typed-in numbers are gone). The *absolute* still needs the device |

---

## 2. What is already done — verified against the code

Every row was checked twice: **does the module exist**, and **does the gate run it**.
"Gate" means a stage in `scripts/gate.sh` (read, not executed) or a script it calls.

| Milestone | Claim | Verified in the code | Gate |
|---|---|---|---|
| **M0** | Workspace, pinned toolchain, both bare-metal targets | `rust-toolchain.toml` pins `1.99.1` with `armv7a-none-eabihf` + `armv7a-none-eabi`; `Cargo.toml:3-26` lists the 17 crates | `gate.sh:25-33` |
| **M1** | Factory firmware recovered; RKFW parsed; parameter block decoded; partition map verbatim; ELFs carved | `tools/firmware-extract/extract_firmware.py`; `research/factory-firmware/extracted/PARTITION-MAP.md`, `parameter.txt`, `RKAF.json`, `MANIFEST.json`, `carved/` | research step, not a build step |
| **M1** | RK2906 identified; NAND 4 GB; DRAM 256 MiB; console pads located | `research/EVIDENCE-INDEX.md` rows `E-002b` (REJECTED for RK2918), `E-008b`, `E-090`–`E-095`; the device's own loader reported `290X-2010.10.01-V100` (`research/device/rkflashtool/chip-version.txt`) | n/a |
| **M2** | Bare-metal ARMv7 kernel: vector table, `.bss`/`.data` init, 16 vectors, panic handler, allocation-free boot log | `firmware/kernel/src/{vectors,heap,uart,main,display}.rs`; `crates/diagnostics/src/lib.rs` | `gate.sh:97` (portability) + `gate.sh:100` (QEMU smoke) |
| **M2** | QEMU smoke passes, 12/12 milestones in order | `scripts/run-qemu-smoke.sh`; the milestones are marked at `firmware/kernel/src/main.rs:207, 210, 213, 231, 244, 249, 265, 322, 335, 337` | **yes** — `gate.sh:100` |
| **M2** | The three ARMv7-A boot-path fixes (branch-not-address vectors, `VBAR`, `FPEXC.EN`) | `firmware/kernel/src/main.rs:221-229` reads back `vbar`/`cpacr`/`sctlr`/`fpexc` and prints them; `enable_fpu()` is called at `:201` | **yes** — via the smoke stage |
| **M3** | Framebuffer, dirty-region tracker, refresh scheduler with ghosting escalation | `crates/eink-core/src/lib.rs:71` (`Frame`), `:270` (`DirtyRegions`), `:807` (`RefreshPlan`), `:835` (`SchedulerPolicy`) | **yes** — `gate.sh:72` |
| **M3** | Compositor with the `PanelBackend` seam | `crates/eink-compositor/src/lib.rs`; the trait is implemented by `Rk29Panel` (`firmware/drivers/src/lib.rs`) and by `SimulatedPanel` | **yes** — `gate.sh:72` |
| **M3** | Host simulator with an explicitly artificial ghosting model | `crates/eink-simulator/src/lib.rs:44` (`GhostingModel`), `:87` (`vendor_phase_counts`) | **yes** — `gate.sh:72` |
| **M3** | One shared rasteriser used by both the CLI and the desktop app | `crates/eink-raster/src/lib.rs`; used by `apps/simulator-cli/src/main.rs:29` and by the companion backend | **yes** — `gate.sh:72`, `gate.sh:110` |
| **M3** | Golden-frame corpus, each frame with a SHA-256 sidecar | `crates/eink-raster/tests/golden_corpus.rs` — `table`, `markdown`, `json`, `csv`, `picture`, `russian`, `ui-home`, `ui-settings`, `partial-update`; `hello` in `golden_frames.rs`; sidecars in `tests/golden/*.sha256`. `epub-sample` is the exception — gap #10 | **yes** — `gate.sh:72` |
| **M3** | Typographic hierarchy fixed (`size_pt` was dead) | `crates/text-layout/src/settings.rs:67-77` (`body_scale`/`heading_scale`) | **yes** — `gate.sh:72` |
| **M3** | Real table layout — cells get their own widths, rows size to the tallest cell | `crates/text-layout/src/lib.rs` table path; `crates/document-core/src/lib.rs` `Block::Table`; pinned by `tests/golden/table-scale1.pgm` | **yes** — `gate.sh:72` |
| **M3** | Benchmark suite: ten scenarios, six measurements each, over the real driver path | `apps/eink-bench/src/scenarios.rs:49-112` — exactly ten named scenarios (`one-line-update`, `cursor-move`, `text-scroll`, `menu-open`, `page-turn`, `image-display`, `video-sequence`, `full-refresh`, `partial-update`, `grayscale-to-monochrome`) | **yes** — `gate.sh:119` (`cargo run --release -q -p eink-bench -- --check`) |
| **M3** | Safe state on a failed refresh — the panel is declared faulted and refused | `crates/eink-core/src/lib.rs` `report_failure`; `crates/eink-compositor/src/lib.rs:62` (`PanelFaulted`) | **yes** — `gate.sh:72` |
| **M3** | No fast mode without a waveform | `crates/eink-core/src/lib.rs` `WaveformAvailability`; `crates/eink-compositor/src/lib.rs:306`; `firmware/drivers/src/lib.rs:184-190` | **yes** — `gate.sh:72` |
| **M4** | `DocumentIR` (reflowable) and `FixedDocument` (fixed layout) | `crates/document-core/src/lib.rs:230` (`FixedDocument`), `:125` (`Document`), `:262` (`DocumentModel`) | **yes** — `gate.sh:72` |
| **M4** | TXT, Markdown, JSON parsers with explicit limits | `crates/document-formats/src/lib.rs:94` (plain text), `:152` (markdown), `:463`/`:663` (JSON); limits at `:39-43` | **yes** — `gate.sh:72` |
| **M4** | EPUB — bounded ZIP + real DEFLATE + XML pull-parser + OPF + XHTML subset | `crates/document-formats/src/epub/{zipfile,inflate,xml,mod}.rs`; pinned against zlib reference vectors by `crates/document-formats/tests/epub.rs` | **yes** — `gate.sh:72` |
| **M4** | FB2 — XML + `windows-1251` + nested sections → `DocumentIR` | `crates/document-formats/src/fb2.rs`; adversarial test `crates/document-formats/tests/fb2_junk.rs` | **yes** — `gate.sh:72` |
| **M4** | CSV — RFC 4180, quoted fields keep commas and newlines, BOM stripped, a file is a **table** | `crates/document-formats/src/csv.rs`; dispatched at `document-formats/src/lib.rs:81`; adversarial test `crates/document-formats/tests/parser_junk.rs` | **yes** — `gate.sh:72` |
| **M4** | PNG — every colour type reduced to the panel's 4-bit grey; alpha over white; Adam7 refused | `crates/document-formats/src/png.rs:80` (`decode_png`); adversarial test `crates/document-formats/tests/png_junk.rs`; golden `tests/golden/picture.pgm` | **yes** — `gate.sh:72` |
| **M4** | A face that draws Cyrillic, pinned as pixels | `crates/eink-raster/src/font_table.rs:29` (`Range { first: 0x0400, last: 0x045F, .. }`), `:39` (`NUM_GLYPHS = 308`); golden `tests/golden/russian-scale1.pgm` + `golden_russian()` in `crates/eink-raster/tests/golden_corpus.rs`; licence in `docs/THIRD-PARTY-LICENSES.md` §1b | **yes** — `gate.sh:72` — **but see §5, this landed *during* this audit and is uncommitted** |
| **M4** | The reader's typography — size, margin, leading, in the reader's store | `crates/text-layout/src/settings.rs:79-130`; `crates/reader-state/src/lib.rs:85` | **yes** — `gate.sh:72` — but the CLI ignores it, gap #9 |
| **M4** | The reader's memory — position, bookmarks, history, bounded and tolerant | `crates/reader-state/src/lib.rs` (22 `#[test]`s) | **yes** — `gate.sh:72` — but no firmware user, gap #20 |
| **M4** | Table of contents + case-insensitive character-level search | `crates/document-core/src/reader.rs:41` (`TableOfContents::from_document`), `:115` (`search`) | **yes** — `gate.sh:72` — but the search has no surface, gap #8 |
| **M4** | Property/fuzz tests over untrusted input — a deterministic generator, no dependency | `crates/document-formats/tests/{parser_junk,png_junk,fb2_junk}.rs`; `crates/platform-rk29/tests/adversarial_blob.rs`; `crates/streaming-protocol/tests/adversarial.rs`; `crates/remote-render/tests/adversarial.rs` | **yes** — `gate.sh:72` |
| **M4** | The document path closed — `DocumentRenderer` + `draw_page` | `crates/text-layout/src/lib.rs:754` (`DocumentRenderer`), `:778` (`render_with_toc`); `crates/eink-raster/src/lib.rs` (`draw_page`) | **yes** — `gate.sh:72` |
| **M5** | VPU question answered for the factory ROM; honest software-decode verdict | `research/media/RK29-VPU-REVERSE.md`, `research/media/AV1-FEASIBILITY.md`, `research/media/H264-VPU.md` | n/a (research) |
| **M5** | Media pipeline API with hardware/software/mock backends | `crates/media-core/src/lib.rs:153` (`DecoderBackend`), `:173` (`MockDecoder`) | **yes** — `gate.sh:72` |
| **M5** | Network device abstraction, loopback device, capability tiling | `crates/network-core/src/lib.rs:100`, `:118`, `:186` | **yes** — `gate.sh:72` |
| **M5** | Streaming wire format with validation | `crates/streaming-protocol/src/lib.rs`; adversarial test `crates/streaming-protocol/tests/adversarial.rs` | **yes** — `gate.sh:72` |
| **M5** | Remote-render sender/receiver pair that moves tiles, byte-identical round trip | `crates/remote-render/src/lib.rs` (`TileSender`/`TileReceiver`) | **yes** — `gate.sh:72` — but no consumer, gap #21 |
| **M6** | Tauri v2 + Svelte 5 console with five views | `apps/desktop-companion/src/lib/{Reader,Preview,Interface,SystemInfo,BootDiag}.svelte` | **yes** — `gate.sh:109` (`pnpm build`), `gate.sh:110` (`cargo check -p desktop-companion`) |
| **M6** | The console calls the same domain crates as the firmware | `apps/desktop-companion/src-tauri/Cargo.toml` imports `texet-eink-*`, `texet-text-layout`, `texet-document-formats`, `texet-reader-state`, `texet-ui-model` | **yes** — `gate.sh:109-110` |
| **M6** | Twelve screens, real 600×800 geometry, 64 px minimum touch target | `crates/ui-model/src/lib.rs:38` (`PANEL_WIDTH = 600`), `:41` (`PANEL_HEIGHT = 800`), `:49` (`MIN_TOUCH = 64`), `:82-95` (`Screen::ALL`, twelve) | **yes** — `gate.sh:72` |
| **M6** | The companion's fallback mock is *generated* from the model, so it cannot drift | `apps/ui-layout-dump/src/main.rs` (a workspace member, `Cargo.toml:23`); the committed `apps/desktop-companion/src/lib/ui-layout.mock.json` holds exactly the model's twelve screens | **yes** — `gate.sh:72` |
| **M6** — *correction 2026-11-12* | **"Generated" was true; "cannot drift" was not.** Nothing compared the generated mock with its source, so a **dump** could rot — and one did: the prepared-images mock held **3 of the manifest's 11** images, and the image the owner had just approved was not among them (`E-330`). The native shell reads the manifest live, so the rot was invisible in the window and visible only in the browser. The gate now ties every mock to its source: `scripts/check-companion-mocks.py --images` (the manifest, projected the way the backend projects it — no cargo needed) and `--dumps` (the other three, byte-for-byte what their dumpers print). | `scripts/check-companion-mocks.py`; `scripts/gate.sh` (`companion mocks (the browser's fallback data)`, `companion mock (the prepared images)`); `research/quality/COMPANION-MOCK-DRIFT.md` | **yes** — `gate.sh` (both stages) |
| **M7** | Goose — real build attempt, licence verified, isolated, never linked into the kernel | `goose/{README.md,experiments,ffi}`; the kernel's `Cargo.toml` lists no goose dependency | n/a (isolated) |
| **M8** | Build, test and clippy gates green; zero-warning clippy policy | `gate.sh:70` (fmt), `:71` (build), `:72` (test), `:76-88` (clippy, `FAILED=1` on any `warning:`) | **yes** — `gate.sh:70-88` |
| **M8** | A dedicated verifier pass over the claims | `docs/audit/AUDIT-001..004.md` | n/a |
| **M-002 P2** | A typed RK2906 HAL — `no_std`, zero-dependency, verified addresses only, host simulation backend | `crates/platform-rk29/src/{backend,ebc,lutcodec,mmio,mode,regs,waveform}.rs` | **yes** — `gate.sh:97` |
| **M-002 P3** | The 13 vendor modes named and mapped to the compositor's own three-mode vocabulary | `crates/platform-rk29/src/mode.rs`; the bridge is `firmware/drivers/src/mode_map.rs:26-32` (`Full→2`, `Partial→7`, `FastMono→12`) | **yes** — `gate.sh:72`, `gate.sh:97` |
| **M-002 P3** | The vendor waveform decoded — 70 records, phase counts 10…145, varying with temperature | `crates/platform-rk29/src/waveform.rs` (`VENDOR_PHASE_COUNTS`); fed into the compositor via `crates/eink-simulator/src/lib.rs:87` | **yes** — `gate.sh:72` — but gap #25/#26 |
| **M-002 P3** | The EBC refresh sequence recovered, and the driver that programs it | `firmware/drivers/src/lib.rs:181-224` (`drive`); the factory-sequence test at `:432-475` | **yes** — `gate.sh:72`, `gate.sh:97` |
| **M-002 P3** | The whole host-side chain runs in the kernel: source window → phase table → drive codes → EBC image buffer | `firmware/kernel/src/display.rs`; `firmware/drivers/src/lib.rs:268-296` (`transform`); `crates/platform-rk29/src/waveform.rs` (`apply_phase_table`) | **yes** — `gate.sh:100` (the smoke prints `panel: … codes=…/…ph`) |
| **M9** | The device answered — its own flash read over Rockchip LOADER mode; the kernel is byte-for-byte the factory one; NAND geometry and MTD layout `VERIFIED` | `research/device/rkflashtool/` (chip version, NAND info, partition table, parameter block, kernel SHA-256); `research/device/LIVE-DEVICE-EVIDENCE.md`; rows `E-146`/`E-147` | n/a (device session) |
| **M9** | The capture path is armed and fake-device tested | `scripts/adb-snapshot.py`, `scripts/rkflashtool-nand-hunt.py`, `scripts/uart-sweep.py`, `scripts/uart-console-watch.py` | **yes** — `gate.sh:122` (`scripts/tests/test-adb-snapshot.sh`) |
| **M9** | The mission's safety rules are machine-checked | `scripts/check-mission-rules.sh` — no destructive `rkflashtool` verb, recovery docs present, TLS never disabled, no plaintext credential, no listening socket, licence documents present | **yes** — `gate.sh:123` — but the socket grep misses `firmware/`, gap #28 |
| **M9** | The hardware-test suite — twelve categories, all `NOT RUN — HARDWARE REQUIRED`, and the policy machine-checked | `scripts/check-hardware-tests.py`, `research/device/HARDWARE-TESTS.md`, `research/device/hardware-tests.json` | **yes** — `gate.sh:127` |

### 2a. Doc claims I could **not** find in the code

These are documentation bugs, not code gaps. Each was checked against the code and not
found there.

| Claim | Where | What the code shows |
|---|---|---|
| "Physical part \| most likely **RK2918** \| `INFERRED`" | `README.md:37`; `docs/architecture/OVERVIEW.md:40` | The part is **RK2906**, `VERIFIED` — `research/EVIDENCE-INDEX.md` row `E-002b` marks RK2918 **`REJECTED`**. Both documents' *own* banners say so (`README.md:5-6`, `OVERVIEW.md:5-6`). The device's own loader agreed: `290X-2010.10.01-V100` (`research/device/rkflashtool/chip-version.txt`) |
| "RAM \| **128 MiB** @ `0x60000000` \| **VERIFIED** — the package's `BEGIN RAM` block" | `README.md:39` | **Withdrawn as the board's RAM**: the `RKAF` `size=128` is the SDK *template's* value, not this board's. The board is 256 MiB (`E-029b`, `E-092`); `docs/MISSION-002-BRIEF.md:41` states this explicitly. The README still presents a withdrawn number as `VERIFIED` |
| "All conclusions were re-based onto **RK2918**." | `docs/architecture/OVERVIEW.md:69` | The conclusions were re-based onto **RK2906**. As written, the document names the wrong die as the target of the whole project |
| "E-Ink / touch / Wi-Fi / NAND drivers \| **do not exist** — `HARDWARE REQUIRED`" | `docs/architecture/OVERVIEW.md:81` | An **E-Ink driver does exist**: `firmware/drivers/src/lib.rs` (`Rk29Panel`, `drive()`, the factory-sequence test at `:432-475`) plus the register programming in `crates/platform-rk29/src/ebc.rs`. It has never run on silicon — but "does not exist" is wrong, and `docs/architecture/SYSTEM-DESIGN.md:16-18` repeats it ("drivers themselves do not exist yet") |
| "the following were *not* added because nothing depends on them yet: **a scheduler**, a VFS, IPC, a widget toolkit, a font cache, a full TCP stack, a GPU driver." | `docs/KNOWN-LIMITATIONS.md` §10 | **A scheduler is added and central**: `crates/eink-core/src/lib.rs:835` (`SchedulerPolicy`), `:807` (`RefreshPlan`), driven by `crates/eink-compositor/src/lib.rs`. The other six are indeed absent. *(Still present in the working tree at 04:15 — this one was not swept by the concurrent doc pass.)* |
| "**No physical teXet is available**, so everything below is `HARDWARE REQUIRED`" | `docs/MISSION-STATE.md:621-622` | The device **answered**: the same file's §0 says it is "**in hand**" (`:258-259`); `research/device/rkflashtool/` holds its own flash capture; rows `E-146`/`E-147`. *(Still present in the working tree.)* |
| "a **touch emulation** whose hit test is the model's own, so the companion cannot disagree with the firmware about what is under the finger" | `docs/MISSION-STATE.md:205-206`; `apps/desktop-companion/src/lib/Interface.svelte:10-11` | `crates/ui-model/src/lib.rs` exposes `partial_zones` (:203), `is_sound` (:213), `layout` (:232), `panel_layout` (:364) — **no hit test**. The hit test is re-implemented in TypeScript at `Interface.svelte:28-33`, and there is no firmware hit test to agree with |
| "Per-mode phase counts arrive with the real waveform blob (**`BLOCKED_HARDWARE`**)" | `crates/eink-simulator/src/lib.rs:16-18` (module doc) | The same crate exports `vendor_phase_counts()` (`:87`), and `crates/platform-rk29/src/waveform.rs:77` ships `VENDOR_PHASE_COUNTS`. The counts are measured; the *durations* are the placeholders. (The documents were corrected in the working tree; this in-code doc comment was not.) |
| "The QEMU **Versatile/AB** platform (ARM926EJ-S). This is the configuration that is actually executed and verified in CI." | `firmware/kernel/Cargo.toml:23-24` | The smoke runs `-M realview-pb-a8` (`scripts/run-qemu-smoke.sh:27`), and `docs/HANDOFF.md:272-275` says **not** to use `versatileab` for ARMv7 code. The manifest points at the one machine the project rejected |
| "The teXet reader app (AlReader), Android build. **Not yet analysed.**" | `research/EVIDENCE-INDEX.md:30` (`SRC-APK`) | It was analysed on 2026-11-02: `research/eink/ALREADER-EINK-STACK.md` (the Onyx EPD SDK stack, the `EINK_TEXET176` profile, the mode tables) and `research/eink/EPD-ABI-FROM-ARTIFACTS.md` |
| "Code (13 crates + kernel + 2 host apps)" · "Documentation (77 files, ~4 600 lines)" · "`cargo test --workspace` \| **128 passed**" | `docs/HANDOFF.md:129`, `:151`, `:166` | The tree holds **17** crates + the kernel and **4** host applications (`Cargo.toml:3-26`, `apps/`); **279** `#[test]` functions. The crate list also omits `eink-raster`, `platform-rk29`, `reader-state`, `ui-model`, `ui-render`, `remote-render` and `firmware/drivers` |
| "Host test suite: **60 tests**" · "**188 passed**, 0 failed, 1 ignored" · "Host test suite (**53 tests**)" | `docs/MISSION-STATE.md:535`, `:683`; `docs/architecture/OVERVIEW.md:79` | **Three different numbers** for the same thing; the tree now holds **279** `#[test]` functions. Note the `#[test]` count is an upper bound on what `cargo test` reports, not the same figure — but the docs disagree with each other three ways, which is the finding |
| "Crate inventory (**11** + 2 applications)" | `docs/architecture/OVERVIEW.md:87-104` | **17** host-buildable crates + the kernel. The same seven crates are missing from `docs/architecture/MODULE-BOUNDARIES.md:18-33` — the document that *governs* where MMIO may live, and which never mentions `firmware/drivers` |
| "▶ Real font: embed a small typeface subset, measure the size and shaping cost." | `docs/ROADMAP.md:93` | The subset landed during this audit (see §5): `crates/eink-raster/src/font_table.rs` — 308 glyphs, ASCII + Latin-1 + Cyrillic `0x400..0x45F`, DejaVu Sans Mono, renamed "Texet Mono", licence recorded in `docs/THIRD-PARTY-LICENSES.md` §1b, generator verifies the TTF's SHA-256 before writing. The roadmap row is now behind the code |
| "▶ Licence audit of anything added since the register was written." | `docs/ROADMAP.md:236` | Partly done in the working tree — the face has an entry (`docs/THIRD-PARTY-LICENSES.md` §1b) — but the OEM waveform blob (`research/eink/artifacts/README.md`: licence **unknown**) and the derived `VENDOR_PHASE_COUNTS` shipped in `crates/platform-rk29` still have none |

---

## 3. Documentation vs code disagreements

This is the section that matters most, and the pattern is consistent: **the
documentation was written at a point in time and not revised when the code moved on**.
The docs are *right* about the hardware boundary and *stale* about the software.

**17 disagreements** (D-01…D-17) in §3a and §3b, **7 gate holes** (G-01…G-07) in §3c,
and **7 more** (§3d) that a concurrent pass corrected while this audit was running.

The repository has been through this once: commit `8576157` ("docs: the roadmap claimed
EPUB and FB2 were not implemented - they are", 2026-11-04 17:19) fixed exactly this
class of defect for EPUB/FB2. **The same pass was never applied after CSV, PNG, the
reader-state, the ui-model, the remote-render crate, the E-Ink driver or the RK2906
correction landed.** The CSV and PNG commits are `82ddfda` (21:47) and `d8a564f` (22:06)
on 2026-11-04 — *after* the last edit to `docs/KNOWN-LIMITATIONS.md` (mtime
2026-11-04 20:05).

### 3a. The docs over-claim — they say something the code does not do

| # | The docs say | The code says | Severity |
|---|---|---|---|
| **D-01** | `docs/architecture/OVERVIEW.md:81`: "E-Ink / touch / Wi-Fi / NAND drivers \| **do not exist** — `HARDWARE REQUIRED`" | An **E-Ink driver exists**: `firmware/drivers/src/lib.rs` (`Rk29Panel`; `drive()` at `:181-224`; the factory-sequence test at `:432-475`), plus the register programming in `crates/platform-rk29/src/ebc.rs`. The kernel drives it (`firmware/kernel/src/display.rs`). `docs/architecture/SYSTEM-DESIGN.md:16-18` repeats the claim: "**drivers themselves do not exist yet**" | **High** — the architecture overview is the entry point and it denies the project's centrepiece |
| **D-02** | `docs/architecture/OVERVIEW.md:40`: "The physical part is most likely **RK2918** but that is `INFERRED`"; `docs/architecture/OVERVIEW.md:69`: "All conclusions were re-based onto **RK2918**"; `README.md:37`, `README.md:130` | The part is **RK2906**, `VERIFIED` — `research/EVIDENCE-INDEX.md` row `E-002b` marks RK2918 **`REJECTED`**. Both documents' *own* banners (`README.md:5-6`, `OVERVIEW.md:5-6`) say the opposite. The device's own loader reported `290X-2010.10.01-V100` (`research/device/rkflashtool/chip-version.txt`) | **High** — the wrong die is named as the target of the entire project, in the two documents a newcomer reads first |
| **D-03** | `README.md:39`: "RAM \| **128 MiB** @ `0x60000000` \| **VERIFIED** — the package's `BEGIN RAM` block" | **Withdrawn as this board's RAM.** The `RKAF` `size=128` is the SDK *template's* value (`docs/MISSION-002-BRIEF.md:41` says so explicitly); the board is 256 MiB (`E-029b`, `E-092`). The README presents a withdrawn number as `VERIFIED` — the worst possible failure mode for a table whose column is called "verified" | **High** — a reader sizing the DRAM budget from the README is wrong by 2× |
| **D-04** | `docs/KNOWN-LIMITATIONS.md` §10: "the following were *not* added because nothing depends on them yet: **a scheduler**, a VFS, IPC, a widget toolkit, a font cache, a full TCP stack, a GPU driver" | **A scheduler is the centre of the codebase**: `crates/eink-core/src/lib.rs:835` (`SchedulerPolicy`), `:807` (`RefreshPlan`), `report_failure` → safe state, driven by `crates/eink-compositor/src/lib.rs`. The other six are genuinely absent | **High** — it names as "deliberately not built" the one component that is most built |
| **D-05** | `docs/MISSION-STATE.md:621-622`: "**No physical teXet is available**, so everything below is `HARDWARE REQUIRED`" | The device **answered**: the same file's §0 says it is "**in hand**" (`:258-259`); `research/device/rkflashtool/` holds the capture of its own flash; rows `E-146`/`E-147` make the NAND geometry and MTD layout `VERIFIED` | **High** — it reframes the whole project as blocked when the main hardware blocker has partly opened |
| **D-06** | `docs/MISSION-STATE.md:205-206` and `apps/desktop-companion/src/lib/Interface.svelte:10-11`: the touch emulation's "hit test is the model's own, so the companion cannot disagree with the firmware about what is under the finger" | `crates/ui-model/src/lib.rs` has **no hit-test function** — only `partial_zones` (:203), `is_sound` (:213), `layout` (:232), `panel_layout` (:364). The hit test is re-implemented in TypeScript at `Interface.svelte:28-33`, and there is no firmware hit test to agree with | **High** — the stated guarantee ("cannot disagree with the firmware") is not implemented anywhere |
| **D-07** | `docs/architecture/OVERVIEW.md:87-104`: "Crate inventory (**11** + 2 applications)"; `docs/architecture/MODULE-BOUNDARIES.md:18-33`: a 13-crate dependency table | **17** host-buildable crates + the kernel (`Cargo.toml:3-26`). `eink-raster`, `platform-rk29`, `reader-state`, `ui-model`, `ui-render`, `remote-render` and `firmware/drivers` are all missing from both tables — and `MODULE-BOUNDARIES.md` is the document that *governs* where MMIO may live, yet never mentions the crate that owns the MMIO | **Medium-High** — a reader following it would not know `firmware/drivers` exists, and might add a second one |
| **D-08** | `docs/MISSION-STATE.md:59`, `:133`, `:550` and `docs/HANDOFF.md:181`: the pasted boot trace reads `panel: geometry=800x600 words=120000` | The kernel prints the panel geometry from `PANEL_WIDTH`/`PANEL_HEIGHT` = **600 × 800** (`firmware/kernel/src/display.rs:224-225`; `crates/ui-model/src/lib.rs:38,41`), and the smoke script asserts `codes=1200000/` (`scripts/run-qemu-smoke.sh`). `docs/MISSION-STATE.md:52` and `:127` say 600×800 — so the same file contradicts itself between its headline and its pasted trace | **Medium** — the trace is what a reader checks the code against |
| **D-09** | `docs/HANDOFF.md:129`: "Code (**13 crates** + kernel + 2 host apps)"; `:151` "Documentation (77 files, ~4 600 lines)"; `:166` "`cargo test --workspace` \| **128 passed**" | **17** crates + the kernel and **4** host applications; the tree holds **279** `#[test]` functions. The crate list also omits the seven of D-07 | **Medium** |
| **D-10** | `docs/MISSION-STATE.md:535`: "Host test suite: **60 tests**"; `:683`: "**188 passed**, 0 failed, 1 ignored"; `docs/architecture/OVERVIEW.md:79`: "Host test suite (**53 tests**)" | **Three different numbers** for the same quantity; the tree now holds **279** `#[test]` functions. (`#[test]`-attribute count is an upper bound on what `cargo test` reports — but the docs disagree with each other three ways, which is the finding) | **Low-Medium** — it is the project's own "verification standard" evidence, and the numbers are quoted in audits |
| **D-11** | `crates/eink-simulator/src/lib.rs:16-18`: "Per-mode phase counts arrive with the real waveform blob (**`BLOCKED_HARDWARE`**)" | The same crate exports `vendor_phase_counts()` (`:87`) and `crates/platform-rk29/src/waveform.rs:77` ships `VENDOR_PHASE_COUNTS`; `docs/KNOWN-LIMITATIONS.md` §4 was corrected in the working tree to say the counts are read out of the blob. The in-code doc comment was not swept | **Medium** — a stale `BLOCKED_HARDWARE` marker inside the code misleads the next developer who greps for it |
| **D-12** | `firmware/kernel/Cargo.toml:23-24`: the `qemu` feature is "The QEMU **Versatile/AB** platform (ARM926EJ-S). This is the configuration that is actually executed and verified in CI" | `scripts/run-qemu-smoke.sh:27` runs `-M realview-pb-a8` (Cortex-A8), and `docs/HANDOFF.md:272-275` explicitly says **not** to use `versatileab` for ARMv7 code. The manifest sends a reader to the one machine the project rejected | **Medium** |
| **D-13** | `docs/MISSION-002-BRIEF.md` — the whole file | Issued 2026-10-30, "**Status: ready to run**" (`:3`), titled "RK2918 Hardware Reconstruction" (`:1`), listing the E-Ink "controller type, register map, waveform format, refresh modes" as `UNKNOWN` (`:46`) and the physical part as "most likely RK2918" (`:39`) — all superseded. Its acceptance criterion 12 requires the tree "left uncommitted" (`:174`); the tree is **99 commits ahead of origin** | **Medium** — a "ready to run" brief that is four hardware discoveries out of date is a trap |
| **D-14** | `research/EVIDENCE-INDEX.md:30` (`SRC-APK`): "The teXet reader app (AlReader), Android build. **Not yet analysed.**" | It was analysed on 2026-11-02: `research/eink/ALREADER-EINK-STACK.md` (the Onyx EPD SDK stack, the `EINK_TEXET176` profile, the mode tables) and `research/eink/EPD-ABI-FROM-ARTIFACTS.md` | **Low** — but it is in the *evidence* index, the one file whose whole job is to say what is and is not known |
| **D-15** | `crates/eink-raster/tests/golden_corpus.rs:10`: the corpus table lists `epub-sample` as a row of the corpus | The EPUB golden is not in the corpus: `crates/eink-raster/tests/document_golden.rs:16` reads a path relative to the crate, which resolved to `tests/golden/epub-sample-scale1.pgm` — a path that does not exist under the crate — and the frame had **no SHA-256 sidecar** while every other frame did, and it has **no SHA-256 sidecar** while every other frame does (`crates/eink-raster/tests/common/mod.rs:29-42`) | **Low** — but it is a *test-side* doc, and the corpus table is how a reader learns what is pinned |

| **D-16** | `docs/architecture/OVERVIEW.md:54`: "Display: E-Ink, exact controller **unknown** (`E-043`)"; `:83`: "E-Ink controller type, registers, waveform \| `UNKNOWN` (`E-043`)" | The EBC **register block, ioctl ABI, 13-mode dispatch and waveform container** are recovered and implemented: `crates/platform-rk29/src/regs.rs:15-144`; `crates/platform-rk29/src/mode.rs`; `crates/platform-rk29/src/waveform.rs`; `firmware/drivers/src/lib.rs`. What is still unknown is the *panel-side* controller, on the unopened panel module (`research/EVIDENCE-INDEX.md` `E-095`, `E-150`) — the two were conflated into one "UNKNOWN" | **Medium** — technically defensible in the narrow sense, but it reads as "nothing is known about the E-Ink", which is what makes §3 of `KNOWN-LIMITATIONS` read as if the E-Ink work had not happened |
| **D-17** | `docs/MISSION-STATE.md:604`: "Device bring-up attempt (USB + LAN) \| lead \| **blocked**: the device does not enumerate on USB and is not on the LAN" | It enumerates on USB as `teXet` (Rockchip VID `0x0BB4`) with a recovery adbd, and in Rockchip **LOADER** mode (VID `0x2207`) it streamed whole partitions (`docs/MISSION-STATE.md:291-320`; `research/device/BRING-UP-RUNBOOK.md`; evidence rows `E-146`/`E-147`). The row is stale in the **active task table** — the handover's own working list — so it misdirects the next session | **Medium-High** — a stale blocker in the table the next agent reads first |

### 3b. The docs under-claim — they hide finished work

These matter just as much, because they hide work and invite it to be re-done.

| # | The docs say | The code says |
|---|---|---|
| **U-01** | `docs/KNOWN-LIMITATIONS.md:20`: "There is **no bare-metal E-Ink driver running on hardware**." | **True and precise** — nothing has run on silicon. The driver exists and runs in QEMU through the real HAL (`firmware/drivers/src/lib.rs`, `firmware/kernel/src/display.rs`). This is the correct way to state it, and the model the other rows should follow |
| **U-02** | `docs/KNOWN-LIMITATIONS.md:39`: "The EBC entries remain the strongest evidence, because they were cross-checked against the factory kernel's *own* board data (a device-side fact)." | **True**, and now stronger: the device's own parameter block was captured and agrees field for field (`research/device/rkflashtool/parameter-block.err`; rows `E-146`/`E-147`) |
| **U-03** | `docs/KNOWN-LIMITATIONS.md` §3 lists five items still open under the E-Ink panel | Three of the five are now closed: the vendor `zip` record compression — **recovered** and implemented (`crates/platform-rk29/src/lutcodec.rs`, pinned against Python reference vectors); the waveform's *structure* — 70 records, phase counts 10…145 (`crates/platform-rk29/src/waveform.rs`); and the waveform's *location* — closed **negatively**: the container is in neither the device's 4 GB of NAND nor the update package (`E-150`), so it must be on a SPI NOR flash on the panel module |
| **U-04** | `docs/KNOWN-LIMITATIONS.md:144`: "Software AV1/H.264 on a single Cortex-A8 is not assumed to be feasible in real time" | Accurate and appropriately hedged; `research/media/AV1-FEASIBILITY.md` backs it. No disagreement |
| **U-05** | `docs/KNOWN-LIMITATIONS.md` §8: the companion's native shell "runs", with three specific bugs fixed | **True** — `apps/desktop-companion/src-tauri/src/lib.rs` has the backend tests, including `the_contents_command_returns_the_table_of_contents` (`apps/desktop-companion/src-tauri/src/lib.rs:896`) and a repository-root test |
| **U-06** | `docs/KNOWN-LIMITATIONS.md:8-15` §1: "The teXet TB-176FL has **not executed any of our code**." | **True, and still true** after the device session: the device ran the *factory* code; our firmware has never run on it. This boundary survived the session intact — the strongest evidence that §1 was written carefully |
| **U-07** | `docs/ROADMAP.md:46-47`: "○ Timer / interrupt plumbing on the QEMU target (the milestone currently reports `pending`)." | **Accurate** — `firmware/kernel/src/main.rs:249` marks `TimerReady` with `"pending"`. Kept as a control case: the roadmap's ○ items are trustworthy, and the ROADMAP↔CODE cross-check on this row passes |

### 3c. Where the docs and the code agree, but the **gate** does not

Neither document is wrong here; the repository's own safety net has a hole.

| # | What | Evidence |
|---|---|---|
| **G-01** | `crates/remote-render` is `no_std` (`crates/remote-render/src/lib.rs:31`) and a workspace member (`Cargo.toml:16`), but is **not** in the firmware-portability list | `scripts/check-firmware-portability.sh:26-44` lists 17 crates; `texet-remote-render` is absent while `texet-reader-state` and `texet-ui-render` are present. Corroboration that it has never been built for the target: `ls target/armv7a-none-eabihf/debug/deps/ \| grep remote_render` returns **nothing**, while `reader_state` and `ui_render` are there |
| **G-02** | The waveform's real-blob test **skips itself** when the artefact is absent | `research/eink/artifacts/README.md`; `.gitignore` excludes the artefact. On CI the assertion that pins the vendor phase table to the real blob is **inert** |
| **G-03** | The EPUB golden has no SHA-256 sidecar and lives outside the shared corpus directory | `crates/eink-raster/tests/document_golden.rs:16` vs `crates/eink-raster/tests/common/mod.rs:29-42, 60-80` |
| **G-04** | The gate never checks that the **licence register** is current — only that the two licence *documents* exist | `scripts/check-mission-rules.sh:76-80` |
| **G-05** | The gate never runs `cargo test` for the *kernel* workspace — it only builds it | `scripts/check-firmware-portability.sh:57-63` builds; `firmware/kernel/Cargo.toml` sets `test = false` on the binary, and the kernel has **zero** `#[test]` functions |
| **G-06** | `scripts/gate.sh` has no stage that fails when a *skipped* stage leaves a hole | `skip()` (`:47-49`) prints a line and continues. Without `qemu-system-arm`, `pnpm` or WebKit, the gate can print **ALL CHECKS PASSED** (`:131`) with the kernel smoke and both companion stages unrun. `docs/MISSION-STATE.md:462-466` records that this exact macOS path once aborted the gate entirely |
| **G-07** | The "no listening socket" rule is not checked in `firmware/` | `scripts/check-mission-rules.sh:70` greps `crates/ apps/desktop-companion/src-tauri/ scripts/ tools/` — the product itself is not in the path set |

### 3d. Disagreements that were **fixed** (2026-11-05)

Recorded because they are the control group: they prove the sweep works, and they date the
gap. The whole of §3a has been swept — every row D-01…D-17 — plus §3c's holes.

**The documentation** (`docs/KNOWN-LIMITATIONS.md` §1 the device answered, §3 the waveform's
location, §4 the phase counts are no longer `BLOCKED_HARDWARE`, §5 the CSV and PNG rows, §6
the typeface, §8 the sender exists, §10 the scheduler is *not* deferred work;
`docs/MISSION-STATE.md` the boot traces and the stale task-table row; `docs/MISSION-002-BRIEF.md`
a SUPERSEDED banner; `README.md` the part, the RAM and the NAND; `docs/HANDOFF.md` the counts
and the trace; `docs/architecture/OVERVIEW.md` the part, the driver, the crate table and the
"controller unknown" row; `docs/architecture/SYSTEM-DESIGN.md` the drivers; and
`docs/architecture/MODULE-BOUNDARIES.md` the seven missing crates — including
`firmware/drivers`, **the only crate that may touch hardware registers**, which the document
that governs MMIO never mentioned).

**The code** — four real defects, not just stale prose:

* the companion's preview measurer used a fixed advance per character, so the console
  paginated differently from the firmware;
* the frontend re-derived the format list in TypeScript, so the dropdown offered a `.csv`
  and a `.png` that were then parsed as plain text — three copies of the format map, none
  of them the parsers';
* the frontend had **no `tsconfig.json` and no `svelte.config.js`**, so its TypeScript was
  never type-checked at all; adding them found a **crash** — an arrow key pressed before the
  first click destructured an `undefined` cursor — and a re-render dependency that read only
  the text size and not the margin or the leading;
* `crates/eink-simulator`'s doc comment still said the per-mode phase counts were
  `BLOCKED_HARDWARE`, in the crate that exports them.

**The corpus** — the EPUB golden had no SHA-256 sidecar and lived outside the shared
directory, so it was the one frame that could be edited on disk without failing. It now
lives in `tests/golden/` with its sidecar and is checked by the same code as the rest.

**The gate** — §3c's holes, all of them:

* a *skipped* stage used to print one line and the gate still finished with
  **"ALL CHECKS PASSED"**. A machine with no qemu could therefore report a green gate
  without the kernel smoke ever having booted. The gate now **fails** on a skip and names
  what was not verified; `--allow-skips` downgrades it to a loud warning;
* `texet-remote-render` was `no_std` and a workspace member but was **not** in the
  firmware-portability list — it is now, and it builds for `armv7a-none-eabihf`;
* the "no listening socket" rule did not cover `firmware/` — the product itself was not in
  the path set;
* the companion's frontend stage built the bundle but never type-checked it — it now runs
  `svelte-check` as well.

---

## 4. The five gaps that matter most

Ranked by what unblocks the most work per unit of effort. None of the five needs the
device.

### 1 — Make the documentation agree with the code, and keep it agreeing (D-01…D-17)

This is not a "feature gap", but it is where the next developer loses the most time, and
the brief asks for a precise inventory — which requires saying it plainly. The
`README.md` is the worst case: it still says the part is "most likely **RK2918**"
(`:37`) and that RAM is "**128 MiB** … **VERIFIED**" (`:39`), when the part is RK2906 and
the 128 MiB figure was withdrawn as the SDK template's value — a withdrawn number
presented as verified, in the table whose column is called "verified". The
`docs/architecture/OVERVIEW.md` denies that *any* E-Ink driver exists (`:81`), names the
wrong die three times, and lists 11 crates where the tree has 17;
`docs/KNOWN-LIMITATIONS.md` §10 names the scheduler — the centre of `crates/eink-core` —
as "deliberately not built"; `docs/MISSION-STATE.md` §5 says "No physical teXet is
available" while its own §0 says the device is in hand. Fifteen disagreements are
catalogued in §3, spread over nine files, and a concurrent sweep during this audit
already fixed six of them — which proves the fix is cheap and proves the drift is
continuous. The durable fix is *mechanical*, not editorial: a script that asserts the
document-format table against `Format::from_extension`, the crate inventory against
`Cargo.toml`, the boot-trace geometry against `PANEL_WIDTH`/`PANEL_HEIGHT`, and the
"not implemented" list against the modules actually on disk — run from `scripts/gate.sh`
so the docs cannot drift again. The project already machine-checks its own rules
(`scripts/check-mission-rules.sh`, `scripts/check-hardware-tests.py`); the doc claims are
simply not in the set. Effort: hours. It protects every other hour spent here.

### 2 — Put the finished parsers where a user can reach them (gaps #5, #6, #7, #8, #9)

CSV, PNG and FB2 are implemented and adversarially tested, and **no application can open
any of them**. `grep -rn "png\|decode_png" --include=*.rs apps/` returns nothing — the PNG
decoder is exercised only by a golden test (`crates/eink-raster/tests/golden_corpus.rs`),
because there is no `Format::Png` variant to dispatch to. The CLI's `--format` accepts
`txt|md|json|epub` only (`apps/simulator-cli/src/main.rs:86-92`); the companion's
`format_from_str` accepts `md|json|epub` and falls back to `PlainText`
(`apps/desktop-companion/src-tauri/src/lib.rs:204-211`); the frontend re-derives the same
map in TypeScript (`apps/desktop-companion/src/App.svelte:35-38`) — three copies that
disagree with each other and with `Format::from_extension`, which *does* know `csv` and
`fb2`. The companion's own dropdown lists `sample.csv` and `picture.png` and then parses
them as plain text. Meanwhile `search()` — correct, Cyrillic-aware, fully tested
(`crates/document-core/src/reader.rs:115`) — has **no caller outside its own test block**,
and the reader's typography settings are stored but ignored by the CLI, contradicting
`docs/ROADMAP.md:116-118` ("**every** command lays the page out with them"). This is
days of work, not months: the code exists, the wiring does not, and the moment it is
wired the formats the project already built become demonstrable — which is also the
cheapest possible proof that the parsers work.

> **Dated correction — 2026-11-12 (`E-351`).** The finding above is about
> **reachability**, and it stands exactly as it was written. A quieter half of the same
> story is closed for the **XML pull-parser**: until today that parser was checked
> against **itself** — its own unit tests compared its event stream with its own
> expectations — and a test like that cannot see a wrong constant (the JPEG decoder's
> cosine table carried two of them for a whole release, `E-342`). The XML parser now has
> an **outside** oracle: `scripts/check-xml-reference.py` compares its event stream with
> **expat** — Python's own XML, reached through `xml.etree.ElementTree` — over a corpus
> of 32 documents, and the comparison found two real defects (**CDATA was decoded**; the
> **prolog's whitespace was handed out as text**). Both are fixed, both are pinned by
> tests, and the check is a gate stage. **The other decoders named in this report — PNG,
> FB2, DOCX, EPUB, CSV, JSON and Markdown — still have no outside oracle**: their tests
> still compare our code with our own code, and that half of the finding stays **open**.

### 3 — Give the device a storage layer and a reader application (gaps #13, #19, #20)

Today the kernel boots to `UI_READY`, draws the interface and stops: `STORAGE_PROBE` is
`skipped` (`firmware/kernel/src/main.rs:265`), there is no filesystem anywhere in the
tree, and `texet-reader-state` — a finished, bounded, 22-test crate holding position,
bookmarks and history — is used **only by the desktop console**
(`apps/desktop-companion/src-tauri/Cargo.toml:25` is its sole dependent). `ui-render`
can draw all twelve screens, but no application drives them: no navigation, no event
loop, no document list, no way to open a file. The result is a device that can display a
page but cannot *be* a reader. The soft part is entirely buildable now: a RAM-backed
store behind a small VFS interface, the reader-state crate wired into the kernel, and a
state machine over `ui-model` — all `no_std`, all host-testable, and the crates are
already in the firmware portability list. The NAND driver itself is the hard part and
waits on the RK2906 controller's command set (`Q-002`), but it does **not** have to wait
for the VFS, the application or the state machine.

### 4 — Build the input path, and make the model's hit test real (gaps #11, #12, #19)

Two halves of one gap, and the documentation currently claims both are done when neither
is. The model's hit test **does not exist**: `crates/ui-model/src/lib.rs` exposes
`partial_zones`, `is_sound`, `layout` and `panel_layout` and nothing that answers "what
is under this point". Yet `docs/MISSION-STATE.md:205-206` and the companion's own
`Interface.svelte:10-11` both assert that the touch emulation uses "the model's hit
test, so the companion cannot disagree with the firmware about what is under the finger".
The hit test is in fact re-implemented in TypeScript at `Interface.svelte:28-33`, and
there is no firmware hit test to agree with — so the stated guarantee cannot hold, and
the two implementations will drift. Moving `panelAt()` into `ui-model` as a real
function, and having both the companion and the firmware call it, is a small, pure,
host-testable change that makes a documented promise true. On top of that, the firmware
has no input path at all: no touch driver (`firmware/drivers/src/` is `hal.rs`,
`lib.rs`, `mode_map.rs`), and the `INPUT_PROBE` milestone reports the EBC sequence
rather than an input device (`firmware/kernel/src/main.rs:322-328`) — a name that will
mislead the next reader. The controller driver needs the part (`Q-006`), but the event
queue, the dispatcher and the milestone's honesty do not.

### 5 — Close the gate's holes, then build the network and the decoder (G-01…G-07, gaps #15, #26)

The gate is the project's own honesty mechanism, and it currently has seven holes that
let it report success while its strongest assertions are inert: the real-blob waveform
test **skips itself** when the git-ignored artefact is absent (G-02); `texet-remote-render`
is `no_std` but missing from the portability list, so a `std` creep would go unseen
(G-01) — it has, in fact, never been built for the target, which the absence of any
`libtexet_remote_render` artifact under `target/armv7a-none-eabihf/` confirms; the
EPUB golden has no SHA-256 sidecar and lives outside the shared corpus (G-03); the
licence register is never checked for currency (G-04); the kernel is built but never
tested and has zero `#[test]` functions (G-05); `skip()` lets the gate print **ALL
CHECKS PASSED** with the QEMU smoke and both companion stages unrun (G-06); and the
"no listening socket" rule is not checked in `firmware/` — the product itself (G-07).
These are cheap — most are one-line changes — and they protect everything else. After
them, the two large device-independent subsystems: a **TCP/IP stack** (`smoltcp` is
`no_std`, `NetworkDevice` is the seam it plugs into, and the entire remote-rendering
transport above it is already built and byte-identical in round trip — the manifest does
not even have a `smoltcp` line yet, so this is an unmade decision) and a **media
decoder** (`crates/media-core` has the `DecoderBackend` trait and a mock and nothing
else, while the factory kernel carries a JPEG2000 codec with an EBCOT path — the panel
path literally speaks JP2K). Both are what turn "a document reader" into "a device",
and both are honestly reachable without silicon.

---

## 5. The audit's own limits, and one thing the reader must know

### 5a. Concurrency — the tree changed *while this audit was running*

This matters for reading every row above, so it is stated first. The working tree was
**actively being modified** by a concurrent pass throughout this audit:

| Time (2026-11-05) | What changed |
|---|---|
| 04:10–04:12 | `crates/eink-raster/src/font.rs`, `font_table.rs`, `tools/gen-font.py` — the face was replaced with a DejaVu Sans Mono subset ("Texet Mono", 308 glyphs, Cyrillic `0x400..0x45F`) |
| 04:12–04:14 | All nine golden frames re-blessed; `tests/golden/russian-scale1.pgm` + sidecar added; `golden_corpus.rs` extended with `golden_russian()` |
| 04:14 | `docs/THIRD-PARTY-LICENSES.md` gained §1b (the bitmap face); `docs/research/FONT-AND-GOLDEN.md` rewritten; `docs/KNOWN-LIMITATIONS.md` §1, §4, §5, §6, §8 corrected; `docs/MISSION-STATE.md` bullet corrected; `research/EVIDENCE-INDEX.md` gained `E-153` |
| 04:14–04:15 | `apps/desktop-companion/src-tauri/src/lib.rs` — the preview measurer's **fixed-advance bug fixed** to use the rasteriser's per-glyph advances; `crates/text-layout/src/settings.rs` adjusted for the new 15 px cell |
| 04:25–04:28 | **In flight, uncommitted:** `crates/document-formats/src/lib.rs` gained a `Format::Png` variant, `Format::ALL`, `Format::from_name` (a single source of truth), `Format::extension`, `Format::is_reflowable` and a new `parse_model()` entry point; `apps/simulator-cli/src/main.rs` switched to `Format::from_name` and gained a `--search` flag; `apps/desktop-companion/src-tauri/src/lib.rs` switched to `parse_model` and `Format::from_name`. **This closes gaps #5, #6, #7 and #8 on the Rust side** — the TypeScript `formatOf` (`apps/desktop-companion/src/App.svelte:35-38`) was still un-updated at 04:28, so a `.csv` picked in the companion's *frontend* still would not have reached the CSV parser |
| 04:23–04:24 | The whole batch was **committed**: `5e50ba8` ("fix: the capture collector no longer loses the window") and `627ba79` ("feat: the reader can read Russian"), the latter carrying the face, the nine re-blessed goldens, `tests/golden/russian-scale1.pgm`, the licence entry, the `KNOWN-LIMITATIONS` corrections and the companion measurer fix. HEAD moved `5fd2fc1 → 627ba79`; the tree is now clean apart from this report |

Three consequences for this report:

1. **The font gaps I originally found are closed in the working tree.** The face now
   covers Cyrillic, the licence is recorded, the generator verifies the TTF's SHA-256
   before writing, and a Russian page is pinned as pixels. What survives is only the
   *scalability* of that face (gap #1) and the absence of shaping (gap #2). The
   corresponding roadmap row (`docs/ROADMAP.md:93`) is now behind the code.
2. **Six of the fifteen documentation disagreements in §3a were fixed during the audit**
   (see §3d). The nine that remain were checked against the tree **after** those fixes.
3. **The font work is now committed** — as `627ba79`, together with the six
   `docs/KNOWN-LIMITATIONS.md` corrections, the licence entry, the `russian` golden and
   the companion measurer fix. It is *not* pushed to `origin/main` (the branch is 101
   commits ahead), so a gap that is "closed" only in an unpushed tree is not closed for
   the next person who clones the repository.

A second agent was also writing this same file (`research/audit/SOFTWARE-GAP-AUDIT.md`)
during the audit. Its §1 gap table, its §2 milestone verification and its §3
disagreements were read, checked against the code, and **carried forward** into this
report rather than discarded; this version adds the gaps and disagreements it did not
have (D-02, D-03, D-06, D-08, D-09, D-12, D-13, D-14, D-15, G-07, and gaps #7, #12,
#20, #21, #22, #23, #24, #28), and updates its now-closed font findings.

### 5b. What this audit did **not** do

* **No hardware action is proposed.** The device sessions, the UART console, the logic
  analyser, the NAND dump and the panel-timing measurement are out of scope by
  instruction; they appear only to mark where a software item *ends*.
* **The physical half of the ghosting model** (the per-phase effect on the glass) and the
  panel's **absolute** refresh timings genuinely cannot be closed without the device.
  They are excluded from §4's ranking for that reason.
* **`scripts/gate.sh` was not run** (slow, and explicitly forbidden). Every "the gate
  runs it" statement is a reading of `scripts/gate.sh:70-127`,
  `scripts/check-firmware-portability.sh` and `scripts/check-mission-rules.sh` — not an
  execution.
* **The test suite was not executed.** Test *counts* are `#[test]`-attribute counts (279),
  an upper bound on what `cargo test` reports and not the same figure. The project's own
  documents disagree with each other on that number three ways (D-10), which is itself
  the finding.
* **`crates/platform-rk29`'s real-blob test was not run**, because the blob is
  git-ignored and absent (G-02). Its presence and its skip behaviour were read from
  `research/eink/artifacts/README.md` and the test's own skip logic, not observed.
* **No claim rests on a document that was not also checked against the code.** Where a
  doc claim was checked and **held**, it is in §2's table or in §3b's U-07 control row —
  the disagreement list is a list of what does not match, not of everything that is
  wrong.
* **The empty firmware directories** (`firmware/arch-armv7`, `firmware/boot`,
  `firmware/linker`, `firmware/targets`, `firmware/platform-a13` — gap #34) are untracked
  and empty. Whether they are abandoned scaffolding or intended future structure could
  not be determined from the tree; `docs/ROADMAP.md:43` ("per-target cargo config")
  suggests the latter for at least one of them.

---

*Audit performed read-only against `main` @ `627ba79`, with two commits (`5e50ba8`,
`627ba79`) landing during it. The only file this audit wrote is this one —
`research/audit/SOFTWARE-GAP-AUDIT.md`. Nothing was committed by this audit.*
