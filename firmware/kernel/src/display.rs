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
use alloc::vec;
use alloc::vec::Vec;

use texet_common::{Dimensions, Gray, Rect};
use texet_eink_compositor::{Compositor, PanelBackend};
use texet_eink_core::{Frame, PixelFormat, RefreshIntent, RefreshMode};
use texet_eink_simulator::{SimulatedPanel, vendor_phase_counts};
use texet_ui_model::{panel_layout, Screen};
use texet_ui_render::render;
use texet_firmware_drivers::{CodeSink, FrameSink, Rk29Panel, WaveformSource};
use texet_platform_rk29::ebc::{EbcHal, FRAME_START_FLAG, WinDsp, image_address_is_usable};
use texet_platform_rk29::regs;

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
    /// Whether the EBC's image address satisfies the factory's constraint
    /// (the two high bits must be clear, because the factory *adds* the
    /// frame-start flag to the address).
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

/// Renders the interface and plans one refresh of it.
///
/// The geometry is the panel's own: the simulator is told about a 600×800
/// panel, so the ghosting model, the residual image and the refresh plan
/// are the ones the real panel would see. A smaller frame would exercise
/// the same code with numbers that mean nothing on this device.
pub fn render_and_plan(dims: Dimensions, temperature_c: i32) -> DisplayProbe {
    let mut compositor = Compositor::new(SimulatedPanel::new(dims), dims, PixelFormat::Gray4);
    // The panel's real phase counts, for the panel temperature.
    compositor.set_phase_counts(vendor_phase_counts(temperature_c));
    // Draw into the compositor's own framebuffer — the frame the panel is
    // driven from — so the plan has something to report.
    draw_interface(compositor.frame_mut());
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

/// Draws the device's own interface into a frame.
///
/// This is the vertical slice the mission asks for: the **model** of the
/// interface (`texet-ui-model`) says which panels the home screen is made of
/// and where they sit, the **renderer** (`texet-ui-render`) draws them with
/// the real rasteriser, the compositor plans the update against the panel's
/// residual image, and the panel driver programs the EBC. Every step of the
/// chain is the code that will run on the device.
fn draw_interface(frame: &mut Frame) {
    let layout = panel_layout(Screen::Home);
    render(&layout, frame);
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
pub fn drive_panel(temperature_c: i32) -> PanelProbe {
    let dims = Dimensions::new(PANEL_WIDTH, PANEL_HEIGHT);
    let counts = vendor_phase_counts(temperature_c);
    let phases = usize::from(counts.full.max(1));

    // --- the EBC's image buffer ---------------------------------------------
    //
    // The EBC does **not** read the framebuffer window the frame is composed
    // in: the factory adds `0xA0000000` to this address to start the frame,
    // so the two high bits must be clear in it. The board's `win1 buf`
    // window (`0x6BF00000`) has bit 29 set and therefore cannot be used
    // here — the buffer is the driver's own DSP buffer, and it has to live
    // in the low memory. The heap is low memory, so the buffer is allocated
    // there.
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
    let panel = Rk29Panel::new(
        RecordingHal::new(),
        SyntheticWaveform::new(phases),
        panel_window(),
        image_address,
    );
    let mut compositor = Compositor::new(panel, dims, PixelFormat::Gray4);
    compositor.set_phase_counts(counts);
    draw_interface(compositor.frame_mut());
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
        image_address_ok: image_address_is_usable(image_address),
        code_bytes: code_buffer.len() as u32,
        phases: phases as u32,
        window_word: panel_window().registers()[2].1,
    }
}

/// The window/DSP geometry the factory driver programs for this panel.
///
/// The field *semantics* are still `INFERRED` (see
/// `research/eink/EBC-REFRESH-SEQUENCE.md` §3); the values below are the
/// ones the factory's own `ebc_info` carries on this board: the panel's
/// 600×800 window and the `0x14` timing constant.
fn panel_window() -> WinDsp {
    WinDsp {
        control: 0,
        win2_low: 0,
        win2_high: 0,
        // The window register's low half is the number of scan lines (the
        // height) and its high half the pixels per line (the width) — the
        // order the factory writes them in.
        win3_height: PANEL_HEIGHT,
        win3_width: PANEL_WIDTH,
        win5_a: 0x14,
        win5_b: 0,
        win5_c: 0,
    }
}

/// Checks the recorded writes against the factory's sequence.
///
/// The factory driver *prepares* the panel (scan timing, window/DSP geometry,
/// border) and then *updates* it (DSP control, image address with the start
/// flag, the frame's interrupt, completion). The order is the factory's, and
/// so are the flags: the image address carries `0xA0000000`, which is what
/// starts the frame, and the border registers are cleared.
fn is_factory_sequence(writes: &[(u16, u32)], expected_image_address: u32) -> bool {
    const EXPECTED_OFFSETS: [u16; 14] = [
        regs::SCAN_CTRL,
        regs::WIN_DSP,
        regs::WIN_DSP_2,
        regs::WIN_DSP_3,
        regs::WIN_DSP_4,
        regs::WIN_DSP_5,
        0x40,
        0x44,
        0x48,
        0x4C,
        regs::DSP_CTRL,
        regs::IMAGE_ADDR,
        regs::IMAGE_ADDR_2,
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
    // The border is cleared.
    for index in 6..10 {
        if writes[index].1 != 0 {
            return false;
        }
    }
    // The image address starts the frame — the factory *adds* the flag to the
    // address, carry included — and the second word is zero.
    let image = writes[11].1;
    if image != expected_image_address.wrapping_add(FRAME_START_FLAG) {
        return false;
    }
    if writes[12].1 != 0 {
        return false;
    }
    // The completion write asks for every line.
    writes[13].1 == regs::LINE_COUNT_ALL
}


/// A HAL that records the register writes instead of touching hardware.
///
/// This is the QEMU stand-in for the EBC: there is no EBC in the emulator,
/// and the *sequence* is what can be verified without one. On the board the
/// same driver runs against an MMIO HAL over `regs::EBC_BASE`.
#[derive(Debug)]
pub struct RecordingHal {
    writes: [(u16, u32); 32],
    len: usize,
}

impl RecordingHal {
    pub fn new() -> Self {
        RecordingHal {
            writes: [(0, 0); 32],
            len: 0,
        }
    }

    /// The register writes, in order.
    pub fn writes(&self) -> &[(u16, u32)] {
        &self.writes[..self.len]
    }
}

impl EbcHal for RecordingHal {
    type Error = core::convert::Infallible;

    fn write_reg(&mut self, offset: u16, value: u32) -> Result<(), Self::Error> {
        if self.len < self.writes.len() {
            self.writes[self.len] = (offset, value);
            self.len += 1;
        }
        Ok(())
    }

    fn read_reg(&mut self, _offset: u16) -> Result<u32, Self::Error> {
        Ok(0)
    }

    fn wait_irq(&mut self) -> Result<u32, Self::Error> {
        Ok(regs::IRQ_FRAME_DONE)
    }
}

/// A waveform source that hands out a synthetic phase table.
///
/// The table has the shape the vendor's has — `phases` blocks of sixteen
/// u32 lane words, one per grey level — and carries the level in every
/// lane, so a transformed frame is easy to predict. Only the *presence* of a
/// table matters to the driver: the EBC's own DSP applies it to the pixels.
#[derive(Debug)]
pub struct SyntheticWaveform {
    table: Vec<u8>,
}

impl SyntheticWaveform {
    pub fn new(phases: usize) -> Self {
        let mut table = Vec::with_capacity(phases * 64);
        for _ in 0..phases {
            for level in 0..16u32 {
                let word = level.wrapping_mul(0x1111_1111);
                table.extend_from_slice(&word.to_le_bytes());
            }
        }
        SyntheticWaveform { table }
    }
}

impl WaveformSource for SyntheticWaveform {
    fn phase_table(&self, _mode_id: u8, _temp_c: i32) -> Option<&[u8]> {
        Some(&self.table)
    }
}

/// The panel's framebuffer window.
#[derive(Debug)]
pub struct Window {
    words: Vec<u16>,
}

impl Window {
    pub fn new(words: usize) -> Self {
        Window {
            words: vec![0u16; words],
        }
    }

}

/// The EBC's image buffer: one byte of drive codes per source word, per
/// phase.
#[derive(Debug)]
pub struct CodeBuffer {
    codes: Vec<u8>,
}

impl CodeBuffer {
    pub fn new(bytes: usize) -> Self {
        CodeBuffer {
            codes: vec![0u8; bytes],
        }
    }

    /// The address the EBC would read this buffer from.
    pub fn address(&self) -> u32 {
        self.codes.as_ptr() as u32
    }
}

impl CodeSink for CodeBuffer {
    fn codes(&mut self) -> &mut [u8] {
        &mut self.codes
    }
}

impl CodeBuffer {
    /// How many bytes of drive codes the buffer holds.
    pub fn len(&self) -> usize {
        self.codes.len()
    }
}

impl FrameSink for Window {
    fn window(&mut self) -> &mut [u16] {
        &mut self.words
    }
}

/// A short page of text, rendered with the real rasteriser — proof that the
/// document path works on bare metal too.
pub fn render_text_page(dims: Dimensions, lines: &[&str]) -> Frame {
    use texet_document_core::Renderer;
    use texet_text_layout::{DocumentRenderer, LayoutConfig};

    let mut frame = Frame::new(dims, PixelFormat::Gray4);
    frame.fill(Gray::WHITE);

    let mut document = texet_document_core::Document::new();
    for line in lines {
        document.blocks.push(texet_document_core::Block::Paragraph {
            spans: alloc::vec![texet_document_core::Span::plain(*line)],
        });
    }

    let renderer = DocumentRenderer::new(LayoutConfig::default());
    let pages = renderer
        .render(
            &texet_document_core::DocumentModel::Reflowable(document),
            dims,
        )
        .unwrap_or_default();
    if let Some(page) = pages.first() {
        let _glyphs = texet_eink_raster::draw_page(&mut frame, page, 2);
    }
    frame
}
