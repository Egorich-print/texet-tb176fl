//! The teXet TB-176FL E-Ink panel driver.
//!
//! This crate is the seam between the hardware-independent compositor
//! (`texet-eink-compositor`) and the RK29xx hardware abstraction
//! (`texet-platform-rk29`). Everything it does is derived from the factory
//! kernel — the register sequence in
//! `research/eink/EBC-REFRESH-SEQUENCE.md`, the waveform container in
//! `research/eink/VENDOR-LUT-CODEC.md`.
//!
//! The driver drives the panel the way the factory driver does:
//!
//! 1. the compositor hands over a frame and a [`RefreshPlan`];
//! 2. the frame is **repacked** into what the EBC reads — 4 bpp grey, four
//!    pixels per 16-bit word (`full_win_mode_data_change`);
//! 3. the EBC is programmed: scan control, window/DSP geometry, the border,
//!    the image address, the DSP control;
//! 4. the refresh runs and is acknowledged.
//!
//! What it deliberately does **not** do: it does not invent a waveform. The
//! phase table for a mode and temperature comes from a [`WaveformSource`],
//! and a plan without a waveform is refused (`BackendError::NoWaveform`) —
//! the mission forbids driving the panel with a mode whose waveform is not
//! known.
#![cfg_attr(not(feature = "std"), no_std)]
#![forbid(unsafe_code)]

extern crate alloc;

use alloc::format;
use core::fmt::Debug;

use texet_common::Dimensions;
use texet_eink_compositor::{BackendError, PanelBackend};
use texet_eink_core::{Frame, PixelFormat, RefreshMode, RefreshPlan};
use texet_platform_rk29::ebc::{
    EbcDriver, EbcHal, FrameTail, PanelGeometry, PanelScan, PixelWord, WinDsp,
};
use texet_platform_rk29::waveform;

mod hal;
mod lanes;
mod mode_map;

pub use hal::{CodeBuffer, RecordingHal, SyntheticWaveform, Window};
pub use lanes::{
    differential_lanes, full_refresh_lanes, lane_array, lane_array_into, lane_array_with_history,
};
pub use mode_map::vendor_mode_for;

/// The phase table of one refresh mode at one panel temperature.
///
/// The vendor waveform is a container of per-mode, per-temperature records;
/// each record decodes into a table of `phases × 16 levels × u32`, where each
/// u32 holds sixteen 2-bit lane codes. That table is what the panel is
/// driven with.
pub trait WaveformSource {
    /// The phase table for a refresh mode at a panel temperature.
    ///
    /// `None` means "this mode has no waveform at this temperature" — the
    /// driver must then refuse the update.
    fn phase_table(&self, mode_id: u8, temp_c: i32) -> Option<&[u8]>;

    /// Whether this source is a **stand-in** rather than the board's own
    /// table.
    ///
    /// The QEMU model's synthetic table is one table for every mode and every
    /// temperature — it is there so the driver has *something* to drive, not
    /// to be the waveform — so it may be longer than the refresh needs. The
    /// board's own container is not: its record belongs to one band, and the
    /// driver refuses when that record and the plan disagree about the phase
    /// count (see [`Rk29Panel::transform`]).
    fn is_stand_in(&self) -> bool {
        false
    }
}

/// A parsed vendor waveform container is a [`WaveformSource`].
///
/// This is the production implementation the driver needs: the container that
/// the loader copies into the waveform window, parsed into the phase tables
/// the EBC is driven with.
impl WaveformSource for texet_platform_rk29::waveform::WaveformBlob {
    fn phase_table(&self, mode_id: u8, temp_c: i32) -> Option<&[u8]> {
        texet_platform_rk29::waveform::WaveformBlob::phase_table(self, mode_id, temp_c)
    }
}

/// A boxed waveform source is a waveform source.
///
/// The driver takes its waveform by a generic parameter, so the kernel can
/// hand it either the **real** container parsed out of the EBC window or the
/// synthetic table it falls back to — whichever exists at the time.
impl WaveformSource for alloc::boxed::Box<dyn WaveformSource> {
    fn phase_table(&self, mode_id: u8, temp_c: i32) -> Option<&[u8]> {
        (**self).phase_table(mode_id, temp_c)
    }
}

