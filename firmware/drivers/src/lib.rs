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
use alloc::string::String;
use core::fmt::Debug;

use texet_common::Dimensions;
use texet_eink_compositor::{BackendError, PanelBackend};
use texet_eink_core::{Frame, PixelFormat, RefreshMode, RefreshPlan};
use texet_platform_rk29::dspram::{PHASE_BYTES, PHASES_PER_PAGE};
use texet_platform_rk29::ebc::{
    EbcDriver, EbcHal, FrameTail, PanelGeometry, PanelScan, PixelWord, WinDsp,
    image_address_is_usable,
};
use texet_platform_rk29::mode::ModeId;
use texet_platform_rk29::regs;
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

/// The two fallible points before each page's GO in a paged frame.
#[derive(Debug)]
pub enum PagedStep {
    Stage(usize),
    BeforeGo { first: bool },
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
    first_white_reset: bool,
    /// How the frame path ends — the factory's two endings.
    ///
    /// The default is the factory's **whole-page** form (`REG 0x3C = 0x8028`,
    /// `REG 0x00 = 0xFD`). The **ending** of this driver's sequence is the
    /// factory's own bytes (`E-269`,
    /// `research/eink/EBC-FRAME-ENDING.md`); the golden
    /// `tests/golden/panel-sequence.txt` pins it. A caller that knows the
    /// runtime count states the other form with [`Self::set_frame_tail`].
    frame_tail: FrameTail,
    /// The one-shot permission to keep the geometry a completed reset wrote.
    ///
    /// Set only by Self::arm_geometry_reuse, after a reset that finished every
    /// page and a read-back that matched the board's own constants, and taken
    /// exactly once by Self::take_geometry_reuse at the start of one Home
    /// attempt. A permission that is taken but never spent is dropped with the
    /// attempt: it cannot reach a second frame, a new instance or another mode.
    geometry_reuse_armed: bool,
    // OEM ebc_info+0xdc retains GO across completed paged frames.
    paged_go: bool,
    /// The permission as it reaches the **frame** that will use it.
    ///
    /// Armed immediately before that frame's drive and cleared after it, so the
    /// skip is bounded by one call even if the drive fails. Consumed by
    /// prepare_frame before its first write.
    geometry_reuse_frame: bool,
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
            first_white_reset: false,
            frame_tail: FrameTail::ModeGroup,
            geometry_reuse_armed: false,
            paged_go: false,
            geometry_reuse_frame: false,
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

    /// Grants **one** frame the right to keep the geometry already in the EBC.
    ///
    /// The caller may grant this only after a reset completed every page and
    /// after it read the ten geometry words back and found them equal to
    /// PanelScan::tb176fl and WinDsp::tb176fl. The grant is not a mode: it is
    /// taken once, spent by one frame, and a frame that never runs leaves
    /// nothing behind.
    pub fn arm_geometry_reuse(&mut self) {
        self.geometry_reuse_armed = true;
    }

    /// Takes the grant, if one is outstanding — the attempt's own copy.
    pub fn take_geometry_reuse(&mut self) -> bool {
        core::mem::replace(&mut self.geometry_reuse_armed, false)
    }

    /// Makes the **next** drive keep the geometry; that drive clears it.
    pub fn arm_geometry_reuse_for_frame(&mut self) {
        self.geometry_reuse_frame = true;
    }

    /// Drops an unspent frame grant — always safe, and always called.
    pub fn disarm_geometry_reuse(&mut self) {
        self.geometry_reuse_frame = false;
    }

    /// OEM probe C05A460C/4614: the very first white descriptor has no
    /// history. Both DMA inputs read slot zero; the spare slot is still
    /// validated separately. Consumed on the next paged attempt, even on error.
    pub fn arm_first_white_reset(&mut self) {
        self.first_white_reset = true;
    }

