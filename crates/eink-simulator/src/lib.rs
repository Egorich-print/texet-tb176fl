//! Host-side E-Ink panel simulator.
//!
//! The simulator implements the same [`PanelBackend`] trait as the future
//! teXet controller driver, so the whole UI and document pipeline can be
//! developed and tested without the hardware. It records every refresh, models
//! an *artificial* ghosting effect, and can render the result to PGM/PNG-ish
//! text output for eyeballing.
//!
//! # The ghosting model is artificial
//!
//! The residual-image behaviour modelled here is a hand-tuned approximation of
//! how a greyscale E-Ink panel smears, chosen so the scheduler can be exercised
//! (ghosting accumulates, a full refresh clears it). It is **not** a physical
//! simulation and its numbers must not be quoted as panel characteristics.

#![cfg_attr(not(feature = "std"), no_std)]
#![forbid(unsafe_code)]

extern crate alloc;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use texet_common::{Dimensions, Gray, Point, Rect};
use texet_eink_compositor::{BackendError, PanelBackend};
use texet_eink_core::{Frame, PixelFormat, RefreshMode, RefreshPlan};

/// How the simulator models the residual image left on the panel.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GhostingModel {
    /// How much of the previous tone survives a partial refresh (0..1).
    pub partial_residue: f32,
    /// How much of the previous tone survives a fast mono refresh (0..1).
    pub fast_residue: f32,
    /// How much survives a full refresh (0..1). Full refreshes clear ghosting.
    pub full_residue: f32,
}

impl Default for GhostingModel {
    fn default() -> Self {
        GhostingModel {
            partial_residue: 0.35,
            fast_residue: 0.55,
            full_residue: 0.02,
        }
    }
}

/// One recorded refresh event.
#[derive(Debug, Clone, PartialEq)]
pub struct RefreshRecord {
    pub mode: RefreshMode,
    pub region: Rect,
    pub changed_pixels: u64,
    pub driven_pixels: u64,
    pub estimated_ms: u32,
    /// Tone of the panel right after this refresh, as the model sees it.
    pub panel_tone: Vec<Gray>,
}

/// A simulated E-Ink panel.
#[derive(Debug, Clone)]
pub struct SimulatedPanel {
    dims: Dimensions,
    /// What the panel is believed to be showing, including residual smear.
    panel: Vec<Gray>,
    ghosting: GhostingModel,
    /// Records of every refresh performed.
    pub history: Vec<RefreshRecord>,
}

impl SimulatedPanel {
    pub fn new(dims: Dimensions) -> Self {
        let mut panel = Vec::new();
        panel.resize(dims.area() as usize, Gray::WHITE);
        SimulatedPanel {
            dims,
            panel,
            ghosting: GhostingModel::default(),
            history: Vec::new(),
        }
    }

    pub fn with_ghosting(dims: Dimensions, ghosting: GhostingModel) -> Self {
        let mut p = Self::new(dims);
        p.ghosting = ghosting;
        p
    }

    pub fn ghosting(&self) -> &GhostingModel {
        &self.ghosting
    }

    /// The tone the simulated panel is currently showing.
    pub fn tone(&self, p: Point) -> Option<Gray> {
        if p.x >= self.dims.width || p.y >= self.dims.height {
            return None;
        }
        self.panel
            .get(p.y as usize * self.dims.width as usize + p.x as usize)
            .copied()
    }

    /// Renders the simulated panel as a PGM (P5) greyscale image.
    pub fn to_pgm(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(
            format!("P5\n{} {}\n255\n", self.dims.width, self.dims.height).as_bytes(),
        );
        for g in &self.panel {
            out.push(g.to_u8());
        }
        out
    }

    /// Renders the simulated panel as ASCII art, for terminal inspection.
    pub fn to_ascii(&self) -> String {
        let mut s = String::new();
        for y in 0..self.dims.height {
            for x in 0..self.dims.width {
                let g = self.tone(Point::new(x, y)).unwrap_or(Gray::WHITE);
                s.push(match g.0 {
                    0..=2 => '#',
                    3..=5 => '+',
                    6..=9 => '.',
                    _ => ' ',
                });
            }
            s.push('\n');
        }
        s
    }

    fn residue_for(&self, mode: RefreshMode) -> f32 {
        match mode {
            RefreshMode::Full => self.ghosting.full_residue,
            RefreshMode::Partial => self.ghosting.partial_residue,
            RefreshMode::FastMono => self.ghosting.fast_residue,
        }
    }
}

