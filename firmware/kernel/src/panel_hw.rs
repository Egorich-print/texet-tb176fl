//! The panel, driven over the **real** registers.
//!
//! Everything else in this kernel drives the EBC through a HAL that *records*
//! the register writes, so the sequence can be compared with the factory's
//! (`research/eink/EBC-REFRESH-SEQUENCE.md`). This module is the path that
//! writes to the chip:
//!
//! 1. the panel is brought up — the EBC's bus clock, the bus mux and the
//!    panel's power lines, in the factory's order (`E-241`,
//!    `crates/platform-rk29/src/bringup.rs`);
//! 2. the mode's **phase table** is staged into the EBC's own memory, the
//!    4 KiB aperture at `base + 0x1000` — the factory's own copy, word by
//!    word (`E-246`, `research/unknown-aspects-wave2/EBC-DSP-0x1000.md` §4);
//! 3. the frame's registers are written and the frame runs;
//! 4. the panel's power and clocks are taken back down.
//!
//! # What is written, and where
//!
//! | address | what |
//! |---|---|
//! | `0x20000068` | the CRU's clock gate for the EBC's bus (`hclk_ebook`, **active low**) |
//! | `0x200080C0` | the GRF's bus mux for the panel |
//! | `0x2003C000` / `0x2008C000` / `0x2003E000` | GPIO 4 / 5 / 6 — the panel's power, CABC and VCOM lines |
//! | `0x10114000` | the EBC's register block, and at `+0x1000` its DSP RAM aperture |
//!
//! All of them are the **physical** addresses of this board, taken from the
//! factory kernel's own iomap table (`rk29_io_desc`) and its disassembly.
//! This kernel runs without an MMU, so a physical address is the address to
//! write — the factory's `0xFED0_xxxx` are its *virtual* ones (`E-241`).
//!
//! # The module is only compiled for the board
//!
//! It is behind the `panel-hw` feature, which is **off** by default and must
//! never be on in the QEMU build: there the MMIO addresses are not mapped,
//! and a write to them would fault rather than reach a chip.

use texet_firmware_drivers::SyntheticWaveform;
use texet_platform_rk29::backend::{MmioBackend, MmioBus};
use texet_platform_rk29::bringup;
use texet_platform_rk29::dspram;
use texet_platform_rk29::mmio::MmioWindow;
use texet_platform_rk29::regs;
use texet_platform_rk29::waveform::WaveformBlob;
use texet_reader_app::ReaderApp;

use crate::display::{self, PanelProbe, PreFrame, Source};

/// Drives one frame on the real hardware.
///
/// The order is the factory's: the panel's bus clock, the bus mux and the
/// panel's power lines first, then the mode's phase table into the EBC's own
/// memory, then the frame's registers — and the panel is powered back down
/// when the frame is done.
///
/// The phase table can only be staged when the **board's own container** is
/// there: the vendor blob is a third-party binary and is not committed, and
/// the synthetic fallback table is not the panel's. So a build without the
/// container drives nothing and says so.
pub fn drive(
    reader: &ReaderApp,
    temperature_c: i32,
    waveform: Option<WaveformBlob>,
    phases: usize,
) -> PanelProbe {
    // SAFETY: the board build. The CRU, the GRF and the three GPIO ports are
    // mapped in this firmware's address space (no MMU), and the panel's
    // bring-up is what makes the EBC's own block reachable.
    let mut bus = unsafe { MmioBus::new() };
    // SAFETY: as above — the EBC's register block, 16 KiB at `0x10114000`,
    // whose offset `0x1000` is the DSP RAM aperture.
    let mut window = unsafe { MmioWindow::new(regs::EBC_BASE) };
    // SAFETY: as above, and the EBC's bus clock is opened by the preparation
    // below before a single register is written.
    let hal = unsafe { MmioBackend::new(regs::EBC_BASE) };

    let source = match &waveform {
        Some(blob) => Source::Container(blob),
        None => Source::Synthetic(SyntheticWaveform::new(phases)),
    };

    let mut preparation = BoardPreparation {
        bus: &mut bus,
        window: &mut window,
        blob: waveform.as_ref(),
        temperature_c,
    };
    let probe =
        display::drive_panel_core(hal, source, reader, temperature_c, phases, &mut preparation);

    // The panel's power and clocks go back down, in the factory's order: the
    // E-Ink panel holds its image without power.
    bringup::tear_down(&mut bus);

    probe
}

/// The board's preparation: the panel's power-up and its phase table.
struct BoardPreparation<'a> {
    /// The CRU, the GRF and the GPIO ports — the bring-up's bus.
    bus: &'a mut MmioBus,
    /// The EBC's register block, whose offset `0x1000` is the aperture.
    window: &'a mut MmioWindow,
    /// The board's own container, when the loader staged one.
    blob: Option<&'a WaveformBlob>,
    /// The panel's temperature — the container's tables are per temperature.
    temperature_c: i32,
}

impl PreFrame for &mut BoardPreparation<'_> {
    fn prepare(&mut self, mode_id: u8) -> Result<u32, &'static str> {
        (**self).prepare(mode_id)
    }
}

impl BoardPreparation<'_> {
    /// Brings the panel up and stages the mode's phase table.
    ///
    /// Returns the number of 64-byte phase chunks that went in — the
    /// factory's *count*, which decides which ending the frame gets
    /// (`crates/platform-rk29/src/ebc.rs`, `FrameTail`).
    fn prepare(&mut self, mode_id: u8) -> Result<u32, &'static str> {
        // The factory's order: the bus clock, the bus mux, the panel's power
        // lines. Nothing may touch the EBC before this.
        bringup::bring_up(self.bus);

        // The mode's phase table into the EBC's own memory. The factory
        // copies a whole 4 KiB page when the table is longer than 64 chunks
        // and a short tail otherwise
        // (`research/unknown-aspects-wave2/EBC-DSP-0x1000.md` §4–§5).
        let Some(blob) = self.blob else {
            return Err("no waveform container: the panel has no phase table");
        };
        let Some(image) = dspram::image_for(blob, mode_id, self.temperature_c) else {
            return Err("the container carries no phase table for this mode and temperature");
        };
        let Some(page) = image.page(0) else {
            return Err("the phase table has no page to stage");
        };
        let chunks = page.phases() as u32;
        // The window's error type is `Infallible`: the write cannot fail.
        dspram::write_page(self.window, &page).unwrap_or(());
        Ok(chunks)
    }
}
