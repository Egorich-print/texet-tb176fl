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
//! **The full refresh reads `EPD_FULL_GL16` (mode 3), not `EPD_FULL_GC16`
//! (mode 2).** On this board the two read **different** tables, and the
//! measurement of the board's own container settled which one a greyscale
//! panel needs (`E-280`):
//!
//! | mode | table | phases at 22 °C | grey levels driven |
//! |---|---|---:|---|
//! | 2 `EPD_FULL_GC16` | the default row `0x111` | 10 | **2** (black, white) |
//! | 3 `EPD_FULL_GL16` | the `0xD1` GC16 row | 54 | **16** |
//! | 7 `EPD_PART_GC16` | the `0xD1` GC16 row | 54 | **16** |
//! | 12 `EPD_A2` | the default row `0x111` | 10 | **2** (black, white) |
//!
//! Mode 2's table is a **two-level** waveform — the same one the fast
//! monochrome pass uses — so a full refresh on it could not show grey at
//! all, and under the driver's own lane array a black pixel gets **no
//! drive code at all** out of it. The full refresh therefore reads the row
//! that drives all sixteen levels; the fast monochrome pass keeps the
//! two-level row, which is what `EPD_A2` is for.
//!
//! The choice is the *firmware's*, not the hardware's: a device whose
//! waveform file favours another family should map it here instead, because
//! the phase counts and the refresh time follow the family.

use texet_eink_core::RefreshMode;
use texet_platform_rk29::mode::{ModeId, ModeKind};

/// The vendor mode that represents a compositor refresh mode.
///
/// * `Full` → `EPD_FULL_GL16` (mode 3) — the sixteen-level GC16 waveform
/// * `Partial` → `EPD_PART_GC16` (mode 7) — the same row, a driven region
/// * `FastMono` → `EPD_A2` (mode 12) — the two-level waveform
///
/// The ids live in one place — [`ModeKind::representative`] — so that the
/// firmware's map and the host-side model cannot drift apart.
pub const fn vendor_mode_for(mode: RefreshMode) -> Option<ModeId> {
    match mode {
        RefreshMode::Full => ModeKind::Full.representative(),
        RefreshMode::Partial => ModeKind::Partial.representative(),
        RefreshMode::FastMono => ModeKind::FastMono.representative(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mapping_uses_the_gc16_family() {
        assert_eq!(vendor_mode_for(RefreshMode::Full).unwrap().get(), 3);
        assert_eq!(vendor_mode_for(RefreshMode::Partial).unwrap().get(), 7);
        assert_eq!(vendor_mode_for(RefreshMode::FastMono).unwrap().get(), 12);
    }

    /// The full refresh must not read the **two-level** row: that table
    /// drives black and white only, and a greyscale page would be driven
    /// with a waveform that cannot show grey (`E-280`).
    #[test]
    fn the_full_refresh_reads_a_sixteen_level_waveform() {
        let full = vendor_mode_for(RefreshMode::Full).unwrap();
        let fast = vendor_mode_for(RefreshMode::FastMono).unwrap();
        let full_shape = texet_platform_rk29::waveform::board_table_shape(full.get()).unwrap();
        let fast_shape = texet_platform_rk29::waveform::board_table_shape(fast.get()).unwrap();
        assert_eq!(
            full_shape.levels_driven, 16,
            "the full refresh must drive all sixteen grey levels"
        );
        assert_eq!(
            fast_shape.levels_driven, 2,
            "the fast monochrome pass is the two-level waveform"
        );
    }
}
