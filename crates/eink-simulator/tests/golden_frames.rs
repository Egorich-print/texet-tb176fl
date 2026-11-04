//! Golden-frame tests: the same deterministic scene pushed through the
//! simulated panel under every mechanism profile must render byte-identical
//! output. A change in the update path (scheduler, ghosting model, region
//! handling) that alters pixels is an explicit, visible act — it has to
//! change the pinned hashes here.

use texet_common::{Dimensions, Gray, Point};
use texet_eink_compositor::PanelBackend;
use texet_eink_core::{Frame, MechanismProfile, PixelFormat, RefreshMode, RefreshPlan};
use texet_eink_simulator::{SimulatedPanel, blank_frame};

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

/// Pins one full update cycle per mechanism profile.
#[test]
fn golden_frames_pin_every_mechanism() {
    let dims = Dimensions::new(64, 48);

    // Fast mono first, then partial, then a full refresh — the canonical
    // ghosting-clearing cycle.
    let mut panel = SimulatedPanel::new(dims);
    let expected_sequence: [(RefreshMode, u64); 3] = [
        (RefreshMode::FastMono, GOLDEN_FAST),
        (RefreshMode::Partial, GOLDEN_PARTIAL),
        (RefreshMode::Full, GOLDEN_FULL),
    ];
    for (i, (mode, golden)) in expected_sequence.into_iter().enumerate() {
        let frame = scene(dims, i as u32);
        panel.refresh(&frame, &plan_for(mode, dims)).unwrap();
        let hash = fn1a(&panel);
        assert_eq!(hash, golden, "golden frame drifted for {mode:?}");
    }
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

// Pinned FNV-1a hashes of the 64×48 cycle above. Regenerate by temporarily
// replacing the expected values with the observed ones — the diff then shows
// exactly which frames changed.
const GOLDEN_FAST: u64 = 0xff36_0815_d48e_a0be;
const GOLDEN_PARTIAL: u64 = 0x050a_0a52_ca04_9d5e;
const GOLDEN_FULL: u64 = 0x93f6_63fa_cb0c_faee;