    /// Drops everything the **previous frame** left in the driver.
    ///
    /// A run that serves several experiments in one boot keeps its HAL and
    /// its waveform; the per-attempt state does not survive: the image pair,
    /// the one-shot geometry grant and the frame tail are set by the drive
    /// that is about to run, and a second drive that inherited them could
    /// address the first frame's buffers or keep a geometry it never read
    /// back. The panel's own registers are programmed afresh by every frame;
    /// this is only the driver's memory of the last one.
    pub fn reset_for_new_experiment(&mut self) {
        self.image_pair = None;
        self.first_white_reset = false;
        self.geometry_reuse_armed = false;
        self.paged_go = false;
        self.geometry_reuse_frame = false;
        self.frame_tail = FrameTail::ModeGroup;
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

        // Prepare, then update; the prepare half is shared with the reset.
        let dsp_word = mode_id.dsp_ctrl_word();
        // **Taken before the first write.** A frame that ends early for any
        // reason afterwards cannot leave the grant behind: it is spent here.
        let reuse_geometry = core::mem::replace(&mut self.geometry_reuse_frame, false);
        self.prepare_frame(dsp_word, reuse_geometry)?;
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
        // The factory's five-write ending; `frame_tail` picks its form.
        self.write_ending(
            dsp_word,
            self.frame_tail,
            self.frame_tail.top_control() & !1,
            || Ok(()),
        )?;

        let status = self
            .hal
            .wait_irq()
            .map_err(|e| BackendError::Transport(format!("{e:?}")))?;
        // The factory's acknowledge: five `REG 0x3C` writes, then completion.
        self.acknowledge(self.frame_tail.irq_control())?;
        Ok(status)
    }

    /// The factory's prepare half (`EBC-REFRESH-SEQUENCE.md`), shared.
    fn prepare_frame(&mut self, dsp_word: u32, reuse_geometry: bool) -> Result<(), BackendError> {
        if !reuse_geometry {
            self.driver
                .program_panel_scan(&mut self.hal, self.scan)
                .map_err(transport_error)?;
        }
        self.program_line_count()?;
        if !self.scan_ctrl_preprogrammed {
            self.driver
                .program_scan_ctrl(&mut self.hal)
                .map_err(transport_error)?;
        }
        if !reuse_geometry {
            self.driver
                .program_win_dsp(&mut self.hal, self.window)
                .map_err(transport_error)?;
        }
        self.program_line_count()?;
        self.driver
            .program_dsp_word(&mut self.hal, dsp_word)
            .map_err(transport_error)?;
        self.program_line_count()
    }

    /// `REG 0x50 = 0xFFFF`.
    fn program_line_count(&mut self) -> Result<(), BackendError> {
        self.driver
            .program_line_count(&mut self.hal)
            .map_err(transport_error)
    }

    /// The factory's five-write ending (`E-269`). `first_top` is the first
    /// `REG 0x00` word: `top & !1` for one frame; a reset continuation keeps
    /// the running GO bit (`0x19AB1C`…`0x19AB74`).
    fn write_ending(
        &mut self,
        dsp_shadow: u32,
        tail: FrameTail,
        first_top: u32,
        before_go: impl FnOnce() -> Result<(), BackendError>,
    ) -> Result<(), BackendError> {
        let hal = &mut self.hal;
        hal.write_reg(regs::IRQ_STATUS, tail.irq_control())
            .map_err(transport_error)?;
        hal.write_reg(regs::DSP_CTRL, tail.dsp_ctrl_word(dsp_shadow))
            .map_err(transport_error)?;
        // Continuations can carry GO even in the first TOP_CTRL word.
        let mut before_go = Some(before_go);
        if first_top & 1 != 0 {
            before_go.take().unwrap()()?;
        }
        hal.write_reg(regs::TOP_CTRL, first_top)
            .map_err(transport_error)?;
        hal.write_reg(regs::LINE_COUNT, regs::LINE_COUNT_ALL)
            .map_err(transport_error)?;
        if let Some(admit) = before_go {
            admit()?;
        }
        hal.write_reg(regs::TOP_CTRL, tail.top_control())
            .map_err(transport_error)
    }

    /// The factory's acknowledge (`E-270`): five `REG 0x3C` writes, then
    /// `REG 0x50 = 0xFFFF`.
    fn acknowledge(&mut self, shadow: u32) -> Result<(), BackendError> {
        self.driver
            .acknowledge_frame(&mut self.hal, shadow)
            .map_err(transport_error)?;
        self.program_line_count()
    }

