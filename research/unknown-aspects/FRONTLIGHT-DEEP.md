# RK29 backlight driver deep analysis — PWM, channel and leakage

**Status:** reverse-engineering analysis. No code changed; no source edits in `crates/`.  
**Deliverable:** `research/unknown-aspects/FRONTLIGHT-DEEP.md`  
**Date:** 2026-11-06.  
**Driver name in the factory kernel:** `rk29_backlight` (platform device class `rk28_bl`; backlight class name `rk28_bl`).

## 1. Why this matters

The factory front-light is the only illumination of the 600x800 grey-scale E-Ink
panel. It is also the peripheral still marked unrecovered (`research/audit/SOFTWARE-GAP-AUDIT.md` #17, `Q-005`, `H-008`). The question is not only
"which PWM pin?" but "what else does that same pin do while the lamp is being driven?".

## 2. Sources and confidence

- Recovered kernel Image + `System.map` (`rk29_backlight*` symbols): probes, register
  sequence, GPIOs, work queue. **VERIFIED** (disassembly).
- Kernel literals: `"backlight ctr"`, `"RK29_PIN5_PD2"`, `"gpio1b5_pwm0_name"`,
  `"rk28_bl"`. **VERIFIED**.
- `research/kernel/BOARD-CONFIG.md` §7-§8 and `crates/platform-rk29/src/board.rs`:
  PWM 0, 100 ms, 52, GPIO 186. **VERIFIED**.
- RK29 reference: PWM virtual base `0xFED50000`. **VERIFIED** define; virtual base is the established reference value.
- E-Ink power path (`E-174`, `EBC_GPIO_PANEL_POWER`): GPIO 186 as panel power/standby. **INFERRED** from recovered behaviour and board notes.

Anything `INFERRED` below has not been measured on hardware. Anything `UNKNOWN` cannot be decided from bytes.

## 3. Driver identity and sysfs shape

- Platform registration and class device name is `rk28_bl`, although driver symbols are
  `rk29_backlight*`. This matches `/sys/class/backlight/rk28_bl/brightness`
  (`VERIFIED`, `elf_00` @ `0x0172CE40`).
- User-space / UI HAL (`elf_00`) also knows `/sys/class/leds/lcd-backlight/brightness`
  and `/als`, `/registers` (`E-041`).
- There is no separate light rail: the control/dim side is the same GPIO that the
  E-Ink driver uses for panel power (section 6).

## 4. PWM: base, channel and programming

- Virtual PWM base: `0xFED50000`.
- Registers used:
  - `+0x00` function hook / initial write
  - `+0x04` duty
  - `+0x08` period
  - `+0x0C` control word (mask, then `0x09`)
- Channel: **0**.
- Pin: `gpio1b5`, muxed to SoC PWM0 via
  `rk29_mux_api_set("gpio1b5_pwm0_name", 1)`.
- Clock path: `"pwm"` clock / `clk_get_rate`, rate divided by 1000; the period
  count (`sl`) is half of that value.

Probe sequence (`rk29_backlight_probe`, `0xC059A9D4`):

1. platform callbacks for init/deinit/suspend/resume;
2. `backlight_device_register` as `rk28_bl`;
3. `"pwm"` clock acquisition;
4. `rk29_mux_api_set("gpio1b5_pwm0_name", 1)`;
5. `rk29_backlight_io_init`;
6. program:
   - `0xFED5000C = 0x80`
   - `0xFED5000C = 0x09`
   - `0xFED50008 = sl` (period)
   - `0xFED50004 = sb` (`1` when the board field is unset)
   - `0xFED50000 = 0x00`
7. `clk_enable`;
8. `msleep(50)`;
9. `__gpio_set_value(GPIO 186, 1)` (from `io_init`);
10. `register_early_suspend`.

**Duty is inverted** in `rk29_bl_update_status` (`0xC059A5C4`): the level is
subtracted from `0xFF` (unless the private "direct" flag is set), multiplied by
the period count and divided by 255. Brightness 0 yields full duty; brightness 255
yields duty 0. The light's off decision is therefore "full PWM", not zero.

Board defaults in this repository:

- PWM channel: `0`
- PWM pin: `gpio1b5`
- Control GPIO: `186`
- Poll interval: `100 ms`
- Driver saturation ceiling: `52` (`0x34`)

## 5. Poll interval and saturation behaviour

`rk29_backlight_work_func` resends the userspace level every **100 ms** through
`rk29_bl_update_status`. Sysfs writes are continuously reinforced by the driver.

Saturation logic in probe (around `0xC059AA08`):

- platform field at `+0x18` is checked against `0xFF`;
- if it is greater than `0xFF`, it is replaced by `0x34` and `52` becomes the
  effective ceiling;
- `max_brightness` is initialized to `0xFF`, so displayed level and PWM
  headroom are not the same knob.

The port must therefore keep the `0-255` work register and the displayed ceiling
of `52` separate. Whether 52 is a duty-ratio limit or a discrete count is
**UNKNOWN** (`Q-005`, `H-008`).

## 6. Control GPIO 186 — the shared line

`rk29_backlight_io_init` (`0xC0448460`):

1. `rk29_mux_api_set("gpio1b5_pwm0_name", 1)`;
2. `gpio_request(0xBA = 186, "backlight ctr")`, retrying with `gpio_free(186)`
   if the request fails;
3. `gpio_direction_output(186, 0)`;
4. `__gpio_set_value(186, 0)`;
5. after probe's 50 ms sleep: `__gpio_set_value(186, 1)`.

`rk29_backlight_io_deinit` (`0xC0448644`):

1. `gpio_direction_output(186, 0)`;
2. `__gpio_set_value(186, 0)`;
3. `gpio_free(186)`;
4. `msleep(100)`;
5. `rk29_mux_api_set("gpio1b5_pwm0_name", 0)`.

Thus the control GPIO is active-high in ordinary I/O programming, while the PWM
duty path is inverted. Both together produce the observed lighting behaviour.

### 6.1 The same pin is the E-Ink panel power line

- E-Ink platform symbol `RK29_PIN5_PD2` resolves to `5 * 32 + 26 = 186`,
  described as the panel power/standby line;
- factory drives GPIO 186 **high** to power the panel **down** and low to power
  it up (`EBC_GPIO_PANEL_POWER`, active low);
- the backlight driver also prints `RK29_PIN5_PD2` in suspend paths.

Therefore one physical pin is used as "panel power" by the E-Ink block and as
"backlight enable/control" by the LED block. Shared ownership is the core of
the leakage risk.

### 6.2 Suspend/resume

`rk29_backlight_pwm_suspend` (`0xC04483A0`):

1. `rk29_mux_api_set("gpio1b5_pwm0_name", 0)`;
2. state byte = 0;
3. read/print GPIO 186 with `isIrqWake`;
4. request GPIO 45 (`0x2D`), direction output, value 0;
5. `__gpio_set_value(186, 0)`.

`rk29_backlight_pwm_resume` (`0xC0448570`):

1. `gpio_free(45)`;
2. re-mux PWM0;
3. read/print GPIO 186;
4. `get_suspend_state`: if state is 1 or 2, only log "idle backlight resume";
   otherwise wait 80 ms, then 300 ms, then set GPIO 186 output/value `1` and clear
   state;
5. always end with read/print of GPIO 186.

Shutdown (`rk29_backlight_shutdown`, `0x059A648`) performs a two-phase settle:

- set brightness to its shifted form and re-run `update_status`;
- roughly 100 delay iterations;
- a second near-zero settle;
- 100 more delay iterations;
- finally level `0xFF` with inverted mapping, i.e. fully off.

## 7. Leakage analysis

All items are **INFERRED** unless marked **VERIFIED**. None was bench-measured,
because this file is produced under the no-code-edit / no-device-write
constraint.

### 7.1 Shared-pin electrical coupling (high confidence)

- Any change of GPIO 186 direction or level while the other block still believes
  it owns the pin can inject a transient into the E-Ink panel power supply;
- the off decision is "duty approximately 0" because of the inverted path, not
  electrically idle duty, so a 100 ms worker update can re-light the pin while
  the panel is high-impedance;
- the VCOM line, GPIO 209, is discussed with backlight-related wording in kernel
  text and can back-feed when the panel is in standby.

The same `backlight ctr` string names the exact pin that the E-Ink path calls
`RK29_PIN5_PD2`.

### 7.2 Software race on the shared state (medium confidence)

- The brightness worker runs every 100 ms without evident mutual exclusion with
  panel power transitions;
- `rk29_bl_update_status` writes `0xFED50004` directly from that worker, so a
  simultaneous panel power-down on GPIO 186 can overlap a duty update;
- the suspend shim drives the pin low and touches GPIO 45 before the panel has
  necessarily been turned off, leaving the LED likely floating.

### 7.3 "Ceiling 52" is not obviously a PWM count (medium confidence)

- The probe clamps only when a field exceeds 0xFF, so 52 is most likely a
  displayed level, not a duty-count cap;
- the PWM period is on the order of 500 Hz to 1 kHz depending on the RK29 clock;
  the port should not tune away from the factory frequency without ghosting
  tests;
- teardown clears work, disables the early-suspend hook, disables and puts the
  PWM clock, and calls the board callback; there is no stronger "safe off"
  reset, so the last-written duty can survive.

### 7.4 GPIO 45 is an undecoded second pin (UNKNOWN)

`rk29_backlight_pwm_suspend` acquires and drives GPIO 45 and sometimes frees it
only on resume. Its role is not identified by this pass, so dropping it from a
port would be unsafe.

## 8. Remaining unknowns

- `H-008`: LED electrical arrangement, resulting PWM frequency and duty;
- `Q-005`: channel now verified, levels and mapping are not;
- identity and necessity of GPIO 45;
- ALS behaviour at `/sys/class/leds/lcd-backlight/als`;
- meaning of `/registers`;
- whether the 50 ms and 80+300 ms timings are panel-chain or LED requirements.

## 9. Port consequences (planning only; no code)

1. Do not share GPIO 186 with the E-Ink enable in firmware unless sequencing
   exactly follows the factory order and delays.
2. Keep PWM channel 0 separate from the control level; allow at least one full
   100 ms worker interval after a panel change.
3. Safe off means `GPIO186 = 0`, PWM duty `0`, PWM clock gated, not merely
   "level zero under inverted mapping".
4. Do not enumerate 53 LED levels until hardware confirms the stepping.
5. Before any production change, step brightness from 0 to 52 in 1-unit
   increments while observing current and panel glow.

## 10. Validation performed

- Recovery tooling inspected; no new flashing or device write occurred.
- No code was edited, so the mission gate was not required to run; quoted facts
  come from the gate-generated evidence in the repository.
- Addresses are kernel virtual/kernel-file pairs, not bare-metal constants.

**Bottom line:** channel 0 on `gpio1b5` controls an inverted PWM whose control
GPIO is not private. It is GPIO 186, the E-Ink panel's power/standby line. The
ceiling 52 is a documented saturation constant, but its pin mapping must be
bench-measured. Until then the safe decision is to model "light enable" and
"panel power" separately even when they share a trace, and never update one from
the other's worker.
