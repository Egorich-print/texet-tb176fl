# rk29_backlight: PWM channel, brightness-52 curve, GPIO 186 and polarity

**Status:** reverse-engineering analysis. No code changed; no writes to device or firmware.

**Deliverable:** `research/unknown-aspects-wave2/FRONTLIGHT-CURVE.md`
**Date:** 2026-11-06.
**Driver in factory kernel:** `rk29_backlight` (platform class `rk28_bl`; sysfs backlight name `rk28_bl`; user space also knows `/sys/class/leds/lcd-backlight/brightness`, `/als`, `/registers` -- `E-041`).
**Supersedes in scope:** extends `research/unknown-aspects/FRONTLIGHT-DEEP.md` with recovered update path and brightness curve.

---

## 1. Sources

| Source | Role | Confidence |
|---|---|---|
| `recover_factory/kernel_0.Image` + recovered `System.map` | `rk29_backlight_*`, `rk29_bl_*` symbols and machine code | `VERIFIED` (disassembly) |
| Kernel strings: `backlight ctr`, `gpio1b5_pwm0_name`, `RK29_PIN5_PD2`, `rk28_bl` | names on the shared pin | `VERIFIED` |
| `research/kernel/BOARD-CONFIG.md` section 7 and `crates/platform-rk29/src/board.rs` | PWM 0, 100 ms, 52, GPIO 186 | `VERIFIED` |
| `research/unknown-aspects/FRONTLIGHT-DEEP.md` | IoInit/deInit/suspend/resume, shared-pin leakage model | `VERIFIED`/`INFERRED` as labelled there |

Disassembly uses virtual addresses with base `0xC0408000`; e.g. `rk29_bl_update_status` = `0xC059A5C4` (image offset `0x1925C4`).

---

## 2. Summary

1. PWM frequency is fixed at about 2 kHz. In probe period count is `sl = pwm_clk_rate / 2000`, and `update_status` reuses it, so `f = clk / sl ~ 2000 Hz` independent of the exact Rockchip clock.
2. The recoverable `0x34` (52) field is not a plain "max" in the update path. The measured branch is `strlt`: when incoming level is below the field, it is raised to 52. Observed behaviour is a **low-side clamp / floor**, not a hard upper ceiling; the field remains the probe saturation constant and the two readings still have to be reconciled on hardware.
3. Polarity is selectable at runtime. `update_status` either inverts (`255 - level`) or not, depending on platform-data flag `+0x04`. Probe sets that flag to `sl` when it starts zero and to `0` otherwise, so its final meaning is ambiguous.
4. The resulting brightness curve is piecewise linear: flat below 52 through the clamp and linear from 52 to 255. Duty is `level*period/255` or `(255-level)*period/255` depending on the polarity flag.
5. GPIO 186 remains the central ambiguity. The same physical line is "backlight enable" for the LED block (active high in IoInit) and "E-Ink panel power" for the E-Ink block (active low). The driver's inverted PWM path and control-GPIO path work in opposite electrical directions on that shared trace.

---

## 3. PWM programming recovered

- Virtual PWM base: `0xFED50000`; channel 0, on `gpio1b5` via `rk29_mux_api_set("gpio1b5_pwm0_name", 1)`.
- Registers used: `+0x00` function/reset (`0x00`), `+0x04` duty, `+0x08` period (`sl`), `+0x0C` control word (`0x80` then `0x09`).
- Frequency: about 2 kHz (`period count = clk / 2000`).
- Clock: `clk_get("pwm")` plus `clk_get_rate`; rate divided by 1000 and then by 2.

Probe sequence (`rk29_backlight_probe`, `0xC059A9D4`):

1. platform callbacks (init/deinit/suspend/resume);
2. `backlight_device_register` as `rk28_bl`;
3. acquire `"pwm"` clock; platform field `+0x18` is compared with `0xFF` and, if greater, overwritten with `0x34` (52);
4. `rk29_mux_api_set("gpio1b5_pwm0_name", 1)`;
5. `rk29_backlight_io_init`: request GPIO 186 as output 0, set to 1 after the probe delay;
6. program control `0x80`, period `sl`, duty `sb`, function `0x00`, control `0x09`;
7. `clk_enable`;
8. `msleep(50)`;
9. `__gpio_set_value(GPIO 186, 1)`;
10. `register_early_suspend`.

Duty path in `rk29_bl_update_status` (`0xC059A5C4`):

```text
period = *PWM_PERIOD;              // 0xFED50008
if (direct == 0)                   // r3 == 0 path
    level = 255 - level;           // inverted
duty = (level * period) / 255;     // unsigned divide
*PWM_DUTY = duty;                  // 0xFED50004
```

- with `direct == 0`, brightness 0 gives 100% duty and brightness 255 gives 0 duty;
- with `direct != 0`, duty rises with brightness.

The driver reinforces the written level every 100 ms (`rk29_backlight_work_func`).

---

## 4. Brightness 52: saturation and clamp