/// Where the packed frame goes — the **source window**.
///
/// On the real device this is the EBC's framebuffer window: the board data
/// puts `win1 buf` at `0x6BF00000` with 9 MiB (`E-043b`). It holds the
/// frame in the factory's *source* format — 16-bit words, four 4-bit greys
/// each — and it is what the host-side transformation reads.
pub trait FrameSink {
    /// The source window, as 16-bit words.
    fn window(&mut self) -> &mut [u16];
}

/// Where the drive codes go — the **EBC's image buffer**.
///
/// The EBC reads **one byte per source word, per phase**: the four 2-bit
/// drive codes of that phase (`full_win_mode_data_change` @`0xC05A1EA8`).
/// The factory's output index is reset at every phase boundary
/// (`movlt ip, #0` @`0xC05A1FFC`), so the buffer is `phases × bytes-per-frame`
/// long and the EBC reads the slice of the phase it is driving.
pub trait CodeSink {
    /// The bytes the drive codes are written into.
    fn codes(&mut self) -> &mut [u8];
}

/// The panel driver.
#[derive(Debug)]
pub struct Rk29Panel<H, W> {
    hal: H,
    waveform: W,
    driver: EbcDriver,
    geometry: PanelGeometry,
    /// The panel temperature in °C — the waveform tables are indexed by it.
    temperature_c: i32,
    /// The window/DSP geometry the EBC is programmed with.
    window: WinDsp,
    /// The address the EBC reads the frame from.
    ///
    /// This is the **DSP buffer** the driver hands to the EBC — not the
    /// framebuffer window the frame is composed in. It is the buffer's
    /// **physical** address: the EBC reads the frame from a kernel-heap
    /// buffer in System RAM by DMA, and this kernel is linked at a physical
    /// address, so no translation is applied; see
    /// [`texet_platform_rk29::ebc::image_address_is_usable`].
    image_address: u32,
    /// The two 4-bpp payloads the factory's **mode 3** path addresses.
    ///
    /// Mode 3 never runs the host transform: it points `REG 0x24` at the
    /// previous frame's payload and `REG 0x28` at the current one, feeds the
    /// LUT to the aperture, and starts the frame with its ending. Both values
    /// are **physical** addresses of 4-bpp frames. When this is set and the
    /// refresh resolves to mode 3, the driver writes that pair once and does
    /// not write the single image address or the frame-start address.
    image_pair: Option<(u32, u32)>,
    /// The scan parameters the EBC is programmed with (`REG 0x0C`…`0x1C`).
    ///
    /// The factory computes these from the board's own `ebc_info` block; the
    /// values here are that block's, so they are the panel's own.
    scan: PanelScan,
    scan_ctrl_preprogrammed: bool,
    /// How the frame path ends — the factory's two endings.
    ///
    /// The default is the factory's **whole-page** form (`REG 0x3C = 0x8028`,
    /// `REG 0x00 = 0xFD`). The **ending** of this driver's sequence is the
    /// factory's own bytes (`E-269`,
    /// `research/eink/EBC-FRAME-ENDING.md`); the golden
    /// `tests/golden/panel-sequence.txt` pins it. A caller that knows the
    /// runtime count states the other form with [`Self::set_frame_tail`].
    frame_tail: FrameTail,
}

impl<H, W> Rk29Panel<H, W> {
    /// Creates a driver for the TB-176FL's panel.
    ///
    /// `window` is the window/DSP geometry the EBC is programmed with; the
    /// driver does not guess it, because most of its fields are still
    /// `UNKNOWN` (see `research/eink/EBC-REFRESH-SEQUENCE.md` §3).
    ///
    /// **`temperature_c` is the panel temperature the refresh is planned
    /// for, and it must be the same number the plan was built with.** The
    /// driver reads the waveform *record* of the band that temperature falls
    /// into (`band_index`), so a driver that planned at one temperature and
    /// read the table of another would stage a waveform the plan does not
    /// describe — and would stage **more** phases than the plan's buffer
    /// holds. It is an argument and not a default for that reason: a default
    /// is a number nobody sets (`E-300`).
    pub fn new(
        hal: H,
        waveform: W,
        window: WinDsp,
        image_address: u32,
        temperature_c: i32,
    ) -> Self {
        Rk29Panel {
            hal,
            waveform,
            driver: EbcDriver::tb176fl(),
            geometry: PanelGeometry::TB176FL,
            temperature_c,
            window,
            image_address,
            image_pair: None,
            scan: PanelScan::tb176fl(),
            scan_ctrl_preprogrammed: false,
            frame_tail: FrameTail::ModeGroup,
        }
    }

