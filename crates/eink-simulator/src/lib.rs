//! Host-side E-Ink panel simulator.
//!
//! The simulator implements the same [`PanelBackend`] trait as the future
//! teXet controller driver, so the whole UI and document pipeline can be
//! developed and tested without the hardware. It records every refresh,
//! models a residual-image effect, and can render the result to PGM/text
//! output for eyeballing.
//!
//! # The ghosting model is structural, not physical
//!
//! The *shape* of the model was derived from the recovered waveform
//! structure rather than three independent magic numbers: the factory
//! driver decomposes every waveform into `phases × 16 grey levels`,
//! and the model makes the surviving residual fall off with the phase
//! count — `residue = floor + span / phases`. The two calibration constants
//! are the old measured points: `floor` is what a full refresh leaves
//! (0.02), `span` is set so a single-phase drive leaves the old fast-mono
//! residue (0.55). The per-mode phase counts are **known**: they were read
//! out of the recovered OEM waveform blob and ship as
//! `VENDOR_PHASE_COUNTS` (see `texet_platform_rk29::waveform`), so the
//! simulator plans against the panel's own numbers. [`MechanismProfile`]
//! still supplies the structural minimums for a mode the blob does not
//! cover. The numbers must still not be quoted as panel
//! characteristics.

#![cfg_attr(not(feature = "std"), no_std)]
#![forbid(unsafe_code)]

extern crate alloc;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use texet_common::{Dimensions, Gray, Point, Rect};
use texet_eink_compositor::{BackendError, PanelBackend};
use texet_eink_core::{Frame, MechanismProfile, PixelFormat, RefreshMode, RefreshPlan};

/// How the simulator models the residual image left on the panel.
///
/// The residue of an update is `floor + span / phases` where `phases` is
/// the waveform phase count of the plan's [`MechanismProfile`]. The default
/// calibration pins `floor = 0.02` (the previous full-refresh constant) and
/// `span = 0.53` (so a single-phase update leaves 0.55, the previous
/// fast-mono constant).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GhostingModel {
    /// Residual image left by an infinitely long (many-phase) waveform.
    pub floor: f32,
    /// Calibration span: a single-phase update leaves `floor + span`.
    pub span: f32,
}

impl GhostingModel {
    /// The residue for a mechanism with the given phase count, clamped to
    /// `floor..=1`.
    pub fn residue_for_phases(&self, phases: u8) -> f32 {
        let phases = phases.max(1) as f32;
        (self.floor + self.span / phases).clamp(self.floor, 1.0)
    }

    /// The residue for a refresh mode under the default mechanism mapping.
    pub fn residue_for_mode(&self, mode: RefreshMode) -> f32 {
        self.residue_for_phases(MechanismProfile::for_refresh_mode(mode).phases)
    }
}

impl Default for GhostingModel {
    fn default() -> Self {
        GhostingModel {
            floor: 0.02,
            span: 0.53,
        }
    }
}

