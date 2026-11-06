# Touch driver probe / reset / IRQ timing on power and boot

**Question.** `Q-006`: how the teXet TB-176FL touch driver comes up, resets and
wires its IRQ at power-on and boot, and what constraints that places on a
bare-metal port.

**Method.** Static analysis of the factory kernel `kernel_0.Image`
(SHA-256 `8d4c01a8…74b5c`, VA base `0xC0408000`; file/VA map
`VA = offset + 0xC0408000`), its symbols (`E-169`, `E-170`, `E-175`, `E-177`)
and the existing protocol report. No device access, no destructive operation,
no code edits.

**Status.** The *shape* of probe, reset, IRQ and standby timings is recovered
from the factory driver's call graph and constants. The **part number** and
the **rotation sense** remain **UNKNOWN** (see §7 and §8). Timing values that
the firmware never states are recorded as unknown rather than inferred.

---

## 1. Summary

- Boot brings the touch driver up through the kernel init path
  `inferpoint_ts_init` (`0xC041AA98`, initcall slot `0xC0424A60`); there is
  no device-tree entry and no platform-data entry for it. The driver's
  `i2c_driver` binds by the name `cytts_touch` only.
- `inferpoint_ts_probe` (`0xC0686B4C`, size `0x2E8`) does **no I²C**. Its
  timing budget is all GPIO reset and `msleep` calls, plus input-device and
  IRQ setup.
- Reset is on **GPIO 205** (`0xCD`); IRQ is on **GPIO 2**, mapped to **Linux
  IRQ 102** (GPIO + 100 on this board). These numbers are hard-coded in the
  driver; the board client table supplies only the I²C address `0x71`.
- The only I²C activity at boot is therefore **none** in `probe`: the first
  I²C transaction happens later, when `inferpoint_ts_work` is first
  scheduled after an IRQ.
- Resume does **no I²C**; it pulses the reset line, mirroring `probe`.
- Standby (`cytts_touch_earlysuspend`) is the only power-saving I²C write:
  `[0x00, 0x02]`.

---

## 2. Probe timing (`inferpoint_ts_probe`, `0xC0686B4C`)

Observed call-graph order (from the disassembly, as recorded in
`research/unknown-aspects/TOUCH-CONTROLLER-PART-DEEP.md` §3.1):

1. `gpio_request(205, …)` — the reset line.
   - On failure the driver falls through to `gpio_request(2, …)` for the IRQ
     line (the error path is shared).
2. `gpio_pull_updown(2, 1)`.
3. `gpio_direction_input(2)` — IRQ pin configured first.
4. `gpio_direction_output(205, 1)` — reset pin configured high (initial level
   `1`). The observed initial level is a fact; its reset polarity or which
   edge is active is **not** stated by the driver.
5. Sleeps `msleep(100)` and `msleep(500)` around the reset action.
   - These two constants are the whole software timing budget in `probe`. Their
     exact ordering relative to each GPIO edge is not reproduced as an
     independent sequence here; only their presence as `msleep(100)` and
     `msleep(500)` around reset is supported by the kernel text.
6. `input_allocate_device`.
7. `dev_set_drvdata`.
8. Geometry constants written into the input device:
   - `0x320` (800) at `input + 0x33C`
   - `0x258` (600) at `input + 0x340`
9. `input_register_device`.
10. `request_threaded_irq(irq = 102, handler = inferpoint_ts_isr,
    thread = inferpoint_ts_work)`.
11. `register_early_suspend(…)`.

Consequences for the port:

- The controller is given a minimum of `100 ms` and `500 ms` worth of host-side
  delay across probe. These are the only waits a bare-metal driver can
  honestly copy from the firmware.
- No chip-id, version or capability read occurs during these waits, so the
  `msleep` values are **delays the OEM chose**, not durations negotiated with
  the controller. Whether they match the controller's internal power-up or
  reset-recovery time is not known from the bytes.
- The driver's error strings name the lines as `TPS_GPIO_RESET` and
  `TPS_GPIO_IRQ`; the underlying LPD is inferred from the symbol prefix
  `inferpoint_ts_*` and the Inferpoint Systems patent record. The
  `TPS_GPIO_*` strings are the OEM's own wrappers and do not contain a part
  number.