    /// Points the **mode 3** path at two 4-bpp payloads: previous, current.
    ///
    /// The factory's mode-3 branch leaves the pair in place and starts the
    /// frame with its ending: there is no single-address write and no separate
    /// frame-start write on that path. The addresses must be physical payloads
    /// the EBC may read; the caller owns that check.
    pub fn use_image_pair(&mut self, previous: u32, current: u32) {
        self.image_pair = Some((previous, current));
    }

    /// Keeps the power-on `REG 0x04` value instead of rewriting it per frame.
    /// Call only after programming it for this power cycle.
    pub fn use_preprogrammed_scan_ctrl(&mut self) {
        self.scan_ctrl_preprogrammed = true;
    }

    /// The hardware abstraction the driver programs.
    pub fn hal(&self) -> &H {
        &self.hal
    }

    /// The same, mutably — what a caller needs to **read** the hardware
    /// back. Reading is a `&mut` operation on the HAL (it is the same bus the
    /// writes go through), and a panel whose writes are all reported green
    /// still has to be able to say what its registers hold afterwards
    /// (board53: the frame completes and the glass does not move).
    pub fn hal_mut(&mut self) -> &mut H {
        &mut self.hal
    }

    /// The address the EBC reads the frame from.
    pub fn image_address(&self) -> u32 {
        self.image_address
    }

    /// The panel temperature the driver plans with.
    pub fn temperature_c(&self) -> i32 {
        self.temperature_c
    }

    /// Sets the panel temperature (°C) and returns the phase counts that go
    /// with it — the vendor's measured counts, per waveform table.
    pub fn set_temperature(&mut self, temp_c: i32) -> texet_eink_core::PhaseCounts {
        self.temperature_c = temp_c;
        let counts = waveform::compositor_phase_counts(temp_c);
        texet_eink_core::PhaseCounts {
            full: counts.full,
            partial: counts.partial,
            fast_mono: counts.fast_mono,
        }
    }

    /// The frame's ending: the factory's whole-page form unless the caller
    /// knows the runtime count.
    ///
    /// The factory ends a frame in one of **two** ways, and which one it
    /// takes depends on the runtime chunk count it has staged
    /// (`research/unknown-aspects-wave2/EBC-DSP-0x1000.md` §4–§5; the
    /// encodings themselves live in
    /// [`texet_platform_rk29::ebc::FrameTail`], and the factory's own bytes
    /// are in `research/eink/EBC-FRAME-ENDING.md`, `E-269`):
    ///
    /// * the **whole-page** ending — `REG 0x3C = 0x8028`, `REG 0x00 = 0xFC`
    ///   then `0xFD` — taken when the **remaining** count is **greater than
    ///   64**, i.e. a whole 4 KiB page of the phase table was staged
    ///   (`VERIFIED`);
    /// * the **count** ending — `REG 0x3C = (count << 9) | 0x28`,
    ///   `REG 0x00 = ((count - 1) << 2) & 0xFF` then that word with bit 0
    ///   set — taken when the count is **64 or less**, i.e. a short tail was
    ///   staged (`VERIFIED`).
    ///
    /// The count is measured in **64-byte chunks** — one phase block each:
    /// the factory's copy loops move `count << 6` bytes, or `count << 4`
    /// words (`VERIFIED`). That this chunk count is the number of **phases**
    /// the frame drives is `INFERRED` (the same note, §7); the project takes
    /// the count from the vendor's own phase count for the mode
    /// ([`texet_platform_rk29::waveform::vendor_phase_count`]).
    ///
    /// For the mode this firmware drives — `Full` (`EPD_FULL_GL16`, mode 3) —
    /// that count is **54** phases at 22 °C, so that frame takes the **count**
    /// ending: [`FrameTail::Count(54)`.
    ///
    /// `FrameTail::Count(64)` is the whole-page form byte for byte
    /// (`(64 << 9) | 0x28 == 0x8028` and `((64 - 1) << 2) & 0xFF == 0xFC`), so
    /// one expression covers both endings.
    ///
    /// The default is [`FrameTail::ModeGroup`] — the whole-page form.
    pub fn frame_tail(&self) -> FrameTail {
        self.frame_tail
    }

    /// Sets the frame's ending.
    ///
    /// The caller states the ending the factory would use for the frame it is
    /// about to drive; [`Self::frame_tail`] describes the two paths and what
    /// the count means. The default is the factory's whole-page form; a
    /// caller that changes it changes what the panel is told.
    pub fn set_frame_tail(&mut self, tail: FrameTail) {
        self.frame_tail = tail;
    }
}

