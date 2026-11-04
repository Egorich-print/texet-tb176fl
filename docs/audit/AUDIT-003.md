# AUDIT-003 — compliance with the mission's own safety rules (section 19)

**Date:** 2026-11-04 · **Scope:** the rules the mission brief states in section 19
(safety) and section 20 (gates) · **Result:** **PASS** — all rules are either
implemented in code or checked mechanically by `scripts/check-mission-rules.sh`,
which now runs as part of `scripts/gate.sh`.

This audit was triggered by the hardware bring-up: with the device in hand it
became possible to check the mission's *safety* rules against reality instead of
taking them on trust. Two of them turned out to be **open**, and both were
closed while the audit was running.

---

## 1. Section 19.1 — Firmware

| Rule | Status | Where |
|---|---|---|
| Never modify the original firmware file | ✅ | the factory image is only read; `tools/firmware-extract/` writes into `research/`, and the image itself is hashed in `MANIFEST.json` |
| Always keep the SHA-256 | ✅ | `research/factory-firmware/extracted/MANIFEST.json`, `research/device/teardown/` |
| Do not modify partitions without a backup | ✅ | no partition is written at all — the only partition reads are `rkflashtool r` |
| Do not use another revision's data as known-compatible | ✅ | **fixed during this audit**: the factory image's RKAF table is the SDK's `rk28xxnand` layout, the device's own parameter block declares `rk29xxnand`; the difference is now documented in `docs/flashing/IRREVERSIBLE-FAILURES.md` (F2) and `research/factory-firmware/extracted/PARTITION-MAP.md` |
| Prepare recovery instructions | ✅ | `docs/flashing/RECOVERY-PLAN.md`, `docs/flashing/FLASHING-ROUTES.md` |
| **Separately describe the possible irreversible failures** | ✅ **fixed during this audit** | `docs/flashing/IRREVERSIBLE-FAILURES.md` — six panel failure modes, six flash/loader ones, each with recognition and avoidance |
| Prioritise RAM-boot | ✅ | `docs/flashing/RECOVERY-PLAN.md` orders the routes RAM-boot-first |
| No automatically executed destructive flashing commands | ✅ **checked mechanically** | `scripts/check-mission-rules.sh` greps the whole tree for destructive `rkflashtool` verbs |

## 2. Section 19.2 — E-Ink

| Rule | Status | Where |
|---|---|---|
| Do not guess voltages | ✅ | the TPS65185 is never programmed; the panel rails are listed as device-side unknowns |
| Do not guess power-on sequences | ✅ | same; the sequence is on the device-side open list |
| Do not generate physical pulses without a verified controller | ✅ | the firmware has no E-Ink driver at all (roadmap M9), and `crates/eink-core` is a pure model |
| **Do not enable high-speed modes without correct waveforms** | ✅ **fixed during this audit** | `WaveformAvailability` + the scheduler's degrade-or-refuse logic + `BackendError::NoWaveform` (`crates/eink-core`, `crates/eink-compositor`) |
| Do not ignore the temperature dependence | ✅ | the LUT codec keeps the per-mode temperature tables and the 0–49 °C clamp |
| **Provide a safe state on a failed update** | ✅ **fixed during this audit** | `RefreshScheduler::report_failure` + `BackendError::PanelFaulted`: after `max_consecutive_failures` the panel is faulted and is not driven again, because a partial refresh against an unknown residual image bakes artefacts into the glass |

## 3. Section 19.3 — Networking

| Rule | Status | Where |
|---|---|---|
| Treat libraries and documents as untrusted input | ✅ | bounded parsers everywhere: `crates/document-formats` (size/depth limits, fuzz-tested), `crates/streaming-protocol` (frame and allocation limits) |
| Limit network packet sizes | ✅ | `crates/streaming-protocol` caps frame and buffer sizes |
| Validate every length/offset | ✅ | the document parsers validate before indexing; the FB2 parser had exactly this class of bug and it is now covered by `tests/parser_junk.rs` |
| Limit allocations | ✅ | bounded readers in `crates/document-formats`, `crates/eink-raster` |
| No plaintext passwords | ✅ **checked mechanically** | `scripts/check-mission-rules.sh` |
| Do not disable TLS verification | ✅ **checked mechanically** | same |
| Do not open unsafe diagnostic services by default | ✅ **checked mechanically** | same — the device-facing scripts are passive watchers and readers; the adb server binds localhost only |

## 4. Section 19.4 — Licensing

| Rule | Status | Where |
|---|---|---|
| Check the licences of the kernel, Cedrus, U-Boot, Buildroot, IronFox, Gecko, Goose, the Rust crates, the document decoders, the PDF libraries, AV1 and the third-party waveform tools | ✅ | `docs/THIRD-PARTY-LICENSES.md`, `docs/LICENSE-DECISION.md` |
| Do not copy GPL code into the new kernel without a deliberate licence decision | ✅ | the firmware crates have an **empty dependency graph** (`scripts/check-firmware-portability.sh`) — the waveform codec and the JP2K/E-Ink SDK code are read for understanding only, never linked |
| Create `THIRD-PARTY-LICENSES.md` and `LICENSE-DECISION.md` | ✅ **checked mechanically** | both exist |

## 5. Section 20 — Gates

`scripts/gate.sh` runs: `cargo fmt --all --check` · `cargo build --workspace` ·
`cargo test --workspace` · `cargo clippy` (zero warnings) · a target-specific
`armv7a-none-eabihf` build of every firmware crate and of the kernel ·
`scripts/check-firmware-portability.sh` (empty dependency graph) ·
`scripts/run-qemu-smoke.sh` (12 boot milestones + sentinel) · the companion
frontend build and Rust check · **and now `scripts/check-mission-rules.sh`**.

The mission's host-test list (coordinates and rectangles, dirty-region merging,
grayscale, **dithering**, pixel packing, the streaming protocol) is covered —
and the dithering gap it hid is what produced the first finding of this
audit round: the ordered dithering was inverted, so a black frame came out as a
50 % white checkerboard.

## 6. Findings

| # | Finding | Severity | Status |
|---|---|---|---|
| 1 | Ordered dithering was inverted (`level + threshold >= 128` instead of `level > threshold`): black came out as 2048 white pixels out of 4096 | **Major** — a black-text page would render as a washed-out checkerboard | fixed, with a regression test |
| 2 | No safe state existed: a failed refresh advanced the residual image as if it had succeeded | **Major** — a partial update against an unknown residual image is unrecoverable in the glass | fixed: faulted panel, refused refresh, explicit reset |
| 3 | Nothing prevented scheduling a mode whose waveform the panel does not have | **Major** — the mission forbids it explicitly | fixed: degrade-or-refuse, `BackendError::NoWaveform` |
| 4 | The irreversible failure modes were not described separately | Minor (documentation) | fixed: `docs/flashing/IRREVERSIBLE-FAILURES.md` |
| 5 | The mission's safety rules were prose only — nothing checked them | Minor (process) | fixed: `scripts/check-mission-rules.sh`, wired into the gate |

## 7. What the audit could not check

Everything that needs the physical panel or the live device: the actual panel
voltages, the bus timing on GPIO0, the real per-mode waveforms and timings, the
panel's pixel format, and the E-Ink controller's own register map beyond what
the factory driver reveals. Those remain in `docs/hardware/HARDWARE-UNKNOWNS.md`
with their closing methods.

Cross-ref: `docs/flashing/IRREVERSIBLE-FAILURES.md`, `docs/audit/AUDIT-001.md`,
`docs/audit/AUDIT-002.md`, `scripts/check-mission-rules.sh`, `scripts/gate.sh`.