    /// OEM mode-5 (`EPD_FULL_GLD16`) reset. The pair is validated and written
    /// once (`0x19AA6C`); the table must be exactly `total_phases × 64` bytes
    /// (157 at 22 °C). `stage_page(page)` stages that page (short for the
    /// tail), then each page takes the ending (GO), a fresh frame-done IRQ and
    /// the acknowledge. >64 remaining is whole-page; the final page — 64
    /// included — the count ending (`REG 0x08` bit 27 clear, `E-269`). Page 0
    /// writes `0xFC → 0xFD`; continuations keep GO bit 0 (`0x71 → 0x71`).
    pub fn reset_panel(
        &mut self,
        previous: u32,
        current: u32,
        total_phases: u32,
        stage_page: impl FnMut(usize) -> Result<(), &'static str>,
    ) -> Result<(), BackendError> {
        self.drive_paged(RESET_MODE, previous, current, total_phases, stage_page)
    }

    /// A **paged** frame of any mode -- the shape the reset uses, opened to the
    /// mode a caller names.
    ///
    /// The factory ends a frame in two forms depending on the chunks it staged,
    /// and a table longer than one 4 KiB page is driven page by page: stage,
    /// end with GO, wait for a fresh frame-done, acknowledge, repeat. Mode 5
    /// (the reset) was the first user; mode 1 -- the row the factory draws its
    /// own full frame through -- is the second, and it is why this is a function
    /// with a mode rather than the reset's private loop.
    pub fn drive_paged(
        &mut self,
        mode: ModeId,
        previous: u32,
        current: u32,
        total_phases: u32,
        mut stage_page: impl FnMut(usize) -> Result<(), &'static str>,
    ) -> Result<(), BackendError> {
        self.drive_paged_checked(mode, previous, current, total_phases, |step| match step {
            PagedStep::Stage(page) => stage_page(page),
            PagedStep::BeforeGo { .. } => Ok(()),
        })
    }

