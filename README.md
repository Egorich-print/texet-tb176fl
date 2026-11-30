# texet-tb176fl

A from-scratch **bare-metal reader environment for the teXet TB-176FL**, written
in Rust 2024 for ARMv7-A. The hardware-independent document, UI, refresh and
simulator core is reusable; the RK2906 board port is the reference
implementation, not a drop-in image for other readers.

**Navigate the repository:** [project graph](docs/PROJECT-GRAPH.md) connects
components, workflows, tests and evidence; the [complete inventory](docs/PROJECT-INVENTORY.md)
accounts for every tracked file. **Port another reader:** start with
[PORTING.md](PORTING.md), the [port registry](docs/ports/README.md) and
[CONTRIBUTING.md](CONTRIBUTING.md).

## Current status

**`HARDWARE_BOOT`, not a release-ready reader.** The custom kernel boots on the
physical board and reaches `TB176FL_BOOT_OK`; QEMU verifies all 12 boot
milestones. Documents, UI, compositor, refresh scheduling and simulation are
host-tested.

Board19 completed its four-bus I²C diagnostic scan. I²C2 touch and I²C3 ACT8931
answer, while every I²C1 address times out. At the scan snapshot both I²C1 pads
are inputs, as under the factory system, but SCL remains low. The VCOM/panel
path is therefore **not release-ready**. The snapshot follows the boot's VCOM
probe, so it is not a claim about the kernel's very first I²C1 transaction.
Host or QEMU success must never be presented as a physical-panel result.

Current record: [MISSION-STATE.md](docs/MISSION-STATE.md), §109. Hardware claims
and confidence labels: [EVIDENCE-INDEX.md](research/EVIDENCE-INDEX.md), `E-361`.
Unsupported functionality: [KNOWN-LIMITATIONS.md](docs/KNOWN-LIMITATIONS.md).

## Reference hardware

| Component | Established value |
|---|---|
| SoC / CPU | Rockchip **RK2906**, one ARM Cortex-A8, ARMv7-A |
| RAM | 256 MiB at `0x60000000` |
| Storage | Micron 4 GB x8 MLC NAND; ten MTD partitions |
| Panel | 600×800 greyscale E-Ink |
| Console | `ttyS1`, 115200 8N1, 3.3 V pads |
| Factory system | Android, Linux 2.6.32.27 |
| Other hardware | RTL8188EUS Wi-Fi, Cypress touch, TPS65185 panel PMIC, ACT8931 power PMIC |

Physical evidence: [TEARDOWN-EVIDENCE.md](research/device/TEARDOWN-EVIDENCE.md).
The original Allwinner A13 assumption was wrong; RK2918-derived addresses are
not automatically RK2906 facts.

## What runs where

| Layer | Current state | Entry point |
|---|---|---|
| Document parsing: TXT, Markdown, JSON, CSV, EPUB, FB2, DOCX, PNG, JPEG | Host-tested with bounds, malformed inputs and external oracles | `crates/document-formats` |
| Pagination, rasterisation and UI | Host-tested with golden frames | `crates/text-layout`, `crates/eink-raster`, `crates/ui-render` |
| Refresh planning and persistent simulated glass | Host-tested | `crates/eink-core`, `crates/eink-compositor`, `crates/eink-simulator` |
| Reader and simulator CLI | Runs on the host | `apps/simulator-cli` |
| Tauri v2 + Svelte 5 engineering companion | Host development tool; never a firmware dependency | `apps/desktop-companion` |
| ARMv7-A kernel | Hardware-booted and QEMU-verified | `firmware/kernel` |
| RK29 platform and panel driver | Host/QEMU-tested; physical I²C1/VCOM unresolved | `crates/platform-rk29`, `firmware/drivers` |
| Touch, Wi-Fi and NAND hardware support | Incomplete | [Known limitations](docs/KNOWN-LIMITATIONS.md) |

## Quick start

Rust **1.100.0** is pinned in `rust-toolchain.toml`; the workspace uses edition
2024 and targets `armv7a-none-eabihf` / `armv7a-none-eabi`.

```bash
# Host build and tests
cargo build
cargo test

# Complete verification: host, UI, kernel, QEMU, images and documentation
bash scripts/gate.sh

# Bare-metal QEMU smoke test only
scripts/run-qemu-smoke.sh

# Terminal simulator
cargo run -p simulator-cli -- tests/fixtures/sample.md --format md --ascii --size normal

# Visual page gallery
python3 scripts/sim-play.py --list
python3 scripts/sim-play.py tests/fixtures/tb176fl.epub
python3 scripts/sim-play.py --all --open

# Rebuild the complete file inventory after adding/removing/renaming files
python3 scripts/project-inventory.py
python3 scripts/project-inventory.py --check
```

A board image is built **only** with `scripts/build-board-image.sh`. Its board
link address is not the QEMU link address. Flashing is a separate deliberate
operation requiring an exact image hash, approval, current full backup, live
preflight and post-write read-back. See [AGENTS.md](AGENTS.md) and the
[recovery plan](docs/flashing/RECOVERY-PLAN.md).

## Documentation routes

- **Now:** [mission state](docs/MISSION-STATE.md) and
  [evidence index](research/EVIDENCE-INDEX.md).
- **Architecture:** [overview](docs/architecture/OVERVIEW.md),
  [system design](docs/architecture/SYSTEM-DESIGN.md),
  [module boundaries](docs/architecture/MODULE-BOUNDARIES.md) and
  [ADRs](docs/adr/).
- **Hardware:** [inventory](docs/hardware/HARDWARE-INVENTORY.md),
  [port status](docs/ports/texet-tb176fl.md) and
  [hardware test matrix](research/device/HARDWARE-TESTS.md).
- **Device work:** [session runbook](docs/flashing/DEVICE-SESSION.md),
  [recovery](docs/flashing/RECOVERY-PLAN.md) and
  [prepared images](research/device/prepared-images.json).
- **Planning:** [roadmap](docs/ROADMAP.md),
  [known limitations](docs/KNOWN-LIMITATIONS.md) and
  [owner decisions](docs/DECISIONS-REQUIRED.md).
- **History:** [HANDOFF.md](docs/HANDOFF.md), old briefs and reports are useful
  background but are not the source of current hardware status.

## Project rules

- No fabricated hardware claims; use the evidence index's confidence labels.
- No unverified MMIO, GPIO, voltage, partition or waveform transfers between
  boards.
- Keep firmware dependency-free and independent of the desktop application.
- Bound untrusted parser, protocol and media inputs.
- Never modify vendor originals; proprietary blobs, private backups, raw UART
  captures and build products stay out of Git.
- Reconstruct UART bytes into lines before interpreting console output.
- Put new files in their owning subsystem and regenerate the complete inventory.

## Licence

The repository has a **split licence**:

- `firmware/kernel`, `firmware/drivers` and the combined book firmware:
  **GPL-3.0-or-later**;
- reusable `crates/*`, host tools, research documents and the desktop companion:
  **Apache-2.0 OR MIT**.

See [LICENSE](LICENSE), [LICENSE-GPL-3.0](LICENSE-GPL-3.0),
[LICENSE-APACHE](LICENSE-APACHE), [LICENSE-MIT](LICENSE-MIT) and the
[licence decision](docs/LICENSE-DECISION.md). Third-party terms are registered
in [THIRD-PARTY-LICENSES.md](docs/THIRD-PARTY-LICENSES.md).
