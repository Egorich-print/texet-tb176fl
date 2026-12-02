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
}