impl<H: EbcHal<Error: core::fmt::Debug>, W: WaveformSource> Rk29Panel<H, W> {
    /// Programs the EBC for a refresh and runs it.
    ///
    /// The order is the factory driver's: the plan is checked against the
    /// waveform first (a mode without a waveform is refused), then the
    /// registers are written and the refresh is acknowledged.
    pub fn drive(&mut self, plan: &RefreshPlan) -> Result<u32, BackendError> {
        let mode_id = vendor_mode_for(plan.mode).ok_or(BackendError::UnsupportedMode(plan.mode))?;
        // The mission's rule: never drive a mode whose waveform we do not have.
        if self
            .waveform
            .phase_table(mode_id.get(), self.temperature_c)
            .is_none()
        {
            return Err(BackendError::NoWaveform(plan.mode));
        }

        // The factory driver has two phases: it *prepares* the panel (the
        // scan parameters, the window/DSP geometry) and then *updates* it
        // (DSP control, image address, and the control words that start the
        // frame). This driver does the same, minus the waveform application
        // itself - the EBC's DSP does that.
        //
        // The order of the writes is this project's own (the factory writes
        // the scan/window block at probe time and `REG 0x04` at power-up,
        // not per frame); the *registers* and their values are the factory's
        // (`research/eink/EBC-REFRESH-SEQUENCE.md`). The frame's closing
        // ending is the factory's byte for byte (`E-269`,
        // `research/eink/EBC-FRAME-ENDING.md`).
        //
        // The order is: the scan block `0x0C`..`0x1C`, the line count, the
        // scan control, the window block `0x20`..`0x38`, the line count
        // again - and then the frame: the DSP word, the line count, the
        // image address pair, the line count, the address with the start
        // flag, and the ending's control words.
        //
        // The factory does **not** clear the border registers: its
        // `ebc_border_set` is never called, so this driver does not either.
        self.driver
            .program_panel_scan(&mut self.hal, self.scan)
            .map_err(|e| BackendError::Transport(format!("{e:?}")))?;
        self.driver
            .program_line_count(&mut self.hal)
            .map_err(|e| BackendError::Transport(format!("{e:?}")))?;
        if !self.scan_ctrl_preprogrammed {
            self.driver
                .program_scan_ctrl(&mut self.hal)
                .map_err(|e| BackendError::Transport(format!("{e:?}")))?;
        }
        self.driver
            .program_win_dsp(&mut self.hal, self.window)
            .map_err(|e| BackendError::Transport(format!("{e:?}")))?;
        self.driver
            .program_line_count(&mut self.hal)
            .map_err(|e| BackendError::Transport(format!("{e:?}")))?;

        let dsp_word = mode_id.dsp_ctrl_word();
        self.driver
            .program_dsp_word(&mut self.hal, dsp_word)
            .map_err(|e| BackendError::Transport(format!("{e:?}")))?;
        self.driver
            .program_line_count(&mut self.hal)
            .map_err(|e| BackendError::Transport(format!("{e:?}")))?;
        // **Two paths, one register pair.** Mode 3 — the mode this firmware
        // selects for a full refresh — is the factory's *image* path: it points
        // `REG 0x24` at the previous 4-bpp payload and `REG 0x28` at the current
        // one, and starts the frame with the ending below. Every other mode goes
        // through the host transform and is addressed by the single image
        // address (E-239). Board72 and Board73 both filled a phase-major code
        // array and pointed `0x24` at it while selecting mode 3 — a buffer that
        // path never reads (report §15–17).
        let mode3_pair = match (mode_id.get(), self.image_pair) {
            (3, Some((previous, current))) => Some((previous, current)),
            _ => None,
        };
        if let Some((previous, current)) = mode3_pair {
            self.driver
                .program_image_addr(&mut self.hal, previous, current)
                .map_err(|e| BackendError::Transport(format!("{e:?}")))?;
            self.driver
                .program_line_count(&mut self.hal)
                .map_err(|e| BackendError::Transport(format!("{e:?}")))?;
        } else {
            self.driver
                .program_image_addr(&mut self.hal, self.image_address, 0)
                .map_err(|e| BackendError::Transport(format!("{e:?}")))?;
            self.driver
                .program_line_count(&mut self.hal)
                .map_err(|e| BackendError::Transport(format!("{e:?}")))?;
            // The frame starts when the image address is written: the factory's
            // `ebc_frame_start` points the EBC at the frame's buffer (E-239).
            self.driver
                .program_frame_start(&mut self.hal, self.image_address)
                .map_err(|e| BackendError::Transport(format!("{e:?}")))?;
        }
        // The frame path's ending — the factory's, five writes, byte for
        // byte (`E-269`, `research/eink/EBC-FRAME-ENDING.md`): the control
        // word `REG 0x3C`, the DSP word `REG 0x08`, the top control word
        // `REG 0x00` with bit 0 **clear**, the line count `REG 0x50`, and
        // the top control word again with bit 0 **set**. Which of the
        // factory's two endings it is depends on the runtime chunk count
        // (see `Self::frame_tail`): the whole-page form — `0x3C = 0x8028`,
        // `0x00 = 0xFC` then `0xFD` — on its **full-page** branch (a whole
        // 4 KiB page was staged), and the count form — `0x3C = (count << 9) |
        // 0x28`, `0x00 = ((count - 1) << 2) & 0xFF` then that word with bit
        // 0 set — on the *tail* branch, which copies a short frame. The
        // default is the whole-page form; a caller that knows the runtime
        // count states it with `set_frame_tail`.
        self.driver
            .program_frame_go(&mut self.hal, dsp_word, self.frame_tail)
            .map_err(|e| BackendError::Transport(format!("{e:?}")))?;

        let status = self
            .hal
            .wait_irq()
            .map_err(|e| BackendError::Transport(format!("{e:?}")))?;
        // The factory's **acknowledge** — five writes to `REG 0x3C`, then the
        // completion write. The factory's interrupt handler (`rk29_ebc_irq`,
        // file `0x19B918`…`0x19B9FC`) keeps the interrupt shadow in its own
        // structure and writes *that* — never the register's own value; the
        // register is read only to test the frame-done bit. The shadow is
        // the word the ending above wrote to `REG 0x3C`, so the five words
        // follow from it (`E-270`, `research/eink/wave3/EBC-IRQ.md`).
        self.driver
            .acknowledge_frame(&mut self.hal, self.frame_tail.irq_control())
            .map_err(|e| BackendError::Transport(format!("{e:?}")))?;
        self.driver
            .write_completion(&mut self.hal)
            .map_err(|e| BackendError::Transport(format!("{e:?}")))?;
        Ok(status)
    }
}

