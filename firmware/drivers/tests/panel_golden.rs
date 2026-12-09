//! What the panel driver hands to the EBC — pinned.
//!
//! The rasterer's golden frames (`crates/eink-raster/tests/golden_corpus.rs`)
//! pin **what the reader sees**. They say nothing about **what the panel is
//! told**, and that is the half a refactor can break silently: a different
//! register order, a different pixel order inside a word, a different
//! grey→code mapping — all of them compile, all of them pass every other
//! test, and all of them change what the glass receives.
//!
//! So this file pins the driver's output as two goldens:
//!
//! | golden | what it pins |
//! |---|---|
//! | `panel-sequence` | the **driver's** register sequence for one full refresh — the order and the values; its **closing ending** is the factory's own, byte for byte (`E-269`) |
//! | `panel-frame` | the packed 4 bpp frame the EBC reads, and the 2-bit drive codes its DSP derives from it |
//!
//! Both live in the repository's `tests/golden/` directory, next to the
//! rasterer's corpus, and are re-blessed with:
//!
//! ```text
//! UPDATE_GOLDEN=1 cargo test -p texet-firmware-drivers --test panel_golden
//! ```
//!
//! Two things are deliberately **not** pinned here: the vendor's own
//! container (a third-party binary that is not committed — its SHA-256 and
//! the fetch command are), and the address the EBC reads the frame from (on
//! the host that is a heap address, which is not reproducible). The golden
//! uses a **fixed, usable** address instead, and the driver's behaviour with
//! the real container is covered by the tests that have the artefact.

use std::fs;
use std::path::PathBuf;

use texet_common::{Dimensions, Rect};
use texet_eink_core::{Frame, PixelFormat, RefreshIntent};
use texet_eink_simulator::SimulatedPanel;
use texet_firmware_drivers::{CodeBuffer, RecordingHal, Rk29Panel, SyntheticWaveform, Window};
use texet_platform_rk29::ebc::WinDsp;
use texet_platform_rk29::regs;

/// The panel's real geometry (`ED060SCET1`, 600×800).
const PANEL_WIDTH: u32 = 600;
const PANEL_HEIGHT: u32 = 800;

/// The panel temperature the golden is taken at.
///
/// 22 °C is the temperature the factory's own capture was read at. The full
/// refresh reads the `0xD1` GC16 row, whose band at 22 °C runs **54**
/// phases (`E-209`, `E-280`) — the count the kernel prints in its boot
/// trace.
const TEMPERATURE_C: i32 = 22;

/// A **fixed** image address for the golden.
///
/// On the board this is the driver's own DSP buffer — a kernel-heap address
/// in System RAM; on the host it would be a heap address, which changes from
/// run to run. `0x6044_F330` is a usable address
/// (`image_address_is_usable`: it lies in System RAM) and therefore a
/// constant one. It is written to `REG 0x24` **as it is**: the factory's
/// `+0xA0000000` is its own virtual→physical conversion, and this kernel is
/// linked at a physical address (E-239).
const IMAGE_ADDRESS: u32 = 0x6044_F330;

/// The repository's golden directory — the same one the rasterer's corpus
/// uses, because the two kinds of golden belong together.
fn golden_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests")
        .join("golden")
}

/// Checks a **text** golden, or re-blesses it when `UPDATE_GOLDEN` is set.
///
/// This mirrors `crates/eink-raster/tests/common/mod.rs`: a golden that was
/// edited by hand fails against what the driver produces now, and the diff is
/// printed in full, because the point of a golden is that the change is
/// *visible*.
fn check_golden_text(name: &str, actual: &str) {
    let dir = golden_dir();
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{name}.txt"));

    if std::env::var("UPDATE_GOLDEN").is_ok() {
        fs::write(&path, actual).unwrap();
        println!("re-blessed {}", path.display());
        return;
    }

    let expected = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(_) => panic!(
            "missing golden {}; run with UPDATE_GOLDEN=1 to create",
            path.display()
        ),
    };
    assert_eq!(
        expected, actual,
        "golden {name} drifted:\n--- expected ---\n{expected}\n--- actual ---\n{actual}"
    );
}

