//! The frame's **ending** and its **acknowledge** must be the factory's,
//! and the ending must be selectable.
//!
//! The factory ends a frame with **five** writes, in one order, and it has
//! **two** ways of filling them (`research/eink/EBC-FRAME-ENDING.md`,
//! `E-269` — the factory kernel's own bytes, disassembled):
//!
//! * the **whole-page** ending (factory file `0x19AAE4`…`0x19AB74`) —
//!   `REG 0x3C = 0x8028`, `REG 0x08 = <the shadow> | bit 27`,
//!   `REG 0x00 = 0xFC`, `REG 0x50 = 0xFFFF`, `REG 0x00 = 0xFD`;
//! * the **count** ending (factory file `0x19ABB4`…`0x19AC64`) —
//!   `REG 0x3C = (count << 9) | 0x28`, `REG 0x08 = <the shadow> & !bit 27`,
//!   `REG 0x00 = ((count - 1) << 2) & 0xFF`, `REG 0x50 = 0xFFFF`,
//!   `REG 0x00 = ((count - 1) << 2) & 0xFF | 1`.
//!
//! The factory writes the `REG 0x00` word **twice** — the first time with
//! bit 0 **clear**, the second with bit 0 **set** — and that is the only
//! difference between the two words of that register. **One formula covers
//! both endings**: a count of 64 gives `(64 << 9) | 0x28 == 0x8028` and
//! `((64 - 1) << 2) & 0xFF == 0xFC`, the whole-page words.
//!
//! After the frame is done, the factory's interrupt handler acknowledges it
//! with **five** more writes to `REG 0x3C` — its own shadow, never the
//! register's value (`research/eink/wave3/EBC-IRQ.md`, `E-270`) — and then
//! writes `REG 0x50 = 0xFFFF`.
//!
//! The mode this firmware drives (`Full`, `EPD_FULL_GL16`) runs **54** phases
//! at the panel's temperature, so it takes the count ending. The driver
//! therefore has to be able to state the ending — while its **default** stays
//! the whole-page form.
//!
//! What is checked here:
//!
//! * the default ending writes the factory's whole-page words, write for
//!   write, in the factory's order;
//! * `set_frame_tail(FrameTail::Count(54))` writes the count form instead,
//!   write for write;
//! * the `REG 0x00` word appears **twice**, and the first one has bit 0
//!   clear;
//! * the acknowledge is the factory's five writes, for both endings, and the
//!   completion write comes **after** them;
//! * nothing else in the sequence moves — only the ending's words differ.

use texet_common::{Dimensions, Rect};
use texet_eink_core::{MechanismProfile, RefreshMode, RefreshPlan, WaveformProfile};
use texet_firmware_drivers::{RecordingHal, Rk29Panel, SyntheticWaveform};
use texet_platform_rk29::ebc::{FrameTail, WinDsp};
use texet_platform_rk29::regs;

/// The count of the mode this firmware drives: `Full` reads the `0xD1` GC16
/// row, whose count at the panel's temperature is **54** phases
/// (`texet_platform_rk29::waveform::VENDOR_PHASE_COUNTS`, `E-280`).
const FULL_PHASE_COUNT: u32 = 54;

/// The panel's nominal temperature — the number the plan and the driver
/// must both use.
const TEMPERATURE_C: i32 = 22;

/// A fixed, usable image address — the same one the golden uses.
const IMAGE_ADDRESS: u32 = 0x6044_F330;

/// The number of writes the driver makes **before** the ending.
const PREPARATION_WRITES: usize = 20;

/// The number of writes in the factory's ending.
const ENDING_WRITES: usize = 5;

/// The number of writes in the factory's acknowledge.
const ACK_WRITES: usize = 5;

/// The factory's **whole-page** ending, write for write: the offset and the
/// value of each of the five writes (`E-269`).
const WHOLE_PAGE_ENDING: [(u16, u32); 5] = [
    (regs::IRQ_STATUS, 0x0000_8028),
    (regs::DSP_CTRL, 0xF803_0000),
    (regs::TOP_CTRL, 0x0000_00FC),
    (regs::LINE_COUNT, 0x0000_FFFF),
    (regs::TOP_CTRL, 0x0000_00FD),
];

