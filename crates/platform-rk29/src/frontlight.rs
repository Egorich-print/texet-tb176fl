//! The front light: the factory's brightness ceiling and the PWM seam.
//!
//! The factory's rk29_backlight platform data gives PWM channel 0, muxed
//! onto gpio1b5, a control line on GPIO 186, a poll interval of 100 ms and
//! a brightness ceiling of **52** (E-175, research/kernel/BOARD-CONFIG.md
//! §7). The duty is an 8-bit fraction of the period, inverted; the exact
//! duty is the hardware session's to confirm, so this model stores the
//! factory's level and does not invent a duty formula.
//!
//! The control line's number is the same one the E-Ink driver names
//! RK29_PIN5_PD2, the panel's power line. Whether the two share a net is
//! UNKNOWN until the board is measured; this model therefore does not touch
//! the GPIO.

/// The factory's brightness ceiling: levels 0..=52.
pub const BRIGHTNESS_MAX: u8 = 52;

/// The PWM channel the factory's backlight uses.
pub const PWM_CHANNEL: u8 = 0;

/// The control line the factory names "backlight ctr"; shared-net status is UNKNOWN.
pub const CONTROL_GPIO: u8 = 186;

/// The factory driver's poll interval, in milliseconds.
pub const POLL_MS: u32 = 100;

/// The front light's level.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Frontlight {
    level: u8,
}

impl Frontlight {
    /// A front light at a level, clamped to the factory's ceiling.
    pub const fn new(level: u8) -> Self {
        Frontlight {
            level: if level > BRIGHTNESS_MAX {
                BRIGHTNESS_MAX
            } else {
                level
            },
        }
    }

    /// The current level, 0..=52.
    pub const fn level(&self) -> u8 {
        self.level
    }

    /// Whether the light is off.
    pub const fn is_off(&self) -> bool {
        self.level == 0
    }

    /// Sets the level, clamped. It reports whether anything changed.
    pub fn set_level(&mut self, level: u8) -> bool {
        let next = level.min(BRIGHTNESS_MAX);
        if next == self.level {
            return false;
        }
        self.level = next;
        true
    }

    /// The level as a percentage, rounded.
    pub fn percent(&self) -> u8 {
        ((u32::from(self.level) * 100 + u32::from(BRIGHTNESS_MAX) / 2) / u32::from(BRIGHTNESS_MAX))
            as u8
    }

    /// The level nearest a percentage.
    pub fn from_percent(percent: u8) -> Self {
        let percent = percent.min(100);
        let level = (u32::from(percent) * u32::from(BRIGHTNESS_MAX) + 50) / 100;
        Frontlight::new(level as u8)
    }
}

// ---------------------------------------------------------------------------
// The hardware seam: the factory's own PWM sequence
// ---------------------------------------------------------------------------
//
// The factory's `rk29_backlight` probe programs the PWM in one order and the
// board's live registers were read back on the factory boot
// (`research/unknown-aspects/FRONTLIGHT-DEEP.md` §4;
// `docs/MISSION-STATE.md` §139.8). This module reproduces **that order and
// those values** and nothing else: it never touches GPIO 186, the panel's
// own power line, whose polarity is contested (`FRONTLIGHT-DEEP.md`
// §6.1–6.4) and which this kernel's panel path already drives.
//
// Clock gate: the factory's `pwm` clock object carries gate id **85** at
// `+0x44`; `gate_mode` decodes it as `(85 >> 5) * 4 + 0x5C = 0x64` and
// `85 & 0x1F = 21`, and the gate is **active low** (clear to run). On the
// live factory boot `CLKGATE2_CON` read `0x07CC300E` with bit 21 clear
// while the light was on. `VERIFIED`.
//
// Pin mux: `GPIO1B5` (port 1, pin 13) on PWM0 — the factory's own record
// `gpio1b5_pwm0_name` (file `0x4DF6FC`) and its call site (file
// `0x4046C`); `GPIO1L_CON` is `GRF + 0x50`, the field is bits **27:26**
// and function **1** is the PWM. `VERIFIED`.

use crate::bringup::{Block, Bus, Op};

/// The PWM block's physical base — the factory's `pwm` device at virtual
/// `0xFED50000`, the reference tree's `RK29_PWM_PHYS`. `VERIFIED`.
pub const PWM_BASE: u32 = 0x2005_0000;

