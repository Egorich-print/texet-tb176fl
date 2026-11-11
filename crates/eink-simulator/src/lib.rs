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
//! were the old measured points: `floor` is what a full refresh leaves
//! (0.02), `span` is set so a single-phase drive leaves the old fast-mono
//! residue (0.55). The per-mode phase counts are **known**: they were read
//! out of the recovered OEM waveform blob and ship as
//! `VENDOR_PHASE_COUNTS` (see `texet_platform_rk29::waveform`), so the
//! simulator plans against the panel's own numbers. The structural estimate
//! ([`texet_eink_core::MechanismProfile`]) still supplies the minimums for a
//! mode the blob does not cover. The numbers must still not be quoted as
//! panel characteristics.
//!
//! ⚠ **What came after this shape** (2026-11-10): the phase count turned
//! out not to be comparable across waveform families (`E-193`), so the
//! residue belongs to the **mode** and the count refines it **within that
//! mode's own family**; the `single-phase → 0.55` anchor described a drive
//! this board does not have (`E-282`); and the panel's own tables now decide
//! **which pixels a refresh moves** at all (`E-281`, `E-282`). The two
//! sections below are the current model; this one is the shape it grew
//! out of.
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
//! * `fast_mono` → 0.02 — the fast monochrome pass drives a **complete**
//!   binary flip (nine of its ten phases push one way, `E-282`), so the
//!   residue is the floor; what the pass leaves is the pixels it does not
//!   move;
//! * the phase count scales the residue by `reference / phases`, where the
//!   reference is that family's own count at 22 °C — a colder panel runs
//!   more phases and cleans better, and no family's count is ever compared
//!   with another's.
//!
//! # What the board's own waveforms say (`E-280`, `E-281`, `E-282`)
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
//! # Which pixels a refresh moves (`E-282`)
//!
//! The third step came from the table itself. A waveform drives a pixel by
//! pushing the glass up in some phases and down in others, and where the
//! two **cancel out** the pixel does not move — it keeps its tone, ghost
//! included. The board's own tables say where that happens, and the answer
//! is the differential behaviour of this panel in one table:
//!
//! * the **`0xD1` GC16 row** leaves a pixel alone **when it is already at
//!   its target** (the imbalance on the diagonal is zero) and moves it
//!   otherwise — so a partial refresh leaves the ghost of an unchanged
//!   pixel behind, exactly as the device does;
//! * the **two-level row** moves exactly two pairs — black out of white and
//!   white out of black — so the fast monochrome pass **flips only what
//!   changed** and cannot show grey at all;
//! * the **full refresh** is the one that has to clean, so it drives every
//!   pixel **as if it were at the far end of the scale**
//!   ([`texet_platform_rk29::waveform::strongest_lane`]) — the strongest
//!   drive the table has for that target, and the only one that moves every
//!   pixel.
//!
//! To do that the simulator keeps the **source buffer** — the page's
//! previous tones, which is what the driver carries per pixel (the lane
//! array, `E-281`), because the device cannot read the glass back. A caller
//! that seeds the panel without driving a refresh should say so with
//! [`SimulatedPanel::seed`].
//!
//! **⇒ and this part is checked against the device.** The board printed its
//! own counts when it drove the calibration pattern — `moved=480000/480000`
//! for the full refresh, `moved=26600/480000` for the fast monochrome pass,
//! `moved=112000/480000` for the differential one (`E-299`) — and the model,
//! driven through the same pattern, reproduces all three **exactly**
//! (`E-308`). The criterion that says *which* pixels a refresh moves is
//! therefore the model's part that is verified against the device; the
//! residue — *how much* of the old tone survives — is the part that still
//! waits for a photograph.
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
use texet_platform_rk29::mode::ModeKind;
use texet_platform_rk29::waveform::{strongest_lane, waveform_moves};

/// The temperature the model measures its residue against.
///
/// The vendor's waveform tables are indexed by temperature band; 22 °C is
/// the band the board's own tables are usually read at, and the one the
/// calibration anchors use.
///
/// **It is the same number the kernel plans with**
/// ([`texet_platform_rk29::waveform::NOMINAL_PANEL_TEMPERATURE_C`]) — the
/// model has to be the device, and the band it names decides how many phases
/// a refresh runs. One constant, both sides.
pub const NOMINAL_TEMPERATURE_C: i32 = texet_platform_rk29::waveform::NOMINAL_PANEL_TEMPERATURE_C;