/// The name of an EBC register, so the golden can be checked against
/// `research/eink/EBC-REFRESH-SEQUENCE.md` by eye.
fn reg_name(offset: u16) -> &'static str {
    match offset {
        regs::TOP_CTRL => "TOP_CTRL",
        regs::SCAN_CTRL => "SCAN_CTRL",
        regs::DSP_CTRL => "DSP_CTRL",
        regs::SCAN_PARAM_1 => "SCAN_PARAM_1",
        regs::SCAN_PARAM_2 => "SCAN_PARAM_2",
        regs::SCAN_PARAM_3 => "SCAN_PARAM_3",
        regs::SCAN_PARAM_4 => "SCAN_PARAM_4",
        regs::SCAN_PARAM_5 => "SCAN_PARAM_5",
        regs::WIN_DSP => "WIN_DSP",
        regs::WIN_DSP_2 => "WIN_DSP_2",
        regs::WIN_DSP_3 => "WIN_DSP_3",
        regs::WIN_DSP_4 => "WIN_DSP_4",
        regs::WIN_DSP_5 => "WIN_DSP_5",
        regs::IMAGE_ADDR => "IMAGE_ADDR",
        regs::IMAGE_ADDR_2 => "IMAGE_ADDR_2",
        regs::IRQ_STATUS => "IRQ_STATUS",
        regs::LINE_COUNT => "LINE_COUNT",
        regs::BORDER => "BORDER",
        _ => "UNKNOWN",
    }
}

/// A frame whose greys exercise the packing: every pixel is a different
/// value, and the pattern crosses word and row boundaries.
///
/// The pattern is `((x * 7) ^ (y * 13)) & 0xF` — cheap to write down, and
/// different at every position, so a mistake in the pixel order inside a
/// word shows up in the golden instead of cancelling out.
fn pattern_frame(dims: Dimensions) -> Frame {
    let mut frame = Frame::new(dims, PixelFormat::Gray4);
    let data = frame.data_mut();
    let width = dims.width as usize;
    for (byte, cell) in data.iter_mut().enumerate() {
        let x0 = (2 * byte) % width;
        let y0 = (2 * byte) / width;
        let x1 = (2 * byte + 1) % width;
        let y1 = (2 * byte + 1) / width;
        let low = ((x0 * 7) ^ (y0 * 13)) & 0xF;
        let high = ((x1 * 7) ^ (y1 * 13)) & 0xF;
        *cell = (low | (high << 4)) as u8;
    }
    frame
}

/// The compositor's plan for a **full** refresh of the whole panel.
fn full_plan(dims: Dimensions) -> texet_eink_core::RefreshPlan {
    let mut compositor =
        texet_eink_compositor::Compositor::new(SimulatedPanel::new(dims), dims, PixelFormat::Gray4);
    compositor.set_phase_counts(texet_eink_simulator::vendor_phase_counts(TEMPERATURE_C));
    compositor.invalidate(Rect::new(0, 0, dims.width, dims.height));
    compositor
        .refresh(RefreshIntent::Quality)
        .expect("the compositor plans a full refresh")
}

