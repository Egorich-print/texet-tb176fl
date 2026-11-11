//! The whole panel path, end to end, on the host.
//!
//! The pieces were built separately - the compositor plans a refresh, the
//! driver repacks the frame and programs the EBC, the vendor waveform
//! supplies the phase table. This test is where they are proved to fit
//! together: a greyscale frame goes in, and what comes out is the factory's
//! register sequence plus the 2-bit drive codes for the panel.
//!
//! The EBC itself is mocked (there is no EBC in QEMU); the *sequence* and
//! the *pixel transformation* are what is checked.
use texet_common::{Dimensions, Gray, Rect};
use texet_eink_core::{Frame, PixelFormat, RefreshIntent};
use texet_eink_simulator::SimulatedPanel;
use texet_firmware_drivers::{FrameSink, Rk29Panel, WaveformSource};
use texet_platform_rk29::ebc::{EbcHal, VA_TO_PHYSICAL_OFFSET, WinDsp, image_address_is_usable};
use texet_platform_rk29::regs;

/// The panel's nominal temperature — the number the plan and the driver must
/// both use, or they read different bands of the board's own container.
const TEMPERATURE_C: i32 = 22;

/// Records every register write, in order.
#[derive(Debug, Default)]
struct RecordingHal {
    writes: Vec<(u16, u32)>,
}

impl EbcHal for RecordingHal {
    type Error = core::convert::Infallible;

    fn write_reg(&mut self, offset: u16, value: u32) -> Result<(), Self::Error> {
        self.writes.push((offset, value));
        Ok(())
    }

    fn read_reg(&mut self, _offset: u16) -> Result<u32, Self::Error> {
        Ok(0)
    }

    fn wait_irq(&mut self) -> Result<u32, Self::Error> {
        Ok(0x010)
    }
}

/// The panel's framebuffer window.
struct Window(Vec<u16>);

impl FrameSink for Window {
    fn window(&mut self) -> &mut [u16] {
        &mut self.0
    }
}

/// A waveform source that hands out a fixed phase table.
struct FixedWaveform(Vec<u8>);

impl WaveformSource for FixedWaveform {
    fn phase_table(&self, _mode_id: u8, _temp_c: i32) -> Option<&[u8]> {
        Some(&self.0)
    }
}

/// The phase table of one phase: sixteen u32 lane words, one per grey level.
/// Level L's word carries the code L in every lane, so the transformation is
/// easy to predict.
fn synthetic_phase_table() -> Vec<u8> {
    let mut table = Vec::with_capacity(64);
    for level in 0..16u32 {
        let word = level.wrapping_mul(0x1111_1111);
        table.extend_from_slice(&word.to_le_bytes());
    }
    table
}

