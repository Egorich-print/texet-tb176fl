# Handoff — Board19 archive

> **12 December 2026:** Start with the [Board92 and Home report](../reports/home-2026-12-12/REPORT.md).
> The briefing below predates the optical tests and EEPROM stop. Do not follow its hardware steps.

**Updated:** 2026-11-30, after the verified board19 hardware run.
**Audience:** a developer or agent joining without the earlier session context.

This file preserves the November briefing, not the current hardware state. The dated record is
[`MISSION-STATE.md`](MISSION-STATE.md); the evidence and confidence vocabulary
are in [`research/EVIDENCE-INDEX.md`](../research/EVIDENCE-INDEX.md). Older briefs,
reports and roadmaps may contain claims that were true only when written.

## 1. Read in this order

1. [`README.md`](../README.md) — public overview and host quick start.
2. [`PROJECT-GRAPH.md`](PROJECT-GRAPH.md) — components, workflows and ownership.
3. [`MISSION-STATE.md`](MISSION-STATE.md), §§106–109 — board17/18, the factory
   comparison and the current board19 result.
4. [`PORTING.md`](../PORTING.md) and [`CONTRIBUTING.md`](../CONTRIBUTING.md) before
   adding support for another reader.
5. [`AGENTS.md`](../AGENTS.md) before any board build or hardware operation.

Use [`PROJECT-INVENTORY.md`](PROJECT-INVENTORY.md) to locate any tracked file. Do
not reconstruct repository structure by hand or regenerate that inventory by
editing its rows.

## 2. What the project is

A from-scratch reader environment for electronic paper, with:

- a hardware-independent document, pagination, rasterisation, UI and refresh core;
- a host panel simulator with persistent glass state;
- a Tauri v2 / Svelte 5 desktop engineering companion;
- a separate bare-metal ARMv7-A kernel and an RK29 reference port for the teXet
  TB-176FL.

Rust **1.100.0** is pinned in `rust-toolchain.toml`. The host workspace has 28
members; `firmware/kernel` is deliberately a separate Cargo workspace. Firmware
crates remain dependency-free. The desktop companion is a development tool, not
a firmware dependency or the book's product UI.

## 3. Current hardware state

**Maturity: `HARDWARE_BOOT`, not release-ready.**

The custom kernel has booted on the physical reader and reached
`TB176FL_BOOT_OK`. **`board49-home` is the image currently on the book's
`boot` partition** — written 2026-12-07, read-back verified (every byte the
image carries is on the device, the loader's digest and all eight of its rules
pass), and booted: `TB176FL-HANDOVER`, `ui: screen=HOME`, the clock measured at
74 842 560 Hz on timer3, and the panel path reaching its frame.

**The glass did not change — and the reason is measured.** Four runs on
2026-12-07 narrowed it from "unknown" to one number. The frame completes with
the board's **own** 54-phase table (`waveform=container phases=54`,
`frame=done`, `irq=0x02`), the drive codes are **not empty**
(`codes … nonzero=2967754` of 6 480 000), and the EBC was given **exactly** the
buffer's address (`img=0x60C0F188` = `buffer=0x60C0F188`). The panel's power line
is low at the pad (`gpio5 ext` bit 26 clear — the line is active low). Then the
part itself answered:

```
panel: rail revid=0x65 enable=0x00 vcom1=0xAD vcom2=0x00 power_good=0x00
```

The TPS65185 is **there** and **holds the VCOM code** (0xAD = 173), but its
rail-enable mask is **zero** and `power_good` is the chip's own word for the
rails being down (`E-405`: `0xFA` is good). Those are bus reads, not the driver's
cached images. The glass never moved because it was never given a voltage:
VDDH, VGH, VGL, VPOS and VNEG all hang off that mask.

**That is fixed, and the glass moves.** `board63-rails` read the part at three
moments and found the lost mask:

```
rail before[after power_on] enable=0xA0 power_good=0x20
rail after [after power_on] enable=0xAF power_good=0xFA
rail before[after program]  enable=0x00 power_good=0x00   int1=0x00 int2=0x00
rail after [after program]  enable=0x3F power_good=0xFA
rail before[before frame]   enable=0x3F power_good=0xFA
```

`program_vcom` **drops the rails** — its first step drives the enable line, which
is another power edge, and the part clears its registers (`E-291`, measured on
this board). No fault bit is set (`int1`/`int2` are both zero), so the part did
not abort: the mask was simply wiped. Writing `ENABLE = 0xAF` again right before
the frame puts `power_good` at `0xFA`, and `ACTIVE` reads back clear because it is
**self-clearing** — `0xAF` is the command, `0x3F` the healthy post-sequence word.