    /// Like drive_paged, with a fallible admission check after staging and
    /// before writing any TOP_CTRL word with GO set.
    pub fn drive_paged_checked(
        &mut self,
        mode: ModeId,
        previous: u32,
        current: u32,
        total_phases: u32,
        mut step: impl FnMut(PagedStep) -> Result<(), &'static str>,
    ) -> Result<(), BackendError> {
        // Consume before validation: a failed drive must not grant the next one reuse.
        let reuse = core::mem::take(&mut self.geometry_reuse_frame) && mode == HOME_MODE;
        let first_white = core::mem::take(&mut self.first_white_reset) && mode == RESET_MODE;
        let what = if mode.get() == RESET_MODE.get() {
            "reset"
        } else {
            "paged"
        };
        validate_image_pair(previous, current)
            .map_err(|message| BackendError::Transport(format!("{what}: {message}")))?;
        let expected = (total_phases as usize)
            .checked_mul(PHASE_BYTES)
            .filter(|bytes| *bytes > 0)
            .ok_or_else(|| BackendError::Transport(format!("{what}: bad phase count")))?;
        let table = self
            .waveform
            .phase_table(mode.get(), self.temperature_c)
            .ok_or_else(|| {
                BackendError::Transport(format!("{what}: no mode-{} waveform", mode.get()))
            })?;
        if table.len() != expected {
            return Err(BackendError::Transport(format!(
                "{what}: mode {} table is {} bytes, not {expected}",
                mode.get(),
                table.len()
            )));
        }

        let dsp_word = mode.dsp_ctrl_word();
        // The reset always programs the geometry: it is where the values the
        // first Home may keep come from.
        if reuse && self.scan_ctrl_preprogrammed {
            // OEM C05A2130 starts at DSP_CTRL (C05A1E4C). Skip the two
            // +0x50 writes belonging to the omitted geometry blocks.
            self.driver
                .program_dsp_word(&mut self.hal, dsp_word)
                .map_err(transport_error)?;
            self.program_line_count()?;
        } else {
            self.prepare_frame(dsp_word, reuse)?;
        }
        // **Two forms, and the mode decides which.**
        //
        // The factory's `ebc_register_update` writes the **pair** before its
        // per-mode switch: `0x19A1A8`–`0x19A1C4` reads `+0x170` (the history)
        // and `+0x174` (the frame being handed over), takes each descriptor's
        // physical address at `+4`, and calls the board hook at `+0x14` —
        // `ebc_image_addr_set`, `0x199E7C`/`0x199E8C`. So `REG 0x24` is the
        // **history** and `REG 0x28` the **pending** frame for every mode that
        // reaches that function, mode 1 included; the `(buffer, 0)` form is
        // `ebc_frame_start`'s (`0x19A82C`/`0x19A83C`), which the factory's
        // **mode-0** branch uses, not the paged image modes.
        //
        // Board80 sent the pair and Board82 sent `(current, 0)`; both were
        // wrong on the glass, and Board80's shear is now explained by the
        // tiling alone (896 rows of 300 B read as 600 of 448). Pairing the
        // vendor's form with the vendor's tiling is the unchanged-variable
        // step: the reset keeps its pair, mode 1 takes the vendor's pair, and
        // every other paged branch keeps the single form it had.
        let (addr_a, addr_b) = if first_white {
            (previous, previous)
        } else if mode == RESET_MODE || mode == HOME_MODE {
            (previous, current)
        } else {
            (current, 0)
        };
        self.driver
            .program_image_addr(&mut self.hal, addr_a, addr_b)
            .map_err(transport_error)?;
        self.program_line_count()?;

        self.require_frame_done_clear()?;
        let mut remaining = total_phases;
        let mut page = 0usize;
        let mut running_top_bit0 = u32::from(mode.get() == HOME_MODE.get() && self.paged_go);
        self.paged_go = false;
        while remaining > 0 {
            self.hal.page_checkpoint(page, false);
            step(PagedStep::Stage(page)).map_err(|message| {
                BackendError::Transport(format!("{what} page {page}: {message}"))
            })?;
            let tail = if remaining > PHASES_PER_PAGE as u32 {
                FrameTail::ModeGroup
            } else {
                FrameTail::Count(remaining)
            };
            let top = tail.top_control();
            self.write_ending(dsp_word, tail, (top & !1) | running_top_bit0, || {
                step(PagedStep::BeforeGo { first: page == 0 }).map_err(|message| {
                    BackendError::Transport(format!("{what} before GO: {message}"))
                })
            })?;
            running_top_bit0 = top & 1;
            let status = self
                .hal
                .wait_irq()
                .map_err(|e| BackendError::Transport(format!("{what} page {page}: {e:?}")))?;
            if status & regs::IRQ_FRAME_DONE == 0 {
                return Err(BackendError::Transport(format!(
                    "{what} page {page}: no frame-done bit"
                )));
            }
            self.acknowledge(tail.irq_control())?;
            self.require_frame_done_clear()?;
            self.hal.page_checkpoint(page, true);
            remaining -= remaining.min(PHASES_PER_PAGE as u32);
            page += 1;
        }
        self.paged_go = running_top_bit0 != 0;
        Ok(())
    }

