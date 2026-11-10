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
//! simulator plans against the panel's own numbers. The structural estimate
//! ([`texet_eink_core::MechanismProfile`]) still supplies the minimums for a
//! mode the blob does not cover. The numbers must still not be quoted as
//! panel characteristics.
//!
//! # What changed, and why (2026-11-10)
//!
//! The model above had the **phase count** decide everything, and the phase
//! count is **not comparable across waveform families** (`E-193`): the
//! compositor's *full* refresh reads the vendor's **default** table (10
//! phases at 22 °C) while its *partial* refresh reads the **`0xD1`** table
//! (54 phases at 22 °C). A single monotone law therefore claimed that a
//! full refresh leaves **2.5× more** ghost than a partial one — backwards.
//!
//! The residue now belongs to the **refresh mode** (the intent), and the
//! phase count refines it **within that mode's own family**:
//!
//! * `full` → 0.02 — a cleaning update leaves almost nothing;
//! * `partial` → 0.10 — a differential update leaves a tenth of the old
//!   tone (a **project choice**: the order is what the model is for, the
//!   absolute value is not measured);
//! * `fast_mono` → 0.55 — the legacy fast-mono point;
//! * the phase count scales the residue by `reference / phases`, where the
//!   reference is that family's own count at 22 °C — a colder panel runs
//!   more phases and cleans better, and no family's count is ever compared
//!   with another's.
//!
//! # What the board's own waveforms say (`E-280`)
//!
//! The residue constants above are a **calibration**; the *structure* is not.
//! Measured on this board's own waveform container, the three modes' tables
//! are:
//!
//! | mode | table | phases at 22 °C | grey levels driven |
//! |---|---|---:|---|
//! | full | the `0xD1` GC16 row | 54 | **16** |
//! | partial | the `0xD1` GC16 row | 54 | **16** |
//! | fast mono | the default row | 10 | **2** (black, white) |
//!
//! Two facts follow, and the model takes them as given:
//!
//! * the fast monochrome pass is a **two-level** waveform — the board's own
//!   table drives black and white and nothing between, so the model
//!   quantises its target before driving it ([`levels_driven`]);
//! * the full and the partial refresh read the **same** waveform, so what
//!   separates them is not the waveform but **how much of the panel was
//!   driven** — a full refresh drives all of it, a partial one a region.
//!   That is why the full refresh is the cleaner of the two.
//!
//! The two-level row is also why the full refresh may **not** read it: out of
//! that table a black pixel gets **no drive code at all** under the driver's
//! own lane array, so a refresh on it cannot darken anything
//! (`crates/platform-rk29/src/waveform.rs`).
//!
//! # What the model does **not** do
//!
//! * it does not apply the vendor's **phase table** to the frame — the real
//!   chain is frame → `apply_phase_lut` → drive codes → EBC, and the blend
//!   here is in grey space; what the model takes from the table is its
//!   *shape* (how many levels it drives), not its bytes;
//! * it does not model the **register sequence** (28 registers — that lives
//!   in `texet-platform-rk29::ebc` and in `firmware/drivers`);
//! * it does not model the **frontlight** (the device has one:
//!   `/sys/class/leds/lcd-backlight/brightness`);
//! * it does not model the **rotation** between the device's landscape
//!   framebuffer (`fb0` is `U:800x600p-0`) and the portrait panel: the
//!   simulator works in **panel space**, so its PGM is a quarter-turn away
//!   from what an Android userspace app sees;
//! * it does not model the **battery check** the vendor driver makes
//!   through the SoC's ADC before every E-Ink operation.
//!
//! What it *does* model, and what the scheduler can therefore see, is
//! spelled out in [`SimulatedPanel`].
//!
//! # The waveforms the board has
//!
//! The compositor plans with three of the vendor's thirteen modes:
//! `EPD_FULL_GL16` (mode 3), `EPD_PART_GC16` (mode 7) and `EPD_A2`
//! (mode 12). **All three have a waveform on this board** — the first two
//! read the container's `0xD1` table and the third its `0x111` table
//! (`E-209`, `E-280`). The one mode with **no** waveform is
//! `EPD_PART_GLD16` (mode 10): this board's container leaves that path
//! empty, every band declaring zero phases — and the compositor never
//! plans it.