impl<H: EbcHal<Error: core::fmt::Debug>, W: WaveformSource> Rk29Panel<H, W> {
    /// The phase table the driver would use for a refresh mode at its own
    /// temperature.
    ///
    /// `None` means the mode has no waveform at this temperature, and the
    /// driver must then refuse the update. This is the same lookup
    /// [`Self::transform`] performs; it is exposed so that the *parts* of
    /// the driver's work can be measured separately (the host benchmark in
    /// `apps/eink-bench` measures the packing and the drive-code generation
    /// apart) without re-implementing the lookup.
    pub fn phase_table(&self, mode: RefreshMode) -> Option<&[u8]> {
        let mode_id = vendor_mode_for(mode)?;
        self.waveform.phase_table(mode_id.get(), self.temperature_c)
    }

    /// Repacks a frame into the **source** window's word format and hands it
    /// to the sink.
    ///
    /// This is the *framebuffer* format: 16-bit words, four 4-bit greys each
    /// (`pack_gray4_frame`). It is **not** what the EBC reads: the EBC's own
    /// image buffer holds one byte per source word — the four 2-bit drive
    /// codes that `waveform::apply_phase_lut` produces from this source
    /// window and the phase's table (`research/eink/EBC-REFRESH-SEQUENCE.md`
    /// §3c). The factory fills that second buffer in `ebc_frame_start`, right
    /// after writing the image address; a backend that cannot run the
    /// transformation yet points the EBC at a buffer it has not filled.
    /// The **whole** host-side chain: the frame is packed into the source
    /// window, the phase table is applied to it, and the resulting drive
    /// codes land in the EBC's image buffer — one byte per source word, per
    /// phase.
    ///
    /// This is what the factory does after writing the image address
    /// (`ebc_frame_start` @`0xC05A27BC` calls `full_win_mode_data_change`
    /// @`0xC05A1EA8`).
    ///
    /// `lanes` is the per-source-word lane array — one 16-bit word per
    /// source word. **Whether it changes the codes depends on the table:**
    /// the **RST** row's expanded table is a broadcast (every lane of a
    /// level's word holds the same code, `E-141`), but the tables the
    /// compositor drives are **not** broadcasts — the board's own `0xD1`
    /// table drives all sixteen levels with a code per lane (`E-280`).
    /// The driver passes the array the factory derives (`E-143`), which is
    /// what the factory itself does; what the DSP *means* by the codes is
    /// still `UNKNOWN`.
    pub fn transform<Sink: FrameSink, Codes: CodeSink>(
        &self,
        frame: &Frame,
        lanes: &[u16],
        source_window: &mut Sink,
        codes: &mut Codes,
        plan: &RefreshPlan,
    ) -> bool {
        if !self.publish(frame, source_window) {
            return false;
        }
        let mode_id = match vendor_mode_for(plan.mode) {
            Some(id) => id.get(),
            None => return false,
        };
        let table = match self.waveform.phase_table(mode_id, self.temperature_c) {
            Some(table) => table,
            None => return false,
        };
        // The **window** decides how many words this refresh covers, not the
        // frame: the EBC scans the geometry it was programmed with — 896 rows
        // here, against the panel's 800 — so a window sized for the frame alone
        // would leave the controller reading past the codes it was given. The
        // frame fills the rows it has; the rest keep what the caller wrote.
        let words = source_window.window().len();
        if words == 0 || lanes.len() < words {
            return false;
        }
        let source = source_window.window();
        let phases = usize::from(plan.mechanism.phases);
        // **The table must be the one the plan describes.**
        //
        // The board's own container holds one record per band, and the driver
        // reads the record of the band the panel's temperature falls into. If
        // that record carries a different number of phases than the plan
        // expects, the two do not describe the same refresh — and the wrong
        // one is silently applied, because a longer table still *fits* the
        // buffer and only its first `phases` phases are used. The refresh
        // would then be driven with a waveform the plan never described.
        //
        // That is not a hypothetical: the driver and the plan once named
        // different temperatures (20 °C and 22 °C), and the bands they chose
        // carry 57 and 54 phases (`E-300`). The driver **refuses** instead.
        //
        // A **stand-in** — the QEMU model's synthetic table — is exempt: it
        // is one table for every mode, and it is not the waveform.
        if !self.waveform.is_stand_in() {
            let table_phases = table.len() / 64;
            if table_phases != phases {
                return false;
            }
        }
        let buffer = codes.codes();
        // The buffer may be **larger** than this refresh needs.
        //
        // It is sized for the panel's longest table — the GC16 row's 54
        // phases at 22 °C — while a shorter mode writes only its own phases
        // into it: the fast monochrome pass runs **ten** (`E-280`). The codes
        // are laid out phase by phase, so the first `words × phases` bytes
        // are this refresh's, and that is what the EBC reads.
        if buffer.len() < words * phases {
            return false;
        }
        waveform::apply_phase_table(source, &lanes[..words], table, phases, buffer)
    }