/// PWM channel 0's **control** register.
pub const PWM_CTRL: u16 = 0x00;
/// PWM channel 0's **duty** register.
pub const PWM_DUTY: u16 = 0x04;
/// PWM channel 0's **period** register, in counts.
pub const PWM_PERIOD: u16 = 0x08;
/// PWM channel 0's **control mask** register.
pub const PWM_CONTROL_MASK: u16 = 0x0C;

/// The factory's first control write: the mask word it puts in before the
/// control word itself (`0x80`, then `0x09`).
pub const PWM_CTRL_MASK_VALUE: u32 = 0x80;
/// The factory's control word when the channel runs — measured live as
/// `ctl=0x9` on this board. `VERIFIED`.
pub const PWM_CTRL_ON: u32 = 0x09;
/// The factory's period on this board: **18 000** counts (`0x4650`),
/// measured live. `VERIFIED`.
pub const PWM_PERIOD_COUNTS: u32 = 18_000;

/// Offset of `CLKGATE2_CON` inside the CRU — the PWM's gate register.
pub const CRU_CLKGATE2_OFFSET: u16 = 0x64;
/// The PWM's gate bit in [`CRU_CLKGATE2_OFFSET`] — bit **21**, active low.
pub const PWM_GATE_BIT: u32 = 1 << 21;

/// Offset of `GPIO1L_CON` inside the GRF — where `GPIO1B5`'s function
/// field lives.
pub const GRF_GPIO1L_CON: u16 = 0x50;
/// The PWM's pad: `GPIO1B5` — port 1, pin 13, GPIO number 45.
pub const PWM_PIN: (u8, u8) = (1, 13);
/// The pad's field shift inside [`GRF_GPIO1L_CON`] — bits 27:26.
pub const PWM_MUX_SHIFT: u32 = 2 * (PWM_PIN.1 as u32 % 16);
/// The field's mask.
pub const PWM_MUX_MASK: u32 = 0b11 << PWM_MUX_SHIFT;
/// The field's value for **PWM0** (function 1).
pub const PWM_MUX_FUNCTION: u32 = 1 << PWM_MUX_SHIFT;

/// The duty count for a brightness in `0..=255`.
///
/// The factory's own ratio, read back live: brightness **130** gives
/// **9176** = `130 x 18000 / 255` (`0x23D8`), exactly linear in the
/// 0…255 sysfs scale. `VERIFIED` for the one measured point; the linearity
/// is the factory driver's own arithmetic.
pub const fn duty_count(brightness: u8) -> u32 {
    brightness as u32 * PWM_PERIOD_COUNTS / 255
}

/// The factory's enable sequence, as data.
///
/// The order is the factory probe's (`FRONTLIGHT-DEEP.md` §4): the clock
/// gate first (a gated block cannot be programmed), then the pad's function,
/// then the control mask, the control word, the period, the duty and the
/// final `0x00` write to the control register. Every word is recorded, so a
/// host test can check the sequence without hardware.
pub fn enable_ops(brightness: u8) -> [Op; 8] {
    [
        // 1. The PWM's clock gate: active low, so clear bit 21.
        Op::ClearBits {
            block: Block::Cru,
            offset: CRU_CLKGATE2_OFFSET,
            bits: PWM_GATE_BIT,
        },
        // 2. The pad: clear the field, then select function 1 (PWM0).
        Op::ClearBits {
            block: Block::Grf,
            offset: GRF_GPIO1L_CON,
            bits: PWM_MUX_MASK,
        },
        Op::SetBits {
            block: Block::Grf,
            offset: GRF_GPIO1L_CON,
            bits: PWM_MUX_FUNCTION,
        },
        // 3. The factory's control sequence, then the period and the duty.
        Op::Write32 {
            block: Block::Pwm,
            offset: PWM_CONTROL_MASK,
            value: PWM_CTRL_MASK_VALUE,
        },
        Op::Write32 {
            block: Block::Pwm,
            offset: PWM_CONTROL_MASK,
            value: PWM_CTRL_ON,
        },
        Op::Write32 {
            block: Block::Pwm,
            offset: PWM_PERIOD,
            value: PWM_PERIOD_COUNTS,
        },
        Op::Write32 {
            block: Block::Pwm,
            offset: PWM_DUTY,
            value: duty_count(brightness),
        },
        Op::Write32 {
            block: Block::Pwm,
            offset: PWM_CTRL,
            value: 0x00,
        },
    ]
}