### 4.1 What the 52 field is

Platform data offsets used by the driver:

| Offset | Observed use | Meaning (best fit) |
|---|---|---|
| `+0x00` | feeds PWM base calculation, result `0xFED50000` | clock/channel descriptor, collapses to channel 0 |
| `+0x04` | `0` -> initial duty `sl`, otherwise `0`; also invert/direct selector in `update_status` | polarity/direct flag, ambiguous (section 6) |
| `+0x18` | if `> 0xFF`, replaced by `0x34`; update path compares requested level against it | saturation/limit field; 52 is recovered representative value (`H-008`, `Q-005`) |

Probe saturation logic:

```text
if (platform[0x18] > 0xFF) platform[0x18] = 0x34;
```

So 52 is the driver's own safe representative value, not an accidental threshold. `max_brightness` is still initialised to `0xFF` (255), so the userspace range remains 0...255 while the hardware/saturation side uses the separate 52-centred scale.

### 4.2 Observed clamp in `update_status`

Recovered update code:

```text
r2 = platform[0x18];   // typically 52
r1 = current level;    // requested/backlight level path
if (r1 < r2) store r2; // strlt: raise low values to the field
```

Thus the **observed** behaviour is a **floor at 52**, not a ceiling:

- requested 0...51 are forced to 52;
- requested 52...255 pass through unchanged;
- the result is then inverted or not, depending on polarity flag, and converted to a duty count.

This deliberately contradicts the looser "ceiling 52" wording in `FRONTLIGHT-DEEP.md`; the measured branch is `strlt`, so a port model must treat 52 as minimum drive level first and must not silently rename it. Whether it is best called a safety floor or a saturation clamp can only be settled by bench current measurement (`H-008`).

### 4.3 Normalized curve

For `direct == 0` (inverted path) the normalized duty is `(255 - L_eff) / 255`; for `direct != 0` it is `L_eff / 255`, where `L_eff = max(requested, 52)` from the observed floor. Frequency stays about 2 kHz.

| Requested | Effective `L` | Inverted duty (%) `direct=0` | Direct duty (%) `direct=1` |
|---:|---:|---:|---:|
| 0 | 52 | 79.6 | 20.4 |
| 10 | 52 | 79.6 | 20.4 |
| 51 | 52 | 79.6 | 20.4 |
| 52 | 52 | 79.6 | 20.4 |
| 80 | 80 | 68.6 | 31.4 |
| 128 | 128 | 49.8 | 50.2 |
| 200 | 200 | 21.6 | 78.4 |
| 255 | 255 | 0.0 | 100.0 |

- in the inverted path the lamp's lowest PWM state is already about 80% of the pulse, i.e. the 52 region is a high-duty floor, which reads as "minimum light" only if LED intensity is active-low relative to the pin;
- the direct path gives the more intuitive 20.4% minimum at 52;
- choosing between these is exactly the polarity ambiguity in section 6, so **the curve cannot be finalised without bench measurement**.

Do not enumerate 53 discrete user LED levels or tune frequency away from about 2 kHz before hardware confirms stepping (`Q-005`, `H-008`).

---

## 5. Level work register vs. displayed ceiling

- `max_brightness = 0xFF` (255): the displayed/userspace range.
- Platform field `+0x18` (52): the drive/saturation side that enters duty conversion.
- The 100 ms worker re-sends the level through `update_status` continuously, so once a value is written it is reinforced every worker interval. Any safe-off sequence must account for this reinforcement.

Shutdown (`rk29_backlight_shutdown`, `0xC059A648`) is a two-phase settle: it re-runs inverted `update_status` at a shifted level, waits roughly 100 delay iterations, performs a second near-zero settle, waits again, then finally writes level `0xFF` through the inverted mapping (duty 0). This confirms the firmware idea of "off" is **duty 0 on the PWM**, not merely "level 0 under inverted mapping".

---

## 6. GPIO 186 and polarity ambiguity

### 6.1 What the driver does with the pin

`rk29_backlight_io_init` (`0xC0448460`):

1. `rk29_mux_api_set("gpio1b5_pwm0_name", 1)` -- put `gpio1b5` on PWM0;
2. `gpio_request(186, "backlight ctr")`, retrying with `gpio_free(186)` on failure;
3. `gpio_direction_output(186, 0)`;
4. `__gpio_set_value(186, 0)`;
5. after probe's 50 ms sleep: `__gpio_set_value(186, 1)`.

`rk29_backlight_io_deinit` (`0xC0448644`):

1. `gpio_direction_output(186, 0)`;
2. `__gpio_set_value(186, 0)`;
3. `gpio_free(186)`;
4. `msleep(100)`;
5. `rk29_mux_api_set("gpio1b5_pwm0_name", 0)`.

So the I/O side of the backlight treats GPIO 186 as **active high** (it ends up high while the lamp is being driven).

### 6.2 Same physical pin is E-Ink panel power line

