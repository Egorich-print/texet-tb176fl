# Reusable Patterns for our bare-metal Rust E-Ink OS

## Adopt
1. Embedded-source loading of reader fonts (CrossPoint MIT): SD-card `.ttf/.otf` selectable; font subsetter; cache metrics.
2. Refresh cadence model (CrossPoint): configurable full vs partial refresh policy to combat ghosting; default "every N pages full refresh".
3. Display+input+power partition (PocketMage): clean separation into Display driver, Input (TCA8418-style matrix / LRADC buttons), Power (PMIC), Storage, App loader; even though on ESP32, the module boundaries port directly.
4. Waveform temp-range aware update selection (inrwave KOReader references): pick partial/full waveform by source->target gray + temperature; never blindly DU.
5. KOReader's page-turn latency budget (< half of stock) as a target metric to track.

## Reject / avoid
1. AGPL (KOReader): cannot link; reinvent or port under clean-room using spec, not code.
2. CC BY-NC (Micro Journal): do not ship any derived code; only study layout.
3. Dependence on Linux EPDC (PocketBook Platform_A13 / pb515): we have no Linux; e-ink driver must be ours on RK28xx.
4. GPL tooling (inrwave): re-implement WBF/WRF parser/writer in Rust.
5. RPi/Penkesu hardware (no E-Ink); irrelevant.

## Must-have traps
- Button "back" on Android/WebView must pushState (see agent memory) — for our UI, ensure modal surfaces add history entry even on bare-metal equivalent (state stack).
- Non-flashing waveforms (REAGL/REAGLD) cost latency but reduce ghosting; mobile-readable text wants DU4/GL16.
- Don't assume panel auto-clears; partial framebuffers must track dirty regions.