/// The factory's **count** ending for a count of 54, write for write
/// (`E-269`): `(54 << 9) | 0x28 == 0x6C28` and `((54 - 1) << 2) & 0xFF ==
/// 0xD4`, then that word with bit 0 set — `0xD5`.
const COUNT_ENDING: [(u16, u32); 5] = [
    (regs::IRQ_STATUS, 0x0000_6C28),
    (regs::DSP_CTRL, 0xF003_0000),
    (regs::TOP_CTRL, 0x0000_00D4),
    (regs::LINE_COUNT, 0x0000_FFFF),
    (regs::TOP_CTRL, 0x0000_00D5),
];

/// The factory's **acknowledge** for the whole-page ending: five writes to
/// `REG 0x3C`, each carrying the accumulated shadow (`E-270`). The shadow is
/// the control word the ending wrote — `0x8028` — and the handler ORs the
/// bits `0x40`, `0x80`, `0x100` and `0x10` into it, then clears `0x10` and
/// writes once more.
///
/// ⚠ `0x8028` carries **no bit 8**, so ORing `0x100` into it gives
/// `0x81E8`, not `0x90E8`: the shadow's own bits are what the words are made
/// of.
const WHOLE_PAGE_ACK: [(u16, u32); 5] = [
    (regs::IRQ_STATUS, 0x0000_8068),
    (regs::IRQ_STATUS, 0x0000_80E8),
    (regs::IRQ_STATUS, 0x0000_81E8),
    (regs::IRQ_STATUS, 0x0000_81F8),
    (regs::IRQ_STATUS, 0x0000_81E8),
];

/// The factory's **acknowledge** for the count ending with a count of 54:
/// the same five writes, on the shadow `0x6C28` (`E-270`).
const COUNT_ACK: [(u16, u32); 5] = [
    (regs::IRQ_STATUS, 0x0000_6C68),
    (regs::IRQ_STATUS, 0x0000_6CE8),
    (regs::IRQ_STATUS, 0x0000_6DE8),
    (regs::IRQ_STATUS, 0x0000_6DF8),
    (regs::IRQ_STATUS, 0x0000_6DE8),
];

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
        TEMPERATURE_C,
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

/// The frame's **ending**: the five writes before the acknowledge.
fn ending(writes: &[(u16, u32)]) -> &[(u16, u32)] {
    let start = writes.len() - ACK_WRITES - 1 - ENDING_WRITES;
    &writes[start..start + ENDING_WRITES]
}

/// The factory's **acknowledge**: the five writes before the completion.
fn acknowledge(writes: &[(u16, u32)]) -> &[(u16, u32)] {
    let start = writes.len() - ACK_WRITES - 1;
    &writes[start..start + ACK_WRITES]
}

/// Everything **before** the ending.
fn preparation(writes: &[(u16, u32)]) -> &[(u16, u32)] {
    &writes[..PREPARATION_WRITES]
}

/// The default ending is the factory's **whole-page** form, write for write.
#[test]
fn the_default_ending_is_the_factorys_whole_page_form() {
    let mut panel = panel();
    assert_eq!(
        panel.frame_tail(),
        FrameTail::ModeGroup,
        "the default is the factory's whole-page form"
    );

    panel.drive(&full_plan()).expect("the refresh drives");

    let writes = panel.hal().writes();
    assert_eq!(
        ending(writes),
        WHOLE_PAGE_ENDING,
        "the ending is the factory's whole-page ending, write for write"
    );
}

/// The count ending is selectable, and writes the factory's count words.
#[test]
fn the_count_ending_can_be_selected() {
    let mut panel = panel();
    panel.set_frame_tail(FrameTail::Count(FULL_PHASE_COUNT));
    assert_eq!(panel.frame_tail(), FrameTail::Count(FULL_PHASE_COUNT));

    panel.drive(&full_plan()).expect("the refresh drives");

    // (54 << 9) | 0x28 == 0x6C28, and ((54 - 1) << 2) & 0xFF == 0xD4
    assert_eq!((FULL_PHASE_COUNT << 9) | 0x28, 0x6C28);
    assert_eq!(((FULL_PHASE_COUNT - 1) << 2) & 0xFF, 0xD4);

    let writes = panel.hal().writes();
    assert_eq!(
        ending(writes),
        COUNT_ENDING,
        "the ending is the factory's count ending, write for write"
    );
    assert_eq!(
        last_write(writes, regs::IRQ_STATUS),
        Some(0x6DE8),
        "REG 0x3C ends with the acknowledge's last word"
    );
}