With the rails up the panel answered for the first time: the factory's USB screen
came out **streaked and half-erased**
(`research/device/panel/board63-glass-20261207.jpg`). The frame had started 12 ms
after `power_good` rose, so the drive ran while the bias was still settling —
`board64-settle` holds the rails for the factory's own gap after they come up and
prints `power_good` after the hold. A picture of **our page** stays **UNPROVEN**
until a photograph shows it; the glass moving is no longer in doubt.
`reports/board50-2026-12-07/REPORT.md` and `MISSION-STATE.md` §131 carry the
evidence.

The earlier I²C finding is narrower than “I²C does not work”:

- I²C2 touch `0x71` and I²C3 ACT8931 `0x5b` answer; their reserved controls NACK.
- Every scanned I²C1 address times out, including TPS65185 `0x68` and the
  reserved control.
- At board19's scan snapshot both I²C1 pads are inputs, SDA is high and SCL is
  low. The factory comparison has the same input directions and pulls, but both
  lines high.
- The snapshot follows the boot's earlier VCOM probe. It is **not** a capture
  before the kernel's first I²C1 transaction and does not identify what holds
  SCL low.
- Board19 did not drive the glass. Physical panel readiness and safe refresh
  remain unestablished.

Primary records: `E-357`…`E-361`, `MISSION-STATE.md` §§106–109, and
`research/device/prepared-images.json` (`board19-i2c-gpio-state`). UART captures
must be reconstructed into lines with `scripts/capture_lines.py` before they are
interpreted; raw adapter chunks are not console lines.

### Board19 identity (superseded — kept as the record of that write)

- `our-boot.bin`: 425 984 bytes / 832 sectors;
- SHA-256: `80f180a613990b41c736da52de294e3954dae0974e897adcee6ad8a7944a2262`;
- source: `68c9eaaf9d865a730915850f1c46c81f430a1964`;
- read-back: every carried byte checked over 103 pages, stored loader digest and
  all eight applicable loader rules passed.

The full hashes and write record live in the prepared-image registry. Do not
substitute a rebuild: absolute build paths can change the bytes and the hash.

## 4. Reference hardware

| Component | Established value |
|---|---|
| SoC / CPU | Rockchip **RK2906**, one Cortex-A8, ARMv7-A |
| PCB | `IDIG P020 -V1.1` |
| RAM | 256 MiB at `0x60000000` |
| NAND | Micron 4 GB x8 MLC, 4 KiB pages, 1 MiB blocks |
| Panel | 600 × 800 greyscale E-Ink, `ED060SCET1` |
| Console | `ttyS1`, 115200 8N1, 3.3 V `TX/RX/3.3V/GND` pads |
| Wireless | Realtek RTL8188EUS USB Wi-Fi |
| Power devices | TPS65185 panel PMIC and ACT8931 system PMIC |

The original Allwinner A13 premise was wrong. RK2918 material is a reference for
the family, not automatic proof of an RK2906 address or behaviour. The physical
evidence is indexed from [`TEARDOWN-EVIDENCE.md`](../research/device/TEARDOWN-EVIDENCE.md).

The running factory system returned TPS65185 VCOM1 register code `0xad` (173).
That is a register observation, **not** a multimeter voltage measurement; VCOM2
and the physical rail voltage remain unmeasured.

## 5. Code map

| Path | Responsibility |
|---|---|
| `crates/document-*`, `crates/text-layout` | Bounded parsing, document models and pagination |
| `crates/eink-*` | Framebuffer, rasterisation, refresh planning, composition and simulation |
| `crates/ui-*`, `crates/reader-*`, `crates/ram-fs` | Screens, reader behaviour, persistent state and bounded storage |
| `crates/platform-rk29` | Evidence-backed RK29 platform implementation |
| `firmware/drivers` | Board panel driver and waveform/memory boundaries |
| `firmware/kernel` | Bare-metal entry, exceptions, boot, board and QEMU paths |
| `apps` | Simulator, benchmarks, layout/calibration tools and desktop companion |
| `scripts`, `tools` | Reproducible gates, imaging, read-only acquisition and factory analysis |
| `docs`, `research` | Current decisions/runbooks and cited evidence respectively |

The principal portable panel seam is `texet_eink_compositor::PanelBackend`.
`platform-rk29` is not a universal HAL. Read `PORTING.md` before transferring
any implementation to another SoC, board or panel.

## 6. Verification and everyday commands

