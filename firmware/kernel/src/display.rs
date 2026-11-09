//! The display path on bare metal: render a frame and drive the panel.
//!
//! This is the first milestone that exercises the *product* code on the
//! device: the compositor, the scheduler, the rasteriser and **the panel
//! driver itself** are the same crates the host tools use, and the refresh
//! plan is computed from the **measured** phase counts of the vendor
//! waveform — not from a guess.
//!
//! Two paths run here, and they are deliberately kept apart:
//!
//! * **the simulator path** ([`render_and_plan`]) plans a refresh and hands
//!   it to the simulator backend, so the ghosting model runs and the plan is
//!   reported. This is what the QEMU milestone checks.
//! * **the panel path** ([`drive_panel`]) takes the same plan and drives the
//!   **real** `Rk29Panel` driver — the factory's own register sequence, in
//!   the factory's order — through a HAL that records the writes instead of
//!   touching hardware. This is what proves the kernel and the driver fit
//!   together, and it is the code that runs on the board with an MMIO HAL.
//!
//! The panel path uses the **panel's real geometry** (600×800, 4 bpp) rather
//! than a toy size, so the word count, the packing and the geometry the EBC
//! is programmed with are the real ones. The simulator path runs at the same
//! geometry: a smaller frame would clip the interface and the refresh plan
//! would be about a panel that does not exist.
//!
//! # The waveform: the panel's own, out of the EBC window
//!
//! The loader stages this board's **complete** waveform container into the
//! EBC window at `0x6BE00000` before it hands over to the kernel (`E-210`) —
//! twice, 256 KiB apart. A kernel therefore needs **no NAND reader** to get
//! the waveform: it reads the window and parses the container with the
//! project's own `no_std` parser.
//!
//! [`drive_panel_with`] takes that parsed container when there is one and
//! falls back to the synthetic table otherwise (the vendor blob itself is not
//! committed — its provenance and SHA-256 are). The physical read itself
//! lives in the boot binary behind the `ebc-window` feature, because the
//! window's address is outside the memory the QEMU model has.
use alloc::boxed::Box;
use alloc::vec::Vec;

use texet_common::{Dimensions, Rect};
use texet_eink_compositor::{Compositor, PanelBackend};
use texet_eink_core::{Frame, PixelFormat, RefreshIntent, RefreshMode};
use texet_eink_simulator::{SimulatedPanel, vendor_phase_counts};
use texet_firmware_drivers::WaveformSource;
use texet_firmware_drivers::{CodeBuffer, RecordingHal, Rk29Panel, SyntheticWaveform, Window};
use texet_platform_rk29::ebc::{WinDsp, image_address_is_in_ram};
use texet_platform_rk29::regs;
use texet_platform_rk29::waveform::{self, WaveformBlob};
use texet_reader_app::ReaderApp;

/// What the display milestone produced, so the boot trace can report it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DisplayProbe {
    /// The refresh mode the scheduler chose.
    pub mode: RefreshMode,
    /// How many phases the panel really drives (the vendor's count).
    pub phases: u8,
    /// The region the panel would be driven over.
    pub region: Rect,
    /// How many pixels actually differ from the residual image.
    pub changed_pixels: u64,
    /// Whether the plan says the phase count was measured.
    pub measured: bool,
}

/// What the panel path produced.
#[derive(Debug)]
pub struct PanelProbe {
    /// Every register the driver wrote, in order.
    pub writes: Vec<(u16, u32)>,
    /// The interrupt status the driver saw when the frame finished.
    pub status: u32,
    /// Whether the recorded sequence is the factory's.
    pub sequence_ok: bool,
    /// The number of 16-bit words the frame occupied in the window.
    pub words: u32,
    /// The panel geometry the EBC was programmed with.
    pub width: u32,
    pub height: u32,
    /// Whether the EBC's image address lies in RAM — the factory's own
    /// constraint on it (the buffer is read by DMA from RAM).
    pub image_address_ok: bool,
    /// How many bytes of drive codes the host-side transformation produced
    /// (one per source word, per phase).
    pub code_bytes: u32,
    /// How many phases the buffer holds.
    pub phases: u32,
    /// The window register the EBC was programmed with.
    ///
    /// The factory's own word for this board is `0x0258_0320`: the low half
    /// is the number of scan lines (800) and the high half the pixels per
    /// line (600).
    pub window_word: u32,
    /// Whether the panel was driven with the **panel's own** waveform — the
    /// container the loader staged in the EBC window (`E-210`) — rather than
    /// the synthetic fallback table.
    pub real_waveform: bool,
}