impl PanelBackend for SimulatedPanel {
    fn refresh(&mut self, frame: &Frame, plan: &RefreshPlan) -> Result<(), BackendError> {
        if frame.dims() != self.dims {
            return Err(BackendError::OutOfRange);
        }
        let residue = self.residue_for(plan.mode);
        let r = plan.region.clip_to(self.dims.width, self.dims.height);
        for y in r.y..r.bottom() {
            for x in r.x..r.right() {
                let p = Point::new(x, y);
                let target = frame.get(p).unwrap_or(Gray::WHITE);
                let current = self.tone(p).unwrap_or(Gray::WHITE);
                // The panel moves only part of the way to the new tone; the
                // rest is residual image.
                let mixed = mix_tone(current, target, residue);
                let idx = y as usize * self.dims.width as usize + x as usize;
                if let Some(slot) = self.panel.get_mut(idx) {
                    *slot = mixed;
                }
            }
        }
        self.history.push(RefreshRecord {
            mode: plan.mode,
            region: r,
            changed_pixels: plan.changed_pixels,
            driven_pixels: plan.driven_pixels,
            estimated_ms: plan.estimated_ms,
            panel_tone: self.panel.clone(),
        });
        Ok(())
    }

    fn dims(&self) -> Dimensions {
        self.dims
    }

    fn name(&self) -> &str {
        "simulated-eink"
    }
}

/// Moves `from` towards `to`, leaving `residue` of the old tone behind.
fn mix_tone(from: Gray, to: Gray, residue: f32) -> Gray {
    if from == to {
        return to;
    }
    let from_v = from.0 as f32;
    let to_v = to.0 as f32;
    let moved = to_v + (from_v - to_v) * residue;
    let clamped = moved.clamp(0.0, 15.0);
    // `f32::round` is std-only; clamped is >= 0 so truncation of +0.5
    // is round-half-up.
    Gray(((clamped + 0.5) as u8) & 0x0F)
}

/// A blank frame of the requested format and size.
pub fn blank_frame(dims: Dimensions, format: PixelFormat) -> Frame {
    let mut f = Frame::new(dims, format);
    f.fill(Gray::WHITE);
    f
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_refresh_leaves_residue() {
        let dims = Dimensions::new(10, 10);
        let mut panel = SimulatedPanel::new(dims);
        let mut frame = blank_frame(dims, PixelFormat::Gray4);
        frame.fill(Gray::BLACK);
        let plan = RefreshPlan {
            mode: RefreshMode::Partial,
            waveform: texet_eink_core::WaveformProfile::Partial,
            region: dims.bounds(),
            changed_pixels: 100,
            driven_pixels: 100,
            estimated_ms: 180,
            escalated_to_full: false,
        };
        panel.refresh(&frame, &plan).unwrap();
        // A partial refresh moves the tone only part way towards black.
        let t = panel.tone(Point::new(5, 5)).unwrap();
        assert!(t.0 > 0 && t.0 < 15, "expected residue, got {:?}", t);
    }

    #[test]
    fn full_refresh_clears_ghosting() {
        let dims = Dimensions::new(10, 10);
        let mut panel = SimulatedPanel::new(dims);
        let mut frame = blank_frame(dims, PixelFormat::Gray4);
        frame.fill(Gray::BLACK);
        let plan = RefreshPlan {
            mode: RefreshMode::Full,
            waveform: texet_eink_core::WaveformProfile::Full,
            region: dims.bounds(),
            changed_pixels: 100,
            driven_pixels: 100,
            estimated_ms: 1200,
            escalated_to_full: false,
        };
        panel.refresh(&frame, &plan).unwrap();
        let t = panel.tone(Point::new(5, 5)).unwrap();
        assert!(
            t.0 <= 1,
            "expected near-black after full refresh, got {:?}",
            t
        );
    }

    #[test]
    fn ghosting_coefficients_are_pinned() {
        // These coefficients are deliberately hand-tuned placeholders, not a
        // physical model. They are pinned here so that changing them is an
        // explicit, visible act rather than a silent behaviour change.
        let g = GhostingModel::default();
        assert_eq!(g.full_residue, 0.02);
        assert_eq!(g.partial_residue, 0.35);
        assert_eq!(g.fast_residue, 0.55);
        // A full refresh must clear the residue best, a fast refresh worst.
        assert!(g.full_residue < g.partial_residue);
        assert!(g.partial_residue < g.fast_residue);
        // All three are fractions.
        for v in [g.full_residue, g.partial_residue, g.fast_residue] {
            assert!((0.0..=1.0).contains(&v));
        }
    }

    #[test]
    fn pgm_has_valid_header() {
        let dims = Dimensions::new(4, 3);
        let panel = SimulatedPanel::new(dims);
        let pgm = panel.to_pgm();
        assert!(pgm.starts_with(b"P5\n4 3\n255\n"));
        assert_eq!(pgm.len(), 11 + 12);
    }
}
