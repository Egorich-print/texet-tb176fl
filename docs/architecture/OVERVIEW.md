# teXet TB-176FL — Architecture Overview

> ⚠️ **SoC correction (2026-11-03, teardown):** the SoC on this board is a **Rockchip
> RK2906** — `VERIFIED`, from the chip's top mark `Rockchip RK2906 APSB284 1347` —
> **not** an RK2918. RK2906 and RK2918 are different dies, so every address mined
> from the public RK2918 tree is *RK2918-flavoured* and unconfirmed for this board.
> The NAND is a **Micron 4 GB x8 MLC TSOP-48**, the DRAM is **256 MiB**, and the
> board carries `TX/RX/3.3V/GND` serial-console pads. Full evidence:
> `research/device/TEARDOWN-EVIDENCE.md`; index rows `E-002b`, `E-008b`, `E-029b`,
> `E-090`–`E-095`.

This document is the entry point for understanding the teXet TB-176FL firmware
project. It states what exists, on what hardware it is built, what is verified,
and what is still `HARDWARE REQUIRED`. It is deliberately conservative: every
line restates a fact that is backed by `research/EVIDENCE-INDEX.md`,
`docs/KNOWN-LIMITATIONS.md`, or by code in this repository.

## 1. What this project is

A bare-metal firmware stack for the teXet TB-176FL e-book reader. The
product is a self-contained ARM system that boots straight into a reader,
with no Linux and no Android underneath. The firmware owns the display,
input, storage and networking path directly. A desktop companion (Tauri +
Svelte) is allowed for engineering work, but is never the product UI.

The repository holds three kinds of artefacts:

* the firmware itself: `firmware/kernel` (ARMv7 bare-metal) plus the
  hardware-independent crates under `crates/`;
* a host-side simulator that drives the same compositor against a simulated
  panel, so the document and UI paths can be exercised without the device;
* research recovered from the teXet factory firmware image, plus the tooling
  that extracted it (`tools/firmware-extract/extract_firmware.py`).

## 2. The device

* Manufacturer: teXet (a Russian brand). Product: TB-176FL, an e-book reader.
* SoC: **Rockchip RK29xx generation** (board model `rk29sdk`, machine `2929`) —
  `VERIFIED` from two independent factory config blocks. The physical part is
  most likely **RK2918** but that is `INFERRED`: the loader's `emSupportChip`
  field is `0x50` = `RK29_DEVICE`, the family, with no sub-chip selector —
  see `research/rk29-reference/RK29-CHIP-IDENTIFICATION.md`.
  `E-002`, not Allwinner A13 (`E-001` / `E-003`).
* CPU: single ARM Cortex-A8, ARMv7-A, VFPv3, no NEON (corroborated,
  `E-009`).
* RAM: **≥ 192 MiB** (likely a 256 MiB part; exact total `UNKNOWN`) at
  `0x60000000` — the `RKAF` `size=128` is the SDK *template's* value, not
  this board's (`E-029b`).
* Storage: NAND flash, ten MTD partitions recovered verbatim from the
  factory image `mtdparts` string (`E-008`; see
  `research/factory-firmware/extracted/PARTITION-MAP.md`).
* Factory OS: Linux 2.6.32.27 + Android, `init=/init`
  (`E-006`, `E-007`).
* Display: E-Ink, exact controller **unknown** (`E-043`).
* Wi-Fi: RTL8188EU USB dongle (corroborated, `E-045`).
* Touch: CYTTSP Cypress (corroborated, `E-046`).
* PMIC: TPS65185 (corroborated, `E-047`).
* UART console: `ttyS1`, `115200n8n` (`E-027`).
* Factory image: Rockchip RKFW container, sha256
  `1804e8b441945b903fc1889c8f8076f98cf1f247647746cf773b7976b884665c`
  (`E-001`).
* Waveform/table blob at `WAV_ADDR = 0x6be00000` (`E-024`).

## 3. The most important correction

