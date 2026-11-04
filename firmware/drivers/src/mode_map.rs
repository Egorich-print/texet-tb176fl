//! The bridge from the compositor's three-mode vocabulary to the vendor's 13
//! refresh-mode ids.
//!
//! The vendor has five `EPD_FULL_*` and five `EPD_PART_*` waveform families
//! plus `EPD_OVERLAY`, `EPD_A2` and `EPD_AUTO`. The families are **not**
//! interchangeable: they use different waveform tables, and the tables hold
//! different phase counts (`research/eink/VENDOR-LUT-CODEC.md` §11).
//!
//! This mapping picks the **GC16** family as the representative — the
//! vendor's plain 16-grey waveform — and `EPD_A2` for the fast monochrome
//! pass, which is what the compositor's third mode means.
//!
//! The choice is the *firmware's*, not the hardware's: a device whose
//! waveform file favours another family should map it here instead, because
//! the phase counts and the refresh time follow the family.

use texet_eink_core::RefreshMode;
use texet_platform_rk29::mode::ModeId;

/// The vendor mode that represents a compositor refresh mode.
///
/// * `Full` → `EPD_FULL_GC16` (mode 2)
/// * `Partial` → `EPD_PART_GC16` (mode 7)
/// * `FastMono` → `EPD_A2` (mode 12)
pub const fn vendor_mode_for(mode: RefreshMode) -> Option<ModeId> {
    match mode {
        RefreshMode::Full => ModeId::new(2),
        RefreshMode::Partial => ModeId::new(7),
        RefreshMode::FastMono => ModeId::new(12),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mapping_uses_the_gc16_family() {
        assert_eq!(vendor_mode_for(RefreshMode::Full).unwrap().get(), 2);
        assert_eq!(vendor_mode_for(RefreshMode::Partial).unwrap().get(), 7);
        assert_eq!(vendor_mode_for(RefreshMode::FastMono).unwrap().get(), 12);
    }
}