#[test]
fn a_frame_becomes_register_writes_and_drive_codes() {
    let dims = Dimensions::new(4, 2);
    let mut frame = Frame::new(dims, PixelFormat::Gray4);
    frame.fill(Gray::WHITE);
    // one pixel set to black: x=0 in the low nibble, x=1 stays white
    frame.data_mut()[0] = 0xF1;

    // --- the compositor's side -------------------------------------------------
    let mut compositor =
        texet_eink_compositor::Compositor::new(SimulatedPanel::new(dims), dims, PixelFormat::Gray4);
    compositor.set_phase_counts(texet_eink_simulator::vendor_phase_counts(22));
    compositor.invalidate(Rect::new(0, 0, dims.width, dims.height));
    let plan = compositor
        .refresh(RefreshIntent::Quality)
        .expect("the compositor plans a refresh");
    assert!(plan.mechanism.measured, "the phase count must be measured");
    assert!(
        plan.mechanism.phases > 1,
        "a full refresh runs many phases, not {}",
        plan.mechanism.phases
    );

    // --- the driver's side ----------------------------------------------------
    let hal = RecordingHal::default();
    let table = synthetic_phase_table();
    let geometry = WinDsp {
        control: 0,
        win2_low: 0,
        win2_high: 0,
        win3_height: 800,
        win3_width: 600,
        win5_a: 20,
        win5_b: 0,
        win5_c: 0,
    };
    // The EBC's image address: the buffer's **physical** address, in System
    // RAM. This kernel is linked at a physical address, so the factory's
    // `+0xA0000000` — its own virtual→physical conversion — must not be
    // applied here (E-239).
    const IMAGE_ADDRESS: u32 = 0x6044_F330;
    assert!(image_address_is_usable(IMAGE_ADDRESS));
    let mut panel = Rk29Panel::new(
        hal,
        FixedWaveform(table.clone()),
        geometry,
        IMAGE_ADDRESS,
        TEMPERATURE_C,
    );

    let mut sink = Window(vec![0u16; (dims.width as usize * dims.height as usize) / 4]);
    assert!(panel.publish(&frame, &mut sink));

    // the framebuffer window now holds the packed 4 bpp frame: x0 = 1 (the
    // black pixel), x1..x3 = 15 (white) -> 0xFFF1
    assert_eq!(sink.0[0], 0xFFF1);

    // --- the host-side pixel transformation ----------------------------------
    // The source word holds four 4-bit greys — A at bits 8..11, B at 4..7,
    // C at 12..15, D at 0..3 — and the output byte carries the four 2-bit
    // codes **in the same pixel order**, D in bits 0..1, B in 2..3, A in
    // 4..5, C in 6..7 (`orr r6, r7, r2, lsl #6` @`0xC05A1FAC`).
    let mut out = [0u8; 1];
    let lanes = [0u16; 1];
    assert!(texet_platform_rk29::waveform::apply_phase_lut(
        &frame_word(&frame),
        &lanes,
        &table,
        &mut out,
    ));
    // grey D = 1 → code 1 in bits 0..1
    assert_eq!(out[0] & 0x03, 0x01);

    // --- and the register sequence -------------------------------------------
    // The sequence is the expected one, register by register: the scan block
    // `0x0C`..`0x1C`, the line count, the scan control, the window block
    // `0x20`..`0x38`, the line count; then the frame: the DSP word, the line
    // count, the image address pair, the line count, the address with the
    // start flag, and the factory's ending (five writes — `E-269`).
    panel.drive(&plan).expect("the refresh drives");
    let offsets: Vec<u16> = panel.hal().writes.iter().map(|(o, _)| *o).collect();
    assert_eq!(
        offsets,
        vec![
            // prepare: the scan block, the line count, the scan control,
            // the window block, the line count
            regs::SCAN_PARAM_1,
            regs::SCAN_PARAM_2,
            regs::SCAN_PARAM_3,
            regs::SCAN_PARAM_4,
            regs::SCAN_PARAM_5,
            regs::LINE_COUNT,
            regs::SCAN_CTRL,
            regs::WIN_DSP,
            regs::WIN_DSP_2,
            regs::WIN_DSP_3,
            regs::WIN_DSP_4,
            regs::WIN_DSP_5,
            regs::LINE_COUNT,
            // update: the DSP word, the line count, the address pair, the
            // line count, the address with the start flag
            regs::DSP_CTRL,
            regs::LINE_COUNT,
            regs::IMAGE_ADDR,
            regs::IMAGE_ADDR_2,
            regs::LINE_COUNT,
            regs::IMAGE_ADDR,
            regs::IMAGE_ADDR_2,
            // and the factory's ending: the control word, the shadowed DSP
            // word, the top control register with bit 0 clear, the line
            // count, and the top control register again with bit 0 set
            regs::IRQ_STATUS,
            regs::DSP_CTRL,
            regs::TOP_CTRL,
            regs::LINE_COUNT,
            regs::TOP_CTRL,
            // and the factory's acknowledge: five writes to REG 0x3C
            regs::IRQ_STATUS,
            regs::IRQ_STATUS,
            regs::IRQ_STATUS,
            regs::IRQ_STATUS,
            regs::IRQ_STATUS,
            // the completion write
            regs::LINE_COUNT,
        ],
        "the register sequence must be the expected one"
    );
    assert!(
        !offsets.contains(&regs::BORDER),
        "the factory never clears the border registers"
    );
    assert!(
        panel
            .hal()
            .writes
            .iter()
            .any(|(o, v)| *o == regs::IMAGE_ADDR && *v == IMAGE_ADDRESS),
        "the frame address is the buffer's physical address, written as it is"
    );
    assert!(
        panel
            .hal()
            .writes
            .iter()
            .any(|(o, v)| *o == regs::LINE_COUNT && *v == regs::LINE_COUNT_ALL)
    );
}

/// The frame's first 16-bit word, as the EBC reads it.
fn frame_word(frame: &Frame) -> [u16; 1] {
    let data = frame.data();
    let mut word = 0u16;
    for (i, byte) in data.iter().take(2).enumerate() {
        word |= u16::from(*byte) << (8 * i);
    }
    [word]
}

