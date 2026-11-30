# texet-tb176fl

> ⚠️ **SoC correction (2026-11-03, teardown):** the SoC on this board is a **Rockchip
> RK2906** — `VERIFIED`, from the chip's top mark `Rockchip RK2906 APSB284 1347` —
> **not** an RK2918. RK2906 and RK2918 are different dies, so every address mined
> from the public RK2918 tree is *RK2918-flavoured* and unconfirmed for this board.
> The NAND is a **Micron 4 GB x8 MLC TSOP-48**, the DRAM is **256 MiB**, and the
> board carries `TX/RX/3.3V/GND` serial-console pads. Full evidence:
> `research/device/TEARDOWN-EVIDENCE.md`; index rows `E-002b`, `E-008b`, `E-029b`,
> `E-090`–`E-095`.

A from-scratch **bare-metal operating environment for the teXet TB-176FL**
e-Ink reader — written in Rust 2024 for ARMv7-A, with an experimental
Goose integration and a Tauri/Svelte desktop companion for development.
It is also a reusable reader core for developers bringing up other E-Ink devices.

**Porting another reader? Start with [`PORTING.md`](PORTING.md).** It separates
the portable document/UI/refresh core from SoC, board, panel and boot work, and
defines the safe path from research to a verified hardware port. See the
[port registry](docs/ports/README.md) and [`CONTRIBUTING.md`](CONTRIBUTING.md).
This is a reference platform, not a drop-in image for arbitrary readers.

The goal is not "an Android skin". It is a computing environment designed
*around* the physics of electronic paper: partial refresh, residual images,
waveform cost, a slow 600×800 greyscale panel and a single weak core.

> **Status: `HARDWARE_BOOT`, not a release-ready reader.** The kernel and I²C
> diagnostics have run on the physical board, and the kernel reaches
> `TB176FL_BOOT_OK`; QEMU independently verifies all 12 boot milestones. The
> document engine, UI, compositor, refresh scheduler and simulator are tested on
> the host. A real panel update was demonstrated earlier, but the current panel
> path is blocked: under the custom boot I²C1 SCL is low before the TPS65185
> transaction, while a factory comparison reads it high. VCOM/panel readiness is
> therefore **not established** (`E-359`). Do not infer physical-panel success
> from host or QEMU tests. Current details:
> [`docs/MISSION-STATE.md`](docs/MISSION-STATE.md); confidence labels:
> [`research/EVIDENCE-INDEX.md`](research/EVIDENCE-INDEX.md).

---

## The device, as far as it is actually known

The original mission brief assumed an Allwinner A13. **That assumption was
wrong**, and the factory firmware says so:

| Property | Value | Confidence |
|---|---|---|
| SoC | **Rockchip RK29xx generation**, board model `rk29sdk` | `VERIFIED` — from two independent factory config blocks |
| Physical part | **Rockchip RK2906** | `VERIFIED` — the chip's top mark, read at the teardown (`E-002b`). The loader's chip field is `0x50` = `RK29_DEVICE`, the *family*, not the part |
| CPU | Single ARM Cortex-A8, ARMv7-A | `CORROBORATED` |
| RAM | **256 MiB** @ `0x60000000` | `VERIFIED` — the DRAM part number and the panel window at `0x6BF00000` (`E-029b`, `E-092`). The package's `BEGIN RAM` block says 128 MiB; that is the **SDK template's** value and it was withdrawn for this board |
| Storage | NAND MTD, 10 partitions | `VERIFIED` — the part is a **Micron 4 GB** MTD NAND (`E-146`); the layout is the device's own (`E-147`) |
| Console | `ttyS1`, 115200 8N1 | `VERIFIED` |
| Kernel (factory) | Linux 2.6.32.27, Android | `VERIFIED` |
| Panel | 600×800 greyscale E-Ink, `/dev/graphics/fb0` + "EPD mode" ioctl | `VERIFIED` for the interface, `UNKNOWN` for the controller |
| Wi-Fi / touch / PMIC | RTL8188EUS (USB) / CYTTSP / TPS65185 | `VERIFIED` (Wi-Fi part, read at the teardown) / `CORROBORATED` |

Evidence: the vendor firmware image, its **two** embedded Rockchip
configuration blocks (the `PARMw` parameter block and the `RKAF` package
descriptor) and 232 carved ARM ELF binaries. See
[`research/EVIDENCE-INDEX.md`](research/EVIDENCE-INDEX.md) and
[`research/factory-firmware/extracted/PARTITION-MAP.md`](research/factory-firmware/extracted/PARTITION-MAP.md).

