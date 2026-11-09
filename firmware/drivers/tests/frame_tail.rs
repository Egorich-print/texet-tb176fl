//! The frame's **ending** must be selectable.
//!
//! The factory ends a frame in one of two ways
//! (`research/unknown-aspects-wave2/EBC-DSP-0x1000.md` §4–§5):
//!
//! * the **mode-group** form — `REG 0x3C = 0x8028`, `REG 0x00 = 0xFD` —
//!   taken when the runtime count of 64-byte chunks is **greater than 64**
//!   (a whole 4 KiB page was staged);
//! * the **count** form — `REG 0x3C = (count << 9) | 0x28`,
//!   `REG 0x00 = ((count - 1) << 2) | 1` — taken when the count is **64 or
//!   less** (a short tail was staged).
//!
//! The mode this firmware drives (`Full`, `EPD_FULL_GC16`) runs **10** phases
//! at the panel's temperature, so it takes the count path. The driver
//! therefore has to be able to state the ending — while its **default** stays
//! the factory's mode-group form, because that is what the pinned full-page
//! sequence (`tests/golden/panel-sequence.txt`) records.
//!
//! What is checked here:
//!
//! * the default ending still writes the factory's mode-group words;
//! * `set_frame_tail(FrameTail::Count(10))` writes the count form instead;
//! * nothing else in the sequence moves — the frame path's own opening write
//!   to `REG 0x3C` is the factory's in both cases.

use texet_common::{Dimensions, Rect};
use texet_eink_core::{MechanismProfile, RefreshMode, RefreshPlan, WaveformProfile};
use texet_firmware_drivers::{RecordingHal, Rk29Panel, SyntheticWaveform};
use texet_platform_rk29::ebc::{FrameTail, WinDsp};
use texet_platform_rk29::regs;

/// The count of the mode this firmware drives: `Full` runs 10 phases at the
/// panel's temperature (`texet_platform_rk29::waveform::VENDOR_PHASE_COUNTS`,
/// the default path's row).
const FULL_PHASE_COUNT: u32 = 10;

/// A fixed, usable image address — the same one the golden uses.
const IMAGE_ADDRESS: u32 = 0x6044_F330;

/// The compositor's plan for a **full** refresh.
fn full_plan() -> RefreshPlan {
    RefreshPlan {
        mode: RefreshMode::Full,
        waveform: WaveformProfile::Full,
        mechanism: MechanismProfile::for_refresh_mode(RefreshMode::Full),
        region: Rect {
            x: 0,
            y: 0,
            width: 800,
            height: 600,
        },
        changed_pixels: 100,
        driven_pixels: 480_000,
        estimated_ms: 1200,
        escalated_to_full: false,
        update_possible: true,
    }
}

/// A panel with the factory's own geometry and a synthetic waveform.
fn panel() -> Rk29Panel<RecordingHal, SyntheticWaveform> {
    Rk29Panel::new(
        RecordingHal::new(),
        SyntheticWaveform::new(FULL_PHASE_COUNT as usize),
        WinDsp::tb176fl(),
        IMAGE_ADDRESS,
    )
}

/// The last value written to a register.
fn last_write(writes: &[(u16, u32)], offset: u16) -> Option<u32> {
    writes
        .iter()
        .rev()
        .find(|(o, _)| *o == offset)
        .map(|(_, value)| *value)
}

/// Every value written to a register, in order.
fn writes_to(writes: &[(u16, u32)], offset: u16) -> Vec<u32> {
    writes
        .iter()
        .filter(|(o, _)| *o == offset)
        .map(|(_, value)| *value)
        .collect()
}

/// The default ending is the factory's **mode-group** form.
#[test]
fn the_default_ending_is_the_factorys_mode_group_form() {
    let mut panel = panel();
    assert_eq!(
        panel.frame_tail(),
        FrameTail::ModeGroup,
        "the default is the factory's mode-group form"
    );

    panel.drive(&full_plan()).expect("the refresh drives");

    let writes = panel.hal().writes();
    assert_eq!(
        last_write(writes, regs::IRQ_STATUS),
        Some(0x8028),
        "REG 0x3C ends the frame with the mode-group word"
    );
    assert_eq!(
        last_write(writes, regs::TOP_CTRL),
        Some(0xFD),
        "REG 0x00 ends the frame with the mode-group word"
    );
}