/// The production [`WaveformSource`]: a parsed vendor container.
#[test]
fn the_real_container_drives_a_refresh() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../research/eink/artifacts/waveform-rk2906-oem.rkf");
    let Ok(blob) = std::fs::read(&path) else {
        eprintln!("skipped: the vendor waveform artefact is not present");
        return;
    };
    let parsed = texet_platform_rk29::waveform::WaveformBlob::parse(&blob)
        .expect("the container passes the kernel's checks");
    // the driver refuses a mode whose waveform it does not have
    let mut panel = Rk29Panel::new(
        RecordingHal::default(),
        parsed,
        WinDsp {
            control: 0,
            win2_low: 0,
            win2_high: 0,
            win3_height: 800,
            win3_width: 600,
            win5_a: 20,
            win5_b: 0,
            win5_c: 0,
        },
        0x1000_0000,
        TEMPERATURE_C,
    );
    let dims = Dimensions::new(4, 2);
    let mut compositor =
        texet_eink_compositor::Compositor::new(SimulatedPanel::new(dims), dims, PixelFormat::Gray4);
    compositor.set_phase_counts(texet_eink_simulator::vendor_phase_counts(22));
    compositor.invalidate(Rect::new(0, 0, dims.width, dims.height));
    let plan = compositor.refresh(RefreshIntent::Quality).unwrap();
    // the full refresh at 22 °C runs the vendor's phase count
    assert!(plan.mechanism.measured);
    assert!(plan.mechanism.phases > 1);
    panel.drive(&plan).expect("the refresh drives");
    assert!(!panel.hal().writes.is_empty());
}

/// **The codes the driver stages move every pixel.**
///
/// This is the eighth image's whole fix, checked against the **bytes** the
/// driver writes — not against the table's masks. The fourth write staged
/// codes that balanced out on every black pixel, so the panel was told to
/// lighten the whites and nothing else, and the image came out half-drawn
/// (`E-280`, `E-282`).
///
/// The comparison is the one that matters: the same frame, the same table,
/// the same driver — and the **old** lane array against the new one.
#[test]
fn the_staged_codes_move_every_pixel() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../research/eink/artifacts/waveform-tb176fl-board.rkf");
    let Ok(blob) = std::fs::read(&path) else {
        eprintln!("skipped: this board's waveform artefact is not present");
        return;
    };
    let parsed = texet_platform_rk29::waveform::WaveformBlob::parse(&blob)
        .expect("the container passes the kernel's checks");

    // The full refresh reads the `0xD1` GC16 row: 54 phases at 22 °C.
    const MODE: u8 = 3;
    const TEMP_C: i32 = 22;
    let phases =
        texet_platform_rk29::waveform::vendor_phase_count(MODE, TEMP_C).expect("the mode's count");
    let table = parsed
        .phase_table(MODE, TEMP_C)
        .expect("the mode has a table at this temperature");
    assert!(
        table.len() >= phases as usize * 64,
        "the table must hold one 64-byte block per phase"
    );

    // A frame of four black pixels — the case the defect broke.
    let dims = Dimensions::new(4, 1);
    let mut frame = Frame::new(dims, PixelFormat::Gray4);
    frame.fill(Gray::BLACK);
    let words = (dims.width as usize * dims.height as usize) / 4;

    let mut source = vec![0u16; words];
    assert!(texet_platform_rk29::ebc::pack_gray4_frame(
        frame.data(),
        dims.width as usize,
        dims.height as usize,
        &mut source
    ));

    // --- the array the kernel used to carry: every pixel in lane 0 ---------
    let zero = vec![0u16; words];
    let mut codes = vec![0u8; words * phases as usize];
    assert!(texet_platform_rk29::waveform::apply_phase_table(
        &source,
        &zero,
        table,
        phases as usize,
        &mut codes
    ));
    assert_eq!(
        texet_platform_rk29::waveform::moved_pixels_from_codes(&codes, phases as usize, words),
        0,
        "the zero array's codes balance out on every black pixel — the image \
         would have come out half-drawn"
    );

    // --- the array the kernel carries now: the opposite extreme -------------
    let lanes = texet_firmware_drivers::full_refresh_lanes(&frame).expect("the lanes are built");
    let mut codes = vec![0u8; words * phases as usize];
    assert!(texet_platform_rk29::waveform::apply_phase_table(
        &source,
        &lanes,
        table,
        phases as usize,
        &mut codes
    ));
    assert_eq!(
        texet_platform_rk29::waveform::moved_pixels_from_codes(&codes, phases as usize, words),
        4,
        "the opposite extreme's codes move every pixel of the picture"
    );
}

