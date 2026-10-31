# Mission State — teXet TB-176FL

_Last updated: 2026-10-30, after the first autonomous pass._

This file is the handover point. A new session should be able to continue from
here **without re-running any research**.

---

## 1. Current phase

**M2/M3 complete, M4 in progress, M8 (audit) pending.**

The project has moved past discovery. The device is *identified*, the factory
firmware is *analysed*, and there is a *working software foundation*:
a bare-metal kernel that boots under QEMU, an E-Ink compositor with a
refresh scheduler, a document engine, and a host simulator that renders
real pages through the real pipeline.

The next real work needs the physical device for some of it — but not for
most of it.

---

## 2. The single most important correction

The mission was briefed around an **Allwinner A13 (sun5i)**. The factory
firmware says **Rockchip RK2918** (`rk29sdk` / machine `2929`, `mtdparts=rk29xxnand`).

Everything downstream was re-based on that: the flash protocol is Rockchip
MASKROM/LOADER, not Allwinner FEL; the kernel is Linux 2.6.32.27 on ARMv7-A;
the storage is NAND with a ten-partition `mtdparts` layout.

**Do not reintroduce Allwinner/PocketBook facts into teXet conclusions.**
PocketBook A13 material is an *architecture* reference only.

---

## 2b. Correction after the owner's review (2026-10-30)

The review of the first pass caught two overclaims. Both were investigated
against the image and **both were real**:

1. **The image contains a second configuration document** that the first pass
   missed — the Rockchip `RKAF` package descriptor at offset `0x2ae40`, with
   its own `MACHINE_INFO`, `RAM` and `PARTITIONS` sections. It is now parsed
   by the extractor and emitted as `RKAF.json`.
2. **The SoC is identified at family level, not at part level.** The loader
   header's `emSupportChip` is `0x50` = `RK29_DEVICE` — RK29xx, with no
   sub-chip selector. "RK2918" is now `INFERRED`, not `CORROBORATED`.
3. **The RAM figure is now stronger, not weaker**: 128 MiB at `0x60000000` is
   `VERIFIED` (`BEGIN RAM size=128`), which makes the review's `WAV_ADDR`
   arithmetic decisive — `0x6be00000` is 62 MiB *past* the end of DRAM, so it
   cannot be a DRAM address on this configuration.
4. **The physical NAND part is `UNKNOWN`**: the image carries both
   `mtd_id=rk28xxnand` and `mtdparts=rk29xxnand`, which are driver-family
   names, not a part number.

Details: `research/rk29-reference/P0-FACTORY-EVIDENCE.md`.

## 3. Completed work

### 3.1 Environment and workspace

* Workspace at `/Volumes/Netac_SSD/ai-workstation/Projects/texet-tb176fl` (Netac SSD), per the Obsidian-vault project template.
* `rust-toolchain.toml` pins **rustc 1.99.1**; targets `armv7a-none-eabihf` and `armv7a-none-eabi` installed.
* Organisation rules read from `~/Documents/Obsidian Vault/Knowledge/System/` (`Project Template.md`, `Project Lifecycle.md`, `Architecture Baseline.md`). **The vault was not modified.**
* Heterion Router reachable at `127.0.0.1:20128` (339 models); REA (6.7.0), LSP (rust-glancer) and Exa MCP servers all enabled and used.

### 3.2 Firmware recovery (M1)

| Step | Result |
|---|---|
| Vendor archive extraction | RAR5 with methods `m3:22`/`m3:17` — p7zip 17.05 and 7-Zip 26.05 both refuse; **`unar` 1.10.8 succeeded** |
| SHA-256 of the image | `1804e8b441945b903fc1889c8f8076f98cf1f247647746cf773b7976b884665c` |
| Container | Rockchip **RKFW** (`RKFW`/`BOOT` entries) |
| Parameter block | `PARMw` at `0x57640` — machine, ATAG, kernel address, `WAV_ADDR`, `mtdparts`, console |
| Partition map | 10 partitions, recovered verbatim (`PARTITION-MAP.md`) |
| Carved artefacts | 2 kernels, 2 gzip initramds, 2 cpio archives, **232 ARM ELF binaries** |
| Tooling | `tools/firmware-extract/extract_firmware.py` — signature-driven, never executes what it extracts |