    /// `REG 0x3C`'s frame-done bit must be clear before a page starts: a set
    /// bit is stale, and the acknowledge leaves it clear.
    fn require_frame_done_clear(&mut self) -> Result<(), BackendError> {
        let status = self
            .hal
            .read_reg(regs::IRQ_STATUS)
            .map_err(transport_error)?;
        if status & regs::IRQ_FRAME_DONE != 0 {
            return Err(BackendError::Transport(String::from(
                "the frame-done flag is stale",
            )));
        }
        Ok(())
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

/// The vendor's mode 5, `EPD_FULL_GLD16` — the only RST-form record
/// (`E-273`), 157 phases at 22 °C.
const RESET_MODE: ModeId = ModeId::new(5).unwrap();

/// The vendor's mode 1, `EPD_FULL` — the framework's full-refresh id, and the
/// mode the factory gives the pair form (`0x19A1A8`–`0x19A1C4`).
const HOME_MODE: ModeId = ModeId::new(1).unwrap();

/// One EBC image payload: the factory's 600 × 448 (800 px + 96 pad, two
/// pixels per byte) 4 bpp frame (`pack_image_payload`).
pub const PANEL_IMAGE_PAYLOAD_BYTES: u32 = 600 * 448;

fn transport_error<E: Debug>(error: E) -> BackendError {
    BackendError::Transport(format!("{error:?}"))
}

fn validate_payload_range(address: u32) -> Result<u32, &'static str> {
    if !address.is_multiple_of(4) {
        return Err("payload address is not 4-byte aligned");
    }
    let end = address
        .checked_add(PANEL_IMAGE_PAYLOAD_BYTES)
        .ok_or("payload range overflows")?;
    if !image_address_is_usable(address) || !image_address_is_usable(end - 1) {
        return Err("payload range is outside System RAM");
    }
    Ok(end)
}

/// Validates a `(previous, current)` 4-bpp pair: 4-byte aligned, both full
/// [`PANEL_IMAGE_PAYLOAD_BYTES`] ranges inside RAM, non-overlapping.
pub fn validate_image_pair(previous: u32, current: u32) -> Result<(), &'static str> {
    let previous_end = validate_payload_range(previous)?;
    let current_end = validate_payload_range(current)?;
    if previous < current_end && current < previous_end {
        return Err("previous and current payload ranges overlap");
    }
    Ok(())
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

    const RESET_PREVIOUS: u32 = 0x6100_0000;
    const RESET_CURRENT: u32 = 0x6104_2000;

    fn fake_panel<W: WaveformSource>(waveform: W) -> Rk29Panel<FakeHal, W> {
        Rk29Panel::new(FakeHal::default(), waveform, window(), 0x6BF0_0000, 22)
    }

    /// A HAL that records writes and can fail, omit or stale the frame-done
    /// IRQ, so the reset's stop conditions can be exercised.
    #[derive(Debug, Default)]
    struct FlakyHal {
        writes: Vec<(u16, u32)>,
        irq_calls: usize,
        fail_irq_on: Option<usize>,
        status: Option<u32>,
        read_status: Option<u32>,
    }

    impl EbcHal for FlakyHal {
        type Error = &'static str;

        fn write_reg(&mut self, offset: u16, value: u32) -> Result<(), Self::Error> {
            self.writes.push((offset, value));
            Ok(())
        }

        fn read_reg(&mut self, _offset: u16) -> Result<u32, Self::Error> {
            Ok(self.read_status.unwrap_or(0))
        }

        fn wait_irq(&mut self) -> Result<u32, Self::Error> {
            self.irq_calls += 1;
            if self.fail_irq_on == Some(self.irq_calls) {
                return Err("simulated EBC timeout");
            }
            Ok(self.status.unwrap_or(regs::IRQ_FRAME_DONE))
        }
    }

    fn flaky_panel(hal: FlakyHal) -> Rk29Panel<FlakyHal, SyntheticWaveform> {
        Rk29Panel::new(hal, SyntheticWaveform::new(157), window(), 0x6BF0_0000, 22)
    }

    fn written_values(writes: &[(u16, u32)], offset: u16) -> Vec<u32> {
        writes
            .iter()
            .filter(|(o, _)| *o == offset)
            .map(|(_, v)| *v)
            .collect()
    }

    #[test]
    fn paged_geometry_grant_removes_only_ten_writes_and_expires_on_failure() {
        let mut panel = fake_panel(SyntheticWaveform::new(54));
        let drive = |panel: &mut Rk29Panel<_, _>, current| {
            panel.drive_paged_checked(HOME_MODE, RESET_PREVIOUS, current, 54, |_| Ok(()))
        };
        panel
            .reset_panel(RESET_PREVIOUS, RESET_CURRENT, 54, |_| Ok(()))
            .unwrap();
        panel.hal.writes.clear();
        drive(&mut panel, RESET_CURRENT).unwrap();
        let full = core::mem::take(&mut panel.hal.writes);
        panel.arm_geometry_reuse_for_frame();
        drive(&mut panel, RESET_CURRENT).unwrap();
        let mut expected = full.clone();
        expected.retain(|(offset, _)| !matches!(*offset, 0x0c..=0x20 | 0x2c..=0x38));
        assert_eq!(full.len() - expected.len(), 10);
        assert_eq!(panel.hal.writes, expected);
        panel.hal.writes.clear();
        drive(&mut panel, RESET_CURRENT).unwrap();
        assert_eq!(panel.hal.writes, full);
        panel.arm_geometry_reuse_for_frame();
        assert!(drive(&mut panel, RESET_CURRENT + 1).is_err());
        assert!(!panel.geometry_reuse_frame);
    }