/// Turns the front light on at a brightness in `0..=255`.
///
/// Returns the duty count it wrote — the number the console reports, so a
/// dark panel can say whether the light was told to run at all.
pub fn enable(bus: &mut impl Bus, brightness: u8) -> u32 {
    let duty = duty_count(brightness);
    for op in enable_ops(brightness) {
        op.apply(bus);
    }
    duty
}

/// Reads back the PWM's gate and its four registers after [`enable`].
///
/// **Why a read-back and not a belief.** A block whose clock is gated reads
/// as **zeros**, not as an error — the EBC experiment of 2026-12-10
/// (`docs/task.md`). So this line separates "the sequence was written" from
/// "the block received it": if these words are the ones [`enable`] wrote,
/// the PWM is clocked and programmed, and a panel that stays dark is the LED
/// rail's business (GPIO 186), not this block's. If they read zero, the gate
/// or the pad is wrong and GPIO 186 cannot be the explanation.
///
/// Returns `(gate, ctrl, duty, period, control_mask)`.
pub fn read_back(bus: &mut impl Bus) -> (u32, u32, u32, u32, u32) {
    (
        bus.read32(Block::Cru, CRU_CLKGATE2_OFFSET),
        bus.read32(Block::Pwm, PWM_CTRL),
        bus.read32(Block::Pwm, PWM_DUTY),
        bus.read32(Block::Pwm, PWM_PERIOD),
        bus.read32(Block::Pwm, PWM_CONTROL_MASK),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_level_is_clamped_to_the_factory_s_ceiling() {
        assert_eq!(Frontlight::new(0).level(), 0);
        assert_eq!(Frontlight::new(52).level(), 52);
        assert_eq!(Frontlight::new(200).level(), 52);
    }

    #[test]
    fn setting_the_same_level_reports_no_change() {
        let mut light = Frontlight::new(20);
        assert!(!light.set_level(20));
        assert!(light.set_level(21));
        assert_eq!(light.level(), 21);
        assert!(light.set_level(255));
        assert_eq!(light.level(), 52);
    }

    #[test]
    fn off_is_zero_and_full_is_one_hundred() {
        assert!(Frontlight::new(0).is_off());
        assert_eq!(Frontlight::new(0).percent(), 0);
        assert_eq!(Frontlight::new(52).percent(), 100);
        assert_eq!(Frontlight::new(26).percent(), 50);
    }

    #[test]
    fn a_percentage_round_trips_within_one_level() {
        for percent in [0, 1, 25, 50, 75, 99, 100] {
            let level = Frontlight::from_percent(percent).level();
            let back = ((u32::from(level) * 100 + 26) / 52) as u8;
            assert!(
                (i16::from(back) - i16::from(percent)).abs() <= 2,
                "{percent} % -> level {level} -> {back} %"
            );
        }
    }

    #[test]
    fn the_factory_constants_are_recorded() {
        assert_eq!(BRIGHTNESS_MAX, 52);
        assert_eq!(PWM_CHANNEL, 0);
        assert_eq!(CONTROL_GPIO, 186);
        assert_eq!(POLL_MS, 100);
    }

    /// The duty is the factory's own ratio, anchored on the one point that
    /// was read back live: brightness 130 → 9176 on an 18 000-count period.
    #[test]
    fn the_duty_is_linear_in_the_brightness() {
        assert_eq!(duty_count(0), 0);
        assert_eq!(duty_count(130), 9176);
        assert_eq!(duty_count(255), 18_000);
        // Monotonic: a brighter level never dims the lamp.
        let mut previous = 0;
        for level in 0..=255u8 {
            let duty = duty_count(level);
            assert!(duty >= previous, "duty fell at level {level}");
            previous = duty;
        }
    }

    /// The gate and the pad land on the fields the factory's live read
    /// proved: CRU+0x64 bit 21, GRF+0x50 bits 27:26 function 1.
    #[test]
    fn the_pwm_gate_and_the_pad_land_on_the_measured_fields() {
        assert_eq!(Block::Pwm.base(), 0x2005_0000);
        assert_eq!(Block::Pwm.size(), 0x0000_1000);
        assert_eq!(Block::Cru.base() + CRU_CLKGATE2_OFFSET as u32, 0x2000_0064);
        assert_eq!(Block::Grf.base() + GRF_GPIO1L_CON as u32, 0x2000_8050);
        assert_eq!(PWM_PIN, (1, 13));
        assert_eq!(
            PWM_PIN.0 as u32 * 32 + PWM_PIN.1 as u32,
            45,
            "GPIO1B5 is GPIO 45"
        );
        assert_eq!(PWM_MUX_SHIFT, 26);
        assert_eq!(PWM_MUX_MASK, 0b11 << 26);
        assert_eq!(PWM_MUX_FUNCTION, 1 << 26);
    }

    /// The read-back hands back the words the sequence wrote — the line a
    /// dark panel needs, because a gated block reads as zeros.
    #[test]
    fn the_read_back_returns_the_words_the_sequence_wrote() {
        use crate::bringup::{Block, Bus};

        struct Mem {
            entries: [(Block, u16, u32); 16],
            len: usize,
        }
        impl Bus for Mem {
            fn read32(&mut self, block: Block, offset: u16) -> u32 {
                let mut index = self.len;
                while index > 0 {
                    index -= 1;
                    let (b, o, v) = self.entries[index];
                    if b == block && o == offset {
                        return v;
                    }
                }
                0
            }
            fn write32(&mut self, block: Block, offset: u16, value: u32) {
                if self.len < self.entries.len() {
                    self.entries[self.len] = (block, offset, value);
                    self.len += 1;
                }
            }
        }

        let mut bus = Mem {
            entries: [(Block::Cru, 0, 0); 16],
            len: 0,
        };
        let written = enable(&mut bus, 130);
        let (gate, ctrl, duty, period, mask) = read_back(&mut bus);
        assert_eq!(written, 9176, "the enable says what it wrote");
        assert_eq!(duty, written);
        assert_eq!(period, 18_000);
        assert_eq!(ctrl, 0, "the factory's last control write is 0");
        assert_eq!(mask, 0x09, "the control word the factory runs with");
        assert_eq!(gate & PWM_GATE_BIT, 0, "bit 21 clear = the clock runs");
    }

    /// The whole sequence, in the factory's order and with its values.
    #[test]
    fn the_enable_sequence_is_the_factory_s_and_nothing_else() {
        let ops = enable_ops(130);
        assert_eq!(
            ops[0],
            Op::ClearBits {
                block: Block::Cru,
                offset: CRU_CLKGATE2_OFFSET,
                bits: PWM_GATE_BIT,
            }
        );
        assert_eq!(
            ops[1],
            Op::ClearBits {
                block: Block::Grf,
                offset: GRF_GPIO1L_CON,
                bits: PWM_MUX_MASK,
            }
        );
        assert_eq!(
            ops[2],
            Op::SetBits {
                block: Block::Grf,
                offset: GRF_GPIO1L_CON,
                bits: PWM_MUX_FUNCTION,
            }
        );
        assert_eq!(
            ops[3],
            Op::Write32 {
                block: Block::Pwm,
                offset: PWM_CONTROL_MASK,
                value: 0x80,
            }
        );
        assert_eq!(
            ops[4],
            Op::Write32 {
                block: Block::Pwm,
                offset: PWM_CONTROL_MASK,
                value: 0x09,
            }
        );
        assert_eq!(
            ops[5],
            Op::Write32 {
                block: Block::Pwm,
                offset: PWM_PERIOD,
                value: 18_000,
            }
        );
        assert_eq!(
            ops[6],
            Op::Write32 {
                block: Block::Pwm,
                offset: PWM_DUTY,
                value: 9176,
            }
        );
        assert_eq!(
            ops[7],
            Op::Write32 {
                block: Block::Pwm,
                offset: PWM_CTRL,
                value: 0,
            }
        );
        // Nothing in the sequence touches GPIO 186, the panel's own power
        // line: its polarity is contested and the panel path already drives
        // it. This is the guard that keeps the light additive.
        for op in ops {
            if let Op::DriveGpio { pin, .. } = op {
                panic!(
                    "the front light must not drive GPIO {}: the panel path owns it",
                    pin.number
                );
            }
        }
    }
}
