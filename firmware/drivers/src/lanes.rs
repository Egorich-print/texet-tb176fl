//! The **lane array** — the tone the driver carries for every pixel.
//!
//! The board's own waveform tables are indexed by **(target grey, the tone
//! the pixel is in now)**: the sixteen 2-bit lanes of a grey's word are the
//! sixteen possible current tones, and the code says how hard to push that
//! pixel from there (`E-281`). The two-level row settles it by its own
//! content — it drives a **black** target only out of **white** and a
//! **white** target only out of **black**, and the grey targets never.
//!
//! So the array the driver builds per pixel is **the tone the pixel is in
//! now** — and the device cannot read the glass back, so that is what it
//! last wrote: the page's previous tone.
//!
//! ## The full refresh is the exception, and it has to be
//!
//! The imbalance of the two polarities says where the drive cancels out
//! (`E-282`), and on the `0xD1` GC16 row it cancels out **on the diagonal**:
//! a pixel that is already at its target is **not moved**. A full refresh
//! that carried the page's own tones could therefore never move — and so
//! never clean — a pixel that did not change, and the image would come out
//! half-drawn: the light pixels driven, the dark ones untouched.
//!
//! So the full refresh carries the **opposite extreme** of each target:
//! the strongest drive the table has for that grey, and the only one that
//! moves every pixel. (The factory's own array is the one it derives from
//! the DSP descriptor's nibbles (`E-143`) — which is a different question,
//! and the one that is still open.)
//!
//! ## The differential refresh is not implemented here
//!
//! A **partial** or **fast monochrome** refresh must carry the page's
//! *previous* tone, because the table's balance is what makes a
//! differential update differential: an unchanged pixel is not moved, so its
//! ghost survives. That needs the page's history, and the caller has to
//! supply it — this module **refuses** rather than guess.

use alloc::vec;
use alloc::vec::Vec;

use texet_eink_core::{Frame, PixelFormat, RefreshMode};
use texet_platform_rk29::ebc::{PixelWord, pack_gray4_lanes};
use texet_platform_rk29::waveform::strongest_lane;

/// The lane array a **full** refresh drives with.
///
/// One 16-bit word per source word, one nibble per pixel, in the same order
/// the source window packs them (`pack_gray4_lanes`).
///
/// Returns `None` for a differential refresh: that one has to carry the
/// page's *previous* tone, which this module does not have.
pub fn full_refresh_lanes(frame: &Frame) -> Option<Vec<u16>> {
    if frame.format() != PixelFormat::Gray4 {
        return None;
    }
    let dims = frame.dims();
    let words = (dims.width as usize * dims.height as usize) / PixelWord::PIXELS;
    let mut lanes = vec![0u16; words];
    if !pack_gray4_lanes(
        frame.data(),
        dims.width as usize,
        dims.height as usize,
        strongest_lane,
        &mut lanes,
    ) {
        return None;
    }
    Some(lanes)
}

/// The lane array for a refresh of this mode.
///
/// Only the **full** refresh can be driven without the page's history — see
/// the module's documentation.
pub fn lane_array(frame: &Frame, mode: RefreshMode) -> Option<Vec<u16>> {
    match mode {
        RefreshMode::Full => full_refresh_lanes(frame),
        RefreshMode::Partial | RefreshMode::FastMono => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use texet_common::{Dimensions, Gray, Point};

    fn frame_of(width: u32, height: u32, tones: &[Gray]) -> Frame {
        let mut frame = Frame::new(Dimensions::new(width, height), PixelFormat::Gray4);
        frame.fill(Gray::WHITE);
        for (index, tone) in tones.iter().enumerate() {
            frame.set(Point::new(index as u32, 0), *tone);
        }
        frame
    }

    /// A full refresh drives every pixel **as if it were at the far end of
    /// the scale** (`E-282`): a black target is carried in lane 15, a white
    /// one in lane 0, and a middle grey in the lane its own side of the
    /// scale ends at.
    #[test]
    fn the_full_refresh_carries_the_opposite_extreme() {
        let frame = frame_of(4, 1, &[Gray::BLACK, Gray::WHITE, Gray(4), Gray(8)]);
        let lanes = full_refresh_lanes(&frame).expect("the lanes are built");
        assert_eq!(lanes.len(), 1);
        // The four pixels are packed D, B, A, C from the low nibble up.
        assert_eq!(lanes[0] & 0xF, 15, "black is carried in lane 15");
        assert_eq!((lanes[0] >> 4) & 0xF, 0, "white is carried in lane 0");
        assert_eq!((lanes[0] >> 8) & 0xF, 15, "grey 4 is carried in lane 15");
        assert_eq!((lanes[0] >> 12) & 0xF, 0, "grey 8 is carried in lane 0");
    }

    /// The **zero** array this replaces is not a neutral placeholder: it
    /// carries every pixel in lane 0, and on the GC16 row lane 0 is the
    /// diagonal for a black target — so a black pixel got **no drive at
    /// all** (`E-280`, `E-282`).
    #[test]
    fn the_zero_array_would_not_drive_a_black_pixel() {
        let frame = frame_of(4, 1, &[Gray::BLACK; 4]);
        let lanes = full_refresh_lanes(&frame).expect("the lanes are built");
        assert_ne!(
            lanes[0] & 0xF,
            0,
            "a black pixel must not be carried in lane 0"
        );
    }

    /// A differential refresh needs the page's previous tone, which this
    /// module does not have — so it refuses rather than guess.
    #[test]
    fn a_differential_refresh_has_no_lanes_here() {
        let frame = frame_of(4, 1, &[Gray::BLACK; 4]);
        assert!(lane_array(&frame, RefreshMode::Partial).is_none());
        assert!(lane_array(&frame, RefreshMode::FastMono).is_none());
        assert!(lane_array(&frame, RefreshMode::Full).is_some());
    }
}
