# ADR-0011: MechanismProfile separates scheduler policy from panel mechanism

## Status

Accepted (MISSION-002 P3).

*Amended 2026-11-10:* the **separation** stands, and the "data, not new
constants" promise was kept — but the **phase-count curve** did not: the
phase count is not comparable across waveform families (`E-193`), so the
residue now belongs to the **mode** and the count refines it **within that
mode's own family**; and the panel's own tables now decide **which pixels a
refresh moves** (`E-281`, `E-282`). The `single-phase → 0.55` anchor below
rested on a single-phase drive this board does not have. See
`docs/KNOWN-LIMITATIONS.md` §4 and `docs/MISSION-STATE.md` §37.

## Context

The refresh vocabulary in `texet-eink-core` was generic (`Full` / `Partial` /
`FastMono`). MISSION-002 P1 recovered the real hardware surface from the
factory kernel: the EBC runs 13 refresh-mode ids (0–12) grouped by dispatch
paths, and the RK2918 datasheet distinguishes **direct vs LUT** update and
**full vs differential** update, with waveforms decomposed into
**phases × 16 grey levels** (`research/eink/EPD-ABI-AND-MODES.md` §4, §7).
Two different concerns were entangled in `RefreshMode`: the *scheduler's
decision* (how thoroughly to refresh, when to escalate) and the *panel
mechanism* the decision engages (which waveform class the silicon runs).

## Decision

`texet-eink-core` gains `MechanismProfile { class: WaveformClass, kind:
UpdateKind, phases: u8 }` — the datasheet's axes, hardware-independent. Every
`RefreshPlan` now carries the mechanism it engages
(`MechanismProfile::for_refresh_mode`); backends consume it instead of
re-deriving from the mode. The scheduler keeps its policy role: it decides
*whether* to escalate, and the mechanism follows. The RK29-specific 13-id
table and register encodings stay in `texet-platform-rk29` (`mode`, `ebc`),
which maps its ids onto this profile vocabulary when the per-mode semantics
are recovered.

The simulator's ghosting model is replaced by the phase-count curve
`residue = floor + span / phases`, calibrated on the two points the previous
hand-tuned model carried (full → 0.02, single-phase → 0.55). When the real
waveform blob is dumped (`BLOCKED_HARDWARE`), per-mode phase counts replace
the structural minimums — data, not new constants.

## Consequences

Positive: a policy decision can no longer silently pick a mechanism the
hardware lacks — the mapping is one function, testable and pinned; golden
frames pin every profile's rendering; the ghosting model consumes
hardware-shaped inputs, so hardware-day work is data entry rather than
re-tuning.

Negative: `RefreshPlan` gained a field (an API break for exhaustive
constructors — all in-repo); the generic mode names remain until the
per-mode semantic names are recovered, so `MechanismProfile::for_refresh_mode`
carries `INFERRED` per-mode class assignments; and the curve silently moves
the partial-refresh residue from the old 0.35 to `0.02 + 0.53/2 = 0.285` —
a documented consequence of the derivation, visible in the pinned test and
the golden frames.

## Evidence

* Dispatch evidence: `epd_lut_data_get` / `ebc_register_update` disassembly,
  `research/eink/EPD-ABI-AND-MODES.md` §4, §7.
* Ghosting pinning: `crates/eink-simulator/src/lib.rs`
  (`ghosting_model_is_pinned`), golden frames
  `crates/eink-simulator/tests/golden_frames.rs`.