    pub fn publish<Sink: FrameSink>(&self, frame: &Frame, sink: &mut Sink) -> bool {
        if frame.format() != PixelFormat::Gray4 {
            return false;
        }
        let dims = frame.dims();
        let words = (dims.width as usize * dims.height as usize) / PixelWord::PIXELS;
        let window = sink.window();
        if window.len() < words {
            return false;
        }
        // **Straight into the window.**
        //
        // The packing used to build a temporary word array and copy it over —
        // 240 KB per refresh, on a heap whose allocator never frees. The
        // window *is* the destination, so the copy was a copy of nothing.
        texet_platform_rk29::ebc::pack_gray4_frame(
            frame.data(),
            dims.width as usize,
            dims.height as usize,
            &mut window[..words],
        )
    }
}

impl<H: EbcHal<Error: Debug>, W: WaveformSource> PanelBackend for Rk29Panel<H, W> {
    fn refresh(&mut self, frame: &Frame, plan: &RefreshPlan) -> Result<(), BackendError> {
        if !plan.update_possible {
            return Err(BackendError::NoWaveform(plan.mode));
        }
        // The frame itself is published by the caller, which owns the
        // framebuffer window; this call only drives the panel.
        let _ = frame;
        self.drive(plan)?;
        Ok(())
    }

    fn dims(&self) -> Dimensions {
        Dimensions {
            width: self.geometry.width as u32,
            height: self.geometry.height as u32,
        }
    }

    fn name(&self) -> &str {
        "rk29xx-ebc"
    }
}