- `RK29_PIN5_PD2 = 5 * 32 + 26 = 186`, port 5, bank D, pin 2.
- The E-Ink driver names this pin `RK29_PIN5_PD2` and the board constant is `EBC_GPIO_PANEL_POWER = 186`.
- The E-Ink path is **active low**: it drives GPIO 186 high to power the panel down (`ebc_power_off`) and low to power it up.

Therefore one trace is both "lamp enable" for the LED block and "panel power" for the E-Ink block, and the two blocks interpret its active level in **opposite** directions. The board does not give that line to one driver exclusively (`FRONTLIGHT-DEEP.md` section 6.1).

### 6.3 Second ambiguity: PWM duty polarity

- flag `+0x04 == 0` => `rk29_backlight` selects inverted PWM duty (low/zero platform data turns this on);
- flag `+0x04 != 0` => `direct`, no inversion;

but the recovered flag value is not a clean boolean. Probe sets it to `sl` (the period count, a large number) when it starts zero, and to `0` otherwise. That value then masquerades as the polarity selector in `update_status`. So **whether board wiring is actually active-high or active-low cannot be decided from the recovered bytes**; changing that field is enough to turn a dimmer into a brightener.

### 6.4 Suspend/resume and GPIO 45

`rk29_backlight_pwm_suspend` (`0xC04483A0`):

1. demux PWM0 to 0;
2. set state byte 0;
3. read/print GPIO 186 with `isIrqWake`;
4. request GPIO 45, direction output, value 0;
5. `__gpio_set_value(186, 0)`.

`rk29_backlight_pwm_resume` (`0xC0448570`):

1. `gpio_free(45)`;
2. re-mux PWM0;
3. read/print GPIO 186;
4. if saved state is 1 or 2, log "idle backlight resume";
5. otherwise wait 80 ms, then 300 ms, then set GPIO 186 output to 1 and clear state;
6. always read/print GPIO 186 at the end.

GPIO 45 remains unidentified and must not be dropped from a port (`FRONTLIGHT-DEEP.md` section 7.4, `UNKNOWN`).

---

## 7. Leakage model update

All items are `INFERRED` unless `VERIFIED`; none was bench-measured.

1. **Shared active-level contradiction (high confidence).** Because GPIO 186 is active-high for the LED path and active-low for the panel path, a value left on the trace by one block is, to the other block, the opposite power state. A poll-driven PWM worker (100 ms) can therefore re-assert the lamp while the panel is being powered down.
2. **Inversion plus floor dead zone (medium confidence).** Under the inverted path, levels below 52 are clamped to 52 and then mapped to about 80% duty. The lamp is never PWM-dark through the low-count region, consistent with firmware offering coarse safe steps rather than a continuous 0...100% range.
3. **Safe off is explicit, not level 0 (high confidence).** The firmware shutdown sequence writes duty 0 on the PWM and gates the control pin; relying on "level zero" is not equivalent because of inversion.
4. **VCOM backfeed (medium confidence).** GPIO 209, `EBC_GPIO_VCOM`, is discussed in the same backlight-related wording and can back-feed when the panel is in standby.

---

## 8. Remaining unknowns

- `H-008`: LED electrical arrangement, resulting PWM frequency and duty, and whether 52 is a true floor or a practical ceiling at light level;
- `Q-005`: exact channel/levels/mapping (channel is verified as 0, levels are not);
- the actual value of the platform `+0x04` polarity flag on this board and the intended meaning of its `sl`/`0` encoding;
- the role of GPIO 45 and the 50 ms / 80 ms / 300 ms timings (panel chain vs LED requirement);
- whether `/als` and `/registers` in the HAL alter the same field or a different register bank;
- whether the floor at 52 is enforced only in software or reflects a minimum sustaining current for the panel/LED rail.

## 9. Port consequences (planning only; no code)

1. Model "lamp enable" and "panel power" as separate ownership states even when they share GPIO 186; never update one from the other's 100 ms worker.
2. If inverting or direct-driving PWM, choose polarity explicitly and make it a documented constant; do not inherit the recovered flag's ambiguous encoding.
3. Treat 52 as a low-side clamp until hardware says otherwise; expose 0...255 to userspace but do not promise anything below the clamp.
4. Safe off means: control GPIO 186 = 0, PWM duty 0, PWM clock gated, control word reset, worker stopped. Level-zero alone is not safe off.
5. Keep PWM at about 2 kHz and amplitude stepping coarse until bench current/ghosting tests exist.

## 10. Validation performed

- Recovered kernel disassembly read directly (`rk29_bl_update_status`, `rk29_backlight_probe`, `rk29_backlight_shutdown`, `rk29_backlight_io_init`) via the recovered Image; no new flashing or device writes.
- No code was edited, so mission gate was not required for the doc. Constants and symbol addresses are cross-checked against recovered `System.map`.
- Normalized percentages above are arithmetic on the recovered formula, not bench data. All electrical conclusions about GPIO 186 remain `INFERRED`.
