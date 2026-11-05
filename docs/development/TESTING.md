# Testing — teXet TB-176FL

Sources: `docs/MISSION-STATE.md` §8, `docs/KNOWN-LIMITATIONS.md`, `docs/research/*`,
crates test modules. No new test claims added here.

## Gates actually run (2026-10-30)

| Gate | Command | Result |
|---|---|---|
| Host build | `cargo build` | pass (1 unused_mut warning) |
| Host tests | `cargo test` | **56 passed, 0 failed** (as measured) |
| Kernel build | `cd firmware/kernel && cargo build --release --target armv7a-none-eabihf` | pass, 80 024-byte ELF, no warnings |
| QEMU smoke | `bash scripts/run-qemu-smoke.sh` | PASS, 12/12 milestones + sentinel |
| Simulator CLI | `cargo run -p simulator-cli -- tests/fixtures/sample.md --format md --ascii --size normal` | renders |
| Firmware extract | `tools/firmware-extract/extract_firmware.py` | 2 kernels, 2 ramdisks, 2 cpio, ~232 ELF |

## Test distribution (claimed in MISSION-STATE, per crate)

| Crate | Tests |
|---|---|
| common | 5 |
| eink-core (framebuffer, dirty, scheduler) | 8 |
| eink-compositor (+ `PanelBackend`) | 3 |
| eink-simulator | 3 |
| eink-raster | 5 |
| document-core (DocumentIR + FixedDocument) | 2 |
| document-formats (TXT/Markdown/JSON) | 5 |
| text-layout (line breaking, pagination) | 4 |
| diagnostics (boot milestone, no-alloc) | 4 |
| media-core (+ mock backend) | 4 |
| network-core (+ tiling) | 5 |
| streaming-protocol (encoder/decoder/validation) | agent-delivered |

Doc-tests are present in several crates and all pass (0 tests in some).

## What is NOT covered (honest)

- RK2918 MMIO: compile-only (feature off by default) — never executed.
- E-Ink hardware, touch, Wi-Fi, NAND storage drivers — none exist yet.
- Hardware-integration tests of any kind — `HARDWARE REQUIRED`.
  The *set* of them now exists, though: `research/device/HARDWARE-TESTS.md`
  and its machine-readable manifest `research/device/hardware-tests.json`
  carry mission §20.5's twelve categories, and
  `scripts/check-hardware-tests.py` enforces the policy — a test may claim a
  result only with an evidence ID, and a test with no result may carry
  none. All twelve are `NOT RUN — HARDWARE REQUIRED`.
- No property/fuzz tests yet (planned in MISSION-STATE §6).
- No E-Ink golden-file tests yet (renderer output changes can still slip).
- QEMU smoke is on realview-pb-a8 (Cortex-A8); it does NOT exercise RK2918 peripherals.

## Red-green expectation

- A firmware (no_std) change that alters milestone order must update the smoke's expected trace.
- Kernel `main.rs` vector-table and trampoline behaviour is part of the smoke.
- Changing `PanelBackend` trait must update both the compositor's 3 tests and the host simulator's 3.

## How to add tests

- Add `#[test]` in the crate; run `cargo test -p <crate>` for narrow feedback.
- Boot milestones: extend protocol in `crates/diagnostics` and keep the no-alloc guarantee (ADR 0005).
- E-Ink: prefer `eink-simulator` (host panel + ghosting model) for fast feedback before any hardware.

Cross-ref: `docs/development/BUILD.md`, `docs/development/HARDWARE-BRINGUP.md`.