/// The vendor mode id the factory dispatcher uses for a compositor refresh
/// mode.
pub fn mode_id_for(mode: RefreshMode) -> Option<u8> {
    vendor_mode_for(mode).map(|id| id.get())
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;
    use alloc::vec::Vec;
    use texet_common::Rect;
    use texet_eink_core::{MechanismProfile, WaveformProfile};
    use texet_platform_rk29::regs;

    /// A HAL that records every register write, so the driver's sequence can
    /// be compared with the factory one.
    #[derive(Debug, Default)]
    struct FakeHal {
        writes: Vec<(u16, u32)>,
    }

    impl EbcHal for FakeHal {
        type Error = core::convert::Infallible;

        fn write_reg(&mut self, offset: u16, value: u32) -> Result<(), Self::Error> {
            self.writes.push((offset, value));
            Ok(())
        }

        fn read_reg(&mut self, _offset: u16) -> Result<u32, Self::Error> {
            Ok(0)
        }

        fn wait_irq(&mut self) -> Result<u32, Self::Error> {
            Ok(regs::IRQ_FRAME_DONE)
        }
    }

    /// A waveform source that only knows one mode.
    struct OneMode(u8);

    impl WaveformSource for OneMode {
        fn phase_table(&self, mode_id: u8, _temp_c: i32) -> Option<&[u8]> {
            if mode_id == self.0 {
                Some(&[0u8; 64])
            } else {
                None
            }
        }

        /// One table for every mode and every temperature — a stand-in, not
        /// the board's own waveform.
        fn is_stand_in(&self) -> bool {
            true
        }
    }

    fn plan(mode: RefreshMode) -> RefreshPlan {
        RefreshPlan {
            mode,
            waveform: WaveformProfile::Full,
            mechanism: MechanismProfile::for_refresh_mode(mode),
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

    fn window() -> WinDsp {
        WinDsp {
            control: 0,
            win2_low: 0,
            win2_high: 0,
            win3_height: 800,
            win3_width: 600,
            win5_a: 20,
            win5_b: 0,
            win5_c: 0,
        }
    }

    #[test]
    fn the_driver_writes_the_factory_sequence() {
        // Mode 3 is `EPD_FULL_GL16` — the sixteen-level GC16 waveform the
        // full refresh reads (`E-280`).
        let mut panel = Rk29Panel::new(FakeHal::default(), OneMode(3), window(), 0x6BF0_0000, 22);
        panel
            .drive(&plan(RefreshMode::Full))
            .expect("the refresh runs");
        let hal = panel.hal;
        let offsets: Vec<u16> = hal.writes.iter().map(|(o, _)| *o).collect();
        assert_eq!(
            offsets,
            vec![
                // prepare: the scan block, the line count, the scan/timing
                // control, the window/DSP block, the line count
                regs::SCAN_PARAM_1, // 0x0C
                regs::SCAN_PARAM_2, // 0x10
                regs::SCAN_PARAM_3, // 0x14
                regs::SCAN_PARAM_4, // 0x18
                regs::SCAN_PARAM_5, // 0x1C
                regs::LINE_COUNT,   // 0x50
                regs::SCAN_CTRL,    // 0x04 scan/timing
                regs::WIN_DSP,      // 0x20 window/DSP
                regs::WIN_DSP_2,    // 0x2C
                regs::WIN_DSP_3,    // 0x30
                regs::WIN_DSP_4,    // 0x34
                regs::WIN_DSP_5,    // 0x38
                regs::LINE_COUNT,   // 0x50
                // update: the DSP control, the line count, the frame
                // address, the line count, the address with the start flag
                regs::DSP_CTRL,     // 0x08
                regs::LINE_COUNT,   // 0x50
                regs::IMAGE_ADDR,   // 0x24
                regs::IMAGE_ADDR_2, // 0x28
                regs::LINE_COUNT,   // 0x50
                regs::IMAGE_ADDR,   // 0x24 with the start flag
                regs::IMAGE_ADDR_2, // 0x28
                // and the factory's ending: the control word, the DSP word,
                // the top control word (bit 0 clear), the line count, and
                // the top control word again (bit 0 set)
                regs::IRQ_STATUS, // 0x3C
                regs::DSP_CTRL,   // 0x08 the shadowed word
                regs::TOP_CTRL,   // 0x00 the go, bit 0 clear
                regs::LINE_COUNT, // 0x50
                regs::TOP_CTRL,   // 0x00 the go, bit 0 set
                // and the factory's acknowledge: five writes to REG 0x3C,
                // each carrying the accumulated shadow
                regs::IRQ_STATUS, // 0x3C
                regs::IRQ_STATUS, // 0x3C
                regs::IRQ_STATUS, // 0x3C
                regs::IRQ_STATUS, // 0x3C
                regs::IRQ_STATUS, // 0x3C
                regs::LINE_COUNT, // 0x50 completion
            ]
        );
        // the image address is the buffer's **physical** address, written as
        // it is — the factory's `+0xA0000000` is its own virtual→physical
        // conversion, and this kernel has no virtual layer (E-239).
        assert!(
            hal.writes
                .iter()
                .any(|(o, v)| *o == regs::IMAGE_ADDR && *v == 0x6BF0_0000u32)
        );
        // the second address word is zero, as the factory writes it
        assert!(
            hal.writes
                .iter()
                .any(|(o, v)| *o == regs::IMAGE_ADDR_2 && *v == 0)
        );
        // the completion write is "all lines"
        assert!(
            hal.writes
                .iter()
                .any(|(o, v)| *o == regs::LINE_COUNT && *v == regs::LINE_COUNT_ALL)
        );
    }

    /// The **map** and the **driver** must not drift apart.
    ///
    /// The map in `texet_platform_rk29::regs` is what the engineering console
    /// shows: every register this project knows, when the factory writes it
    /// and where the claim comes from. The driver is what actually writes the
    /// controller. If the driver writes a register the map does not name, the
    /// map is out of date — and if the map names a register that nobody
    /// writes, that register must be one the factory never writes either
    /// (the border registers: their clearing operation exists, but its slot
    /// is never called).
    ///
    /// This is the check that keeps the console's map honest: it runs the
    /// **real** driver, through the real recording HAL, and compares what it
    /// wrote with what the map claims.
    #[test]
    fn the_map_and_the_driver_agree() {
        let mut panel = Rk29Panel::new(FakeHal::default(), OneMode(3), window(), 0x6BF0_0000, 22);
        panel
            .drive(&plan(RefreshMode::Full))
            .expect("the refresh runs");
        let hal = panel.hal;
        let written: Vec<u16> = hal.writes.iter().map(|(offset, _)| *offset).collect();

        // Every write lands on a register the map names.
        for offset in &written {
            assert!(
                regs::REGISTERS.iter().any(|r| r.offset == *offset),
                "the driver writes 0x{offset:02X}, and the map does not name it"
            );
        }

        // And every map row the driver does not write is one the factory
        // does not write either.
        for row in regs::REGISTERS {
            if written.contains(&row.offset) {
                continue;
            }
            assert_eq!(
                row.factory,
                regs::FactoryRole::NeverCalled,
                "the map names {}, but neither the factory nor our driver writes it",
                row.name
            );
        }
    }

    #[test]
    fn a_mode_without_a_waveform_is_refused() {
        let mut panel = Rk29Panel::new(FakeHal::default(), OneMode(2), window(), 0x6BF0_0000, 22);
        // the partial mode is id 7, and the source only knows id 2
        let err = panel.drive(&plan(RefreshMode::Partial)).unwrap_err();
        assert_eq!(err, BackendError::NoWaveform(RefreshMode::Partial));
        // nothing was written to the panel
        assert!(panel.hal.writes.is_empty());
    }

    #[test]
    fn a_frame_is_repacked_into_the_panel_format() {
        let dims = Dimensions {
            width: 4,
            height: 2,
        };
        let mut frame = Frame::new(dims, PixelFormat::Gray4);
        frame.data_mut()[0] = 0x21; // x0 = 1, x1 = 2
        frame.data_mut()[1] = 0x43; // x2 = 3, x3 = 4
        frame.data_mut()[2] = 0x65; // row 1: x0 = 5, x1 = 6
        frame.data_mut()[3] = 0x87; // x1 = 8, x2 = 7

        struct Window(Vec<u16>);
        impl FrameSink for Window {
            fn window(&mut self) -> &mut [u16] {
                &mut self.0
            }
        }
        let mut sink = Window(vec![0; 2]);
        let panel = Rk29Panel::new(FakeHal::default(), OneMode(2), window(), 0x6BF0_0000, 22);
        assert!(panel.publish(&frame, &mut sink));
        assert_eq!(sink.0[0], 0x4321);
        assert_eq!(sink.0[1], 0x8765);
    }
}