    #[test]
    fn preprogrammed_home_starts_at_oem_dsp_and_preserves_the_suffix() {
        let mut panel = fake_panel(SyntheticWaveform::new(54));
        panel.use_preprogrammed_scan_ctrl();
        panel
            .reset_panel(RESET_PREVIOUS, RESET_CURRENT, 54, |_| Ok(()))
            .unwrap();
        panel.hal.writes.clear();
        let drive = |panel: &mut Rk29Panel<FakeHal, _>| {
            panel
                .drive_paged_checked(HOME_MODE, RESET_PREVIOUS, RESET_CURRENT, 54, |_| Ok(()))
                .unwrap();
            core::mem::take(&mut panel.hal.writes)
        };
        let full = drive(&mut panel);
        panel.arm_geometry_reuse_for_frame();
        let home = drive(&mut panel);
        assert_eq!(home, full[12..]);
        assert_eq!(
            &home[..5],
            &[
                (0x08, 0xd803_0000),
                (0x50, 0xffff),
                (0x24, RESET_PREVIOUS),
                (0x28, RESET_CURRENT),
                (0x50, 0xffff),
            ]
        );
        assert_eq!(drive(&mut panel), full);
    }

    #[test]
    fn first_white_descriptor_is_retained_and_the_spare_is_still_validated() {
        let mut panel = fake_panel(SyntheticWaveform::new(54));
        panel.arm_first_white_reset();
        assert!(
            panel
                .reset_panel(RESET_PREVIOUS, RESET_PREVIOUS, 54, |_| Ok(()))
                .is_err()
        );
        assert!(panel.hal.writes.is_empty());
        for first in [false, true, false] {
            if first {
                panel.arm_first_white_reset();
            }
            panel
                .reset_panel(RESET_PREVIOUS, RESET_CURRENT, 54, |_| Ok(()))
                .unwrap();
            let trace = core::mem::take(&mut panel.hal.writes);
            assert_eq!(written_values(&trace, regs::IMAGE_ADDR), [RESET_PREVIOUS]);
            assert_eq!(
                written_values(&trace, regs::IMAGE_ADDR_2),
                [if first { RESET_PREVIOUS } else { RESET_CURRENT }]
            );
        }
        panel.arm_first_white_reset();
        panel
            .drive_paged_checked(HOME_MODE, RESET_PREVIOUS, RESET_CURRENT, 54, |_| Ok(()))
            .unwrap();
        assert_eq!(
            written_values(&panel.hal.writes, regs::IMAGE_ADDR_2),
            [RESET_CURRENT]
        );
    }

    #[test]
    fn home_carries_completed_go_but_never_skips_admission() {
        for refuse in [false, true] {
            let mut panel = fake_panel(SyntheticWaveform::new(54));
            panel
                .reset_panel(RESET_PREVIOUS, RESET_CURRENT, 54, |_| Ok(()))
                .unwrap();
            panel.hal.writes.clear();
            panel.arm_geometry_reuse_for_frame();
            let result =
                panel.drive_paged_checked(HOME_MODE, RESET_PREVIOUS, RESET_CURRENT, 54, |step| {
                    if refuse && matches!(step, PagedStep::BeforeGo { .. }) {
                        Err("blocked")
                    } else {
                        Ok(())
                    }
                });
            assert_eq!(result.is_err(), refuse);
            let top = written_values(&panel.hal.writes, regs::TOP_CTRL);
            assert_eq!(top, if refuse { vec![] } else { vec![0xd5, 0xd5] });
            panel.reset_for_new_experiment();
            assert!(!panel.paged_go);
        }
    }