#![cfg_attr(not(feature = "std"), no_std)]
#![forbid(unsafe_code)]

extern crate alloc;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use texet_common::{Dimensions, Gray, Point, Rect};
use texet_eink_compositor::{BackendError, PanelBackend};
use texet_eink_core::{Frame, PixelFormat, RefreshMode, RefreshPlan};

/// The temperature the model measures its residue against.
///
/// The vendor's waveform tables are indexed by temperature band; 22 °C is
/// the band the board's own tables are usually read at, and the one the
/// calibration anchors use.
pub const NOMINAL_TEMPERATURE_C: i32 = 22;

/// How the simulator models the residual image left on the panel.
///
/// **The residue belongs to the refresh mode** — the intent, and with it the
/// vendor waveform *family* the mode reads — and not to the number of
/// phases: the phase count is a property of a waveform table and is
/// comparable only **within** one family (`E-193`).
///
/// The default calibration keeps the two legacy anchors — a full refresh
/// leaves `0.02` and a fast monochrome drive `0.55` — and adds the
/// partial's `0.10`, chosen as the **geometric mean** of the two
/// (`√(0.02 × 0.55) = 0.105`): the order (full < partial < fast) is what
/// the model is for, and the absolute values are **not** measurements.
///
/// The order has a **structural** basis in the board's own waveforms
/// (`E-280`), which is what makes it more than a preference:
///
/// * the full and the partial refresh read the **same** sixteen-level GC16
///   waveform, so what separates them is **how much of the panel was
///   driven** — a full refresh drives all of it and cleans; a partial one
///   drives a region and leaves the rest;
/// * the fast monochrome pass reads a **two-level** waveform (the board's
///   own table drives black and white only), so it cannot clean the panel
///   and cannot show grey at all — it is the dirtiest of the three by
///   construction, not by calibration.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GhostingModel {
    /// The residue a **full** refresh leaves.
    pub full: f32,
    /// The residue a **partial** (differential) refresh leaves.
    pub partial: f32,
    /// The residue a **fast monochrome** refresh leaves.
    pub fast_mono: f32,
}

impl GhostingModel {
    /// The residue a refresh in `mode` leaves.
    ///
    /// `phases` is the count the plan's mechanism carries, and `measured`
    /// says whether it is the panel's **own** count (the vendor table's) or
    /// the structural estimate. Only a measured count refines the residue:
    /// the structural estimate belongs to no family, so there is nothing to
    /// compare it against.
    ///
    /// Within the mode's own family the phase count says how hard the
    /// waveform drives the glass: the colder the panel, the more phases it
    /// runs and the cleaner the result.
    pub fn residue(&self, mode: RefreshMode, phases: u8, measured: bool) -> f32 {
        let base = self.base_for(mode);
        if !measured || phases == 0 {
            return base;
        }
        let reference = reference_phases(mode);
        if reference == 0 {
            return base;
        }
        (base * (reference as f32 / phases as f32)).clamp(0.0, 1.0)
    }

    /// The residue a refresh in `mode` leaves at the nominal temperature.
    pub fn residue_for_mode(&self, mode: RefreshMode) -> f32 {
        self.residue(mode, reference_phases(mode), true)
    }

    /// The residue a mode leaves before the temperature refines it.
    fn base_for(&self, mode: RefreshMode) -> f32 {
        match mode {
            RefreshMode::Full => self.full,
            RefreshMode::Partial => self.partial,
            RefreshMode::FastMono => self.fast_mono,
        }
    }
}

impl Default for GhostingModel {
    fn default() -> Self {
        GhostingModel {
            full: 0.02,
            partial: 0.10,
            fast_mono: 0.55,
        }
    }
}