```bash
# Host workspace
cargo build --workspace
cargo test --workspace

# Full local gate, including documentation, kernel, board image and QEMU
bash scripts/gate.sh

# Simulator
cargo run -p simulator-cli -- tests/fixtures/sample.md --format md --ascii
python3 scripts/sim-play.py --all --open

# Navigation after adding, removing or renaming a tracked file
python3 scripts/project-inventory.py
python3 scripts/project-inventory.py --check

# GitHub CI also runs the host, frontend, portability and QEMU checks
bash scripts/check-mission-rules.sh
```

Test totals and board-image sizes are observations tied to a commit, not durable
project facts. Quote them only with their source and date. A green host or QEMU
run never proves physical panel behaviour.

## 7. Board safety contract

These rules are mandatory, including during an interactive hardware session:

1. Build a board image **only** with `scripts/build-board-image.sh`. The default
   kernel Cargo configuration links the QEMU model, not the board's memory map.
2. Do not invoke destructive `rkflashtool` operations from repository scripts.
   A write is a deliberate command, never an unattended gate or watcher action.
3. A write requires the exact registered SHA-256, an approval valid for those
   bytes, a current backup, a live-read-back preflight and post-write read-back
   plus loader verification. The agent's approval route is defined by
   `research/device/write-authorisation.json`; the details are in `AGENTS.md`.
4. Never force SCL/SDA, experiment with pulls, transfer a voltage/waveform from
   another device or drive the panel to see what happens.
5. Keep proprietary originals, private backups, raw personal captures,
   credentials and build products out of Git.
6. A failed or partial capture is unknown, not success. Reconstruct UART lines
   before reading values from them.

Recovery and loader-entry procedures: [`RECOVERY-PLAN.md`](flashing/RECOVERY-PLAN.md)
and [`DEVICE-SESSION.md`](flashing/DEVICE-SESSION.md). Those runbooks contain dated
image references; use the **current** prepared-image registry rather than
copying an old image name from a historical step.

**Superseded (2026-12-10):** the loader does not have to be entered by hand or
installed by hand. A UART `reboot loader` round trip works on this unit, and
`scripts/loader-reset.sh` is the hands-free reset; see
[`MISSION-STATE.md`](MISSION-STATE.md) section 142. The paragraph below is kept
as it stood, including its old abort cause (`E-355`).

For this reader, physical loader entry is available by holding **HOME** while
applying USB power, with the battery disconnected. Connect directly to the Mac.
Do not rely on the custom kernel's loader hand-over: its previous physical test
failed in the factory reset routine (`E-355`).

## 8. What remains open

1. **I²C1 / VCOM:** distinguish controller-held from externally held SCL without
   forcing the line. If another snapshot is needed, place it before the boot's
   first VCOM transaction; board19's snapshot is later.
2. **Panel:** establish safe power, measured VCOM, waveform provenance, refresh
   and recovery on the physical board before claiming `PANEL_VERIFIED`.
3. **Input/storage/network:** the hardware paths for touch, NAND and Wi-Fi are
   incomplete even though the portable models and I²C observations exist.
4. **Simulator calibration:** absolute physical refresh and residue measurements
   remain hardware properties; do not promote nominal constants to measurements.
5. **Documentation:** dated mission reports, `ROADMAP.md`, some development
   notes and some device runbooks still contain historical commands or image
   names. `MISSION-STATE.md` plus the evidence index govern current status.

The complete support boundary is in [`KNOWN-LIMITATIONS.md`](KNOWN-LIMITATIONS.md).
That document also contains dated history, so prefer its latest corresponding
mission/evidence entry when dates disagree.

## 9. Files intentionally outside Git

`git ls-files` is the authority for the tracked inventory. Common local-only
paths include:

- `build/`, `target/` and `firmware/kernel/target/`;
- `apps/desktop-companion/node_modules/` and `dist/`;
- `.venv/`, scratch files and tool installations;
- `research/device/backups/` and private/external NAND backups;
- raw UART captures and proprietary factory originals or extraction products.

Their durable public identities are hashes, manifests and selected redacted
evidence, not the private bytes themselves. See `PROJECT-GRAPH.md` §Tracked
versus local-only artefacts.

## 10. Definition of a completed change

Before reporting completion:

- keep the change scoped and update the owning documentation;
- regenerate the project inventory when the tracked file set changes;
- run `scripts/check-mission-rules.sh` and the relevant Rust checks;
- run `bash scripts/gate.sh` before publishing project changes;
- for hardware claims, name the exact image, board, observation, scope limit and
  evidence ID;
- never describe a skipped, stale or unrun check as passed.