---

## 3. IRQ and work scheduling

The interrupt path is:

```
GPIO 2  (IRQ, hardcoded)  ──►  IRQ 102  ──►  request_threaded_irq
                                       ├─ inferpoint_ts_isr  (0xC0687074)
                                       │      sets flag byte at 0xC0950468
                                       │      disable_irq_nosync
                                       │      schedule_delayed_work(..., 0)
                                       └─ inferpoint_ts_work  (0xC06870AC)
                                              performs the 13-byte transaction
                                              decodes, emits input events
```

Known timing points:

- `inferpoint_ts_isr` is `0x38` bytes; it does no I²C and no GPIO output beyond
  the fact that the IRQ has already fired.
- Work is scheduled with delay `0`, i.e. as soon as the workqueue runs.
- The threaded handler performs the first, and normally the only, I²C
  transaction after boot. On a noise-free boot with no touch, it may not run
  until the first physical touch or spurious edge, so a port that only ever
  reads touch data from IRQ callbacks must tolerate "no first report ever"
  in the idle case.
- The driver emits the full event frame (`finger 0`, optional `finger 1`,
  `SYN_MT_REPORT`, `SYN_REPORT`) from one `i2c_transfer` of 13 bytes; there is
  no separate poll timer visible in the retrieved driver.

What is **not** recoverable from the image in this pass:

- whether `inferpoint_ts_work` re-enables the IRQ after `disable_irq_nosync`,
  or relies on a kernel helper to do so;
- whether the IRQ is edge- or level-triggered on this SoC input;
- whether the IRQ line is pulled up or down externally;
- whether a spurious reset/EXTINT is expected during the `probe` sleeps.

Those are boot-hazard items: a port that re-enables too early can re-enter the
handler while the controller is still settling; one that never re-enables
silently loses all touches.

---

## 4. Reset behaviour on power and boot

### 4.1 First boot

- The controller is not queried for identity at any point. `probe` performs the
  GPIO reset sequence above and registers an input device before any read
  occurs.
- The LCD panel and touch share no visible synchronisation in the driver: the
  touch geometry constants (`800`, `600`) are hard-coded, and the panel
  geometry (`600` × `800`, portrait) is separate. A port that powers the
  controller from a panel rail must ensure the `msleep(100)` / `msleep(500)`
  windows do not race the panel's own reset, but the firmware does not state
  that relationship.
- The reset GPIO starts the sequence at output level `1`; the driver then uses
  sleep timings around the reset action. No later reset is performed from
  `probe`.

### 4.2 Runtime power states

- `cytts_touch_earlysuspend` (called as early suspend from `probe`'s
  registration) issues a separate I²C write:
  - message 0: pointer `0x00`
  - message 1: value `0x02`
  - i.e. the controller's report page selector `0x00` receives `0x02`, which
    the OEM driver treats as standby.
- `cytts_touch_ts_resume` / `_resume` path performs **no I²C**. It pulses
  GPIO 205 the same way `probe` does and then lets the next IRQ/read pick the
  controller up.
- The controller's true internal standby current, wake latency, and whether it
  requires the `0x02` page to be re-initialized are not stated by the kernel.

### 4.3 What happens if the reset timing is wrong

Because the protocol has no chip-id or version read, a failed or too-short
reset looks identical to a working one until the first 13-byte page read
arrives. A port that keeps the `msleep(100)` / `msleep(500)` values and the
GPIO initial level is therefore the safest mechanical copy of the firmware's
behaviour; trimming them is an unvalidated optimization.

---

## 5. Boot placement and registration order

- `inferpoint_ts_init` is an initcall entry at `0xC0424A60`; the driver's own
  banner is `shy  inferpoint_ts_init`. The exact initcall level (module vs.
  late vs. early) is not decoded independently in this document and is left as
  an `INFERRED` property of the symbol-table entry rather than asserted.
