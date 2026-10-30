//! The media pipeline API.
//!
//! ```text
//! CompressedStream -> Demux -> DecoderBackend -> DecodedFrame
//!                  -> Grayscale/Resize -> E-Ink
//! ```
//!
//! The point of this crate is the *seam*. A decoder backend is selected at
//! runtime (hardware VPU / host software / stub), and everything downstream of
//! `DecodedFrame` — grayscale conversion, scaling, dithering, dirty-region
//! detection — is identical regardless of which backend produced the frame.
//!
//! # Status
//!
//! The API and the mock backend are `host-tested`. There is **no** working
//! hardware decoder: the teXet SoC's video capability is itself still under
//! investigation (see `research/media/H264-VPU.md`). Software decoding on a
//! single Cortex-A8 is not assumed to be feasible for real-time playback, so
//! this API is designed so that a reduced-mode path (low resolution, reduced
//! frame rate, frame skipping) is a policy decision rather than a rewrite.

#![cfg_attr(not(feature = "std"), no_std)]
#![forbid(unsafe_code)]

extern crate alloc;

use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;

use texet_common::{Dimensions, Gray};

/// Video codecs the pipeline knows about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Codec {
    H264,
    H265,
    Vp8,
    Vp9,
    Av1,
    Mpeg4,
    Unknown,
}

impl Codec {
    /// True when the codec is likely to be decodeable in software on a weak
    /// CPU at all. This is a policy hint, not a guarantee.
    pub const fn is_software_candidate(self) -> bool {
        matches!(self, Codec::Vp8 | Codec::Vp9)
    }
}

/// Errors from the media pipeline.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MediaError {
    /// The bitstream was malformed.
    Malformed(String),
    /// The codec is not supported by the selected backend.
    UnsupportedCodec(Codec),
    /// A configured limit was hit.
    LimitExceeded { what: &'static str, limit: u64 },
    /// The backend failed.
    Backend(String),
}

impl fmt::Display for MediaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MediaError::Malformed(s) => write!(f, "malformed bitstream: {s}"),
            MediaError::UnsupportedCodec(c) => write!(f, "codec {c:?} is not supported here"),
            MediaError::LimitExceeded { what, limit } => {
                write!(f, "limit exceeded for {what} (max {limit})")
            }
            MediaError::Backend(s) => write!(f, "decoder backend error: {s}"),
        }
    }
}

/// A chunk of compressed data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompressedChunk {
    pub codec: Codec,
    /// Presentation timestamp in milliseconds.
    pub pts_ms: u64,
    /// Is this a keyframe?
    pub keyframe: bool,
    pub data: Vec<u8>,
}

/// A decoded frame in grayscale, 8 bits per pixel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedFrame {
    pub dims: Dimensions,
    pub pts_ms: u64,
    /// Row-major 8-bit grayscale.
    pub pixels: Vec<u8>,
}

impl DecodedFrame {
    pub fn new(dims: Dimensions, pts_ms: u64) -> Self {
        let pixels = alloc::vec![0u8; dims.area() as usize];
        DecodedFrame {
            dims,
            pts_ms,
            pixels,
        }
    }

    /// Converts to 4-bit grayscale, packed two pixels per byte.
    pub fn to_gray4(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.pixels.len() / 2 + 1);
        let mut i = 0;
        while i + 1 < self.pixels.len() {
            let a = self.pixels[i] >> 4;
            let b = self.pixels[i + 1] >> 4;
            out.push((a & 0x0F) | ((b & 0x0F) << 4));
            i += 2;
        }
        if i < self.pixels.len() {
            let a = self.pixels[i] >> 4;
            out.push(a & 0x0F);
        }
        out
    }

    /// Nearest-neighbour downscale.
    pub fn scale(&self, target: Dimensions) -> DecodedFrame {
        if target == self.dims {
            return self.clone();
        }
        let mut out = DecodedFrame::new(target, self.pts_ms);
        for y in 0..target.height {
            let sy = (y as u64 * self.dims.height as u64 / target.height as u64) as u32;
            for x in 0..target.width {
                let sx = (x as u64 * self.dims.width as u64 / target.width as u64) as u32;
                let si = sy as usize * self.dims.width as usize + sx as usize;
                let di = y as usize * target.width as usize + x as usize;
                if let (Some(s), Some(d)) = (self.pixels.get(si), out.pixels.get_mut(di)) {
                    *d = *s;
                }
            }
        }
        out
    }

    /// Converts to 4-bit grayscale tones.
    pub fn to_gray_tones(&self) -> Vec<Gray> {
        self.pixels.iter().map(|p| Gray::from_u8(*p)).collect()
    }
}

