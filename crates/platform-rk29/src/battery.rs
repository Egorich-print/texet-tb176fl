//! The battery gauge: the factory's ADC formula and its charge curve.
//!
//! The board has **no fuel gauge** (E-196). The battery's voltage is the
//! SoC's own ADC, and the pack's remaining charge is the **factory kernel's
//! charge curve**, read out of rk2906-battery's platform data
//! (E-175, research/kernel/BOARD-CONFIG.md §8):
//!
//!    3540->3610  3715->3672  3798->3705  3825->3734  3841->3764  3864->3808
//!    3930->3845  3997->3964  4047->4034  4144->4120  4200->4120
//!    (empty below 3420 mV)
//!
//! The ADC reading converts as raw * 5000 / 1024 mV. The ADC **channel** is
//! a runtime property and stays UNKNOWN; this module is the arithmetic
//! between a raw reading and a percentage, not an ADC driver.
//!
//! The low-battery and charge-ok signals are GPIOs 130 and 131; their
//! polarity is the factory driver's, and the hardware session confirms it.

/// The ADC's full-scale voltage, in millivolts — the factory's constant.
pub const ADC_FULL_SCALE_MV: u32 = 5000;

/// The divisor in the factory's conversion (raw * 5000 / 1024).
pub const ADC_MAX_RAW: u32 = 1024;

/// The voltage at which the curve calls the pack empty.
pub const EMPTY_MV: u32 = 3420;

/// The pack's remaining charge at the top of the curve, in mAh.
pub const FULL_MAH: u32 = 4120;

/// The GPIO the factory driver reads as "battery low".
pub const LOW_BATTERY_GPIO: u8 = 130;

/// The GPIO the factory driver reads as "charge ok".
pub const CHARGE_OK_GPIO: u8 = 131;

/// The factory's charge curve: (millivolts, remaining mAh), ascending.
pub const CHARGE_CURVE: [(u32, u32); 11] = [
    (3540, 3610),
    (3715, 3672),
    (3798, 3705),
    (3825, 3734),
    (3841, 3764),
    (3864, 3808),
    (3930, 3845),
    (3997, 3964),
    (4047, 4034),
    (4144, 4120),
    (4200, 4120),
];

/// The voltage a raw 10-bit ADC reading means, as the factory computes it.
pub fn voltage_mv(raw: u16) -> u32 {
    u32::from(raw) * ADC_FULL_SCALE_MV / ADC_MAX_RAW
}

/// The remaining charge at a voltage, in mAh.
///
/// Below EMPTY_MV the curve says empty; above its last point the pack is
/// full. Between points the curve is interpolated linearly — the factory's
/// table is the shape, not a set of thresholds.
pub fn remaining_mah(voltage_mv: u32) -> u32 {
    if voltage_mv <= EMPTY_MV {
        return 0;
    }
    if voltage_mv >= CHARGE_CURVE[CHARGE_CURVE.len() - 1].0 {
        return FULL_MAH;
    }
    // Between "empty" and the curve's first point: the table starts at
    // 3540 mV, but a pack at 3420…3540 mV is not at zero charge either. The
    // missing segment runs from (EMPTY_MV, 0) to the first point.
    let (first_mv, first_mah) = CHARGE_CURVE[0];
    if voltage_mv < first_mv {
        let span = first_mv - EMPTY_MV;
        return first_mah * (voltage_mv - EMPTY_MV) / span;
    }
    for pair in CHARGE_CURVE.windows(2) {
        let (x0, y0) = pair[0];
        let (x1, y1) = pair[1];
        if voltage_mv <= x1 {
            let dy = i64::from(y1) - i64::from(y0);
            let dx = i64::from(x1) - i64::from(x0);
            if dx == 0 {
                return y1;
            }
            let offset = dy * i64::from(voltage_mv - x0) / dx;
            return (i64::from(y0) + offset) as u32;
        }
    }
    FULL_MAH
}

/// The remaining charge as a percentage, rounded to the nearest unit.
pub fn percent(voltage_mv: u32) -> u8 {
    let mah = remaining_mah(voltage_mv);
    let value = (mah * 100 + FULL_MAH / 2) / FULL_MAH;
    value.min(100) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_adc_conversion_is_the_factory_s() {
        assert_eq!(voltage_mv(0), 0);
        assert_eq!(voltage_mv(512), 2500);
        assert_eq!(voltage_mv(1023), 4995);
    }

    #[test]
    fn the_curve_s_own_points_are_exact() {
        for (mv, mah) in CHARGE_CURVE {
            assert_eq!(remaining_mah(mv), mah, "{mv} mV");
        }
    }

    #[test]
    fn the_empty_and_full_ends_are_flat() {
        assert_eq!(remaining_mah(0), 0);
        assert_eq!(remaining_mah(EMPTY_MV), 0);
        assert_eq!(remaining_mah(EMPTY_MV - 1), 0);
        assert_eq!(remaining_mah(4200), FULL_MAH);
        assert_eq!(remaining_mah(5000), FULL_MAH);
    }

    #[test]
    fn between_two_points_the_charge_is_between_them() {
        let middle = (3540 + 3715) / 2;
        let mah = remaining_mah(middle);
        assert!((3610..=3672).contains(&mah), "{middle} mV -> {mah} mAh");
    }

    #[test]
    fn the_charge_never_falls_as_the_voltage_rises() {
        let mut previous = 0;
        for mv in 3000..=4300 {
            let mah = remaining_mah(mv);
            assert!(mah >= previous, "the curve fell at {mv} mV");
            previous = mah;
        }
    }

    #[test]
    fn the_percentage_is_bounded_and_sensible() {
        assert_eq!(percent(EMPTY_MV), 0);
        assert_eq!(percent(4200), 100);
        assert_eq!(percent(5000), 100);
        assert_eq!(percent(3610), 88);
        for mv in 3000..=4300 {
            assert!(percent(mv) <= 100);
        }
    }

    #[test]
    fn the_gpio_numbers_are_the_factory_s() {
        assert_eq!(LOW_BATTERY_GPIO, 130);
        assert_eq!(CHARGE_OK_GPIO, 131);
    }
}