/// The driver and the plan must read the **same** band of the board's own
/// container.
///
/// The container holds one record per temperature band, and the driver picks
/// the band from the temperature it was given. The plan picks its phase count
/// from the temperature it was given too — and the two were once **20 °C**
/// and **22 °C**, which are different bands: 57 phases and 54. The driver
/// then staged the first 54 phases of a 57-phase table — a waveform the plan
/// never described, and the phases that finish the GC16 drive missing, which
/// on E Ink means a panel that never quite cleans (`E-300`).
///
/// This runs against **this board's own container**, so the bands are the
/// board's own and not a stand-in.
#[test]
fn the_driver_reads_the_band_the_plan_names() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../research/eink/artifacts/waveform-tb176fl-board.rkf");
    let Ok(blob) = std::fs::read(&path) else {
        eprintln!("skipped: this board's waveform artefact is not present");
        return;
    };
    let parsed = texet_platform_rk29::waveform::WaveformBlob::parse(&blob)
        .expect("the container passes the kernel's checks");

    // Mode 3 is `EPD_FULL_GL16` — the sixteen-level GC16 row.
    const MODE: u8 = 3;
    let at_22 = parsed
        .phase_table(MODE, 22)
        .expect("the mode has a table at 22 °C");
    let at_20 = parsed
        .phase_table(MODE, 20)
        .expect("the mode has a table at 20 °C");
    assert_eq!(
        at_22.len(),
        texet_platform_rk29::waveform::vendor_phase_count(MODE, 22).expect("the count") as usize
            * 64,
        "the 22 °C record holds one 64-byte block per phase"
    );
    assert_ne!(
        at_20.len(),
        at_22.len(),
        "the two bands must be different tables — that is the whole hazard: a \
         driver that reads one and a plan that names the other stages a \
         waveform nobody planned"
    );

    // --- and the driver refuses when the two disagree ------------------------
    //
    // A plan of 54 phases, a driver told 20 °C (57 phases of table) — the
    // driver must **refuse**, not stage the first 54 phases of the wrong
    // table.
    let dims = Dimensions::new(4, 2);
    let mut frame = Frame::new(dims, PixelFormat::Gray4);
    frame.fill(Gray::BLACK);
    let words = (dims.width as usize * dims.height as usize) / 4;
    let phases = 54usize;

    let mut compositor = texet_eink_compositor::Compositor::new(
        texet_eink_simulator::SimulatedPanel::new(dims),
        dims,
        PixelFormat::Gray4,
    );
    compositor.set_phase_counts(texet_eink_simulator::vendor_phase_counts(22));
    compositor.invalidate(Rect::new(0, 0, dims.width, dims.height));
    let plan = compositor
        .refresh(RefreshIntent::Quality)
        .expect("the plan");

    let lanes = texet_firmware_drivers::full_refresh_lanes(&frame).expect("the lanes are built");
    let mut source = texet_firmware_drivers::Window::new(words);
    let mut codes = texet_firmware_drivers::CodeBuffer::new(words * phases);

    // The driver, told the **other** band, must refuse.
    let wrong = Rk29Panel::new(
        RecordingHal::default(),
        parsed.clone(),
        WinDsp::tb176fl(),
        0x1000_0000,
        20,
    );
    assert!(
        !wrong.transform(&frame, &lanes, &mut source, &mut codes, &plan),
        "a table that does not match the plan must be refused, not applied"
    );

    // And told the plan's own band, it stages the refresh.
    let right = Rk29Panel::new(
        RecordingHal::default(),
        parsed.clone(),
        WinDsp::tb176fl(),
        0x1000_0000,
        TEMPERATURE_C,
    );
    assert!(
        right.transform(&frame, &lanes, &mut source, &mut codes, &plan),
        "the plan's own band must be driven"
    );
}

/// The `+0xA0000000` in `ebc_frame_start` is the factory kernel's
/// **virtual→physical** conversion, not a frame-start flag.
///
/// `ebc_frame_start` (`0xC05A2820`) does `add r1, r1, #0xA0000000` on the
/// image buffer's **kernel virtual** address and writes the result to
/// `REG 0x24`. The factory kernel maps RAM at physical `0x6000_0000` under
/// `PAGE_OFFSET 0xC000_0000`, so `VA = PA + 0x6000_0000` and
/// `VA + 0xA000_0000 ≡ PA (mod 2³²)` — the word the EBC receives is the
/// buffer's **physical** address.
///
/// This kernel is linked at a physical address, so the address it holds is
/// already physical and the conversion must not be applied: adding
/// `0xA000_0000` to `0x6044_F330` would yield `0x0044_F330`, which is not
/// RAM on this board. The old rule ("bits 29 and 31 must be clear") was read
/// off the addition as if it were a flag, and it rejected the factory's own
/// values too — a physical address around `0x60xx_xxxx` has bit 29 set.
#[test]
fn the_image_address_is_physical_and_lives_in_system_ram() {
    // A heap address in System RAM: usable, and written as it is.
    let address = 0x6044_F330u32;
    assert!(image_address_is_usable(address));

    // The factory's conversion would break it — which is why it must not be
    // applied to an address that is already physical.
    assert_eq!(address.wrapping_add(VA_TO_PHYSICAL_OFFSET), 0x0044_F330);

    // The board's framebuffer window is outside System RAM: the EBC reads
    // the frame from a kernel-heap buffer, not from there.
    let window = 0x6BF0_0000u32;
    assert!(!image_address_is_usable(window));

    // The System RAM window itself: its two ends are usable, the byte past
    // its top is not.
    assert!(image_address_is_usable(0x6000_0000));
    assert!(image_address_is_usable(0x6BDF_FFFF));
    assert!(!image_address_is_usable(0x6BE0_0000));
}