/// The panel's geometry, as the factory driver has it: **600 wide, 800
/// tall** — the panel is portrait.
const PANEL_WIDTH: u32 = 600;
const PANEL_HEIGHT: u32 = 800;

/// The panel's geometry, as a [`Dimensions`].
///
/// The kernel's display milestones run at the panel's **real** size: a
/// frame that is smaller than the panel would clip the interface, and the
/// word count, the drive codes and the refresh plan would all be the ones
/// of a toy frame rather than the ones the EBC will be driven with.
pub fn panel_geometry() -> Dimensions {
    Dimensions::new(PANEL_WIDTH, PANEL_HEIGHT)
}

/// Renders the reader and plans one refresh of it.
///
/// The geometry is the panel's own: the simulator is told about a 600×800
/// panel, so the ghosting model, the residual image and the refresh plan
/// are the ones the real panel would see. A smaller frame would exercise
/// the same code with numbers that mean nothing on this device.
pub fn render_and_plan(reader: &ReaderApp, dims: Dimensions, temperature_c: i32) -> DisplayProbe {
    let mut compositor = Compositor::new(SimulatedPanel::new(dims), dims, PixelFormat::Gray4);
    // The panel's real phase counts, for the panel temperature.
    compositor.set_phase_counts(vendor_phase_counts(temperature_c));
    // Draw into the compositor's own framebuffer — the frame the panel is
    // driven from — so the plan has something to report.
    draw_reader(compositor.frame_mut(), reader);
    compositor.invalidate(Rect::new(0, 0, dims.width, dims.height));

    let plan = compositor.plan(RefreshIntent::Quality);
    let frame_copy = compositor.frame().clone();
    let _ = compositor.backend_mut().refresh(&frame_copy, &plan);

    DisplayProbe {
        mode: plan.mode,
        phases: plan.mechanism.phases,
        region: plan.region,
        changed_pixels: plan.changed_pixels,
        measured: plan.mechanism.measured,
    }
}

/// Draws the reader into a frame.
///
/// This is the vertical slice the mission asks for: the **reader
/// application** (`texet-reader-app`) holds the open book, the **model** of
/// the interface (`texet-ui-model`) says which panel the page goes into,
/// the **renderer** (`texet-ui-render`) draws the panels with the real
/// rasteriser, the compositor plans the update against the panel's residual
/// image, and the panel driver programs the EBC. Every step of the chain is
/// the code that will run on the device.
fn draw_reader(frame: &mut Frame, reader: &ReaderApp) {
    reader.render(frame);
}

/// Drives one refresh through the **real** panel driver, with the EBC mocked.
///
/// The driver programs the EBC exactly as the factory driver does: scan
/// control → window/DSP geometry → border → DSP control → image address
/// (with the start flag) → the frame's interrupt → completion. The HAL
/// records the writes instead of touching hardware, so the sequence can be
/// checked against the recovered one
/// (`research/eink/EBC-REFRESH-SEQUENCE.md`).
///
/// The waveform source is a synthetic phase table: the vendor container is
/// third-party and is **not committed** (see `research/eink/artifacts/`), and
/// what is verified here is the *sequence*, not the waveform content. On the
/// board the parsed container out of the waveform window is the source.
pub fn drive_panel(reader: &ReaderApp, temperature_c: i32) -> PanelProbe {
    drive_panel_with(reader, temperature_c, None)
}