/// The driver's register sequence, as the golden writes it.
fn sequence_text(writes: &[(u16, u32)]) -> String {
    let mut text = String::new();
    text.push_str("# The DRIVER's register sequence for one full refresh (TB-176FL).\n");
    text.push_str("# One line per write, in the order the driver makes it:\n");
    text.push_str("#   <offset> <register> <value>\n");
    text.push_str("# This is *our* driver's write sequence, NOT a capture of the factory's:\n");
    text.push_str("# the preparation writes (the scan block, the 0x04 scan-control write,\n");
    text.push_str("# the window block, the image address pair) are ours - they are\n");
    text.push_str("# described in crates/platform-rk29/src/ebc.rs and\n");
    text.push_str("# research/eink/EBC-REFRESH-SEQUENCE.md.\n");
    text.push_str("# The CLOSING ENDING (the last eleven writes: the ending, the\n");
    text.push_str("# acknowledge and the completion) IS the factory's, byte for byte,\n");
    text.push_str("# verified against the factory kernel's own disassembly: the\n");
    text.push_str("# whole-page ending at factory file 0x19AAE4..0x19AB74, the count\n");
    text.push_str("# ending at 0x19ABB4..0x19AC64\n");
    text.push_str("# (research/eink/EBC-FRAME-ENDING.md, E-269), the interrupt\n");
    text.push_str("# acknowledge at 0x19B918..0x19B9FC\n");
    text.push_str("# (research/eink/wave3/EBC-IRQ.md, E-270).\n");
    text.push_str("# The values are this board's own EBC block.\n");
    for (offset, value) in writes {
        text.push_str(&format!(
            "0x{offset:02X} {name} 0x{value:08X}\n",
            name = reg_name(*offset)
        ));
    }
    text
}

/// The packed frame and the drive codes, as the golden writes them.
fn frame_text(
    dims: Dimensions,
    phases: usize,
    words: usize,
    source: &[u16],
    codes: &[u8],
) -> String {
    // The CRC is the project's own vendor CRC-32 — the same algorithm the
    // kernel checks the waveform container with. A golden needs to notice a
    // change anywhere in the buffers, not only at the sampled positions.
    let mut source_bytes = Vec::with_capacity(source.len() * 2);
    for word in source {
        source_bytes.extend_from_slice(&word.to_le_bytes());
    }
    let source_crc = texet_platform_rk29::waveform::crc32_vendor(&source_bytes);
    let codes_crc = texet_platform_rk29::waveform::crc32_vendor(codes);

    let sample = |index: usize| -> String { format!("0x{:04X}", source[index]) };
    let code = |index: usize| -> String { format!("0x{:02X}", codes[index]) };

    let mut text = String::new();
    text.push_str("# What the driver hands to the EBC for one full refresh.\n");
    text.push_str(&format!("geometry={}x{}\n", dims.width, dims.height));
    text.push_str(&format!("phases={phases}\n"));
    text.push_str(&format!("words={words}\n"));
    text.push_str(&format!("source_bytes={}\n", source_bytes.len()));
    text.push_str(&format!("codes_bytes={}\n", codes.len()));
    text.push_str("# The frame's pattern: grey(x,y) = ((x*7) ^ (y*13)) & 0xF.\n");
    text.push_str("# The source window holds the frame as 16-bit words, four 4-bit greys each.\n");
    text.push_str(&format!("source[0]={}\n", sample(0)));
    text.push_str(&format!("source[1]={}\n", sample(1)));
    text.push_str(&format!("source[599]={}\n", sample(599)));
    text.push_str(&format!("source[600]={}\n", sample(600)));
    text.push_str(&format!("source[{}]={}\n", words - 1, sample(words - 1)));
    text.push_str("# The drive codes: one byte per source word per phase; the byte carries\n");
    text.push_str("# the four 2-bit codes of that phase in the factory's pixel order.\n");
    text.push_str(&format!("codes[0]={}\n", code(0)));
    text.push_str(&format!("codes[1]={}\n", code(1)));
    text.push_str(&format!("codes[599]={}\n", code(599)));
    text.push_str(&format!("codes[600]={}\n", code(600)));
    text.push_str(&format!(
        "codes[{}]={}\n",
        codes.len() - 1,
        code(codes.len() - 1)
    ));
    text.push_str("# A checksum of each buffer, so a change anywhere in them is caught.\n");
    text.push_str(&format!("source_crc32=0x{source_crc:08X}\n"));
    text.push_str(&format!("codes_crc32=0x{codes_crc:08X}\n"));
    text
}