    /// 157 phases stage 64/64/29, 64 as one page; the pair is written once
    /// and every page is started and acknowledged in order.
    #[test]
    fn the_reset_schedule_is_exact() {
        for (total, pages, dsp, top) in [
            (
                157u32,
                vec![0usize, 1, 2],
                vec![0xD803_0000, 0xD803_0000, 0xD803_0000, 0xD003_0000],
                vec![0x00FC, 0x00FD, 0x00FD, 0x00FD, 0x0071, 0x0071],
            ),
            (
                64,
                vec![0],
                vec![0xD803_0000, 0xD003_0000],
                vec![0x00FC, 0x00FD],
            ),
        ] {
            let mut panel = fake_panel(SyntheticWaveform::new(total as usize));
            let mut staged = Vec::new();
            panel
                .reset_panel(RESET_PREVIOUS, RESET_CURRENT, total, |page| {
                    staged.push(page);
                    Ok(())
                })
                .expect("the reset runs");
            assert_eq!(staged, pages);
            let w = &panel.hal.writes;
            assert_eq!(w.len(), 18 + pages.len() * 11);
            // The prepare block is `drive`'s (golden-pinned); the pair is
            // written once at its head and never again between pages.
            assert_eq!(w[0].0, regs::SCAN_PARAM_1);
            assert_eq!(
                &w[15..17],
                &[
                    (regs::IMAGE_ADDR, RESET_PREVIOUS),
                    (regs::IMAGE_ADDR_2, RESET_CURRENT),
                ]
            );
            assert_eq!(written_values(w, regs::IMAGE_ADDR), vec![RESET_PREVIOUS]);
            assert_eq!(written_values(w, regs::IMAGE_ADDR_2), vec![RESET_CURRENT]);
            assert_eq!(written_values(w, regs::DSP_CTRL), dsp);
            assert_eq!(written_values(w, regs::TOP_CTRL), top);
            let irq = written_values(w, regs::IRQ_STATUS);
            assert_eq!(irq.len(), pages.len() * 6);
            if total == 157 {
                assert_eq!(irq[12], 0x3A28, "the 29-phase tail's control word");
            }
        }
    }

    /// Bad pairs and bad tables are refused before any register is written.
    #[test]
    fn a_reset_refuses_bad_inputs() {
        for (previous, current) in [
            (0x5FFF_F000u32, RESET_CURRENT),
            (0x6100_0001u32, RESET_CURRENT),
            (RESET_PREVIOUS, RESET_PREVIOUS + 4),
            (0x6BDD_0000u32, RESET_CURRENT),
        ] {
            let mut panel = fake_panel(SyntheticWaveform::new(157));
            assert!(
                panel
                    .reset_panel(previous, current, 157, |_| Ok(()))
                    .is_err()
            );
            assert!(panel.hal.writes.is_empty());
        }
        let mut missing = fake_panel(OneMode(3));
        assert!(
            missing
                .reset_panel(RESET_PREVIOUS, RESET_CURRENT, 157, |_| Ok(()))
                .is_err()
        );
        assert!(missing.hal.writes.is_empty());
        let mut mismatched = fake_panel(SyntheticWaveform::new(54));
        assert!(
            mismatched
                .reset_panel(RESET_PREVIOUS, RESET_CURRENT, 157, |_| Ok(()))
                .is_err()
        );
        assert!(mismatched.hal.writes.is_empty());
    }