### 3.3 Research (M1/M5)

| Area | Document | Headline |
|---|---|---|
| Hardware | `research/hardware/*` | RK2918; RAM, NAND, RTL8188EU, CYTTSP, TPS65185; **base addresses UNKNOWN** |
| Boot chain | `research/boot/*` | BootROM → MASKROM → LOADER (usbplug) → kernel → init → E-Ink; stock Upgrade Tool v1.5 |
| Flashing | `docs/flashing/*` | Official Russian manual procedure extracted; every write flagged destructive |
| E-Ink | `research/eink/*` | `/dev/graphics/fb0` + `requestEpdMode` ioctl; partial write confirmed; controller/LUT still UNKNOWN |
| Browser | `research/browser/*` | Remote rendering first; local lite engine deferred; native Gecko rejected |
| Networking | `research/network/*` | Stack choice; byte-level streaming protocol; measured compression |
| E-Ink references | `research/references/*` | KOReader / PocketMage / Penkesu / Micro Journal / CrossPoint comparison; wave-table format |
| Goose | `research/goose/*` | Real build attempt; ARM32 cross-compile result; compatibility verdict |
| Media | `research/media/*` | VPU question and AV1 feasibility (second attempt running) |

### 3.4 Implementation (M2/M3/M4)

| Crate | Role | Tests |
|---|---|---|
| `crates/common` | geometry, 4-bit grey | 5 |
| `crates/eink-core` | framebuffer, dirty regions, refresh scheduler | 8 |
| `crates/eink-compositor` | compositor + `PanelBackend` seam | 3 |
| `crates/eink-simulator` | host panel + ghosting model | 3 |
| `crates/document-core` | DocumentIR + FixedDocument | 2 |
| `crates/document-formats` | TXT / Markdown / JSON parsers | 5 |
| `crates/text-layout` | line breaking, pagination | 4 |
| `crates/diagnostics` | boot milestone protocol (no alloc) | 4 |
| `crates/media-core` | media API + mock backend | 4 |
| `crates/network-core` | device/socket abstractions, tiling | 5 |
| `crates/streaming-protocol` | remote-render wire format | agent-delivered |
| `firmware/kernel` | ARMv7 bare-metal kernel | QEMU smoke test |
| `apps/simulator-cli` | host reader + simulator | runs |

**Host test suite: 60 tests, 0 failures** (as of this writing).

### 3.5 Verified behaviour

```
$ scripts/run-qemu-smoke.sh
==> PASS: kernel booted, all 12 milestones emitted in order, sentinel present.
```

Boot trace on QEMU `realview-pb-a8` (ARM Cortex-A8 — the same core family as
the RK2918):