/// The driver's register sequence is pinned.
///
/// The **offsets** and their order are this driver's own — they come from
/// this project, not from the factory kernel, so a golden is the right way
/// to keep them: a refactor that reorders the writes, drops the border clear
/// the factory never does, or programs a different geometry must fail here.
///
/// The **ending** and the **acknowledge** — the last eleven writes — are the
/// factory's own, byte for byte (`E-269`, `E-270`), and the values are this
/// board's own EBC block.
#[test]
fn the_factory_register_sequence_is_pinned() {
    let dims = Dimensions::new(PANEL_WIDTH, PANEL_HEIGHT);
    let plan = full_plan(dims);
    let phases = usize::from(plan.mechanism.phases);

    let mut panel = Rk29Panel::new(
        RecordingHal::new(),
        SyntheticWaveform::new(phases),
        WinDsp::tb176fl(),
        IMAGE_ADDRESS,
        TEMPERATURE_C,
    );
    panel.drive(&plan).expect("the refresh drives");

    let writes = panel.hal().writes();
    // The driver writes 31 registers for one full refresh: 13 preparing the
    // panel, 7 pointing the EBC at the frame, 5 for the factory's ending,
    // 5 for the factory's acknowledge and 1 to complete it.
    assert_eq!(writes.len(), 31, "the driver's sequence has 31 writes");
    // The border registers are never cleared by the factory.
    assert!(
        !writes.iter().any(|(offset, _)| *offset == regs::BORDER),
        "the factory never clears the border registers"
    );
    check_golden_text("panel-sequence", &sequence_text(writes));
}

#[test]
fn a_preprogrammed_scan_control_is_not_written_again_during_the_frame() {
    let plan = full_plan(Dimensions::new(PANEL_WIDTH, PANEL_HEIGHT));
    let phases = usize::from(plan.mechanism.phases);
    let mut board = Rk29Panel::new(
        RecordingHal::new(),
        SyntheticWaveform::new(phases),
        WinDsp::tb176fl(),
        IMAGE_ADDRESS,
        TEMPERATURE_C,
    );
    board.use_preprogrammed_scan_ctrl();
    board.drive(&plan).expect("the board frame drives");
    let expected = include_str!("../../../tests/golden/panel-sequence.txt");
    let actual = sequence_text(board.hal().writes());
    assert_eq!(
        actual,
        expected
            .lines()
            .filter(|line| !line.starts_with("0x04 "))
            .map(|line| format!("{line}\n"))
            .collect::<String>()
    );
}

/// The **window** sizes the codes, not the frame.
///
/// The EBC scans the geometry it was programmed with — 896 rows here, against
/// the panel's 800 — so a window longer than the frame must produce a full
/// `window × phases` code buffer, with the rows the frame does not cover taken
/// from the window itself. Sizing the codes from the frame instead leaves the
/// controller reading the next phase's slice.
#[test]
fn a_window_taller_than_the_frame_sizes_the_codes() {
    const SCAN_ROWS: u32 = 896;
    let dims = Dimensions::new(PANEL_WIDTH, PANEL_HEIGHT);
    let plan = full_plan(dims);
    let phases = usize::from(plan.mechanism.phases);
    let frame = pattern_frame(dims);

    let window_words = (PANEL_WIDTH as usize * SCAN_ROWS as usize) / 4;
    let frame_words = (PANEL_WIDTH as usize * PANEL_HEIGHT as usize) / 4;
    let mut window = Window::new(window_words);
    window.words_mut()[frame_words..].fill(0xFFFF);
    let mut codes = CodeBuffer::new(window_words * phases);
    let lanes = vec![0xFFu16; window_words];

    let panel = Rk29Panel::new(
        RecordingHal::new(),
        SyntheticWaveform::new(phases),
        WinDsp::tb176fl(),
        IMAGE_ADDRESS,
        TEMPERATURE_C,
    );
    assert!(
        panel.transform(&frame, &lanes, &mut window, &mut codes, &plan),
        "the taller window transforms"
    );
    assert_eq!(window_words, 134_400);
    assert_eq!(
        codes.len(),
        window_words * phases,
        "the code buffer is the window's, not the frame's"
    );
    // The rows outside the panel keep what the caller wrote: the packing
    // covers the frame's rows only.
    assert!(
        window.words()[frame_words..]
            .iter()
            .all(|word| *word == 0xFFFF),
        "the rows beyond the frame are left as the caller wrote them"
    );
}