    /// A failed interrupt stops the reset: the failed page is not
    /// acknowledged and the next page is not staged.
    #[test]
    fn a_reset_stops_on_a_failed_interrupt() {
        let mut panel = flaky_panel(FlakyHal {
            fail_irq_on: Some(2),
            ..FlakyHal::default()
        });
        let mut pages = Vec::new();
        assert!(
            panel
                .reset_panel(RESET_PREVIOUS, RESET_CURRENT, 157, |page| {
                    pages.push(page);
                    Ok(())
                })
                .is_err()
        );
        assert_eq!(pages, vec![0, 1]);
        let w = &panel.hal.writes;
        assert_eq!(
            written_values(w, regs::IRQ_STATUS),
            vec![0x8028, 0x8068, 0x80E8, 0x81E8, 0x81F8, 0x81E8, 0x8028]
        );
        assert!(!written_values(w, regs::TOP_CTRL).contains(&0x0071));

        // A frame-done bit already set before the first page is stale, not
        // a fresh completion, so the reset refuses to start.
        let mut stale = flaky_panel(FlakyHal {
            read_status: Some(regs::IRQ_FRAME_DONE),
            ..FlakyHal::default()
        });
        assert!(
            stale
                .reset_panel(RESET_PREVIOUS, RESET_CURRENT, 157, |_| Ok(()))
                .is_err()
        );
        assert!(written_values(&stale.hal.writes, regs::TOP_CTRL).is_empty());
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

    /// The vendor's pair form, and only where the vendor uses it.
    ///
    /// `ebc_register_update` writes `0x24` = history and `0x28` = pending
    /// before its per-mode switch (`0x19A1A8`-`0x19A1C4`); the `(buffer, 0)`
    /// form belongs to `ebc_frame_start`, which the factory's mode-0 branch
    /// uses. Mode 1 is the full-refresh row this revision drives, so it takes
    /// the pair; a non-target mode keeps the single form it had.
    #[test]
    fn mode_one_carries_the_vendor_pair_and_other_modes_keep_the_single_form() {
        const PREVIOUS: u32 = 0x6000_0000;
        const CURRENT: u32 = 0x6005_0000;

        let mut panel = Rk29Panel::new(FakeHal::default(), OneMode(1), window(), 0x6BF0_0000, 22);
        panel
            .drive_paged(ModeId::new(1).unwrap(), PREVIOUS, CURRENT, 1, |_| Ok(()))
            .expect("mode 1 with a one-phase table");
        let addresses: Vec<(u16, u32)> = panel
            .hal
            .writes
            .iter()
            .copied()
            .filter(|(offset, _)| *offset == regs::IMAGE_ADDR || *offset == regs::IMAGE_ADDR_2)
            .collect();
        assert_eq!(
            addresses,
            vec![(regs::IMAGE_ADDR, PREVIOUS), (regs::IMAGE_ADDR_2, CURRENT)]
        );

        let mut panel = Rk29Panel::new(FakeHal::default(), OneMode(6), window(), 0x6BF0_0000, 22);
        panel
            .drive_paged(ModeId::new(6).unwrap(), PREVIOUS, CURRENT, 1, |_| Ok(()))
            .expect("mode 6 with a one-phase table");
        let addresses: Vec<(u16, u32)> = panel
            .hal
            .writes
            .iter()
            .copied()
            .filter(|(offset, _)| *offset == regs::IMAGE_ADDR || *offset == regs::IMAGE_ADDR_2)
            .collect();
        assert_eq!(
            addresses,
            vec![(regs::IMAGE_ADDR, CURRENT), (regs::IMAGE_ADDR_2, 0)]
        );
    }

    #[test]
    fn refusing_a_continuation_blocks_its_first_go_write() {
        let mut panel = flaky_panel(FlakyHal::default());
        let mut staged = Vec::new();
        let error = panel
            .drive_paged_checked(RESET_MODE, RESET_PREVIOUS, RESET_CURRENT, 157, |step| {
                match step {
                    PagedStep::Stage(page) => staged.push(page),
                    PagedStep::BeforeGo { first: true } => assert_eq!(staged, [0]),
                    PagedStep::BeforeGo { first: false } => {
                        assert_eq!(staged, [0, 1]);
                        return Err("selector changed");
                    }
                }
                Ok(())
            })
            .unwrap_err();
        assert_eq!(
            error,
            BackendError::Transport("reset before GO: selector changed".into())
        );
        assert_eq!(
            written_values(&panel.hal.writes, regs::TOP_CTRL),
            [0xFC, 0xFD]
        );
        assert_eq!(panel.hal.irq_calls, 1);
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
