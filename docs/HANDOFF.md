# HANDOFF — teXet TB-176FL bare-metal firmware project

**For:** an AI model picking this project up in a different application, with no
prior context.
**Written:** 2026-10-31 · **updated 2026-11-12** (the simulator's own numbers
are being harvested from the book in **one session**: the rail's voltage, the
refresh's real duration and the glass's residual image — see
`docs/flashing/DEVICE-SESSION.md`, which is the runbook for that session, and
§7b for where the project stands right now. **The factory's own image is on
the board since 2026-11-12**, and the write and its approval are the agent's
— see §7b's correction of the evening and `docs/MISSION-STATE.md` §102).
**Repository:** `/Volumes/Netac_SSD/ai-workstation/Projects/texet-tb176fl`
(external Netac SSD, macOS host; git repo, branch `main`, tag `v0.1.0`).

Read this file first, then `docs/MISSION-002-BRIEF.md`, then
`docs/MISSION-STATE.md`. Nothing else is required to start.

---

## 0. Read this first

This project has one rule that matters more than anything else:

> **A hardware claim is only a fact if the factory firmware, the code, or a
> cited source says so. Everything else is labelled.**

The whole project is organised around that. Most of the interesting work is
*not* writing code — it is deciding what is actually known and refusing to
guess. If you take one thing from this handoff, take that.

Two specific traps this project has already fallen into once:

1. The device was **assumed** to be an Allwinner A13. It is not. It is a
   Rockchip RK29xx part. If you see "A13" or "sun5i" or "FEL" anywhere in
   this project, it is either a red herring or a PocketBook reference.
2. The factory image contains **two** configuration documents that disagree.
   Reading only one produces confident, wrong answers. The first mission got
   this wrong and it was caught in review.

---

## 1. What the project is

A from-scratch **bare-metal operating environment for the teXet TB-176FL**
E-Ink e-reader, written in Rust 2024 for ARMv7-A.

The point is not "an Android skin". It is a computing environment designed
around the physics of electronic paper: partial refresh, residual images
(ghosting), waveform cost, a slow 600×800 greyscale panel, one weak core.

It also aims to become a **reusable** E-Ink platform rather than a one-device
fork — different ARM SoCs, different panels, an independent compositor, a
light document engine, remote rendering. The teXet is the first target.

There is also a **desktop companion** (Tauri v2 + Svelte 5) — an engineering
console, never the product UI. The firmware has its own native Rust
compositor.

---

## 2. The device, as currently known

Confidence vocabulary: `VERIFIED` (factory image / code / reproducible
experiment) · `CORROBORATED` (several independent public sources, not the
device) · `INFERRED` (reasoned from indirect evidence) · `HYPOTHESIS` ·
`UNKNOWN` · `BLOCKED_HARDWARE` · `REJECTED`.

| Property | Value | Confidence |
|---|---|---|
| SoC | **Rockchip RK2906** (`APSB284`, date code `1347`) | `VERIFIED` — chip top mark, teardown photo |
| Board | PCB `IDIG P020 -V1.1`, built 2013-09-16, UL `E353925` | `VERIFIED` — silkscreen |
| CPU | Single ARM **Cortex-A8** core (ARMv7-A, VFPv3 + NEON) | `VERIFIED` (SDK defconfig) |
| DRAM | **256 MiB** DDR3 (128-bit) — part **WINS `VP5TQ2G1635FFP-F9`** (2 Gbit, 96-ball FBGA), @ `0x60000000` | `VERIFIED` (marking) / `CORROBORATED` (Rockchip DDR list) |
| Storage | NAND-style MTD; **physical part = Micron 4 GB x8 MLC TSOP-48** (mark `29F32G08CBACA`) | `VERIFIED` (marking) |
| Wi-Fi | **Realtek RTL8188EUS** (USB 2.0, 802.11n 1×1) on a daughterboard | `VERIFIED` — chip top mark |
| Debug port | **4 gold pads `TX` / `RX` / `3.3V` / `GND`** — a 3.3 V serial console | `VERIFIED` — teardown photo |
| Console | `ttyS1`, 115200 8N1 — the pads above | `VERIFIED` |
| Factory OS | Android, Linux 2.6.32.27 | `VERIFIED` |
| Panel interface | `/dev/graphics/fb0` + `requestEpdMode(int)` ioctl | `VERIFIED` |
| Frontlight | `/sys/class/leds/lcd-backlight/brightness` | `VERIFIED` |
| Panel controller / registers / waveform / modes | — | `UNKNOWN` (the controller is on the panel module) |
| RK2906 peripheral base addresses | — | `UNKNOWN` (the known map is RK2918-tree values — different die) |

**Our firmware has never run on the physical device.** The device itself has now
been inspected: it was disassembled by the owner, and the teardown photographs
settled the SoC, the NAND, the DRAM size, the Wi-Fi part and the board identity
(`research/device/TEARDOWN-EVIDENCE.md`). It also answers on the LAN at
`192.168.1.6` but exposes **no TCP service and no ADB**, so nothing of ours has
been deployed to it. No document in the repository claims otherwise, and you must
not introduce such a claim. The firmware crates keep an empty third-party
dependency graph and the `rk2918` board package is compile-only and off by
default, precisely so that no unverified MMIO address is ever written.

---

## 3. The two configuration documents (the key subtlety)

The factory image `research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img`
(sha256 `1804e8b441945b903fc1889c8f8076f98cf1f247647746cf773b7976b884665c`,
162 494 052 bytes) contains **two** independent configuration blocks that
disagree:

| Document | Offset | Key contents |
|---|---|---|
| `PARMw` parameter block | `0x57640` | `MACHINE_MODEL: rk29sdk`, `MACHINE: 2929`, `MACHINE_ID: 007`, `ATAG: 0x60000800`, `KERNEL_IMG: 0x60408000`, `WAV_ADDR: 0x6be00000`, `COMBINATION_KEY: 0,6,A,1,0`, kernel cmdline with the `mtdparts` table |
| `RKAF` package descriptor | `0x2ae40` | header `rk29sdk`/`007`/`RK29SDK`; `MACHINE_INFO` (`machine_model=rk2818sdk`, `machine_id=1616`); `RAM` (`base_addr=0x60000000`, **`size=128`**, `atag_addr=0x60000800`, `krnl_addr=0x60008000`); `PARTITIONS` (`mtd_id=rk28xxnand`, a second partition table); loader `../tools/RK29xxLoader(L)_V2.37.bin` |

Consequences that are already documented and must not be re-litigated:

* **Chip id.** The `BOOTf` loader header (at `0x66`) carries
  `emSupportChip = 0x50` = `RK29_DEVICE` in `rkdeveloptool`'s
  `ENUM_RKDEVICE_TYPE`. That is the **family**, with no sub-chip selector.
  `MACHINE: 2929` is a *machine id*, not a part number. RK2818 and RK2918 are
  the same silicon under two names, which is why the SDK template says
  `rk2818sdk`. → **RK29xx is `VERIFIED`; RK2918 is `INFERRED`.**
* **`WAV_ADDR = 0x6be00000` — RESOLVED 2026-10-31:** it is the EBC waveform
  buffer (the kernel's `"ebc buf"` platform resource, 1 MiB), populated by
  the bootloader from NAND. The "62 MiB past DRAM" contradiction came from
  the RKAF template's 128 MiB figure — see `research/rk29-reference/
  RK2918-MEMORY-MAP.md`. `VERIFIED`.
* **Two partition tables.** The `PARMw` one is the *running* layout (it is in
  the kernel command line). The `RKAF` one is the *SDK template* the
  Rockchip upgrade tool uses when writing the package.
* **`mtd_id=rk28xxnand` vs `mtdparts=rk29xxnand`** — driver-family names, not
  physical parts. The physical NAND stays `UNKNOWN`.

Full write-up: `research/rk29-reference/P0-FACTORY-EVIDENCE.md`.

---

## 4. What exists today

### Code (19 crates + kernel + 5 host apps)

```
crates/common/          geometry, 4-bit grey
crates/eink-core/       framebuffer, dirty regions, refresh scheduler
crates/eink-compositor/ compositor + the PanelBackend seam
crates/eink-simulator/  host panel with an explicitly artificial ghosting model
crates/eink-raster/     shared bitmap font + page->framebuffer + PGM encoder
crates/document-core/   DocumentIR (reflowable) + FixedDocument (fixed layout)
crates/document-formats/ TXT / Markdown / JSON / CSV / EPUB / FB2 / DOCX / PNG parsers
crates/text-layout/     line breaking, pagination, TextMeasurer seam
crates/diagnostics/     boot milestone protocol (allocation-free)
crates/media-core/      media pipeline API (hardware/software/mock backends)
crates/network-core/    device trait, loopback, capability tiling
crates/streaming-protocol/ remote-render wire format
crates/remote-render/   the tile sender and the receiver that assembles them
crates/platform-rk29/   the verified-only RK29 HAL, the EBC driver, the waveform codec
crates/ui-model/        the device's twelve screens and their layout
crates/ui-render/       draws the interface into a frame
crates/reader-state/    position, bookmarks, history — bounded, no dependency
crates/ram-fs/          the bounded, RAM-backed file store the books come from
crates/reader-app/      the reader: the shelf, opening a book, paging, find, drawing
firmware/drivers/       Rk29Panel — the real E-Ink register writes
firmware/kernel/        bare-metal ARMv7 kernel (its own cargo workspace)
apps/simulator-cli/     tb176fl-sim: host reader + simulator
apps/eink-bench/        the E-Ink benchmark suite
apps/ui-layout-dump/    the interface's layout, as the companion's mock
apps/desktop-companion/ Tauri v2 + Svelte 5 engineering console
apps/calibration-plan/  the E-Ink calibration pattern's plan, as JSON
tools/firmware-extract/ RKFW/RKAF extractor (never executes what it extracts)
tools/{stream-bench,media-bench}/ reproducible benchmarks
```

### Documentation (the tree's `docs/` and `research/` — the numbers drift, so read the files)

`README.md` · `docs/architecture/{OVERVIEW,SYSTEM-DESIGN,MODULE-BOUNDARIES}.md`
· `docs/adr/0001..0010` · `docs/hardware/*` · `docs/research/*`
· `docs/development/{BUILD,TESTING,HARDWARE-BRINGUP,TOOLCHAIN}.md`
· `docs/flashing/{FACTORY-FLASHING-RESEARCH,RECOVERY-PLAN}.md`
· `docs/{ROADMAP,KNOWN-LIMITATIONS,DECISIONS-REQUIRED,LICENSE-DECISION,THIRD-PARTY-LICENSES,MISSION-STATE}.md`
· `docs/audit/AUDIT-001.md` · `docs/reports/MISSION-REPORT-001.md`
· `research/EVIDENCE-INDEX.md` · `research/{hardware,boot,eink,media,browser,network,goose,references,rk29-reference}/`

The **factory kernel** (the board's own Linux, recovered from the update
package) is the single richest source of board facts: the symbol table, the
peripheral map, the NAND driver's tables and the waveform container all come
from it. Re-derive it with
`tools/kernel-recover/recover_factory_kernel.py` (self-validating, 0.6 s over
the 162 MB package) and read `research/kernel/FACTORY-KERNEL-RECOVERY.md`.

The **Rockchip USB loader** (in the same package's BOOT section, RC4-encrypted)
carries the **per-vendor NAND chip driver** — the layer the kernel does not
expose — and therefore the controller's **command set**. Decrypt it with
`tools/kernel-recover/recover_loader.py` (self-validating, 0.24 s) and read
`research/kernel/LOADER-NAND-RECOVERY.md`.

The **board's own configuration** is in the same kernel: the RK29 SDK has no
device tree, so every I2C client, GPIO and power rail is compiled into the
board file. Read it with `tools/kernel-recover/recover_board_config.py`
(self-validating, no third-party dependency) and
`research/kernel/BOARD-CONFIG.md`; the same facts are in code in
`crates/platform-rk29/src/board.rs`.

The **E-Ink driver is in the kernel too**, and comparing it with the
project's own model produced a **22-item work list** (`C-1`…`C-22`):
registers our map does not have (`0x00`, the scan block `0x0C…0x1C`, the
DSP RAM window), values that differ (`0x2C`, `0x38`, `0x08`), and an order
that differs. Read `research/eink/EBC-FACTORY-DRIVER.md` before touching
`crates/platform-rk29/src/{ebc,regs,mode}.rs` — it is the specification for
that work, and the factory side of every item is cited to a file offset.

### Verified state

| Gate | Result |
|---|---|
| `cargo build --workspace` | clean |
| `cargo test --workspace` | **0 failed** — the exact count moves with the tree |
| `cargo clippy --workspace --all-targets` | **0 warnings, 0 errors** |
| `cargo fmt --all --check` | clean |
| `scripts/check-firmware-portability.sh` | **PASS** (all firmware crates + kernel build `no_std` for ARMv7-A) |
| `scripts/run-qemu-smoke.sh` | **PASS** (12/12 boot milestones in order, `TB176FL_BOOT_OK`) |
| `pnpm build` + `cargo check -p desktop-companion` | both pass |
| `scripts/check-mission-rules.sh` | **PASS** (the mission's own safety rules are machine-checked) |

The kernel boots under QEMU's **`realview-pb-a8`** (ARM Cortex-A8 — the same
core family as the RK2918's), on the PL011 UART at `0x10009000`, and emits
this trace:

```
vbar=0x00000000 cpacr=0x00f00000 sctlr=0x00c50078 fpexc=0x40000000
panel: 14 writes seq=factory offs=04,20,2c,30,34,38,40,44,48,4c,08,24,28,50
panel: geometry=600x800 words=120000 irq=0x00000010 img=ok
[00] BOOT_ENTER qemu:realview-pb-a8
[01] STACK_READY sp=__stack_top
[02] BSS_READY bss+data=ok
[03] EXCEPTIONS_READY vectors=16,vbar=set
[04] MMIO_READY uart=ok
[05] TIMER_READY pending
[06] MEMORY_READY no-heap
[07] STORAGE_PROBE skipped
[08] DISPLAY_PROBE skipped
[09] INPUT_PROBE skipped
[10] NETWORK_PROBE skipped
[11] UI_READY boot-complete
TB176FL_BOOT_OK
```

### The host side, as it stands (2026-11-10)

Two facts a newcomer needs, because they are not visible from the code and
they decide what the preview is worth:

1. **The companion keeps ONE panel for the whole session**
   (`apps/desktop-companion/src-tauri/src/lib.rs`, `SessionPanel`). The
   simulated panel *is* the glass: it keeps what the last refresh left, ghost
   included, and the next refresh is planned against what the driver last
   wrote. So the console shows **two** pictures — the **glass** and the
   **target** — and the difference between them is the ghost. (Before this,
   a fresh panel was built per call, so the preview could not ghost at all.)
2. **A refresh's cost in memory is the device's own** (`E-283`): one byte of
   drive codes per source word, **per phase** — **6 960 000 B** for a 54-phase
   GC16 refresh at the panel's 120 000 words, **1 680 000 B** for the fast
   monochrome pass's ten phases, plus the source window and the lane array.
   The arithmetic lives in `texet_platform_rk29::ebc::refresh_footprint_bytes`,
   which the **kernel** takes its refusal threshold from, so the console and
   the kernel cannot disagree. The cost does **not** shrink for a smaller
   region: the driver always stages the whole page.

The simulator's residue curve is still a **calibration**, not a measurement
(`docs/KNOWN-LIMITATIONS.md` §4): the *shape* comes from the board's own
waveform tables (`E-280`…`E-282`), the absolute values do not.

3. **A captured console log is read back.** The companion's **CONSOLE**
   view takes a capture (pasted, or one of the captures on this machine)
   and says **where the boot stopped** — the first of the twelve milestones
   the log does not show — and **what the panel did**. The reading rules
   live in `texet-diagnostics` (`console.rs`), next to the protocol that
   wrote the log, so the console and the kernel cannot disagree about the
   format; the sentinel itself is one string, in that crate, for the same
   reason. The captures are the device's own data and are **not** in the
   repository (`research/device/uart/` is git-ignored).
4. **The board now says how much of the picture it moved**
   (`E-284`). The eighth image prints `panel: moved=480000/480000`: a pixel
   the board's own table leaves alone keeps its tone, so a refresh that moved
   few pixels *drew* few pixels — and the fourth write failed **in silence**
   because nothing said so. The QEMU smoke test asserts the number on the
   **booted** kernel, so a regression in the lane array stops the gate rather
   than the board. Measured from the **staged bytes** with this board's own
   container: the old zero array moves **0 of 4** black pixels, the opposite
   extreme moves **4 of 4**.
5. **The EBC's register map is one table, and the console shows it**
   (`E-289`). `crates/platform-rk29/src/regs.rs` carries `REGISTERS` — 18
   rows whose `offset` **is** the constant, so the addresses the console
   shows are the firmware's own. Each row says what the register is, when the
   **factory** writes it (bring-up, power-up, per frame — or never, for the
   border), and where the claim comes from. The **"ours" column is the
   driver's own recording** (`tests/golden/panel-sequence.txt`, written by the
   driver through the recording HAL and checked by the gate), not a
   hand-written list; a test in `firmware/drivers` ties the map to the real
   driver. The console **does not link `firmware/drivers`** — that crate is
   GPLv3 and the companion is `Apache-2.0 OR MIT`, so it reads the pinned
   recording instead.
6. **A prepared image carries a stamp, and the console shows what is ready to
   write** (`E-290`). The image the owner writes is **one-shot**, and the file
   alone does not say what it is: the probe image and the panel image differ by
   one compile-time constant, and the SHA-256 changes with the build path
   (`E-271`), so the approved image is the archived **file**, not the recipe.
   So the build leaves a **stamp** next to the image (`scripts/board-image-stamp.py`):
   the variant, the VCOM it programs **and whether that voltage was
   measured**, the source it was built from, and the hashes of the files it
   describes — and `verify` re-hashes the files, so a stale stamp is caught
   before a write. The **write's preflight** reads the stamp and stops when it
   does not describe the file about to be written. The project's index of the
   prepared images is `research/device/prepared-images.json` — built out of the
   stamps, never hand-copied — and the **gate** checks it, including the
   kernel's own rule: a panel image may not carry an unmeasured voltage. The
   console's **IMAGES** view shows it all, the number the decision stands on
   included.

---

## 5. How the project is organised

The seam that makes it work: **the E-Ink compositor is hardware-independent
and talks to the panel through a `PanelBackend` trait.** The host simulator
and the future real controller driver are interchangeable, so the UI, the
document renderer and the streaming client can be developed and tested long
before the device exists. The same pattern is planned one layer down, for the
SoC itself (`crates/platform-rk29/` with a simulation backend).

Ten ADRs in `docs/adr/` record the load-bearing decisions and the rejected
alternatives. Read them before changing architecture:

* bare-metal Rust 2024 as the product runtime;
* the `PanelBackend` seam;
* two document models (reflowable IR + fixed layout) rather than one universal IR;
* media API separated from decoder backends;
* boot diagnostics that never allocate;
* Tauri/Svelte is a desktop companion only;
* QEMU `realview-pb-a8` as the verification target;
* Goose isolated as an experiment — Rust remains the kernel language;
* **no fabricated RK2918 MMIO addresses** — compile-only until verified;
* Buildroot is a diagnostic environment, not the product.

---

## 6. Operating rules — follow these

1. **Evidence or it is not a fact.** Every claim carries a source (file path +
   offset, commit SHA + path, or URL) and a confidence level. Use the
   vocabulary in `research/EVIDENCE-INDEX.md`. If you cannot verify it, say
   `UNKNOWN`; a gap is a legitimate result.
2. **Never fabricate a register address.** An address that is not verified does
   not appear in code. If P0/P1 do not close an address, it stays absent.
3. **Never modify the original firmware image.** Everything derived comes
   through `tools/firmware-extract/extract_firmware.py` — extend *that* when
   the reconstruction needs new fields.
4. **No GPL code in the kernel.** The RK2918 kernel tree and the onyx study are
   GPL: study them, do not copy them. Record the clean-room reasoning.
5. **The firmware crates keep an empty third-party dependency graph.**
   `scripts/check-firmware-portability.sh` enforces it — keep it green.
6. **No commits without the owner's explicit permission.** Leave the tree
   uncommitted and say so in the report, listing the changed files. (The
   owner's standing rule, set 2026-10-30.)
7. **Untrusted input is bounded.** Every parser, the streaming protocol and
   the media pipeline enforce explicit size and nesting limits.
8. **Document every change**: what was done, what was measured, what remains
   open.
9. **Do not change other people's projects.** The reference projects are
   read-only.

---

## 7. Environment notes and traps

Things that cost real time and will cost you time again:

* **The vendor archive is RAR5 with methods `m3:22`/`m3:17`.** p7zip 17.05
  and 7-Zip 26.05 both refuse and silently produce **zero-byte files**.
  Use `unar` (`brew install unar`). Always check file sizes after extraction —
  the SHA-256 of every empty file is `e3b0c442...`.
* **QEMU's ARM ELF loader does not set SP.** It jumps to the entry point and
  leaves the stack pointer unset, so a Rust prologue runs on garbage. The
  kernel therefore sets SP in an **assembly trampoline**
  (`global_asm!`), because a Rust function prologue uses the stack first.
* **Three ARMv7-A boot-path requirements, each of which hangs the kernel
  silently** (found 2026-11-04, `research/kernel/ARMV7-BOOT-PATH.md`):
  the exception vector table holds **branch instructions**, not handler
  addresses (the CPU executes what it finds at `VBAR+offset`); **`VBAR` must
  be written**; and the A-profile FPU needs **`FPEXC.EN`** (bit 30 of
  `c15, c10, 0`) as well as `CPACR` — with the access granted but the FP
  system off, the core does not decode float instructions at all and every
  one of them is an undefined instruction. In A/R profile `SCTLR` bit 13 is
  `V` (high vectors), **not** `EEVO`.
* **Do not use QEMU's `versatileab` machine** for ARMv7 code: its ARM926EJ-S
  is ARMv5TEJ and cannot execute `movw`/`movt` — the kernel dies with an
  Undefined instruction that is hard to diagnose without `-d in_asm`.
  Use `-M realview-pb-a8`.
* **The factory adds the frame-start flag to the EBC's image address, it
  does not OR it in** (`add r1, r1, #0xA0000000`). So the address's two
  high bits must be clear, and the board's `win1 buf` window (`0x6BF00000`,
  bit 29 set) **cannot** be the EBC's image address — the addition carries
  out of bit 31. The EBC reads from the driver's own DSP buffer, in the low
  memory.
* **A PL011 UART comes out of reset disabled** and silently discards writes.
  It must be initialised (`ICR`, `IBRD`, `FBRD`, `LCRH`, `CR`).
* `armv7a-none-eabihf` and `armv7a-none-eabi` targets are installed;
  `rustc 1.100.0` is pinned in `rust-toolchain.toml`. Always let rustup pick
  the pinned toolchain rather than relying on the host default.
* The **firmware kernel is its own cargo workspace** (`firmware/kernel/`), so
  `cargo build --workspace` at the root must not try to link an ARM kernel
  into a host object.
* **The book's recovery adbd needs a *power cycle*, not a cable replug.**
  It lives ~10-20 s, then the transport dies with `read failed` while the USB
  gadget stays enumerated - so "present on USB" is not "usable", and
  `adb kill-server`/`adb reconnect`/a fresh adb server do **not** bring it
  back (measured 2026-11-04 06:12). A **USB 2.0 hub breaks the handshake**
  entirely: plug the book directly into the Mac.
* **There is a second, better USB mode: Rockchip LOADER (VID `0x2207`).**
  Power off, hold "enter main menu", plug micro-USB - the board then speaks
  the protocol `rkflashtool` understands, so chip version, NAND geometry, the
  parameter block and any partition can be read with no short window and no
  root. `scripts/rkflashtool-nand-hunt.py` does exactly that, read-only.
* **The vendor's CRC-32 is not CRC-32/MPEG-2.** The polynomial literal in the
  factory kernel reads `b7 0d c1 04` = `0x04C10DB7`, with init 0 and no final
  inversion. Reading those bytes as `0x04C11DB7` is an easy slip - and the
  real waveform blob catches it (`tools/kernel-recover/verify_crc_emulation.py`
  compares the Python implementation with the *emulated kernel code*).
* **macOS refuses `pip install` without `--break-system-packages`** (PEP 668),
  and `capstone`/`unicorn` are needed for the disassembly and emulation
  harnesses in `tools/kernel-recover/`.
* MCP servers available in the original session: `rea` (reverse engineering),
  `lsp` (rust-glancer), `exa` (web search). If your app has no such tools,
  the repository is self-sufficient: everything needed is on disk.

---

## 7a. The physical session, in one page

`research/device/BRING-UP-RUNBOOK.md` is the runbook for the hardware
bring-up: the two USB routes (Rockchip LOADER and the recovery adbd), the
exact timings, what the collectors do on their own, how to read the result,
and the failure modes we have already paid for. Everything is read-only.

**`docs/flashing/DEVICE-SESSION.md` is the newer one** — the runbook for a
*single* visit that takes everything the simulator needs out of the book: the
power cycle, the write, the capture, the rail and the owner's multimeter, the
panel image and the durations, and the glass's residual image. The owner's
hands are needed for exactly two of those steps.

## 7b. Where the project stands (2026-11-11)

The book is at the owner's desk, and the last session ended with **the book
hung**: the loader hand-over died in the factory's own SRAM reset routine
(code written for the factory kernel, which runs **with** an MMU; ours runs
without one), the board stopped enumerating, and the CPU is sitting in
`EXCEPTION_HALT`. **One power cycle brings it back** — the recipe is in
`docs/flashing/RECOVERY-PLAN.md` and in the session runbook.

What is in the flash right now is the **eighth image** (the factory's own
enable edge for the VCOM rail), and it is safe: it boots, it prints its trace,
it drives nothing on the panel. The **tenth image** is built and waiting in
`~/backups/2026-11-11-board10-clock-probe/` (sha256 `4bbdeb92…2265`, 768
sectors, the **probe** variant — the glass is not touched): the ninth
image's I²C pull-up, the kernel's **own clock**, the refresh's **measured
duration**, the patched SRAM stub and the I-cache invalidate before the
hand-over jump.

The simulator's three missing numbers — the **rail's voltage** (the owner's
multimeter), the **refresh's real duration** (measured on the board by the
kernel's own clock, once the rail is up) and the **glass's residual image**
(a photo) — are all on that session's list. Everything else the simulator
needs is already in the tree.

**⇒ the clock is built and wired in** (`research/boot/CLOCK.md`, `E-295`):
the board's timer 3, measured against the console's bit rate, and the delays
go through it — the ~208× spin defect is gone from the code. The refresh's
duration is now measured on the board, between the `GO` word and the
frame-done bit, and the simulator's cost model takes a **measured** price per
phase when one exists (and says "a placeholder" when it does not).

**⇒ the ghosting photo no longer waits for anything.** The differential
drive is implemented (`E-298`): the driver carries the page's **previous
tone**, because the board's own tables are indexed by (target grey, the tone
the pixel is in now) and the balance cancels out on the diagonal — a pixel
already at its target is **not moved** (`E-281`, `E-282`). On this board a
partial refresh differs from a full one in exactly one thing: the full mode
and the partial mode share their DSP word and their waveform table, so the
**only** difference is what the driver carries.

The **panel image now drives five frames** — the reader's page and the
calibration pattern's **four stages** — and three of them leave the glass in
the state their **own** photograph needs. The board says it in numbers:
`moved=480000/480000` for a full refresh, **`moved=26600/480000`** for the
fast monochrome one (only the black and white patches — a two-level
waveform moves nothing else) and **`moved=112000/480000`** for the
differential one (only the residual ladder; the clean ladder was not moved).

⇒ **one visit, three photographs** (`E-299`): the fast monochrome pass's
residue, the full refresh's and the partial one's. The partial stage is
driven **last** — the glass keeps its state, so a photograph taken late
still measures the number worth the most. The experiment waits 120 s between
the stages so the camera has a window, and the console says so.

⇒ **the plan is machine-readable** (`cargo run -p calibration-plan`): the
geometry, the tones, the reference patches and the measurements as JSON, so
the photograph is read against the same numbers the device drew. The reading
itself is `scripts/residue-from-photo.py`, checked against a **synthetic**
photograph with a known residue before it is trusted with a real one.

⇒ **and the extra stages cost no memory.** The per-refresh allocations are
gone — the lane array and the history are the run's own buffers — so the
peak heap after the whole experiment fell by **1.9 MB** and the free heap
rose to 3.1 MB. That is what made the extra stages free
(`research/simulator/RESIDUAL-EXPERIMENT.md`).

**⇒ where the factory's VCOM lives, and where it does not — the offline
search is closed (`E-297`).** The OEM's own user-space VCOM library,
`libxrz.so`, **is** in the factory image (6144 B at offset `0x2F73A40`) — and
it carries **no millivolts**: it opens `/dev/io_enc` and does
`ioctl(fd, 234, 2)` / `ioctl(fd, 234, 1)`, a **binary** GPIO preset. So the
ioctl is **`0xEA`** (not `0xEB`), its state is 1 or 2, and the five
`vcom_voltalgeN` names are GPIO labels on three pins — **not** five voltage
levels. The value is **not** in the kernel (it comes from the USB host),
**not** in the ioctl, **not** in the reader apps, **not** in the PC updater
and **not** in the container (`E-296`). It survives in exactly three
hardware places: the **TPS65185's held registers** (the chip remembers what
it was told), the **panel module's own flash** (per-lot), and the **rail
under the meter**. So the meter is the only way, and the chip's own
registers are the best hint before it.

⇒ **the whole chain is one visit away**, and every number still missing is
`BLOCKED_HARDWARE` — a fact about the hardware, not about the project.

⇒ **and the device and its model now plan the same refresh (`E-300`).** The
QEMU boot said `phases=57` beside a drive that staged `54ph`: the **plan**
was built for 20 °C and the **drive** in the same boot read the band for
22 °C — two literals in one file. The band decides how many phases a refresh
runs, so the plan sized the drive-code buffer for one band while the driver
staged the table of another (the order was lucky, not safe). Now there is
**one** number — `NOMINAL_PANEL_TEMPERATURE_C` = 22 °C — and the kernel plans
*and* drives with it while the simulator's `NOMINAL_TEMPERATURE_C` **is**
it. The kernel's own test compares the plan it builds with the model's
`reference_phases`, so they cannot drift apart again. The panel's **real**
temperature is still `UNKNOWN`: 22 °C is the project's nominal, not a
measurement.

⇒ **and the driver had a third temperature — the one that chose the table.**
The driver's temperature is a **default of 20 °C** that nobody set (the
kernel never called `set_temperature`), and it is the number that selects
the waveform *record* the panel is driven with. On the board the plan would
have named the 22 °C band while the driver read the 20 °C one — 57 phases
against 54 — and staged the first 54 phases of it; nothing would have
refused, and the panel would have been driven with a waveform the plan never
described. The temperature is now an **argument**, and the driver **refuses**
a table that does not match the plan (`firmware/drivers/tests/panel_refresh.rs`,
`the_driver_reads_the_band_the_plan_names`, against this board's own
container).

⇒ **and the measured numbers have one home.** The record is
`research/simulator/panel-measurements.json` — the value, the date, the
artefact and its SHA-256 — and `scripts/check-panel-measurements.py` (in the
gate) checks the Rust constants against it, so a number and its provenance
cannot drift apart. The gate also runs the photograph reader's own test
against a **synthetic** photograph with a known residue.

⇒ **and the book's way back is shorter than it was.** The eighth image died
*inside* the factory's SRAM stub — but only **after** it had written the
loader's boot mode (`GRF + 0xDC = 6`, "boot from USB") and the boot reason
(`0x1888AAFF`), both in the always-on domain (`E-302`). **⇒ after the
owner's power cycle, try `rkflashtool v` FIRST and the console second**: the
board may come up in the loader by itself. With the **battery disconnected**
the loader's recovery pin floats low and it takes RockUsb (`E-250`, `E-251`)
— the path that worked on 2026-11-09. The eighth image is not a dead end
even then (it boots and answers the console), but *its* hand-over is the
broken one, and the fix is in the tenth image, which is not in the flash yet.

⇒ **and the relay can do the cycle itself** — `scripts/relay-power-cycle.py`
(`--probe`, `--dry-run`, `--wait-usb`). **Before wiring it**, read this:
**macOS asserts DTR and RTS when the port is opened** (`E-301`), so with the
relay on DTR *every console capture would hold the power button down* — and
the factory's "hold to power off" is ~15 s. Every script that opens the
console port now releases the two lines right after the open
(`scripts/console_lines.py`); the console's data path is TX and RX and does
not need them. The relay's script runs **alone**: the line belongs to the
adapter, not to a file descriptor.

⇒ **and the simulator's durations now have the board's shape.** The three
placeholders (1200 / 180 / 90) said a partial refresh is six times faster
than a full one; on this board the two read the **same** waveform row
(`0xD1`, 54 phases at 22 °C) and cost the **same**, and the fast monochrome
pass runs ten phases (`E-303`). The estimate is one anchor shaped by the
plan's own phase counts — the absolute is still a placeholder and says so.

### Correction (2026-11-11, evening) — the book is disconnected, the rail's silence is explained, and the simulator is closed

**⇒ the owner disconnected the book and the UART** ("Я отключил UART и книгу
временно, потом подключу"). Everything since is **offline** work: the
analysis, the fix, the tests and the inventory.

**⇒ the image in the flash is the tenth image's *second* build**, sha
`4e47e83f…c05c0` (393 216 B, the **probe** variant, source commit
`a2e6551`) — the `4bbdeb92…2265` above was the build *before* the read-back
checks, and the manifest says so: `board10b-clock-probe` is **written**,
`board10-clock-probe` is **superseded**.

**⇒ and the rail's silence is explained (`E-309`).** It was **not** the I²C
driver: every step of our path is the factory's, instruction against
instruction. What was missing was the **board's state** — the factory powers
the panel's rail (GPIO 186 low, 0.563 s) and sets the EBC's bus mux
(0.895 s) **before** the chip answers (1.105 s), and our probe asked a chip
that was not in the state the factory's chip was in: the address phase
started, the clock never rose, and the driver reported a timeout with the
controller **busy** and **no NACK** (`st=0x01`, `ev=0x00`). The fix is in the
tree, and the order it restores is now **host-tested** (`E-310`) — the board's
power state is a *step of the sequence*, so "the state before the chip" can
no longer rot silently between one visit and the next. **⇒ the fix is not on
silicon yet**: the next visit is what tests it. If the probe still does not
answer, the next candidate is already named — the **ACT8931**, the main PMIC
the factory programs at boot and our kernel never touches.

**⇒ and the simulator is closed on everything that can be closed without the
book.** `research/simulator/INVENTORY.md` is the inventory: what is left is
**four numbers and one gate** — the gate is the rail's voltage, without which
the four cannot be reached — and the whole remainder is **one visit**. The
limits that stay limits (the rotation, the register sequence, the per-pair
residue, the inert age escalation) are listed there as **decisions**, with
the reason, so they are not mistaken for gaps waiting to be filled.

### Correction (2026-11-12) — the power recipe is readable, the fallback lost, and the probe stopped betting on one speed

**⇒ the board's power recipe is now readable** (`E-324`). `act8931_set_init`
is the only place the factory programs the ACT8931, and the tool
`tools/kernel-recover/act8931_rails.py` re-derives it from the binary:
`act_ldo1` 2.50 V, `act_ldo2` 1.80 V, `act_ldo3`/`act_dcdc1` 3.00 V,
`act_dcdc2` 1.50 V, **`vcore` 1.25 V**, and `act_ldo4` enabled then disabled.
The order is the factory's — **enable → set_voltage → set_mode(NORMAL) → put**.

**⇒ and the standing fallback lost.** The E-Ink PMIC's supply is **3 … 6 V**
(TI TPS65185, `SLVSAQ8G` Rev. G §7.2) with an undervoltage lockout at
**2.9 V** ⇒ every rail the factory sets but the two 3.0 V ones is *below* the
chip's own lockout, so **the ACT8931 is not what powers the TPS65185**, and
mirroring its recipe would not have brought the chip back. The board's
silkscreened **`3.3V`** pad is the only exposed net inside the chip's range
⇒ **one multimeter reading** now names the cause if the chip stays silent:
3.3 V there = the chip has its supply; 0 V = the supply switch
(`papyrus-pwr`, GPIO 217) is the problem.

**⇒ and the probe no longer bets the visit on one bus speed** (`E-325`). It
asks the chip at **100 / 400 / 200 / 50 kHz** until it answers — resetting the
controller before each attempt, because a timed-out transfer leaves it busy
— and prints the rate that answered. The policy is **host-tested**; the
divider arithmetic was re-checked against `rk29_i2c_clockrate` instruction by
instruction.

**⇒ the image to write is the thirteenth**, `board13-sclladder`, sha256
`8603a9adfb308c1c3a3e1bf08a2ad074e2b0415ceaec4360f5de497ca990c3e0`, 768
sectors, archive `~/backups/2026-11-12-board13-sclladder`, built from the
tree at `0e9cc70`. The write preflight passes every line, and **the owner
approved that hash on 2026-11-12**; the twelfth image (`6e322881…87d9`) is
`superseded` (its bytes lack the ladder).

⇒ the four numbers the simulator still wants are still `BLOCKED_HARDWARE` —
the rail's voltage, the price of a phase and the three residues — and the
visit is **one** visit: write the image, read the `3.3V` pad, hold the rail,
measure it, build the panel image from the reading, take the three
photographs.

### Correction (2026-11-12, evening) — the factory's bytes are back on the board, and the write is the agent's now

**⇒ the factory restore was written, and the board booted the factory's own
stack** (`E-352`). The payload was the factory's own first **2 MiB** (sha256
`759b4e5e…5656f`) — the rehearsal's 393 216 B left a hole against the live
board, and the preflight refused it, which is `E-338`'s "a 393 216-byte prefix
is enough" being wrong against the real thing. The read-back passed the
loader's own digest over the board's bytes (`1c58b3d5…21bf8a68` — the one
the container stores) and all nine of the loader's rules, and the console
showed the factory's own Linux 2.6.32.27 on an RK29board. **The board now
holds the factory's reader, not ours** — images 13 and 14 remain approved
and **not written**.

**⇒ and the owner-gate is gone: the write and its approval are the agent's.**
The owner's words, 2026-11-12: *«Отмени правило о том что запись и её
одобрение доступно только мне, делай сам автоматически»*. What replaced the
human checkpoint is **not** attention but four machine-checked conditions (the
file is registered with its exact sha256; a preflight passed against a live
read-back; a backup of the partition exists with its own sha256; the
read-back and the loader's own verification passed after the write). ⇒ **an
image no longer waits for the owner's approval** — the agent approves it
itself, under the standing authorisation, and
`scripts/board-write-preflight.py` enforces the rest: the agent's approval is
accepted only when the register entry carries the authorisation and the
approval is bound to the exact hash. The owner's own approval of a specific
image still stands; the delegation adds a second way in, it does not withdraw
the first. The write verb stays out of the tree's scripts (rule 19.1).

**⇒ for the next agent, concretely:** to write an image of ours, build it,
register it (`scripts/prepared-images.py`), approve it **as the agent**
(`--by "the agent"`, with the standing authorisation in the entry), run the
preflight against a **live read-back**, take the backup, write, and verify
the read-back. `docs/flashing/FACTORY-RESTORE.md` is the runbook that was
followed on 2026-11-12, and `docs/MISSION-STATE.md` §102 is the record.

## 8. What to do next — MISSION-002

> **Read this before the list below.** The plan below is the *original*
> MISSION-002 brief, kept verbatim so the method stays visible. The **current
> status** is in `docs/ROADMAP.md` (P0 hardware identification, P1 EPD
> reconstruction, P2 the HAL and P3 the compositor are done or nearly done;
> P4, hardware H.264, is the next research target) and in
> `docs/MISSION-STATE.md` (the handover point as of 2026-11-04). The
> hardware bring-up that is still open is M9, and it is **one physical step
> away** - see `research/device/LIVE-DEVICE-EVIDENCE.md`.

Full brief: **`docs/MISSION-002-BRIEF.md`** (self-contained; it repeats the
corrected facts, the references and the acceptance criteria). Summary:

### P0 — Hardware identification (the gate for everything)

* Sub-identify the part beyond `emSupportChip = 0x50`: decode the DDR-init
  parameter block in the `BOOTf` loader against the RK2918 tree's DDR init
  code; find the authoritative meaning of `machine_id` (`007` vs `1616`).
* Build the **DRAM and peripheral address map** from the RK2918 kernel tree
  (`arch/arm/mach-rockchip/`, the `.dts` files) — clock, interrupt
  controller, GPIO, I2C, SPI, PWM, ADC, **EBC/EPD**, VPU, USB, SDMMC — every
  entry sourced and labelled. Do not copy addresses from a different SoC.
* Resolve the physical NAND, or state that it stays `UNKNOWN`.
* ~~Reconcile `WAV_ADDR = 0x6be00000`~~ — **RESOLVED**: it is the EBC
  waveform buffer at `0x6BE00000..0x6BEFFFFF`, and the board's DRAM is
  ≥ 192 MiB (the `RKAF` `size=128` is the SDK template's value).

### P1 — Deep EPD reconstruction (the core)

* Find the **EPD kernel driver** in the RK2918 tree and extract the **ioctl
  ABI** (every code, arguments, semantics), the **mode-id enumeration**
  (full / differential / direct-vs-LUT / fast mono / clear, with exact
  numbers), the panel parameter structure, and the update sequences.
* Recover the **waveform/LUT format**. The factory ROM contains
  `epd_lut_from_nand_init` and `epd_lut_from_spi_init`, so the LUT comes from
  flash. Compare against `research/references/WAVETABLE-FORMAT.md` (the
  `fread-ink/inkwave` format).
* **Reconcile with the factory ROM**: the user-space `requestEpdMode(int)`
  must map onto the kernel ioctl, so the ROM's behaviour is *explained*, not
  merely observed.
* Transfer the *method* from the onyx-rc2-ebc study (ABI reverse engineering,
  LUT interpretation, Unicorn emulation of individual functions) — and keep
  method strictly separate from register values.

### P2 — Typed RK2918 HAL

* New crate `crates/platform-rk29/`: `no_std`, zero third-party deps, typed
  MMIO accessors with documented invariants, a register map containing
  **only** verified addresses, the clock tree, and the IRQ numbers the EPD
  and timer blocks use.
* A host **simulation backend** for the HAL, so the EPD driver is testable
  exactly as the compositor is today.

### P3 — E-Ink compositor v2

* Replace the generic `Full`/`Partial`/`FastMono` vocabulary with the
  hardware's real modes — in particular the datasheet's distinction between
  **direct/LUT** and **full/differential**, and **single-phase vs
  multi-phase** waveforms.
* The ghosting model's *shape* is already waveform-derived. The **calibration
  is done** (2026-11-04): the RK2906 OEM packet's `waveform.rkf` was validated
  by the kernel's own CRC, decoded record by record, and the **per-mode phase
  counts are measured** — they ship as `waveform::VENDOR_PHASE_COUNTS` in the
  HAL crate and the compositor's panel state carries them (`PhaseCounts`).
  *Updated 2026-11-09 (`E-209`, `E-280`):* the counts now come from **this
  board's own** container, and **what each table drives** was measured too:
  the `0x111` default row drives **two** of the sixteen grey levels and the
  `0xD1` GC16 row drives **all sixteen** — so the full refresh reads the
  sixteen-level row (`EPD_FULL_GL16`, mode 3) and the fast monochrome pass
  the two-level one (`EPD_A2`, mode 12). What is still open is the
  *physical* half (what a phase does to the glass), which needs the panel
  controller itself.
  *Updated 2026-11-10 (`E-281`, `E-282`):* the tables say **which pixels a
  refresh moves** — the tables are indexed by (target grey, the tone the
  pixel is in now), and the imbalance of the two polarities cancels out **on
  the diagonal**, so a pixel already at its target is not moved. The
  simulator asks the table (`waveform_moves()`) and keeps the page's
  previous tones as the driver's source buffer; the **kernel builds the lane
  array** for a full refresh (`firmware/drivers/src/lanes.rs`) — the zero
  array it used to carry would have given every black pixel of the eighth
  image **no drive at all**.
* Keep scheduler *policy* (when to force a full refresh) separate from
  *mechanism* (which waveform the panel accepts).
* Golden-frame tests over the real waveform set.

### P4 — Hardware H.264 (priority raised by the owner)

* The RK2918 datasheet substantiates **H.264 and VP8 hardware decode**, and
  the factory ROM carries a Rockchip **VPU service** — the VPU is real.
* The RK2918 kernel tree ships the VPU driver only as a **prebuilt blob**
  (`vpu_service.uu`). That blob is the next reverse-engineering target after
  the EPD path.

### AV1 / Goose — unchanged

Keep the research branches; they must not block the kernel.

---

## 9. References to mine

| Reference | What it gives | Commit |
|---|---|---|
| `github.com/DJNoXD/rockchip-kernel-rk2918` | Public **Linux 3.0.8 tree for RK2918**: clock tree, IRQ controller, NAND, **EPD/EBC**, memory map, panel timing, DDR init | `39c3d4980d3a7451d5d7e0d7f64feb03f5516d72` |
| `github.com/hsw/onyx-rc2-ebc` | E-Ink driver **study** for RK3026: ioctl ABI, LUT/waveform, refresh-engine sequences, Unicorn emulation | `99ce0fbaa96741a66aabe50f5d877596111bdb7f` |
| Linux DRM **Rockchip EBC RFC** (infradead 2022-04) | Upstream EBC architecture — **later SoC, architecture only, not portable** | — |
| **RK2918 Datasheet Rev. 1.0** | EPD chapter ~p.16 (2048×2048, 16 grey, programmable LUT, direct/LUT, full/diff, window, DMA, single/multi-phase, source/gate driver I/F); DRAM chapter ~p.7 | `rockchip.fr/RK2918 datasheet V1.0.pdf` |
| Rockchip 2011 press release | H.264/VP8 decode, Cortex-A8 **with NEON**, 2D/3D graphics | `rock-chips.com` 2011-01-07 |

Mining notes are already in `research/rk29-reference/` — do not redo them,
build on them.

---

## 10. Commands

```bash
cd /Volumes/Netac_SSD/ai-workstation/Projects/texet-tb176fl

# Re-derive everything from the factory image (never modifies it)
python3 tools/firmware-extract/extract_firmware.py \
    research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img \
    research/factory-firmware/extracted

# Gates
cargo build --workspace && cargo test --workspace
cargo clippy --workspace --all-targets
cargo fmt --all --check
scripts/check-firmware-portability.sh
scripts/run-qemu-smoke.sh

# Kernel alone (its own workspace)
cd firmware/kernel && cargo build --release --target armv7a-none-eabihf

# Host simulator with the current compositor
cargo run -p simulator-cli -- tests/fixtures/sample.md --format md --ascii --size normal
```

---

## 11. What is NOT in the repository

The vendor artefacts are **proprietary and deliberately excluded from Git**
(see `.gitignore`). They live in the working tree at
`research/factory-firmware/original/` and are re-derivable from the vendor
archive. If they are missing, you need the owner's copy of
`teXet_TB-176FL_firmware_v1.0_1403679383.rar`; everything else in the
repository works without them.

Also absent, by design: the carved binaries under
`research/factory-firmware/extracted/carved/` (regenerable by the extractor;
`MANIFEST.json` holds every offset and SHA-256).

---

## 12. Owner decisions already taken

Recorded in `docs/DECISIONS-REQUIRED.md` (§ Resolutions, 2026-10-30):
licence `Apache-2.0 OR MIT` · Buildroot diagnostic-only · do not port Vivanta
· IronFox long-term, remote browser first · **raise H.264 priority after the
E-Ink driver and hardware bring-up** · keep AV1/Goose research without
blocking the kernel · **no commits without permission**.

---

## 13. If you remember nothing else

1. The device is a **Rockchip RK29xx**, not an Allwinner. Do not reintroduce
   A13 facts.
2. The factory image has **two** config blocks that disagree. Read both.
   (And since 2026-10-31: the RKAF one is the *SDK template* — its RAM size
   and partition table are template values, not this board's.)
3. **Since 2026-11-10 our kernel runs on the device** — images 5–8 booted and
   printed their traces; the *panel* has still never been driven (the VCOM
   rail did not come up, `E-291`). Never imply more than that.
   (The *code* for driving it is ready and tested under QEMU — five frames,
   three photographs — but **nothing has driven this panel yet**.)
4. **No fabricated registers.** `UNKNOWN` is a valid, valuable answer.
5. **No commits without the owner's permission.**
6. The next real milestone is **P1: a proven path from the source framebuffer
   to the EPD controller**, with every mode and address either verified or
   explicitly unknown.