/// The panel's **real** phase counts at a given panel temperature.
///
/// The vendor waveform carries the phase count in every record, so the count
/// is a fact about the panel - and it depends on the temperature. **Mind the
/// family**: the fast monochrome pass (`EPD_A2`, mode 12) reads the default
/// waveform table (20 phases at 3 °C, 10 at 22 °C; 22 is the count of
/// the coldest band, 0…2 °C) while the full and the partial refreshes read
/// the `0xD1` table (85 phases at 3 °C, 54 at 22 °C; 119 is its coldest
/// band's count) - so a *bigger* phase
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

/// The phase count a mode's **own family** runs at the nominal temperature.
///
/// This is the reference the residue's temperature refinement is measured
/// against — and it is the reason the refinement cannot compare families:
/// the reference belongs to the mode's family, so the ratio
/// `reference / phases` is a statement about **one** waveform table.
///
/// `VERIFIED` — the mode → family dispatch is the driver's own
/// (`ModePath::for_mode_id`, replayed under Unicorn): the fast monochrome
/// read the **default** table and the full and the partial ones the
/// **`0xD1`** table (`E-193`, `E-280`).
pub fn reference_phases(mode: RefreshMode) -> u8 {
    phases_at(mode, NOMINAL_TEMPERATURE_C)
}

/// The phase count a mode's **own family** runs at a given temperature.
///
/// `VERIFIED` — the counts are the vendor waveform's own
/// (`VENDOR_PHASE_COUNTS`, `E-209`) and the mode → family dispatch is the
/// driver's (`ModePath::for_mode_id`, `E-193`).
pub fn phases_at(mode: RefreshMode, temp_c: i32) -> u8 {
    vendor_phase_counts(temp_c).for_mode(mode)
}