/// The **measured** residue a **differential** (partial) refresh leaves on
/// this glass.
///
/// The simulator's residue is a **calibration** until a photograph of this
/// board's own glass says what it is: the pattern the panel is driven with
/// (`research/simulator/RESIDUAL-EXPERIMENT.md`) is read against the panel's
/// own rendering, and what each patch shows after the refresh is the fraction
/// of the old tone that survived the drive — the very number
/// [`GhostingModel::residue`] uses.
///
/// `None` until that photograph exists. When it does, this constant and
/// [`MEASURED_RESIDUE_PARTIAL_PROVENANCE`] change together, and the
/// provenance names the image, the capture and the patch it was read from. A
/// number without its provenance is a guess.
pub const MEASURED_RESIDUE_PARTIAL: Option<f32> = None;

/// The **measured** residue a **full** refresh leaves on this glass.
///
/// Same discipline as [`MEASURED_RESIDUE_PARTIAL`], and the same
/// photograph: the calibration pattern's **full** stage is one of the stages
/// the experiment drives (`crates/eink-core/src/pattern`), and its stage of
/// the glass is read the same way.
pub const MEASURED_RESIDUE_FULL: Option<f32> = None;

/// The **measured** residue the **fast monochrome** pass leaves on this glass.
///
/// Same discipline again. The fast pass is a **two-level** drive: it moves
/// black out of white and white out of black and nothing else (`E-280`,
/// `E-282`), so the pattern's fast stage asks the clean ladder's **black**
/// and **white** patches for the opposite tone — the only two the waveform
/// can reach.
pub const MEASURED_RESIDUE_FAST_MONO: Option<f32> = None;

/// Where [`MEASURED_RESIDUE_PARTIAL`] came from — or why there is none.
pub const MEASURED_RESIDUE_PARTIAL_PROVENANCE: &str = "not measured: the panel has never been driven with the calibration pattern, and no photograph of this glass exists (E-298)";

/// Where [`MEASURED_RESIDUE_FULL`] came from — or why there is none.
pub const MEASURED_RESIDUE_FULL_PROVENANCE: &str = "not measured: the panel has never been driven with the calibration pattern, and no photograph of this glass exists (E-298)";

/// Where [`MEASURED_RESIDUE_FAST_MONO`] came from — or why there is none.
pub const MEASURED_RESIDUE_FAST_MONO_PROVENANCE: &str = "not measured: the panel has never been driven with the calibration pattern, and no photograph of this glass exists (E-298)";

/// The measured residue of a refresh mode, and where it came from.
///
/// The **mode** is the question, because the residue belongs to the mode:
/// a full refresh cleans, a partial one does not, and the fast monochrome
/// pass is a two-level drive (`E-280`, `E-282`).
pub fn measured_residue(mode: RefreshMode) -> (Option<f32>, &'static str) {
    match mode {
        RefreshMode::Full => (MEASURED_RESIDUE_FULL, MEASURED_RESIDUE_FULL_PROVENANCE),
        RefreshMode::Partial => (
            MEASURED_RESIDUE_PARTIAL,
            MEASURED_RESIDUE_PARTIAL_PROVENANCE,
        ),
        RefreshMode::FastMono => (
            MEASURED_RESIDUE_FAST_MONO,
            MEASURED_RESIDUE_FAST_MONO_PROVENANCE,
        ),
    }
}