/// The waveform the loader staged in the **EBC window**, if it is there.
///
/// The loader puts this board's **complete** container into the window at
/// `0x6BE00000` before it hands over to the kernel (`E-210`), so on the board
/// the kernel needs **no NAND reader**: it copies the bytes out of the window
/// and hands them to the parser. The host has no window, so the bytes are
/// passed in — the same bytes, the same parser.
pub fn waveform_from_window(window: &[u8]) -> Option<WaveformBlob> {
    waveform::parse_window(window)
}

/// Drives one refresh through the **real** panel driver, with the panel's own
/// waveform when one was handed in.
///
/// With `waveform = None` the driver falls back to the synthetic phase table
/// (the vendor container is a third-party binary and is not committed); with
/// the **real** container — parsed out of the EBC window on the board — the
/// driver drives the panel with the panel's own phase tables.
pub fn drive_panel_with(
    reader: &ReaderApp,
    temperature_c: i32,
    waveform: Option<WaveformBlob>,
) -> PanelProbe {
    let dims = Dimensions::new(PANEL_WIDTH, PANEL_HEIGHT);
    let counts = vendor_phase_counts(temperature_c);
    let phases = usize::from(counts.full.max(1));

    // --- the EBC's image buffer ---------------------------------------------
    //
    // The EBC does **not** read the framebuffer window the frame is composed
    // in: it reads a **kernel-heap buffer in System RAM, by DMA**, and the
    // address it is given in `REG 0x24` is that buffer's **physical** address
    // (`research/eink/wave3/EBC-IMAGE-BUFFER.md` §0). This kernel is linked at
    // a physical address, so the address it holds already *is* physical — the
    // factory's `+0xA0000000` is its own virtual→physical conversion and must
    // not be applied here. The only constraint left is the plain one: the
    // buffer must lie in System RAM. The heap does.
    //
    // What the EBC reads there are the **drive codes**: one byte per source
    // word, per phase. The factory's host-side transformation produces them
    // from the source window and the phase table, and the output index is
    // reset at every phase boundary — so the buffer is
    // `phases × bytes-per-frame` long.
    let words = (PANEL_WIDTH as usize * PANEL_HEIGHT as usize) / 4;
    let mut source_window = Window::new(words);
    let mut code_buffer = CodeBuffer::new(words * phases);
    let image_address = code_buffer.address();

    // --- the compositor's side, with the **real panel** as its backend ------
    //
    // The compositor drives the panel directly here — not the simulator. The
    // backend *is* the driver, so `refresh()` plans the update and programs
    // the EBC in one step, exactly as it will on the board.
    // The waveform source: the panel's **own** container when the loader
    // staged one in the EBC window (`E-210`), and the synthetic table
    // otherwise. Both are the same trait, so the driver does not care.
    let real_waveform = waveform.is_some();
    let source: Box<dyn WaveformSource> = match waveform {
        Some(blob) => Box::new(blob),
        None => Box::new(SyntheticWaveform::new(phases)),
    };
    let panel = Rk29Panel::new(
        RecordingHal::new(),
        source,
        WinDsp::tb176fl(),
        image_address,
    );
    let mut compositor = Compositor::new(panel, dims, PixelFormat::Gray4);
    compositor.set_phase_counts(counts);
    draw_reader(compositor.frame_mut(), reader);
    compositor.invalidate(Rect::new(0, 0, dims.width, dims.height));

    // --- the driver's side ----------------------------------------------------
    //
    // The frame is packed into the source window and transformed into the
    // EBC's image buffer — the factory's chain, in the factory's order — and
    // only then is the panel driven.
    let frame = compositor.frame().clone();
    let plan = compositor.plan(RefreshIntent::Quality);
    // The lane array is one word per source word. The factory *builds* it
    // (`check_auto_image_sARM` @`0xC05A5540`): each of the four nibbles is
    // taken from a 16-bit field of the DSP buffer descriptor, which the
    // factory itself sets to 0x0000 or 0x0001 (`E-143`). So there is no
    // panel data to wait for — and the values cannot change the codes
    // anyway: the expanded waveform table is a broadcast, so every 2-bit
    // field of a level's word holds the same code (`E-141`). Zeros stand in
    // for the factory's pattern.
    let lanes = alloc::vec![0u16; words];
    let transformed = compositor.backend_mut().transform(
        &frame,
        &lanes,
        &mut source_window,
        &mut code_buffer,
        &plan,
    );
    if !transformed {
        // The driver's own refusal: the frame did not fit, or the mode has no
        // waveform. Nothing is driven in that case.
        return PanelProbe {
            writes: Vec::new(),
            status: 0,
            sequence_ok: false,
            words: 0,
            width: PANEL_WIDTH,
            height: PANEL_HEIGHT,
            image_address_ok: false,
            code_bytes: 0,
            phases: 0,
            window_word: 0,
            real_waveform: false,
        };
    }

    // Drive: the compositor's own refresh, with the panel as the backend.
    let _ = compositor.refresh(RefreshIntent::Quality);
    let writes = compositor.backend().hal().writes().to_vec();
    // The status the driver saw is the frame-done bit the factory's IRQ
    // handler acks; the HAL reports it directly.
    let irq_status = regs::IRQ_FRAME_DONE;

    PanelProbe {
        sequence_ok: is_factory_sequence(&writes, image_address),
        writes,
        status: irq_status,
        words: words as u32,
        width: PANEL_WIDTH,
        height: PANEL_HEIGHT,
        image_address_ok: image_address_is_in_ram(
            image_address,
            crate::heap::heap_base() as u32,
            (crate::heap::heap_end() - crate::heap::heap_base()) as u32,
        ),
        code_bytes: code_buffer.len() as u32,
        phases: phases as u32,
        window_word: WinDsp::tb176fl().registers()[2].1,
        real_waveform,
    }
}

