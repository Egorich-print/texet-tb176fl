//! Golden-frame tests: the same deterministic scene pushed through the
//! simulated panel under every mechanism profile must render byte-identical
//! output. A change in the update path (scheduler, ghosting model, region
//! handling) that alters pixels is an explicit, visible act — it has to
//! change the pinned hashes here.
//!
//! Three cycles are pinned:
//!
//! * the **structural** cycle — the estimate the scheduler falls back on
//!   when the panel's own counts are unknown;
//! * the **measured** cycle — the same scene driven with the vendor
//!   waveform's own phase counts (`E-209`), which is what the board runs;
//! * the **ordering** and the **ghost** — the contract those hashes encode:
//!   a full refresh lands cleaner than a partial one, and a partial leaves
//!   a ghost that the next plan still has to see.

use texet_common::{Dimensions, Gray, Point};
use texet_eink_compositor::PanelBackend;
use texet_eink_core::{Frame, MechanismProfile, PixelFormat, RefreshMode, RefreshPlan};
use texet_eink_simulator::{SimulatedPanel, blank_frame, phases_at};

/// FNV-1a over the panel's PGM rendering.
fn fn1a(panel: &SimulatedPanel) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in panel.to_pgm() {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

/// A deterministic gradient-and-checker scene (no RNG involved).
fn scene(dims: Dimensions, phase: u32) -> Frame {
    let mut frame = blank_frame(dims, PixelFormat::Gray4);
    for y in 0..dims.height {
        for x in 0..dims.width {
            let v = if (x / 8 + y / 8 + phase).is_multiple_of(2) {
                ((x * 15) / dims.width.max(1)) as u8
            } else {
                15 - ((y * 15) / dims.height.max(1)) as u8
            };
            frame.set(Point::new(x, y), Gray(v.min(15)));
        }
    }
    frame
}

/// A plan built on the **structural** estimate — what the scheduler falls
/// back on when the panel's own counts are unknown.
fn plan_for(mode: RefreshMode, dims: Dimensions) -> RefreshPlan {
    RefreshPlan {
        mode,
        waveform: texet_eink_core::WaveformProfile::Full,
        mechanism: MechanismProfile::for_refresh_mode(mode),
        region: dims.bounds(),
        changed_pixels: dims.area(),
        driven_pixels: dims.area(),
        estimated_ms: 100,
        escalated_to_full: false,
        update_possible: true,
    }
}

/// A plan built on the panel's **own** phase counts — the vendor waveform's
/// count for that mode at `temp_c` (`E-209`).
fn plan_for_measured(mode: RefreshMode, dims: Dimensions, temp_c: i32) -> RefreshPlan {
    RefreshPlan {
        mode,
        waveform: texet_eink_core::WaveformProfile::Full,
        mechanism: MechanismProfile::with_measured_phases(mode, phases_at(mode, temp_c)),
        region: dims.bounds(),
        changed_pixels: dims.area(),
        driven_pixels: dims.area(),
        estimated_ms: 100,
        escalated_to_full: false,
        update_possible: true,
    }
}

/// Pins one full update cycle per mechanism profile.
#[test]
fn golden_frames_pin_every_mechanism() {
    let dims = Dimensions::new(64, 48);

    // Fast mono first, then partial, then a full refresh — the canonical
    // ghosting-clearing cycle.
    let mut panel = SimulatedPanel::new(dims);
    let mut hashes = [0u64; 3];
    let mut modes = [RefreshMode::Full; 3];
    for (i, mode) in [
        RefreshMode::FastMono,
        RefreshMode::Partial,
        RefreshMode::Full,
    ]
    .into_iter()
    .enumerate()
    {
        let frame = scene(dims, i as u32);
        panel.refresh(&frame, &plan_for(mode, dims)).unwrap();
        hashes[i] = fn1a(&panel);
        modes[i] = mode;
    }
    assert_eq!(
        hashes,
        [GOLDEN_FAST, GOLDEN_PARTIAL, GOLDEN_FULL],
        "the golden frames drifted: {modes:?} -> {hashes:x?}"
    );
}

/// The same cycle driven with the panel's **own** phase counts at the
/// **coldest** band — the counts the board really runs on a cold panel
/// (`E-209`).
///
/// At the nominal temperature the measured cycle and the structural one
/// coincide: the residue is then the mode's own base, with nothing to
/// refine it. The cold cycle is the one that pins the refinement — a
/// colder panel runs more phases and lands cleaner.
#[test]
fn golden_frames_pin_the_measured_counts() {
    const COLD_C: i32 = 0;
    let dims = Dimensions::new(64, 48);
    let mut panel = SimulatedPanel::new(dims);
    let mut hashes = [0u64; 3];
    let mut modes = [RefreshMode::Full; 3];
    for (i, mode) in [
        RefreshMode::FastMono,
        RefreshMode::Partial,
        RefreshMode::Full,
    ]
    .into_iter()
    .enumerate()
    {
        let frame = scene(dims, i as u32);
        panel
            .refresh(&frame, &plan_for_measured(mode, dims, COLD_C))
            .unwrap();
        hashes[i] = fn1a(&panel);
        modes[i] = mode;
    }
    assert_eq!(
        hashes,
        [
            GOLDEN_FAST_MEASURED,
            GOLDEN_PARTIAL_MEASURED,
            GOLDEN_FULL_MEASURED
        ],
        "the golden frames drifted: {modes:?} -> {hashes:x?}"
    );
}

/// The panel must end near-black after the full refresh and mid-tone after
/// the partial ones — the behavioural contract the hashes encode.
#[test]
fn golden_cycle_end_state_is_contracted() {
    let dims = Dimensions::new(64, 48);
    let mut panel = SimulatedPanel::new(dims);
    for (i, mode) in [
        RefreshMode::FastMono,
        RefreshMode::Partial,
        RefreshMode::Full,
    ]
    .into_iter()
    .enumerate()
    {
        let frame = scene(dims, i as u32);
        panel.refresh(&frame, &plan_for(mode, dims)).unwrap();
    }
    // Centre of a dark checker cell after the full refresh.
    let t = panel.tone(Point::new(4, 4)).unwrap();
    assert!(t.0 <= 1, "full refresh must land near black, got {t:?}");
}

/// A full refresh cleans; a partial does not.
///
/// The vendor tables make the two modes read **different** waveform
/// families — the full refresh runs the default table (10 phases at 22 °C)
/// and the partial one the `0xD1` table (54) — so the phase count cannot
/// say which one is cleaner (`E-193`). The *mode* says it, and the model
/// must agree.
///
/// ⚠ The **fast monochrome** pass is not in this comparison any more, and
/// the reason is measured (`E-282`): its two-level waveform spends nine of
/// its ten phases pushing one way — the whole waveform is the flip — so the
/// flip lands *crisply*, cleaner per pixel than a differential update. What
/// it does **not** do is clean: it drives only the pixels the page changed,
/// and everything else keeps its tone and its ghost. The coverage claim
/// lives in the simulator's own tests.
#[test]
fn a_full_refresh_lands_cleaner_than_a_partial_one() {
    let dims = Dimensions::new(16, 16);
    let mut frame = blank_frame(dims, PixelFormat::Gray4);
    frame.fill(Gray::BLACK);

    let tone_after = |mode: RefreshMode| {
        let mut panel = SimulatedPanel::new(dims);
        panel
            .refresh(&frame, &plan_for_measured(mode, dims, 22))
            .unwrap();
        panel.tone(Point::new(8, 8)).unwrap().0
    };

    let full = tone_after(RefreshMode::Full);
    let partial = tone_after(RefreshMode::Partial);
    assert!(
        full < partial,
        "a full refresh ({full}) must land cleaner than a partial one ({partial})"
    );
}

/// The ghost **survives** the update that made it — that is what makes it a
/// ghost, and what the scheduler has to see.
#[test]
fn a_partial_leaves_a_ghost_that_the_next_update_can_see() {
    let dims = Dimensions::new(16, 16);
    let mut panel = SimulatedPanel::new(dims);
    let mut frame = blank_frame(dims, PixelFormat::Gray4);
    frame.fill(Gray::BLACK);
    panel
        .refresh(&frame, &plan_for_measured(RefreshMode::Partial, dims, 22))
        .unwrap();

    // The panel holds the ghost — and hands it back, so that the scheduler
    // can diff against what the glass really shows.
    let shown = panel.visible_content().expect("the glass is readable");
    let t = shown.get(Point::new(8, 8)).unwrap();
    assert!(
        t.0 > 0,
        "a partial refresh must leave a ghost on the glass, got {t:?}"
    );
    assert_eq!(shown.get(Point::new(8, 8)), panel.tone(Point::new(8, 8)));
}

// Pinned FNV-1a hashes of the 64×48 cycles above. Regenerate by temporarily
// replacing the expected values with the observed ones — the diff then shows
// exactly which frames changed.
//
// The fast and the partial frames moved on 2026-11-10 (`E-282`): the panel's
// own tables now decide **which pixels a refresh moves**, so a pixel the
// page did not change is not moved at all and keeps its ghost. The full
// frame is unchanged — the full refresh drives every pixel either way.
const GOLDEN_FAST: u64 = 0x33e2_7562_fffc_6ebe;
const GOLDEN_PARTIAL: u64 = 0x29c5_f3a3_6aaa_ce9e;
const GOLDEN_FULL: u64 = 0x1557_deed_73e4_97be;
const GOLDEN_FAST_MEASURED: u64 = 0x33e2_7562_fffc_6ebe;
const GOLDEN_PARTIAL_MEASURED: u64 = 0x9f3d_f6c1_d0d2_56ee;
const GOLDEN_FULL_MEASURED: u64 = 0x1557_deed_73e4_97be;
