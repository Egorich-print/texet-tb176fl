# ADR-0022: Power states and the sleep contract

## Status

Accepted (2026-12-02, product plan).

## Context

The kernel currently draws a page, holds the VCOM rail and watches the console
and the power key for a loader hand-over. There is no sleep, no battery
report, no clock and no frontlight control. The panel is E-Ink: it keeps its
image without power, and the TPS65185 has a power-up/down order that must be
respected. The factory's own boot establishes the panel's board state before
the chip is addressed (`E-309`, `E-310`).

## Decision

1. The power service has explicit states: `On`, `Idle`, `Sleep`,
   `DeepSleep` (only if the silicon supports it), `Charging`, `LowBattery`,
   `Fault`.
2. Transitions are serialized and owned by the power service. A refresh is
   never started while the rail is down; the rail is never raised while the
   panel is being refreshed.
3. Before `Sleep`: save the reader state, finish the current refresh, power
   the panel down in the TPS order, stop the frontlight, log the wake sources.
4. Wake sources: power key, touch (if it stays powered), RTC alarm, charger
   insert. The wake reason is logged and shown in diagnostics.
5. Auto-sleep is a setting (1/5/10/30 minutes). The sleep screen is the last
   page or the cover with the clock and battery, drawn once before the panel
   is powered down.
6. Low battery (< 5%) saves state, warns and powers down. Temperature outside
   the panel's 0…49 °C range refuses a refresh and says so.
7. The product's power key never enters the loader by holding it. Loader entry
   is a Developer action with an explicit confirmation.

## Consequences

Positive: the device behaves like a reader (instant resume, no lost place);
the panel is not damaged by an out-of-order power cycle; the battery estimate
is honest about having no fuel gauge.

Cost: a power manager and its tests; the RTC/touch wake paths need hardware
measurements; a true "off while charging" may not be possible without the
SoC; sleep current is a measurement, not a promise.

## Links

* `docs/PRODUCT-ROADMAP.md` §3.7, Phase 1
* `crates/eink-core/src/lib.rs` (`PanelState`), `crates/platform-rk29/src/vcom.rs`
* `docs/KNOWN-LIMITATIONS.md` §1