/// The count ending is selectable, and writes the factory's count words.
#[test]
fn the_count_ending_can_be_selected() {
    let mut panel = panel();
    panel.set_frame_tail(FrameTail::Count(FULL_PHASE_COUNT));
    assert_eq!(panel.frame_tail(), FrameTail::Count(FULL_PHASE_COUNT));

    panel.drive(&full_plan()).expect("the refresh drives");

    // (10 << 9) | 0x28 == 0x1428, and ((10 - 1) << 2) | 1 == 0x25
    assert_eq!((FULL_PHASE_COUNT << 9) | 0x28, 0x1428);
    assert_eq!(((FULL_PHASE_COUNT - 1) << 2) | 1, 0x25);

    let writes = panel.hal().writes();
    assert_eq!(
        last_write(writes, regs::IRQ_STATUS),
        Some(0x1428),
        "REG 0x3C ends the frame with the count word"
    );
    assert_eq!(
        last_write(writes, regs::TOP_CTRL),
        Some(0x25),
        "REG 0x00 ends the frame with the count word"
    );
}

/// Only the **ending** changes: the frame path's own opening write to
/// `REG 0x3C` is the factory's `0x8028` in both cases.
#[test]
fn only_the_ending_moves() {
    let mut default_panel = panel();
    default_panel
        .drive(&full_plan())
        .expect("the refresh drives");

    let mut count_panel = panel();
    count_panel.set_frame_tail(FrameTail::Count(FULL_PHASE_COUNT));
    count_panel.drive(&full_plan()).expect("the refresh drives");

    let default_writes = default_panel.hal().writes();
    let count_writes = count_panel.hal().writes();

    // The same number of writes, in the same order: only the values of the
    // two closing registers differ.
    let default_offsets: Vec<u16> = default_writes.iter().map(|(o, _)| *o).collect();
    let count_offsets: Vec<u16> = count_writes.iter().map(|(o, _)| *o).collect();
    assert_eq!(default_offsets, count_offsets);

    assert_eq!(
        writes_to(default_writes, regs::IRQ_STATUS),
        vec![0x8028, 0x8028],
        "the default writes the mode-group word twice"
    );
    assert_eq!(
        writes_to(count_writes, regs::IRQ_STATUS),
        vec![0x8028, 0x1428],
        "the frame path's opening word stays the factory's; only the ending changes"
    );
    assert_eq!(
        writes_to(default_writes, regs::TOP_CTRL),
        vec![0xFD, 0xFD, 0xFD]
    );
    assert_eq!(
        writes_to(count_writes, regs::TOP_CTRL),
        vec![0xFD, 0xFD, 0x25]
    );
}

/// The count of 64 chunks is the mode-group form byte for byte — one
/// expression covers both factory paths.
#[test]
fn a_count_of_sixty_four_is_the_mode_group_form() {
    assert_eq!(
        FrameTail::Count(64).irq_control(),
        FrameTail::ModeGroup.irq_control()
    );
    assert_eq!(
        FrameTail::Count(64).top_control(),
        FrameTail::ModeGroup.top_control()
    );
}

/// The geometry the driver programs is the factory's own.
#[test]
fn the_panel_is_the_factorys_own() {
    let panel = panel();
    assert_eq!(panel.image_address(), IMAGE_ADDRESS);
    // the frame's ending does not change the geometry
    let mut panel = panel;
    panel.set_frame_tail(FrameTail::Count(FULL_PHASE_COUNT));
    assert_eq!(panel.frame_tail(), FrameTail::Count(FULL_PHASE_COUNT));
    assert_eq!(
        panel.hal().writes().len(),
        0,
        "nothing is written before the panel is driven"
    );
    // the panel's dimensions are the factory's: 600 × 800
    let dims: Dimensions = texet_eink_compositor::PanelBackend::dims(&panel);
    assert_eq!((dims.width, dims.height), (600, 800));
}