/// The factory writes the `REG 0x00` word **twice**: the first time with
/// bit 0 **clear**, the second with bit 0 **set**.
#[test]
fn the_top_control_word_is_written_twice_bit_zero_clear_first() {
    for (tail, expected) in [
        (FrameTail::ModeGroup, [0x0000_00FCu32, 0x0000_00FD]),
        (
            FrameTail::Count(FULL_PHASE_COUNT),
            [0x0000_00D4, 0x0000_00D5],
        ),
    ] {
        let mut panel = panel();
        panel.set_frame_tail(tail);
        panel.drive(&full_plan()).expect("the refresh drives");

        let writes = panel.hal().writes();
        let top_words = writes_to(ending(writes), regs::TOP_CTRL);
        assert_eq!(
            top_words,
            expected.to_vec(),
            "the ending writes REG 0x00 twice, {expected:?}"
        );
        assert_eq!(
            top_words[0] & 1,
            0,
            "the first REG 0x00 word has bit 0 clear: {expected:?}"
        );
        assert_eq!(
            top_words[1] & 1,
            1,
            "the second REG 0x00 word has bit 0 set: {expected:?}"
        );
    }
}

/// The factory's **acknowledge**: five writes to `REG 0x3C`, each carrying
/// the accumulated shadow, and then the completion write.
#[test]
fn the_acknowledge_is_the_factorys_five_writes() {
    for (tail, expected) in [
        (FrameTail::ModeGroup, WHOLE_PAGE_ACK),
        (FrameTail::Count(FULL_PHASE_COUNT), COUNT_ACK),
    ] {
        let mut panel = panel();
        panel.set_frame_tail(tail);
        panel.drive(&full_plan()).expect("the refresh drives");

        let writes = panel.hal().writes();
        assert_eq!(
            acknowledge(writes),
            expected.as_slice(),
            "the acknowledge is the factory's five writes"
        );
        // The completion write comes **after** the acknowledge.
        assert_eq!(
            writes[writes.len() - 1],
            (regs::LINE_COUNT, 0x0000_FFFF),
            "the completion write is the last one"
        );
    }
}

/// Only the **ending** changes: everything before it is the same in both
/// cases, and the acknowledge follows the ending's control word.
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

    // The driver's sequence: the preparation, the factory's ending, the
    // factory's acknowledge and the completion write.
    assert_eq!(
        default_writes.len(),
        PREPARATION_WRITES + ENDING_WRITES + ACK_WRITES + 1
    );

    // The same number of writes, in the same order: only the values of the
    // ending's registers differ.
    let default_offsets: Vec<u16> = default_writes.iter().map(|(o, _)| *o).collect();
    let count_offsets: Vec<u16> = count_writes.iter().map(|(o, _)| *o).collect();
    assert_eq!(default_offsets, count_offsets);

    assert_eq!(
        preparation(default_writes),
        preparation(count_writes),
        "everything before the ending is the same in both cases"
    );

    assert_eq!(
        writes_to(default_writes, regs::TOP_CTRL),
        vec![0xFC, 0xFD],
        "the whole-page ending writes REG 0x00 twice"
    );
    assert_eq!(
        writes_to(count_writes, regs::TOP_CTRL),
        vec![0xD4, 0xD5],
        "the count ending writes REG 0x00 twice"
    );
    // REG 0x3C carries the ending's control word and then the acknowledge's
    // five words.
    assert_eq!(
        writes_to(default_writes, regs::IRQ_STATUS),
        vec![0x8028, 0x8068, 0x80E8, 0x81E8, 0x81F8, 0x81E8],
        "the whole-page ending and its acknowledge"
    );
    assert_eq!(
        writes_to(count_writes, regs::IRQ_STATUS),
        vec![0x6C28, 0x6C68, 0x6CE8, 0x6DE8, 0x6DF8, 0x6DE8],
        "the count ending and its acknowledge"
    );
}

/// The count of 64 chunks is the whole-page form byte for byte — one
/// expression covers both factory paths.
#[test]
fn a_count_of_sixty_four_is_the_whole_page_form() {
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

/// The count this file uses is the **vendor's own** count for the mode the
/// driver actually asks for — so it cannot drift away from the waveform the
/// panel is driven with (`E-280`).
#[test]
fn the_count_is_the_vendors_count_for_the_mode_we_drive() {
    let mode = texet_firmware_drivers::mode_id_for(RefreshMode::Full).expect("a mode");
    let count = texet_platform_rk29::waveform::vendor_phase_count(mode, 22)
        .expect("the vendor's table has the mode");
    assert_eq!(
        u32::from(count),
        FULL_PHASE_COUNT,
        "mode {mode} runs {count} phases at 22 °C"
    );
}