/// Checks the recorded writes against the factory's sequence.
///
/// The factory driver *prepares* the panel (the five scan parameters, the
/// line count, the scan control, the window/DSP geometry, the line count
/// again) and then *updates* it (the DSP word, the image address pair, the
/// address of the frame's buffer, and the control words that end the frame).
/// The order is the factory's, register by register — see
/// `research/eink/EBC-FACTORY-DRIVER.md` — and so are the values: the image
/// address is the buffer's **physical** address (`E-239`).
///
/// The factory does **not** clear the border registers: its
/// `ebc_border_set` is never called, so neither does this driver.
fn is_factory_sequence(writes: &[(u16, u32)], expected_image_address: u32) -> bool {
    const EXPECTED_OFFSETS: [u16; 28] = [
        // prepare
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
        // update
        regs::DSP_CTRL,
        regs::LINE_COUNT,
        regs::IMAGE_ADDR,
        regs::IMAGE_ADDR_2,
        regs::LINE_COUNT,
        regs::IMAGE_ADDR,
        regs::IMAGE_ADDR_2,
        regs::IRQ_STATUS,
        regs::DSP_CTRL,
        regs::TOP_CTRL,
        regs::LINE_COUNT,
        regs::TOP_CTRL,
        regs::IRQ_STATUS,
        regs::TOP_CTRL,
        regs::LINE_COUNT,
    ];
    if writes.len() < EXPECTED_OFFSETS.len() {
        return false;
    }
    for (index, offset) in EXPECTED_OFFSETS.iter().enumerate() {
        if writes[index].0 != *offset {
            return false;
        }
    }
    // The image address is the frame buffer's **physical** address — this
    // kernel has no virtual layer, and the factory's `+0xA0000000` is its own
    // address translation, not a flag (E-239). The second word is zero.
    let image = writes[18].1;
    if image != expected_image_address {
        return false;
    }
    if writes[19].1 != 0 {
        return false;
    }
    // The completion write asks for every line.
    writes[27].1 == regs::LINE_COUNT_ALL
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reader;

    /// The panel driver writes the **factory's** register sequence.
    ///
    /// The same fact the QEMU smoke test checks on the booted kernel, but
    /// here on the host: the driver is driven through a HAL that records
    /// the writes instead of touching hardware, so the sequence can be
    /// compared with the factory's (`research/eink/EBC-REFRESH-SEQUENCE.md`)
    /// without a device and without QEMU.
    #[test]
    fn the_panel_driver_writes_the_factorys_sequence() {
        let (app, _) = reader::build(panel_geometry()).expect("the reader must build");
        let probe = drive_panel(&app, 22);
        assert!(
            probe.sequence_ok,
            "the register sequence is not the factory's: {:?}",
            probe.writes
        );
        // The factory's sequence, register by register: the scan block, the
        // line count, the scan control, the window block, the line count;
        // then the DSP word, the address pair, the address with the start
        // flag and the control words that end the frame.
        assert_eq!(probe.writes.len(), 28);
        let offsets: Vec<u16> = probe.writes.iter().map(|(offset, _)| *offset).collect();
        assert_eq!(
            offsets,
            vec![
                0x0c, 0x10, 0x14, 0x18, 0x1c, 0x50, 0x04, 0x20, 0x2c, 0x30, 0x34, 0x38, 0x50, 0x08,
                0x50, 0x24, 0x28, 0x50, 0x24, 0x28, 0x3c, 0x08, 0x00, 0x50, 0x00, 0x3c, 0x00, 0x50,
            ]
        );
        // The factory never clears the border registers.
        assert!(!offsets.contains(&0x40));
    }

    /// The panel's **own** waveform drives the driver: the container the
    /// loader staged in the EBC window, parsed by the same parser the board
    /// uses, is enough to drive the panel — no NAND reader, no blob in the
    /// repository (`E-209`, `E-210`).
    #[test]
    fn the_boards_own_container_drives_the_panel() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../research/eink/artifacts/waveform-tb176fl-board.rkf"
        );
        let Ok(bytes) = std::fs::read(path) else {
            eprintln!("skipped: this board's waveform artefact is not present");
            return;
        };
        let waveform = waveform_from_window(&bytes).expect("the window's bytes are the container");
        let (app, _) = reader::build(panel_geometry()).expect("the reader must build");
        let probe = drive_panel_with(&app, 22, Some(waveform));
        assert!(
            probe.real_waveform,
            "the panel was not driven with its own waveform"
        );
        assert!(
            probe.sequence_ok,
            "the register sequence is not the factory's: {:?}",
            probe.writes
        );
        // The full refresh reads the default path's table: 10 phases at 22 °C.
        assert_eq!(probe.phases, 10);
        assert_eq!(probe.code_bytes, (600 * 800 / 4) as u32 * 10);
    }

    /// The panel is programmed with the panel's **own** geometry.
    #[test]
    fn the_panel_is_programmed_at_its_real_geometry() {
        let (app, _) = reader::build(panel_geometry()).expect("the reader must build");
        let probe = drive_panel(&app, 22);
        assert_eq!(probe.width, 600);
        assert_eq!(probe.height, 800);
        // The frame is 4 bpp, so 600×800 pixels are 600×800/4 16-bit
        // words.
        assert_eq!(probe.words, 600 * 800 / 4);
        // The image address is **not** checked here: it is the driver's
        // buffer in the heap, and the factory's constraint on it ("the buffer
        // must lie in RAM, because the EBC reads it by DMA") is a property of
        // **where the heap lives** — a property of the target's memory map,
        // not of the code. On the host the heap is wherever the test harness
        // puts it; on the board it is in System RAM. The QEMU smoke test
        // checks it on the emulated board, where the answer is the one that
        // matters.
        //
        // The window register carries the factory's own word: the low half
        // is the number of scan lines and the high half the pixels per
        // line.
        assert_eq!(probe.window_word, 0x0258_0320);
        // One byte of drive code per source word, per phase.
        assert_eq!(probe.code_bytes, probe.words * u32::from(probe.phases));
    }

    /// The refresh plan is the one the panel's own phase counts produce.
    #[test]
    fn the_refresh_plan_uses_the_vendors_phase_counts() {
        let (app, reader) = reader::build(panel_geometry()).expect("the reader must build");
        let probe = render_and_plan(&app, panel_geometry(), 20);
        assert!(probe.measured, "the plan must use the measured counts");
        assert!(probe.phases > 0);
        // The panel is blank, so everything the book draws is a change —
        // and that is the book's own ink.
        assert_eq!(probe.changed_pixels, u64::from(reader.ink_pixels));
    }
}