- The driver is registered **after** the board I²C client table has already
  registered `cytts_touch` at address `0x71` on bus 1. That table also holds
  `rtc_hym8563` (`0x51`), `act8931` (`0x5B`) and no other touch driver, so
  there is no alternate probe path for the touch part on this board.
- There is no runtime dependency, in the driver we recovered, on the TPS65185
  / ACT8931 / encrypt power path for basic probe: `probe` touches GPIOs and
  input registration only. This does **not** prove the controller's VDD rails
  are not gated by another driver; it only says the `cytts_touch` driver
  assumes the rails are already on when its initcall runs.

---

## 6. Timing-relevant constants to replicate

| item | value | source |
|---|---:|---|
| Reset GPIO | 205 (`0xCD`) | `inferpoint_ts_probe` literals |
| IRQ GPIO | 2 | `inferpoint_ts_probe` |
| Linux IRQ | 102 | `inferpoint_ts_probe` (`GPIO + 100`) |
| I²C bus | 1 | board client table (`cytts_touch`) |
| I²C address | `0x71` | board client table |
| Sleep 1 around reset | `msleep(100)` | `inferpoint_ts_probe` |
| Sleep 2 around reset | `msleep(500)` | `inferpoint_ts_probe` |
| Report page length | 13 bytes | `inferpoint_ts_work` |
| Standby write | `[0x00, 0x02]` | `cytts_touch_earlysuspend` |
| Controller space | 800 × 600 landscape | `input` constants |
| Panel space | 600 × 800 portrait | `PanelGeometry::TB176FL` |

---

## 7. Part number — UNKNOWN

- No part number is recoverable from firmware, strings, call graph or I²C
  reads; `research/unknown-aspects/TOUCH-CONTROLLER-PART-DEEP.md` §8 lists
  every zero-evidence point.
- The `cytts_touch` name, the `inferpoint_*` symbols, the `cyttsp_*`
  hardware-reset naming and the Inferpoint Systems patent record give a
  *family* (Cypress/Infineon InTouch CYTOPS), not a silicon identity.
- Only a better macro photo of the COG mark, a donor FPC of the same
  `-01A-V2` revision, a device-side I²C probe of the controller's own bytes,
  or an OEM datasheet can settle it. Until then, the part number stays open and
  any candidate (CY8CTST341, CY8CTMA340, Inferpoint-labelled variant, etc.)
  remains unconfirmed.

**The part number is UNKNOWN.**

---

## 8. Rotation sense — UNKNOWN

- The controller's coordinate space (`800 × 600` landscape) and the panel's
  (`600 × 800` portrait) are a quarter turn apart, which is a structural fact
  (`research/hardware/TOUCH-PROTOCOL.md` §5).
- Both candidate mappings land inside the panel:
  - `Clockwise`: `(panel_x, panel_y) = (Y_ctrl, 799 - X_ctrl)`
  - `CounterClockwise`: `(panel_x, panel_y) = (599 - Y_ctrl, X_ctrl)`
- Geometry alone cannot discriminate; a ground-truth point at a known panel
  corner is required, and the factory driver hands coordinates through
  unchanged, so the bytes give no sense.
- `TouchRotation` in `crates/platform-rk29/src/touch.rs` keeps both variants
  and marks the choice unknown.

**The rotation sense is UNKNOWN.**

---

## 9. Cross-references

- `research/unknown-aspects/TOUCH-CONTROLLER-PART-DEEP.md` — part / protocol /
  rotation evidence (E-169, E-170, E-177)
- `research/hardware/TOUCH-PROTOCOL.md` — wire protocol and report layout
- `research/kernel/BOARD-CONFIG.md` §3, §6 — board client table and touch GPIOs
- `research/hardware/GPIO-PINMAP.md` — GPIO 205 / 2 / 102
- `research/hardware/POWER-TREE.md` — E-Ink / PMIC power context
- `docs/hardware/HARDWARE-UNKNOWNS.md` — Q-006
- `crates/platform-rk29/src/touch.rs`, `crates/platform-rk29/src/board.rs`
- `docs/hardware/HARDWARE-BRINGUP.md` — bring-up sequencing (in-progress)

No code was modified by this pass.
