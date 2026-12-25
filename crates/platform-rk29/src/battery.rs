//! Battery voltage and the OEM's raw percentage, before status corrections
//! and smoothing. The two columns are voltages, not a capacity in mAh.
//! See reports/oem-full-20261220/power.md §P2 (voltage_to_capacity).

pub use crate::board::{BATTERY_CAPACITY_CURVE as CHARGE_CURVE, BATTERY_EMPTY_MV as EMPTY_MV};

/// The ADC's full-scale voltage, in millivolts — the factory's constant.
pub const ADC_FULL_SCALE_MV: u32 = 5000;

/// The divisor in the factory's conversion (raw * 5000 / 1024).
pub const ADC_MAX_RAW: u32 = 1024;

/// Historical scale for compatibility only. The OEM's 4120 is a voltage.
#[deprecated(note = "The OEM table does not specify a capacity in mAh")]
pub const FULL_MAH: u32 = 4120;

/// The GPIO the factory driver reads as "battery low".
pub const LOW_BATTERY_GPIO: u8 = 130;

/// The GPIO the factory driver reads as "charge ok".
pub const CHARGE_OK_GPIO: u8 = 131;

/// Select the OEM voltage column explicitly; this module reads no charger state.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ChargeState {
    NotCharging,
    Charging,
}

/// The voltage a raw 10-bit ADC reading means, as the factory computes it.
pub fn voltage_mv(raw: u16) -> u32 {
    u32::from(raw) * ADC_FULL_SCALE_MV / ADC_MAX_RAW
}

/// Raw percentage for a known state, truncated within each 10% interval.
pub fn percent_for(voltage_mv: u32, state: ChargeState) -> u8 {
    let knot = |(idle, charging)| match state {
        ChargeState::NotCharging => idle,
        ChargeState::Charging => charging,
    };
    if voltage_mv <= knot(CHARGE_CURVE[0]) {
        return 0;
    }
    for (i, pair) in CHARGE_CURVE.windows(2).enumerate() {
        let hi = knot(pair[1]);
        if voltage_mv < hi {
            let lo = knot(pair[0]);
            return (10 * i as u32 + 10 * (voltage_mv - lo) / (hi - lo)) as u8;
        }
    }
    100
}

/// The non-charging reference curve only. Use [`percent_for`] to select a curve.
pub fn percent(voltage_mv: u32) -> u8 {
    percent_for(voltage_mv, ChargeState::NotCharging)
}

/// Non-charging percentage on the legacy 0..=4120 scale, not physical mAh.
#[deprecated(note = "Use percent_for; the OEM table does not specify mAh")]
#[allow(deprecated)]
pub fn remaining_mah(voltage_mv: u32) -> u32 {
    u32::from(percent(voltage_mv)) * FULL_MAH / 100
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
    fn every_factory_voltage_knot_gives_its_decile() {
        let idle = [
            3420, 3610, 3672, 3705, 3734, 3764, 3808, 3845, 3964, 4034, 4120,
        ];
        let charging = [
            3540, 3715, 3790, 3825, 3841, 3864, 3930, 3997, 4047, 4144, 4200,
        ];
        for (i, (a, b)) in idle.into_iter().zip(charging).enumerate() {
            let expected = 10 * i as u8;
            assert_eq!(percent_for(a, ChargeState::NotCharging), expected);
            assert_eq!(percent_for(b, ChargeState::Charging), expected);
            assert_eq!(percent(a), expected);
        }
    }

    #[test]
    fn interpolation_truncates_on_both_curves() {
        assert_eq!(percent(3540), 6);
        assert_eq!(percent_for(3540, ChargeState::Charging), 0);
        assert_eq!(percent(3609), 9);
        assert_eq!(percent(3641), 15);
        assert_eq!(percent_for(3789, ChargeState::Charging), 19);
        assert_eq!(percent_for(3833, ChargeState::Charging), 35);
    }

    #[test]
    fn both_percentages_saturate_and_never_fall() {
        for (state, empty, full) in [
            (ChargeState::NotCharging, 3420, 4120),
            (ChargeState::Charging, 3540, 4200),
        ] {
            assert_eq!(percent_for(0, state), 0);
            assert_eq!(percent_for(empty - 1, state), 0);
            assert_eq!(percent_for(full - 1, state), 99);
            assert_eq!(percent_for(full + 1, state), 100);
            assert_eq!(percent_for(u32::MAX, state), 100);
            let mut previous = 0;
            for mv in empty..=full {
                let value = percent_for(mv, state);
                assert!(value >= previous && value <= 100, "{state:?} at {mv} mV");
                previous = value;
            }
        }
    }

    #[test]
    #[allow(deprecated)]
    fn legacy_scale_tracks_the_reference_percentage() {
        assert_eq!(remaining_mah(EMPTY_MV), 0);
        assert_eq!(remaining_mah(3764), FULL_MAH / 2);
        assert_eq!(remaining_mah(4120), FULL_MAH);
    }

    #[test]
    fn the_gpio_numbers_are_the_factory_s() {
        assert_eq!(LOW_BATTERY_GPIO, 130);
        assert_eq!(CHARGE_OK_GPIO, 131);
    }
}