/// How the simulator models the residual image left on the panel.
///
/// **The residue belongs to the refresh mode** — the intent, and with it the
/// vendor waveform *family* the mode reads — and not to the number of
/// phases: the phase count is a property of a waveform table and is
/// comparable only **within** one family (`E-193`).
///
/// The default calibration **started** with the two legacy anchors — a full
/// refresh leaves `0.02` and a fast monochrome drive `0.55` — and added the
/// partial's `0.10`, chosen as the **geometric mean** of the two
/// (`√(0.02 × 0.55) = 0.105`): the order (full < partial < fast) was what
/// the model was for, and the absolute values are **not** measurements. One
/// of the three has since moved — see below.
///
/// ⚠ **The fast monochrome anchor has changed, because its premise was
/// measured and found false (`E-282`).** The `0.55` came from the old
/// structural law `residue = floor + span / phases`, anchored so that a
/// **single-phase** drive would leave it. This board's fast monochrome pass
/// (`EPD_A2`) is not a single-phase drive: it runs **ten** phases, nine of
/// them pushing one way — the whole waveform is the flip. A flip that
/// complete lands on the level the waveform asks for, so the residue is the
/// floor (`0.02`), and what the pass leaves behind is **the pixels it does
/// not move** — the panel's history, ghost included, which is exactly why a
/// full refresh exists.
///
/// The order has a **structural** basis in the board's own waveforms
/// (`E-280`, `E-282`), which is what makes it more than a preference:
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

    /// Whether the residue this model uses for a mode is a **measurement** or
    /// the project's own calibration.
    ///
    /// The two are not the same kind of claim, and every tool that prints a
    /// residue has to say which one it is showing.
    pub fn residue_is_measured(&self, mode: RefreshMode) -> bool {
        measured_residue(mode).0.is_some()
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
            // The measurements, when there are any, replace the calibration.
            full: MEASURED_RESIDUE_FULL.unwrap_or(0.02),
            partial: MEASURED_RESIDUE_PARTIAL.unwrap_or(0.10),
            // The fast monochrome pass drives a **complete** binary flip
            // (nine phases of one polarity out of ten, `E-282`), so its
            // residue is the floor — the legacy `0.55` rested on a
            // single-phase drive this board does not have.
            fast_mono: MEASURED_RESIDUE_FAST_MONO.unwrap_or(0.02),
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

/// The **measured** cost of one phase of the panel's GC16 waveform, in
/// milliseconds, and where that measurement came from.
///
/// This is what turns the refresh's duration from a placeholder into a cost
/// model: the estimate becomes the phase count times the price of a phase.
/// The price is measured **on the board**, between the `GO` word and the
/// frame-done bit (`E-295`).
///
/// It is `None` until the panel has been driven with a clock — and while it
/// is, every duration this crate's callers print is the policy's placeholder,
/// and says so.
pub fn measured_phase() -> (Option<u32>, &'static str) {
    texet_platform_rk29::waveform::measured_phase()
}

/// The panel's **declared** frame rate, and where that number comes from.
///
/// The rate is the panel's **own** — E Ink's specification for this panel's
/// model states it (`E-306`) — so the simulator can turn a phase count into a
/// duration *before* the board has been measured. It is a published number,
/// not one this project typed in, and it is **falsifiable**: the board's own
/// measurement either agrees with it or refutes it.
///
/// ⚠ **It is a prediction, not a measurement.** The board's number wins as
/// soon as it exists ([`measured_phase`]), and every tool says which of the
/// two it is showing.
pub fn declared_refresh() -> (Option<u32>, &'static str) {
    (
        Some(texet_platform_rk29::waveform::PANEL_DECLARED_REFRESH_HZ),
        "E Ink's ED060SCE §8-1 (E-306) — a published rate, not a measurement of this board",
    )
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

/// The vendor mode id a compositor mode drives on **this** device.
///
/// The pick lives in one place — [`ModeKind::representative`] — so that the
/// firmware's mode map and this model cannot drift apart: the full refresh
/// reads `EPD_FULL_GL16` (mode 3), the partial `EPD_PART_GC16` (mode 7) and
/// the fast monochrome pass `EPD_A2` (mode 12).
pub fn vendor_mode_id(mode: RefreshMode) -> Option<u8> {
    let kind = match mode {
        RefreshMode::Full => ModeKind::Full,
        RefreshMode::Partial => ModeKind::Partial,
        RefreshMode::FastMono => ModeKind::FastMono,
    };
    kind.representative().map(|id| id.get())
}

/// The **mono** rendering of a tone — the two levels the `EPD_A2` waveform
/// drives and nothing between.
///
/// The two-level table has no codes for the grey targets at all (`E-280`),
/// so a grey page cannot be driven as grey: the compositor renders it mono
/// and the panel gets black or white.
fn mono(tone: Gray) -> Gray {
    if tone.0 < 8 { Gray::BLACK } else { Gray::WHITE }
}

/// The tone the **driver carries** for a pixel in a refresh of `mode`.
///
/// The device cannot read the glass back, so what the driver carries is the
/// tone it last wrote — and the **mode** decides what it carries:
///
/// * the **full** refresh carries the **opposite extreme** of the target: a
///   refresh that carried the page's own tone could not move a pixel that
///   did not change, and so could never clean it (`E-282`);
/// * the **partial** refresh carries the tone the pixel is in now — that is
///   what makes the update differential (`E-281`, `E-298`);
/// * the **fast monochrome** pass carries the mono tone, because its
///   waveform is a two-level one (`E-280`).
///
/// The simulator drives the same policy ([`SimulatedPanel::refresh`]), so
/// this function and the model cannot drift apart.
pub fn carried_tone(mode: RefreshMode, target: Gray, current: Gray) -> Gray {
    match mode {
        RefreshMode::Full => Gray(strongest_lane(target.0)),
        RefreshMode::Partial => current,
        RefreshMode::FastMono => mono(current),
    }
}

/// The **drive length** the board's own table gives a pair, in pulses.
///
/// The number is the imbalance of the two polarities over the mode's whole
/// waveform (`E-307`): how many more pulses push the pixel towards the
/// target than away from it. **Zero** means the waveform does not move that
/// pixel at all — it keeps its tone, ghost included (`E-282`).
///
/// The residual measurement reads sixteen patches, and the board's own table
/// pushes those sixteen pairs with anything from two pulses to twenty-one —
/// so this number is what says whether a residue that differs from patch to
/// patch means something.
///
/// `None` when the mode has no table on this board.
pub fn drive_pulses(mode: RefreshMode, target: Gray, carried: Gray) -> Option<i32> {
    let mode_id = vendor_mode_id(mode)?;
    texet_platform_rk29::waveform::drive_pulses(mode_id, target.0, carried.0)
}

/// The **range of drive lengths** the board's own table gives the pairs a
/// mode drives, in pulses.
///
/// The shortest and the longest imbalance among the pairs the waveform moves
/// (`E-307`): how short and how long the board's own drive is. It is the
/// context the residue is read in — a residue that differs between two pairs
/// of the same mode is read against this range, and a mode whose range is
/// empty moves nothing at all.
///
/// `None` when the mode has no table on this board.
pub fn drive_length_range(mode: RefreshMode) -> Option<(i32, i32)> {
    let mode_id = vendor_mode_id(mode)?;
    let matrix = texet_platform_rk29::waveform::board_balance(mode_id)?;
    let mut shortest: Option<i32> = None;
    let mut longest: Option<i32> = None;
    for row in matrix.iter() {
        for cell in row.iter() {
            let length = i32::from(*cell).abs();
            if length == 0 {
                continue;
            }
            shortest = Some(match shortest {
                Some(value) => value.min(length),
                None => length,
            });
            longest = Some(match longest {
                Some(value) => value.max(length),
                None => length,
            });
        }
    }
    Some((shortest?, longest?))
}

/// What the **model** expects the glass to show after a refresh in `mode`.
///
/// The model's own answer for a pixel that was at `current` and is asked for
/// `target` — the number a photograph of the glass is read against, so the
/// photograph is a **test** of the model and not only a source for it.
///
/// ⚠ **It is a prediction, not a measurement.** The residue it uses is the
/// project's calibration until the photograph of this glass exists
/// ([`MEASURED_RESIDUE_PARTIAL`] and its two siblings); the photograph is
/// what replaces it, and then this function's answer changes with it.
pub fn predicted_tone(mode: RefreshMode, current: Gray, target: Gray) -> Gray {
    let residue = GhostingModel::default().residue_for_mode(mode);
    mix_tone(current, target, residue)
}

/// What a refresh costs **in memory** on the device.
///
/// These three buffers are the ones the kernel allocates **before** it
/// drives the panel (`firmware/kernel/src/display.rs`): the EBC's
/// **drive-code** buffer, the **source window** and the **lane array**. The
/// sizes come from the crate that describes the EBC's own memory
/// ([`texet_platform_rk29::ebc`]), so the number the simulator prints is the
/// number the kernel's refusal is built on — and not an estimate of it.
///
/// The cost does **not** depend on the refreshed region: the driver always
/// stages the whole page and tells the controller which window to scan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RefreshCost {
    /// How many phases the refresh drives the panel through.
    pub phases: u8,
    /// Whether `phases` is the panel's **own** count (the vendor table's) or
    /// the structural estimate.
    pub measured: bool,
    /// How many **source words** the panel's geometry has — one word carries
    /// four pixels.
    pub source_words: u32,
    /// The EBC's drive-code buffer: one byte per source word, per phase.
    pub code_bytes: u32,
    /// The source window: one 16-bit word per source word.
    pub source_window_bytes: u32,
    /// The lane array: one 16-bit word per source word.
    pub lane_array_bytes: u32,
    /// All of it — what the kernel must find in the heap before it drives.
    pub total_bytes: u32,
}

impl RefreshCost {
    /// The cost of a refresh of this geometry, running this many phases.
    pub fn for_geometry(width: u32, height: u32, phases: u8, measured: bool) -> Self {
        let source_words = texet_platform_rk29::ebc::source_words(width, height);
        let code_bytes = texet_platform_rk29::ebc::code_buffer_bytes(width, height, phases as u32);
        let source_window_bytes = texet_platform_rk29::ebc::source_window_bytes(width, height);
        let lane_array_bytes = texet_platform_rk29::ebc::lane_array_bytes(width, height);
        RefreshCost {
            phases,
            measured,
            source_words,
            code_bytes,
            source_window_bytes,
            lane_array_bytes,
            total_bytes: code_bytes + source_window_bytes + lane_array_bytes,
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
    /// The pixels the panel's own table actually **moved**.
    ///
    /// The plan's `driven_pixels` is the *region* the driver addressed; this
    /// is what the waveform moved — the board's tables decide, and where
    /// their drive balances out the pixel stays where it is (`E-282`).
    pub moved_pixels: u64,
    pub estimated_ms: u32,
    /// What the refresh cost **in memory** on the device.
    pub cost: RefreshCost,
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
///
/// A caller can read it back through [`PanelBackend::visible_content`] — the
/// CLI does, and prints how many pixels still differ from the target (the
/// ghost).
///
/// ⚠ **The plan does not use it, on purpose.** The device refreshes the
/// framebuffer's changed region — the glass cannot be read back — so the
/// device's plan is a difference between two *desired* images. A simulator
/// that planned against the glass would predict a **different** refresh than
/// the one the book performs, which is the one thing a simulator must not do.
/// The residual image belongs in the *picture*, not in the plan
/// (`research/simulator/SIMULATOR-REVIEW.md`, item 2 — and the addendum that
/// says why it was refused).
#[derive(Debug, Clone)]
pub struct SimulatedPanel {
    dims: Dimensions,
    /// What the panel is showing, including residual smear.
    panel: Frame,
    /// The driver's **source buffer**: the page as it was at the last
    /// refresh.
    ///
    /// This is the tone the driver carries per pixel — the *lane array*,
    /// `E-281` — because the device cannot read the glass back: it knows
    /// only what it last wrote. The board's own tables are indexed by
    /// (target, carried tone), so this frame is what decides **which
    /// pixels a refresh moves** (`E-282`).
    ///
    /// It costs one more panel-sized frame — 240 KB at the board's
    /// geometry, in Gray4 — and the simulator is a host tool; the crate is
    /// built `no_std` for the firmware path, where `SimulatedPanel` is
    /// never driven.
    source: Frame,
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
        // The panel starts white, and the driver starts with the same
        // belief about every pixel.
        let mut source = Frame::new(dims, PixelFormat::Gray4);
        source.fill(Gray::WHITE);
        SimulatedPanel {
            dims,
            panel,
            source,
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

    /// Puts the panel into a **known state**: the glass shows `page`, and
    /// the driver carries the same tones.
    ///
    /// This is the state a **full refresh** leaves behind, and it is what a
    /// caller needs when it seeds the panel without driving a refresh — a
    /// test that starts from a given page, or a handover that knows what the
    /// glass shows.
    ///
    /// It matters because the model's rules are **differential**: the driver
    /// carries the page's previous tones, so a simulator that still believes
    /// the empty page it started with reads *every* pixel as changed and
    /// drives the whole panel. `page` must have the panel's dimensions.
    pub fn seed(&mut self, page: &Frame) {
        self.panel = page.clone();
        self.source = page.clone();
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
        // page is therefore rendered **mono** before it is driven, so a
        // grey page is driven as the level the waveform can actually reach.
        // (The *glass* may still carry a grey afterwards — that is the
        // residual image, and the panel's sixteen levels are physical.)
        //
        // The two-level property is not an assumption: it is what the
        // board's own table for this mode drives (`E-280`,
        // [`levels_driven`]).
        let two_level = levels_driven(plan.mode) <= 2;
        let Some(mode_id) = vendor_mode_id(plan.mode) else {
            return Err(BackendError::NoWaveform(plan.mode));
        };
        let r = plan.region.clip_to(self.dims.width, self.dims.height);
        let mut moved = 0u64;
        for y in r.y..r.bottom() {
            for x in r.x..r.right() {
                let p = Point::new(x, y);
                let page = frame.get(p).unwrap_or(Gray::WHITE);
                let previous = self.source.get(p).unwrap_or(Gray::WHITE);
                // What the driver looks up: the target grey, and the tone it
                // carries for the pixel (the lane array, `E-281`).
                let target = if two_level { mono(page) } else { page };
                let carried = if two_level { mono(previous) } else { previous };
                // The full refresh drives every pixel as if it were at the
                // far end of the scale — the strongest drive the table has
                // for that target — because a refresh that carries the
                // page's own tone cannot move a pixel that did not change,
                // and would leave that pixel's ghost behind forever.
                let lane = match plan.mode {
                    RefreshMode::Full => Gray(strongest_lane(target.0)),
                    _ => carried,
                };
                // The board's own table decides whether the pixel moves at
                // all: where the waveform's drive balances out, the pixel
                // is not moved and keeps its tone — ghost included (`E-282`).
                if !waveform_moves(mode_id, target.0, lane.0) {
                    continue;
                }
                let current = self.tone(p).unwrap_or(Gray::WHITE);
                // The panel moves only part of the way to the new tone; the
                // rest is residual image.
                let mixed = mix_tone(current, target, residue);
                self.panel.set(p, mixed);
                moved += 1;
            }
        }
        // The driver now believes the panel holds what it last wrote.
        self.source = frame.clone();
        self.history.push(RefreshRecord {
            mode: plan.mode,
            region: r,
            changed_pixels: plan.changed_pixels,
            driven_pixels: plan.driven_pixels,
            moved_pixels: moved,
            estimated_ms: plan.estimated_ms,
            cost: RefreshCost::for_geometry(
                self.dims.width,
                self.dims.height,
                plan.mechanism.phases,
                plan.mechanism.measured,
            ),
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
    /// This is what lets a caller **measure** the residual image (the CLI
    /// prints it as `ghost pixels : N`), and what makes the glass *keep* its
    /// ghost between refreshes.
    ///
    /// ⚠ It is deliberately **not** what the scheduler plans against: the
    /// plan must be the **device's** plan — a difference between two
    /// *desired* images — because the device cannot read the glass back
    /// (`research/simulator/SIMULATOR-REVIEW.md`, item 2, and the addendum
    /// that says why it was refused; the decision is pinned by the test
    /// `the_plan_ignores_the_residual_image`).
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

    /// **Every mode's residue is a calibration until a photograph says
    /// otherwise** — and the model says which one it is showing.
    ///
    /// The three hooks exist for the three refresh modes the panel has, and
    /// all three are `None` while the glass has never been photographed: a
    /// number without a photograph behind it is a guess, and the guess is
    /// labelled as one.
    #[test]
    fn every_residue_says_whether_it_was_measured() {
        let model = GhostingModel::default();
        for mode in [
            RefreshMode::Full,
            RefreshMode::Partial,
            RefreshMode::FastMono,
        ] {
            let (value, provenance) = measured_residue(mode);
            assert_eq!(
                value.is_some(),
                model.residue_is_measured(mode),
                "the model and the hook must agree about the mode"
            );
            assert!(
                !provenance.is_empty(),
                "a residue must always say where it came from"
            );
            if value.is_none() {
                assert!(
                    provenance.contains("not measured"),
                    "a residue that is not a measurement must say so: {provenance}"
                );
            }
        }
    }

    /// The **calibration** the model falls back to is the project's own, and
    /// the fast monochrome pass's legacy `0.55` is gone: the board's fast
    /// row is a complete binary flip, not a single-phase drive (`E-282`).
    #[test]
    fn the_calibration_is_the_projects_own() {
        let model = GhostingModel::default();
        assert_eq!(model.full, 0.02);
        assert_eq!(model.partial, 0.10);
        assert_eq!(model.fast_mono, 0.02);
        // And the order is the one the board's own waveforms imply
        // (`E-280`, `E-282`): the full refresh cleans, the fast pass cannot.
        assert!(model.full < model.partial);
    }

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

    /// **The simulator moves the pixels the board says it moves.**
    ///
    /// The board printed its own numbers when it drove the calibration
    /// pattern (`E-299`) — the very picture this test draws:
    ///
    /// ```text
    /// panel: residue: stage=base        mode=full       moved=480000/480000 changed=324800
    /// panel: residue: stage=fast        mode=fast_mono  moved=26600/480000  changed=26600
    /// panel: residue: stage=full        mode=full       moved=480000/480000 changed=138600
    /// panel: residue: stage=differential mode=partial    moved=112000/480000 changed=112000
    /// ```
    ///
    /// ⇒ the model and the device agree on **how much of the picture a
    /// refresh moves**, and the agreement is checked here — on the board's
    /// own numbers, without the board.
    ///
    /// The three counts are not a coincidence, and the test says so:
    ///
    /// * the **full** refresh moves **every** pixel, because it carries the
    ///   opposite extreme of every target (`E-282`);
    /// * the **fast monochrome** pass moves only the clean ladder's **black**
    ///   and **white** patches — two patches of 140 × 95 pixels — because its
    ///   waveform is a two-level one (`E-280`, `E-282`);
    /// * the **differential** pass moves only the **residual** ladder —
    ///   sixteen patches of 100 × 70 pixels — because the clean ladder is
    ///   already at its target and the diagonal balances out.
    #[test]
    fn the_simulator_moves_what_the_board_says_it_moved() {
        use texet_eink_core::WaveformProfile;
        use texet_eink_core::pattern::Calibration;

        let dims = Dimensions::new(600, 800);
        let pattern = Calibration::new(dims);
        let mut panel = SimulatedPanel::new(dims);

        // The board's own console lines: the stage, the mode, the pixels it
        // moved and the pixels that changed.
        let board = [
            ("base", RefreshMode::Full, 480_000u64, 324_800u64),
            ("fast", RefreshMode::FastMono, 26_600, 26_600),
            ("full", RefreshMode::Full, 480_000, 138_600),
            ("differential", RefreshMode::Partial, 112_000, 112_000),
        ];

        for (name, mode, moved, changed) in board {
            let stage = pattern.stage(name).expect("the stage is in the pattern");
            assert_eq!(stage.expect, mode, "stage {name}: the mode the board used");
            let mut frame = blank_frame(dims, PixelFormat::Gray4);
            pattern.draw(stage, &mut frame);
            let plan = RefreshPlan {
                mode,
                waveform: match mode {
                    RefreshMode::Full => WaveformProfile::Full,
                    RefreshMode::Partial => WaveformProfile::Partial,
                    RefreshMode::FastMono => WaveformProfile::Fast,
                },
                mechanism: MechanismProfile::for_refresh_mode(mode),
                region: dims.bounds(),
                changed_pixels: changed,
                driven_pixels: dims.area(),
                estimated_ms: 0,
                escalated_to_full: false,
                update_possible: true,
            };
            panel.refresh(&frame, &plan).expect("the refresh runs");
            let record = panel.history.last().expect("the refresh is recorded");
            assert_eq!(
                record.moved_pixels, moved,
                "stage {name}: the model moved {} pixels, the board moved {moved}",
                record.moved_pixels
            );
        }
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
        // The residue belongs to the *mode*, and it is a **calibration** —
        // the absolute values are not measurements. Changing them is an
        // explicit, visible act: that is what this test pins.
        let g = GhostingModel::default();
        assert_eq!(g.full, 0.02);
        assert_eq!(g.partial, 0.10);
        // The fast monochrome drive's anchor moved: the legacy `0.55` came
        // from the old structural law, anchored so that a **single-phase**
        // drive would leave it — and this board's `EPD_A2` is not a
        // single-phase drive. It runs ten phases, nine of them pushing one
        // way: the whole waveform *is* the flip (`E-282`). A flip that
        // complete lands on the level the waveform asks for, so its residue
        // is the floor.
        assert_eq!(g.fast_mono, 0.02);
        // The order is what the model is for: a full refresh cleans best.
        assert!(g.full < g.partial);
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
    }

    /// **A partial refresh does not move a pixel that did not change** —
    /// and that is what makes the ghost a ghost.
    ///
    /// The board's own table says it: where the target and the tone the
    /// driver carries for the pixel are the same, the waveform's drive
    /// balances out and the pixel stays where it is (`E-282`). The device
    /// cannot read the glass back, so the tone it carries is the page's
    /// previous one — and a pixel the page did not change is therefore
    /// never driven.
    #[test]
    fn a_partial_refresh_leaves_an_unchanged_pixel_alone() {
        let dims = Dimensions::new(4, 4);
        let mut panel = SimulatedPanel::new(dims);

        // A page that is half black, half white.
        let mut first = blank_frame(dims, PixelFormat::Gray4);
        first.fill(Gray::WHITE);
        first.set(Point::new(0, 0), Gray::BLACK);
        let plan = RefreshPlan {
            mode: RefreshMode::Partial,
            waveform: texet_eink_core::WaveformProfile::Partial,
            mechanism: MechanismProfile::for_refresh_mode(RefreshMode::Partial),
            region: dims.bounds(),
            changed_pixels: 16,
            driven_pixels: 16,
            estimated_ms: 180,
            escalated_to_full: false,
            update_possible: true,
        };
        panel.refresh(&first, &plan).unwrap();

        // The black pixel is a ghost now: a partial drive moved it most of
        // the way, not all of it.
        let ghost = panel.tone(Point::new(0, 0)).unwrap().0;
        assert!(ghost > 0, "the partial drive left a ghost, got {ghost}");

        // Now the page changes somewhere else — the black pixel stays black
        // in the page, so it is not driven, and its ghost **survives**.
        let mut second = first.clone();
        second.set(Point::new(1, 1), Gray::BLACK);
        panel.refresh(&second, &plan).unwrap();
        assert_eq!(
            panel.tone(Point::new(0, 0)).unwrap().0,
            ghost,
            "an unchanged pixel is not moved, so its ghost survives"
        );

        // A **full** refresh is the one that cleans: it drives every pixel
        // as if it were at the far end of the scale, so the balance never
        // cancels and the ghost is mixed away.
        let full = RefreshPlan {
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
        panel.refresh(&second, &full).unwrap();
        assert!(
            panel.tone(Point::new(0, 0)).unwrap().0 <= 1,
            "a full refresh cleans the ghost, got {:?}",
            panel.tone(Point::new(0, 0)).unwrap()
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

        // The glass starts black, so the drive flips it to the quantised
        // target — and the flip is complete: the two-level waveform spends
        // nine of its ten phases pushing one way (`E-282`).
        let mut panel = SimulatedPanel::new(dims);
        let mut black = blank_frame(dims, PixelFormat::Gray4);
        black.fill(Gray::BLACK);
        panel.refresh(&black, &plan).unwrap();
        panel.refresh(&frame, &plan).unwrap();
        let t = panel.tone(Point::new(1, 1)).unwrap();

        // The quantised target (white) is driven as white, not as the grey
        // the page asked for.
        assert_eq!(t.0, 15, "the quantised target must be driven, got {t:?}");
    }

    /// The fast monochrome pass **flips only what changed** — the two-level
    /// table drives black from white and white from black and nothing else
    /// (`E-282`).
    #[test]
    fn the_fast_mono_pass_flips_only_what_changed() {
        let dims = Dimensions::new(4, 4);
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

        let mut panel = SimulatedPanel::new(dims);
        let mut first = blank_frame(dims, PixelFormat::Gray4);
        first.fill(Gray::WHITE);
        panel.refresh(&first, &plan).unwrap();

        // A page that changes one pixel: black on white.
        let mut second = blank_frame(dims, PixelFormat::Gray4);
        second.fill(Gray::WHITE);
        second.set(Point::new(2, 2), Gray::BLACK);
        panel.refresh(&second, &plan).unwrap();

        assert_eq!(
            panel.tone(Point::new(2, 2)).unwrap().0,
            0,
            "the changed pixel is flipped to black"
        );
        assert_eq!(
            panel.tone(Point::new(0, 0)).unwrap().0,
            15,
            "the unchanged pixel is not driven at all"
        );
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

    /// A refresh's **memory cost** is the device's own, and the record says
    /// so: the drive codes, the source window and the lane array, at the
    /// panel's real geometry and the plan's phase count.
    ///
    /// The cost does not shrink for a smaller region — the driver always
    /// stages the whole page — and it does not shrink for the fast
    /// monochrome pass either, except through its ten phases.
    #[test]
    fn a_refresh_costs_the_device_its_own_buffers() {
        let dims = Dimensions::new(600, 800);
        let mut frame = blank_frame(dims, PixelFormat::Gray4);
        frame.fill(Gray::BLACK);

        // The GC16 waveform's 54 phases at 22 °C (`E-280`).
        let mut panel = SimulatedPanel::new(dims);
        let plan = RefreshPlan {
            mode: RefreshMode::Partial,
            waveform: texet_eink_core::WaveformProfile::Partial,
            mechanism: texet_eink_core::MechanismProfile::with_measured_phases(
                RefreshMode::Partial,
                54,
            ),
            region: dims.bounds(),
            changed_pixels: 1,
            driven_pixels: 1,
            estimated_ms: 180,
            escalated_to_full: false,
            update_possible: true,
        };
        panel.refresh(&frame, &plan).unwrap();
        let cost = panel.history[0].cost;
        assert_eq!(cost.phases, 54);
        assert!(
            cost.measured,
            "the plan carried the panel's own phase count"
        );
        // One byte of codes per source word, per phase.
        assert_eq!(cost.code_bytes, 6_480_000);
        assert_eq!(cost.source_window_bytes, 240_000);
        assert_eq!(cost.lane_array_bytes, 240_000);
        assert_eq!(cost.total_bytes, 6_960_000);

        // The fast monochrome pass runs ten phases, so its codes are a
        // tenth of the GC16 ones (`E-282`).
        let fast = RefreshCost::for_geometry(600, 800, 10, true);
        assert_eq!(fast.code_bytes, 1_200_000);
        assert_eq!(fast.total_bytes, 1_680_000);
    }
}