---

## What works today

| Component | Status | How to check |
|---|---|---|
| Bare-metal ARMv7 kernel | **Hardware-booted + QEMU-verified** — all 12 emulator milestones | `scripts/run-qemu-smoke.sh` |
| Boot milestone protocol | Host-tested, allocation-free | `cargo test -p texet-diagnostics` |
| E-Ink framebuffer, dirty tracker, refresh scheduler | Host-tested | `cargo test -p texet-eink-core` |
| E-Ink compositor + `PanelBackend` seam | Host-tested | `cargo test -p texet-eink-compositor` |
| Host panel simulator (ghosting model) | Host-tested | `cargo test -p texet-eink-simulator` |
| DocumentIR + TXT / Markdown / JSON / CSV / EPUB / FB2 / DOCX / PNG parsers | Host-tested | `cargo test -p texet-document-formats` |
| Line breaking + pagination | Host-tested | `cargo test -p texet-text-layout` |
| Host reader / simulator CLI | Runs | `cargo run -p simulator-cli -- tests/fixtures/sample.md --ascii` |
| Firmware extraction pipeline | Runs, reproducible | `python3 tools/firmware-extract/extract_firmware.py …` |
| Streaming wire protocol | Host-tested | `cargo test -p streaming-protocol` |
| Media / network API seams | Host-tested (mock backends) | `cargo test` |
| Tauri v2 + Svelte 5 companion | See `apps/desktop-companion/README.md` | — |
| RK29 platform + TB-176FL panel driver | Host/QEMU-tested; physical I²C diagnostics implemented | `cargo test -p texet-platform-rk29 -p texet-firmware-drivers` |
| Real E-Ink panel | **Blocked for release** — I²C1/VCOM path unresolved (`E-359`) | [`docs/ports/texet-tb176fl.md`](docs/ports/texet-tb176fl.md) |
| Touch, Wi-Fi, NAND | Hardware support remains incomplete | [`docs/KNOWN-LIMITATIONS.md`](docs/KNOWN-LIMITATIONS.md) |

---

## Quick start

```bash
# 1. Host build + tests
cargo build
cargo test

# 2. Bare-metal kernel for ARMv7-A and its QEMU smoke test
scripts/run-qemu-smoke.sh

# 3. Host simulator: parse -> paginate -> raster -> schedule -> panel
cargo run -p simulator-cli -- tests/fixtures/sample.md --format md --ascii --size normal

# 3a. The same thing you can *look at*: every page as a PNG, with the
#     scheduler's numbers per page
python3 scripts/sim-play.py --list
python3 scripts/sim-play.py tests/fixtures/tb176fl.epub

# 3b. The same thing as a book: the whole shelf in a browser, every
#     document rendered, every page turned with the mouse
python3 scripts/sim-play.py --all --open

# 4. Recover the factory firmware partition map (needs the vendor archive)
python3 tools/firmware-extract/extract_firmware.py \
    research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img \
    research/factory-firmware/extracted
```

Toolchain: `rustc 1.100.0` (pinned in `rust-toolchain.toml`), edition 2024,
targets `armv7a-none-eabihf` and `armv7a-none-eabi`.

---

## Repository layout

```
crates/          hardware-independent libraries (no_std + alloc)
  common/          geometry, colours
  eink-core/       framebuffer, dirty regions, refresh scheduler
  eink-compositor/ compositor + the PanelBackend seam
  eink-simulator/  host panel simulator with a ghosting model
  document-core/   DocumentIR (reflowable) + FixedDocument (fixed layout)
  document-formats/ TXT / Markdown / JSON / CSV / EPUB / FB2 / DOCX / PNG parsers
  text-layout/     line breaking and pagination
  diagnostics/     the boot milestone protocol
  media-core/      media pipeline API (decoder backend seam)
  network-core/    network device + socket abstractions
  streaming-protocol/ remote E-Ink rendering wire format
firmware/kernel/  the bare-metal ARMv7 kernel
apps/simulator-cli/ host reader + simulator command line
apps/desktop-companion/ Tauri v2 + Svelte 5 engineering console
research/         evidence: hardware, boot, E-Ink, browser, media, references
tools/            firmware extraction, benchmarking, diagnostics
scripts/          reproducible build and smoke-test scripts
docs/             architecture, ADRs, hardware, research, development, reports
```

---

## Documentation map