/// The panel's **real** phase counts at a given panel temperature.
///
/// The vendor waveform carries the phase count in every record, so the count
/// is a fact about the panel - and it depends on the temperature. **Mind the
/// family**: the compositor's full refresh (`EPD_FULL_GC16`, mode 2) reads the
/// default waveform table (20 phases at 3 °C, 10 at 22 °C; 22 is the count of
/// the coldest band, 0…2 °C) while its partial
/// refresh (`EPD_PART_GC16`, mode 7) reads the `0xD1` table (85 phases at
/// 3 °C, 54 at 22 °C; 119 is its coldest band's count) - so a *bigger* phase
/// count does **not** mean a
/// cleaner update across families, and the residual model below must not be
/// compared across them (see `docs/KNOWN-LIMITATIONS.md`, `E-193`).
/// Feeding these into the panel state replaces the structural estimate
/// (16/2/1) that the ghosting model used to guess with.
///
/// ```ignore
/// let mut panel = PanelState::new(dims);
/// panel.set_conditions(true, 22);
/// panel.set_phase_counts(texet_eink_simulator::vendor_phase_counts(22));
/// ```
pub fn vendor_phase_counts(temp_c: i32) -> texet_eink_core::PhaseCounts {
    let counts = texet_platform_rk29::waveform::compositor_phase_counts(temp_c);
    texet_eink_core::PhaseCounts {
        full: counts.full,
        partial: counts.partial,
        fast_mono: counts.fast_mono,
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

    fn residue_for(&self, plan: &RefreshPlan) -> f32 {
        self.ghosting.residue_for_phases(plan.mechanism.phases)
    }
}

impl PanelBackend for SimulatedPanel {
    fn refresh(&mut self, frame: &Frame, plan: &RefreshPlan) -> Result<(), BackendError> {
        if frame.dims() != self.dims {
            return Err(BackendError::OutOfRange);
        }
        let residue = self.residue_for(plan);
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
            mechanism: MechanismProfile::for_refresh_mode(RefreshMode::Partial),
            region: dims.bounds(),
            changed_pixels: 100,
            driven_pixels: 100,
            estimated_ms: 180,
            escalated_to_full: false,
            update_possible: true,
        };
        panel.refresh(&frame, &plan).unwrap();
        // A partial refresh moves the tone only part way towards black.
        let t = panel.tone(Point::new(5, 5)).unwrap();
        assert!(t.0 > 0 && t.0 < 15, "expected residue, got {:?}", t);
    }

    /// The ghosting model now runs on the panel's **real** phase counts: a
    /// measured vendor count (119 phases — the `0xD1` family's coldest band)
    /// instead of the 16 the structural estimate assumed, so the residue it
    /// leaves is far smaller than the guess predicted — and it changes with the
    /// panel temperature.
    #[test]
    fn the_real_phase_counts_change_the_residue() {
        let dims = Dimensions::new(10, 10);
        let mut frame = blank_frame(dims, PixelFormat::Gray4);
        frame.fill(Gray::BLACK);

        let residue_with = |phases: u8| {
            let mut panel = SimulatedPanel::new(dims);
            let plan = RefreshPlan {
                mode: RefreshMode::Full,
                waveform: texet_eink_core::WaveformProfile::Full,
                mechanism: MechanismProfile::with_measured_phases(RefreshMode::Full, phases),
                region: dims.bounds(),
                changed_pixels: 100,
                driven_pixels: 100,
                estimated_ms: 1200,
                escalated_to_full: false,
                update_possible: true,
            };
            panel.refresh(&frame, &plan).unwrap();
            panel.tone(Point::new(5, 5)).unwrap().0
        };

        // The structural estimate (16 phases) leaves a visible residue; the
        // measured 119-phase waveform leaves almost none.
        let estimated = residue_with(16);
        let measured = residue_with(119);
        assert!(
            measured < estimated,
            "119 phases ({measured}) must leave less residue than 16 ({estimated})"
        );

        // and the counts really do come from the vendor table, per temperature
        let cold = vendor_phase_counts(0);
        let warm = vendor_phase_counts(45);
        assert!(cold.full > warm.full, "cold {cold:?} vs warm {warm:?}");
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
            mechanism: MechanismProfile::for_refresh_mode(RefreshMode::Full),
            region: dims.bounds(),
            changed_pixels: 100,
            driven_pixels: 100,
            estimated_ms: 1200,
            escalated_to_full: false,
            update_possible: true,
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
    fn ghosting_model_is_pinned() {
        // The model is a phase-count curve calibrated on the two points the
        // previous hand-tuned model carried (full → 0.02 floor, fast mono →
        // 0.55 at one phase). Changing the constants or the mapping is an
        // explicit, visible act — that is what this test pins.
        let g = GhostingModel::default();
        assert_eq!(g.floor, 0.02);
        assert_eq!(g.span, 0.53);
        // Single phase = the old fast-mono residue (float-accurate).
        assert!((g.residue_for_phases(1) - 0.55).abs() < 1e-6);
        // Two phases = the default partial profile.
        assert!((g.residue_for_phases(2) - 0.285).abs() < 1e-6);
        // Full profile = 16 phases (all grey levels traversed).
        assert!(
            (g.residue_for_phases(MechanismProfile::LEVELS) - (0.02 + 0.53 / 16.0)).abs() < 1e-6
        );
        // Ordering: more phases, less residue; floor is the limit.
        assert!(g.residue_for_phases(1) > g.residue_for_phases(2));
        assert!(g.residue_for_phases(16) > g.residue_for_phases(32));
        assert!(g.residue_for_phases(64) >= g.floor);
        // The mechanism mapping agrees with the structural minimums.
        assert_eq!(
            MechanismProfile::for_refresh_mode(RefreshMode::FastMono).phases,
            1
        );
        assert_eq!(
            MechanismProfile::for_refresh_mode(RefreshMode::Partial).phases,
            2
        );
        assert_eq!(
            MechanismProfile::for_refresh_mode(RefreshMode::Full).phases,
            MechanismProfile::LEVELS
        );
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