/// **Mode 3 is the image path**: one pair of addresses, no late zero.
///
/// The factory's mode-3 branch points `0x24` at the previous 4-bpp payload and
/// `0x28` at the current one, and starts the frame with its ending — it never
/// writes the single image address and never writes a zero into `0x28`
/// (report §15). Board72 and Board73 pointed `0x24` at a phase-major code
/// array this path does not read (§17).
#[test]
fn the_mode_three_pair_is_written_once_without_a_zero() {
    const PREVIOUS: u32 = 0x6100_0000;
    const CURRENT: u32 = 0x6104_2000;
    let dims = Dimensions::new(PANEL_WIDTH, PANEL_HEIGHT);
    let plan = full_plan(dims);
    let phases = usize::from(plan.mechanism.phases);

    let mut panel = Rk29Panel::new(
        RecordingHal::new(),
        SyntheticWaveform::new(phases),
        WinDsp::tb176fl(),
        IMAGE_ADDRESS,
        TEMPERATURE_C,
    );
    panel.use_image_pair(PREVIOUS, CURRENT);
    panel.drive(&plan).expect("the image path drives");

    let writes = panel.hal().writes();
    let addr_writes: Vec<u32> = writes
        .iter()
        .filter(|(offset, _)| *offset == regs::IMAGE_ADDR)
        .map(|(_, value)| *value)
        .collect();
    let second_writes: Vec<u32> = writes
        .iter()
        .filter(|(offset, _)| *offset == regs::IMAGE_ADDR_2)
        .map(|(_, value)| *value)
        .collect();

    assert_eq!(
        addr_writes,
        vec![PREVIOUS],
        "REG 0x24 carries the previous payload, exactly once"
    );
    assert_eq!(
        second_writes,
        vec![CURRENT],
        "REG 0x28 carries the current payload, exactly once — no zero follows it"
    );
}

/// The packed frame and the drive codes are pinned.
///
/// The frame is the panel's **real** geometry, so the packing is exercised
/// at the size the panel actually has — including the row ends, where a
/// mistake about the words-per-line would hide in a 4×2 toy frame.
#[test]
fn the_packed_frame_and_drive_codes_are_pinned() {
    let dims = Dimensions::new(PANEL_WIDTH, PANEL_HEIGHT);
    let plan = full_plan(dims);
    let phases = usize::from(plan.mechanism.phases);
    let words = (PANEL_WIDTH as usize * PANEL_HEIGHT as usize) / 4;

    let frame = pattern_frame(dims);
    let panel = Rk29Panel::new(
        RecordingHal::new(),
        SyntheticWaveform::new(phases),
        WinDsp::tb176fl(),
        IMAGE_ADDRESS,
        TEMPERATURE_C,
    );

    let mut window = Window::new(words);
    let mut codes = CodeBuffer::new(words * phases);
    // The lane array is the one the driver builds — the factory derives it
    // (`E-143`), and the driver uses zeros. The **synthetic** table used
    // here is a broadcast, so the codes do not depend on the lane values;
    // the board's own tables are **not** broadcasts for the modes the
    // compositor drives (`E-280`), so that is a property of this fixture,
    // not a promise about the driver.
    let lanes = vec![0u16; words];
    assert!(
        panel.transform(&frame, &lanes, &mut window, &mut codes, &plan),
        "the transformation produces the drive codes"
    );

    check_golden_text(
        "panel-frame",
        &frame_text(dims, phases, words, window.words(), codes.codes_slice()),
    );
}