/// How many of the panel's sixteen grey levels a mode's own waveform drives.
///
/// `VERIFIED` — measured from **this board's** waveform container (`E-280`):
/// the full and the partial refresh read the `0xD1` GC16 row, which drives
/// all sixteen levels, while the fast monochrome pass reads the default row,
/// which drives **two** — black and white.
///
/// This is why the model quantises the fast monochrome target before
/// driving it: the mode's waveform cannot ask for a grey, so asking for one
/// would be a lie about what the panel is told.
pub fn levels_driven(mode: RefreshMode) -> u8 {
    let (full, partial, fast) = texet_platform_rk29::waveform::compositor_table_shapes();
    match mode {
        RefreshMode::Full => full.levels_driven,
        RefreshMode::Partial => partial.levels_driven,
        RefreshMode::FastMono => fast.levels_driven,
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
    ///
    /// `None` unless the simulator was asked to keep the history: the tone
    /// is 480 000 bytes at the board's geometry, and the device's
    /// allocator is a bump allocator that never frees
    /// (`firmware/kernel/src/heap.rs`), so a copy per refresh is a leak
    /// per refresh.
    pub panel_tone: Option<Vec<Gray>>,
}

/// A simulated E-Ink panel.
///
/// The panel **holds the glass's content**: what it shows, ghost included.
/// The scheduler can read it back through
/// [`PanelBackend::visible_content`], so the residual image is not a
/// decoration — a pixel that still carries its ghost is a pixel the next
/// plan still has to change.
#[derive(Debug, Clone)]
pub struct SimulatedPanel {
    dims: Dimensions,
    /// What the panel is showing, including residual smear.
    panel: Frame,
    ghosting: GhostingModel,
    /// Whether every refresh records the tone it left behind.
    record_tones: bool,
    /// Records of every refresh performed.
    pub history: Vec<RefreshRecord>,
}

impl SimulatedPanel {
    pub fn new(dims: Dimensions) -> Self {
        let mut panel = Frame::new(dims, PixelFormat::Gray4);
        panel.fill(Gray::WHITE);
        SimulatedPanel {
            dims,
            panel,
            ghosting: GhostingModel::default(),
            record_tones: false,
            history: Vec::new(),
        }
    }

    pub fn with_ghosting(dims: Dimensions, ghosting: GhostingModel) -> Self {
        let mut p = Self::new(dims);
        p.ghosting = ghosting;
        p
    }

    /// Asks the simulator to keep the tone of every refresh.
    ///
    /// Off by default: the tone is the whole panel (480 000 bytes at the
    /// board's geometry) and the device's allocator never frees.
    pub fn record_tones(mut self, record: bool) -> Self {
        self.record_tones = record;
        self
    }

    pub fn ghosting(&self) -> &GhostingModel {
        &self.ghosting
    }

    /// The tone the simulated panel is currently showing.
    pub fn tone(&self, p: Point) -> Option<Gray> {
        self.panel.get(p)
    }

    /// Renders the simulated panel as a PGM (P5) greyscale image.
    ///
    /// The image is in **panel space** (portrait 600×800). The device's own
    /// framebuffer is landscape (`fb0` is `U:800x600p-0`), so this picture
    /// is a quarter-turn away from what an Android userspace app sees.
    pub fn to_pgm(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(
            format!("P5\n{} {}\n255\n", self.dims.width, self.dims.height).as_bytes(),
        );
        for y in 0..self.dims.height {
            for x in 0..self.dims.width {
                let g = self.panel.get(Point::new(x, y)).unwrap_or(Gray::WHITE);
                out.push(g.to_u8());
            }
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
        self.ghosting
            .residue(plan.mode, plan.mechanism.phases, plan.mechanism.measured)
    }

    /// The tone the panel shows as a flat vector — for the history.
    fn tone_vector(&self) -> Vec<Gray> {
        let mut out = Vec::with_capacity(self.dims.area() as usize);
        for y in 0..self.dims.height {
            for x in 0..self.dims.width {
                out.push(self.panel.get(Point::new(x, y)).unwrap_or(Gray::WHITE));
            }
        }
        out
    }
}

impl PanelBackend for SimulatedPanel {
    fn refresh(&mut self, frame: &Frame, plan: &RefreshPlan) -> Result<(), BackendError> {
        if frame.dims() != self.dims {
            return Err(BackendError::OutOfRange);
        }
        let residue = self.residue_for(plan);
        // The fast monochrome pass is `EPD_A2` — a **two-level** update:
        // the waveform asks for black or white and nothing between. The
        // target is therefore quantised before it is driven, so a grey page
        // is driven as the level the waveform can actually reach. (The
        // *glass* may still carry a grey afterwards — that is the residual
        // image, and the panel's sixteen levels are physical.)
        //
        // The two-level property is not an assumption: it is what the
        // board's own table for this mode drives (`E-280`,
        // [`levels_driven`]).
        let two_level = levels_driven(plan.mode) <= 2;
        let r = plan.region.clip_to(self.dims.width, self.dims.height);
        for y in r.y..r.bottom() {
            for x in r.x..r.right() {
                let p = Point::new(x, y);
                let mut target = frame.get(p).unwrap_or(Gray::WHITE);
                if two_level {
                    target = if target.0 < 8 {
                        Gray::BLACK
                    } else {
                        Gray::WHITE
                    };
                }
                let current = self.tone(p).unwrap_or(Gray::WHITE);
                // The panel moves only part of the way to the new tone; the
                // rest is residual image.
                let mixed = mix_tone(current, target, residue);
                self.panel.set(p, mixed);
            }
        }
        self.history.push(RefreshRecord {
            mode: plan.mode,
            region: r,
            changed_pixels: plan.changed_pixels,
            driven_pixels: plan.driven_pixels,
            estimated_ms: plan.estimated_ms,
            panel_tone: if self.record_tones {
                Some(self.tone_vector())
            } else {
                None
            },
        });
        Ok(())
    }

    fn dims(&self) -> Dimensions {
        self.dims
    }

    fn name(&self) -> &str {
        "simulated-eink"
    }

    /// The glass's content — the ghost included.
    ///
    /// This is what makes the residual image reach the scheduler: the
    /// compositor hands it to the panel state, and the next plan diffs
    /// against it.
    fn visible_content(&self) -> Option<&Frame> {
        Some(&self.panel)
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
    use texet_eink_core::MechanismProfile;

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

    /// The ghosting model now runs on the panel's **real** phase counts: the
    /// count the vendor waveform carries refines the residue **within** the
    /// mode's own family — and it changes with the panel temperature.
    #[test]
    fn the_real_phase_counts_change_the_residue() {
        let g = GhostingModel::default();

        // The same mode, two measured counts: the colder panel runs more
        // phases and leaves less residue.
        let at_16 = g.residue(RefreshMode::Full, 16, true);
        let at_119 = g.residue(RefreshMode::Full, 119, true);
        assert!(
            at_119 < at_16,
            "119 phases ({at_119}) must leave less residue than 16 ({at_16})"
        );

        // And it shows in the glass: a differential update leaves a visible
        // ghost, a full refresh does not.
        let dims = Dimensions::new(10, 10);
        let mut frame = blank_frame(dims, PixelFormat::Gray4);
        frame.fill(Gray::BLACK);
        let tone_after = |mode: RefreshMode, phases: u8| {
            let mut panel = SimulatedPanel::new(dims);
            let plan = RefreshPlan {
                mode,
                waveform: texet_eink_core::WaveformProfile::Partial,
                mechanism: texet_eink_core::MechanismProfile::with_measured_phases(mode, phases),
                region: dims.bounds(),
                changed_pixels: 100,
                driven_pixels: 100,
                estimated_ms: 180,
                escalated_to_full: false,
                update_possible: true,
            };
            panel.refresh(&frame, &plan).unwrap();
            panel.tone(Point::new(5, 5)).unwrap().0
        };
        let ghost = tone_after(RefreshMode::Partial, reference_phases(RefreshMode::Partial));
        let cleaned = tone_after(RefreshMode::Full, reference_phases(RefreshMode::Full));
        assert!(
            ghost > cleaned,
            "a partial leaves a ghost ({ghost}) that a full refresh does not ({cleaned})"
        );

        // The counts really do come from the vendor table, per temperature.
        let cold = vendor_phase_counts(0);
        let warm = vendor_phase_counts(45);
        assert!(cold.full > warm.full, "cold {cold:?} vs warm {warm:?}");

        // **Each mode's count is its own family's** (`E-193`): the fast
        // monochrome pass reads the default row, the full and the partial
        // ones the `0xD1` row. A count from another family must never be
        // fed into the refinement — it would say nothing about the update.
        assert_eq!(
            reference_phases(RefreshMode::FastMono),
            10,
            "the fast monochrome pass reads the default row"
        );
        assert_eq!(
            reference_phases(RefreshMode::Full),
            reference_phases(RefreshMode::Partial),
            "the full and the partial refreshes read the same row"
        );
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
        // The residue belongs to the *mode*. The two legacy anchors are
        // kept — a full refresh leaves 0.02, a fast monochrome drive 0.55 —
        // and the partial's 0.10 is a project choice. Changing them is an
        // explicit, visible act: that is what this test pins.
        let g = GhostingModel::default();
        assert_eq!(g.full, 0.02);
        assert_eq!(g.partial, 0.10);
        assert_eq!(g.fast_mono, 0.55);
        // The order is what the model is for: a full refresh cleans best.
        assert!(g.full < g.partial);
        assert!(g.partial < g.fast_mono);
    }

    /// The full refresh reads the vendor's **default** table (10 phases at
    /// 22 °C) and the partial one the **`0xD1`** table (54) — so a law that
    /// turns "phases" into a residue by a single monotone curve claims that
    /// a full refresh leaves *more* ghost than a partial one. It must not.
    #[test]
    fn a_full_refresh_is_cleaner_than_a_partial_one() {
        let g = GhostingModel::default();
        let full = g.residue(RefreshMode::Full, reference_phases(RefreshMode::Full), true);
        let partial = g.residue(
            RefreshMode::Partial,
            reference_phases(RefreshMode::Partial),
            true,
        );
        assert!(
            full < partial,
            "full {full} must be cleaner than partial {partial}"
        );
        // And the fast monochrome drive is the dirtiest of the three.
        let fast = g.residue(
            RefreshMode::FastMono,
            reference_phases(RefreshMode::FastMono),
            true,
        );
        assert!(
            partial < fast,
            "partial {partial} must be cleaner than fast {fast}"
        );
    }

    /// The phase count refines the residue **within** one family: colder is
    /// more phases and a cleaner result — and it never compares families.
    #[test]
    fn the_temperature_refines_the_residue_within_one_family() {
        let g = GhostingModel::default();
        let at_nominal = g.residue(RefreshMode::Partial, 54, true);
        let colder = g.residue(RefreshMode::Partial, 119, true);
        let warmer = g.residue(RefreshMode::Partial, 51, true);
        assert!(colder < at_nominal, "colder {colder} vs {at_nominal}");
        assert!(warmer > at_nominal, "warmer {warmer} vs {at_nominal}");
        // A structural count belongs to no family, so it does not refine.
        assert_eq!(
            g.residue(RefreshMode::Partial, 2, false),
            g.partial,
            "the structural estimate does not refine the residue"
        );
    }

    /// `EPD_A2` is a **two-level** update: the waveform asks for black or
    /// white, so a grey target is driven as the level it can reach — not as
    /// the grey itself.
    #[test]
    fn the_fast_mono_pass_drives_the_quantised_target() {
        let dims = Dimensions::new(4, 4);
        let mut frame = blank_frame(dims, PixelFormat::Gray4);
        // A mid tone: the waveform cannot ask for it, so it is driven as
        // white (9 is above the middle of 0..15).
        frame.fill(Gray(9));
        let plan = RefreshPlan {
            mode: RefreshMode::FastMono,
            waveform: texet_eink_core::WaveformProfile::Fast,
            mechanism: MechanismProfile::for_refresh_mode(RefreshMode::FastMono),
            region: dims.bounds(),
            changed_pixels: 16,
            driven_pixels: 16,
            estimated_ms: 90,
            escalated_to_full: false,
            update_possible: true,
        };

        // The glass starts black, so the drive leaves the residual of the
        // old tone: white-ish (quantised target) and not grey-ish (the
        // target as it was).
        let mut panel = SimulatedPanel::new(dims);
        let mut black = blank_frame(dims, PixelFormat::Gray4);
        black.fill(Gray::BLACK);
        panel.refresh(&black, &plan).unwrap();
        panel.refresh(&frame, &plan).unwrap();
        let t = panel.tone(Point::new(1, 1)).unwrap();

        // The quantised target (white) leaves more residue than the grey
        // one would: 15 + (0 - 15) * 0.55 = 6.75 against 9 + (0 - 9) * 0.55
        // = 4.05.
        assert!(t.0 >= 6, "the quantised target must be driven, got {t:?}");
    }

    /// The tone history is off by default: it is 480 000 bytes per record at
    /// the board's geometry, and the device's allocator never frees.
    #[test]
    fn the_tone_history_is_off_unless_it_is_asked_for() {
        let dims = Dimensions::new(4, 4);
        let mut frame = blank_frame(dims, PixelFormat::Gray4);
        frame.fill(Gray::BLACK);
        let plan = RefreshPlan {
            mode: RefreshMode::Full,
            waveform: texet_eink_core::WaveformProfile::Full,
            mechanism: MechanismProfile::for_refresh_mode(RefreshMode::Full),
            region: dims.bounds(),
            changed_pixels: 16,
            driven_pixels: 16,
            estimated_ms: 1200,
            escalated_to_full: false,
            update_possible: true,
        };
        let mut quiet = SimulatedPanel::new(dims);
        quiet.refresh(&frame, &plan).unwrap();
        assert!(quiet.history[0].panel_tone.is_none());

        let mut loud = SimulatedPanel::new(dims).record_tones(true);
        loud.refresh(&frame, &plan).unwrap();
        assert_eq!(loud.history[0].panel_tone.as_ref().unwrap().len(), 16);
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