The mission was originally briefed around an Allwinner A13 (sun5i). The
factory firmware contradicts this decisively: the image is an RKFW container
for a Rockchip SoC, with `mtdparts=rk29xxnand`. All conclusions were
re-based onto RK2918. PocketBook/A13 material is kept only as an
architecture reference and must never be quoted as a teXet fact. This is
recorded as `E-001` and as lesson #2 in `docs/MISSION-STATE.md`.

## 4. Verified vs unverified

| Claim | Status |
|---|---|
| Kernel boots, emits 12 milestones in order, sentinel `TB176FL_BOOT_OK` | `qemu-verified` on `realview-pb-a8` |
| ARM ELF produced, 80 024 bytes | `qemu-verified` |
| Host test suite (53 tests) | `host-verified` |
| `rk2918` feature compiles | `compile-only`, off by default |
| E-Ink / touch / Wi-Fi / NAND drivers | do not exist — `HARDWARE REQUIRED` |
| RK2918 peripheral base addresses | `UNKNOWN` (`E-048`) |
| E-Ink controller type, registers, waveform | `UNKNOWN` (`E-043`) |

See `docs/KNOWN-LIMITATIONS.md` for the full boundary.

## 5. Crate inventory (11 + 2 applications)

| Crate | Role | Tests |
|---|---|---|
| `common` | geometry, 4-bit grey tones | 5 |
| `eink-core` | framebuffer, dirty regions, refresh scheduler | 8 |
| `eink-compositor` | compositor + `PanelBackend` seam | 3 |
| `eink-simulator` | host panel + ghosting model | 3 |
| `document-core` | `DocumentIR` + `FixedDocument` | 2 |
| `document-formats` | TXT / Markdown / JSON parsers | 5 |
| `text-layout` | line breaking, pagination | 4 |
| `diagnostics` | boot milestone protocol, no alloc | 4 |
| `media-core` | media API + mock backend | 4 |
| `network-core` | device/socket abstractions, tiling | 5 |
| `streaming-protocol` | remote-render wire format | host-tested |
| `firmware/kernel` | ARMv7 bare-metal kernel | QEMU smoke |
| `apps/simulator-cli` | host reader + simulator | runs |
| `apps/desktop-companion` | Tauri + Svelte engineering console | supported-with-Tauri-deps |

Seven pieces of deferred work are recorded in `docs/KNOWN-LIMITATIONS.md`
(EPUB, real font, golden tests, property tests, font shaping, TCP stack,
VFS). None of them is hidden or treated as done.

## 6. Verification targets

* QEMU `realview-pb-a8` (ARM Cortex-A8) — matches the SoC's core family.
  RAM at 0x0, PL011 UART0 at 0x10009000.
* Host tests via `cargo test` at the workspace root (default members).
* Kernel via `cd firmware/kernel && cargo build --release
  --target armv7a-none-eabihf` (80 024 bytes).
* Smoke script `scripts/run-qemu-smoke.sh` — asserts milestones in order and
  the sentinel.

## 7. Standing rules

1. No RK2918 MMIO register is written until its base is confirmed on the
   device (ADR-0009, `E-063`).
2. Firmware code never depends on Tauri, Svelte or any host crate.
3. Unverified facts carry the labels `UNKNOWN`, `PROVISIONAL`, `INFERRED`,
   `HYPOTHESIS` or `BLOCKED_HARDWARE` (`docs/KNOWN-LIMITATIONS.md` uses
   `qemu-verified` / `compile-only` / `hardware-required`).
4. Every technical claim in these documents cites an evidence ID
   (`E-xxx`), a file path, or a command output.

## 8. Where to read next

* Architecture: this folder (`docs/architecture/`).
* Decisions: `docs/adr/` (0001..0010).
* Research: `research/EVIDENCE-INDEX.md`, then `research/hardware`,
  `research/boot`, `research/eink`, `research/media`, `research/browser`,
  `research/network`, `research/goose`, `research/references`.
* Build and test: `docs/development/BUILD.md`, `docs/development/TESTING.md`.
* Hardware bring-up when a device exists: `docs/development/HARDWARE-BRINGUP.md`.
* Flashing (destructive): `docs/flashing/`.