/// A decoder backend.
pub trait DecoderBackend {
    /// A name for diagnostics.
    fn name(&self) -> &str;

    /// Decodes one chunk into a frame.
    ///
    /// A backend may return `Ok(None)` when the chunk is not yet a complete
    /// frame (for example when frames are assembled from several packets).
    fn decode(&mut self, chunk: &CompressedChunk) -> Result<Option<DecodedFrame>, MediaError>;

    /// Flushes any buffered frames.
    fn flush(&mut self) -> Result<Vec<DecodedFrame>, MediaError>;
}

/// A backend that produces no frames.
///
/// This is *not* a decoder: it exists so the pipeline can be exercised end to
/// end (and tested) without a decoder, and so the code that consumes frames
/// has a compiling dependency.
#[derive(Debug, Clone, Default)]
pub struct MockDecoder {
    pub frames_emitted: u32,
}

impl DecoderBackend for MockDecoder {
    fn name(&self) -> &str {
        "mock"
    }

    fn decode(&mut self, _chunk: &CompressedChunk) -> Result<Option<DecodedFrame>, MediaError> {
        Ok(None)
    }

    fn flush(&mut self) -> Result<Vec<DecodedFrame>, MediaError> {
        Ok(Vec::new())
    }
}

/// The frame-rate / resolution policy applied before pushing frames to the
/// panel.
///
/// On an E-Ink device the display refresh rate is the real bottleneck, not the
/// decoder, but on a single weak core the decoder is often the bottleneck too.
/// This policy makes the trade-off explicit and tunable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlaybackPolicy {
    /// Decode at most this many frames per second.
    pub target_fps: u16,
    /// Maximum decoded frame size; larger input is downscaled.
    pub max_frame: Dimensions,
    /// Drop frames that are not keyframes when the decoder is behind.
    pub drop_non_keyframes: bool,
    /// Minimum interval between panel refreshes, in milliseconds.
    pub min_panel_interval_ms: u32,
}

impl Default for PlaybackPolicy {
    fn default() -> Self {
        PlaybackPolicy {
            target_fps: 2,
            max_frame: Dimensions::new(600, 800),
            drop_non_keyframes: true,
            min_panel_interval_ms: 400,
        }
    }
}

impl PlaybackPolicy {
    /// Decides whether a frame should be pushed to the panel now.
    pub fn should_display(&self, pts_ms: u64, last_displayed_ms: Option<u64>) -> bool {
        let Some(last) = last_displayed_ms else {
            return true;
        };
        if pts_ms.saturating_sub(last) < self.min_panel_interval_ms as u64 {
            return false;
        }
        // 1000 / target_fps, guarding against a zero target.
        let min_delta = if self.target_fps == 0 {
            1000
        } else {
            1000 / self.target_fps as u64
        };
        pts_ms.saturating_sub(last) >= min_delta
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mock_backend_produces_nothing() {
        let mut b = MockDecoder::default();
        let chunk = CompressedChunk {
            codec: Codec::H264,
            pts_ms: 0,
            keyframe: true,
            data: Vec::new(),
        };
        assert!(b.decode(&chunk).unwrap().is_none());
        assert!(b.flush().unwrap().is_empty());
    }

    #[test]
    fn gray4_packing() {
        let mut f = DecodedFrame::new(Dimensions::new(2, 1), 0);
        f.pixels[0] = 0x00;
        f.pixels[1] = 0xF0;
        let g = f.to_gray4();
        // 4bpp packing convention (shared with texet-eink-core): the even
        // pixel goes in the low nibble, the odd pixel in the high nibble.
        // 0x00 -> low nibble 0, 0xF0 -> high nibble 0x0F.
        assert_eq!(g[0], 0xF0);
    }

    #[test]
    fn scaling_shrinks() {
        let mut f = DecodedFrame::new(Dimensions::new(100, 100), 0);
        for p in f.pixels.iter_mut() {
            *p = 0xFF;
        }
        let s = f.scale(Dimensions::new(10, 10));
        assert_eq!(s.dims, Dimensions::new(10, 10));
        assert_eq!(s.pixels.len(), 100);
    }

    #[test]
    fn policy_limits_refresh_rate() {
        let p = PlaybackPolicy {
            target_fps: 2,
            min_panel_interval_ms: 400,
            ..Default::default()
        };
        assert!(p.should_display(0, None));
        assert!(!p.should_display(100, Some(0)));
        assert!(p.should_display(500, Some(0)));
    }
}