```
[00] BOOT_ENTER qemu:realview-pb-a8
[01] STACK_READY sp=__stack_top
[02] BSS_READY bss+data=ok
[03] EXCEPTIONS_READY vectors=16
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

Three real bugs were found and fixed by actually running it, not by reading it:
the vector table needed the initial SP, QEMU's ELF loader does not set SP at
all (fixed with an assembly trampoline), and the ARM926EJ-S machine cannot
execute ARMv7 `movw` — which is why the verification target was moved to the
Cortex-A8 machine.

---

## 3b. Handoff

A self-contained handoff for a different model in a different application
lives at **`docs/HANDOFF.md`**. It repeats the corrected facts, the operating
rules, the environment traps and the next steps, so no prior conversation
context is required. The detailed next-mission brief is
**`docs/MISSION-002-BRIEF.md`**.

## 4. Active tasks

| Task | Owner | State |
|---|---|---|
| A07 redo — VPU / AV1 feasibility | worker | done (`research/media/`) |
| Architecture / ADR / development docs | worker | done |
| Hardware / research doc consolidation | worker | done |
| Tauri + Svelte companion (real views) | worker | done (written by the lead) |
| Independent audit | verifier | done — PASS, 0 Critical / 0 Major / 5 Minor, all resolved |
| P0 re-check after the owner's review | lead | done — `research/rk29-reference/` |
| MISSION-002 (P0→P4) | — | ready to run — `docs/MISSION-002-BRIEF.md` |

---

## 5. Blockers

**Hardware (the only true blocker).** No physical teXet is available, so
everything below is `HARDWARE REQUIRED` and stays that way until the device
appears:

* RK2918 peripheral base addresses — no driver can be written safely.
* E-Ink controller type, register map, waveform/LUT format.
* Panel refresh modes and their real timings.
* Frontlight PWM channel, touch controller geometry, battery/charger detail.
* NAND size and the true size of the `user` partition.

**Non-hardware blockers (resolvable in software).**

* EPUB parsing is stubbed (`ParseError::Unsupported`) — needs a ZIP reader and
  an XML pull-parser.
* The `rk2918` feature compiles but is off by default.
* No font beyond the 3×5 preview font; a real typeface is needed for a
  readable reader.

---

## 6. Next actions

**Without the device:**

1. Finish EPUB support (ZIP + OPF + XHTML → DocumentIR) with bounded memory.
2. Real font: embed a small BDF/TTF subset, measure the size cost.
3. E-Ink golden tests: fix renderer output so refactors cannot change it.
4. Property/fuzz tests for the document parsers and the streaming protocol.
5. Finish the desktop companion into a usable engineering console.
6. Investigate the AlReader APK (`SRC-APK`) — it is a teXet-specific Android
   reader and may document the E-Ink ioctl interface in far more detail than
   the system image does.

**With the device (M9):**

1. RAM-boot first. Never write flash before a RAM-only boot works.
2. Dump the NAND partition table and `/proc/iomem`; resolve the base addresses.
3. Capture the E-Ink SPI/I2C traffic during a full and a partial update.
4. Read the panel's waveform blob at `WAV_ADDR` = `0x6be00000`.

---

## 7. Architecture decisions taken

See `docs/adr/` for the full set. The load-bearing ones:

* Bare-metal Rust 2024 is the product; Linux/Buildroot is a *diagnostic* environment.
* The E-Ink compositor is hardware-independent behind a `PanelBackend` trait.
* Two document models (reflowable IR, fixed layout) instead of one universal IR.
* Boot diagnostics never allocate.
* Tauri/Svelte is a development console, never the product UI.
* No RK2918 MMIO address is written until it is confirmed on the device.
* Goose stays an isolated experiment.

---

## 8. Test results

| Gate | Command | Result |
|---|---|---|
| Host build | `cargo build` | pass, no warnings |
| Host tests | `cargo test --workspace` | **60 passed, 0 failed** |
| Kernel build | `cd firmware/kernel && cargo build --release --target armv7a-none-eabihf` | pass, 80 024-byte ARM ELF |
| Firmware portability | `scripts/check-firmware-portability.sh` | **PASS** — all firmware crates + kernel build `no_std` for ARMv7-A |
| QEMU smoke | `scripts/run-qemu-smoke.sh` | **PASS**, 12/12 milestones in order |
| Simulator CLI | `cargo run -p simulator-cli -- tests/fixtures/sample.md --ascii` | renders; partial refresh, 13 012 changed pixels |
| Firmware extract | `tools/firmware-extract/extract_firmware.py` | 2 kernels, 2 ramdisks, 2 cpio, 232 ELF |

---

## 9. Artifacts worth knowing about

* `research/factory-firmware/extracted/PARTITION-MAP.md` — the partition map, straight from the factory image.
* `research/factory-firmware/extracted/MANIFEST.json` — every carved artefact with offset and SHA-256.
* `research/EVIDENCE-INDEX.md` — every hardware fact with its source and confidence.
* `docs/reports/MISSION-REPORT-001.md` — the full report for this pass.