| Document | What it answers |
|---|---|
| [`PORTING.md`](PORTING.md) | **How to port another E-Ink reader**, safely and layer by layer |
| [`CONTRIBUTING.md`](CONTRIBUTING.md) | Issues, PRs, tests, evidence, licensing and hardware safety |
| [`docs/ports/README.md`](docs/ports/README.md) | Registered ports and their demonstrated maturity |
| [`docs/HANDOFF.md`](docs/HANDOFF.md) | **Self-contained handoff** for a different model/app; start here |
| [`docs/MISSION-002-BRIEF.md`](docs/MISSION-002-BRIEF.md) | The mission brief as issued on 2026-10-30 — **superseded**: it predates the RK2906 correction and the device session |
| [`docs/MISSION-STATE.md`](docs/MISSION-STATE.md) | Where the project stands right now; resume here |
| [`docs/architecture/OVERVIEW.md`](docs/architecture/OVERVIEW.md) | The system in one page |
| [`docs/architecture/SYSTEM-DESIGN.md`](docs/architecture/SYSTEM-DESIGN.md) | Runtime, refresh model, module seams |
| [`docs/architecture/MODULE-BOUNDARIES.md`](docs/architecture/MODULE-BOUNDARIES.md) | What may cross a boundary, and what may not |
| [`docs/adr/`](docs/adr/) | Decisions taken, with the alternatives that were rejected |
| [`docs/hardware/HARDWARE-INVENTORY.md`](docs/hardware/HARDWARE-INVENTORY.md) | Every component, its evidence and confidence |
| [`docs/research/FIRMWARE-ANALYSIS.md`](docs/research/FIRMWARE-ANALYSIS.md) | What the factory image actually contains |
| [`docs/research/BOOT-CHAIN.md`](docs/research/BOOT-CHAIN.md) | BootROM → loader → kernel → E-Ink |
| [`docs/research/EINK-RESEARCH.md`](docs/research/EINK-RESEARCH.md) | The panel interface and what is still unknown |
| [`docs/research/BROWSER-FEASIBILITY.md`](docs/research/BROWSER-FEASIBILITY.md) | IronFox/Gecko vs a light local engine vs remote rendering |
| [`docs/flashing/FACTORY-FLASHING-RESEARCH.md`](docs/flashing/FACTORY-FLASHING-RESEARCH.md) | The official update procedure; every write is flagged destructive |
| [`docs/flashing/FLASHING-ROUTES.md`](docs/flashing/FLASHING-ROUTES.md) | The four ways to flash it (Windows USB / the device's own flasher / microSD / ADB) — and why a Mac sees nothing |
| [`docs/flashing/RECOVERY-PLAN.md`](docs/flashing/RECOVERY-PLAN.md) | How to recover a bricked device |
| [`docs/development/HARDWARE-BRINGUP.md`](docs/development/HARDWARE-BRINGUP.md) | The plan for the first day with the real device |
| [`docs/KNOWN-LIMITATIONS.md`](docs/KNOWN-LIMITATIONS.md) | What does **not** work, stated plainly |
| [`docs/DECISIONS-REQUIRED.md`](docs/DECISIONS-REQUIRED.md) | Choices only the owner can make |
| [`docs/reports/MISSION-REPORT-001.md`](docs/reports/MISSION-REPORT-001.md) | The full report on the first autonomous pass |

---

## Rules this project follows

* **No fabricated hardware claims.** A register is not "confirmed" until the
  factory image or the device says so; see the confidence vocabulary in the
  evidence index.
* **No unverified MMIO.** Board register definitions carry explicit evidence;
  an address from another SoC or board is not written as though verified.
* **The firmware never depends on the desktop app.** Tauri and Svelte are a
  development console; the product has its own native compositor.
* **Untrusted input is bounded.** Document parsers, the streaming protocol
  and the media pipeline all enforce explicit size and nesting limits.
* **Originals are never modified.** The vendor firmware is hashed and
  excluded from Git; everything derived from it is reproducible.

---

## Licence

The repository has a **split licence**:

* `firmware/kernel`, `firmware/drivers` and the combined book firmware:
  **`GPL-3.0-or-later`**;
* reusable `crates/*`, host tools, research documents and the desktop companion:
  **`Apache-2.0 OR MIT`**.

See [`LICENSE`](LICENSE), [`LICENSE-GPL-3.0`](LICENSE-GPL-3.0),
[`LICENSE-APACHE`](LICENSE-APACHE), [`LICENSE-MIT`](LICENSE-MIT) and
[`docs/LICENSE-DECISION.md`](docs/LICENSE-DECISION.md). Third-party components,
fonts and embedded assets retain their own terms and are registered in
[`docs/THIRD-PARTY-LICENSES.md`](docs/THIRD-PARTY-LICENSES.md).
