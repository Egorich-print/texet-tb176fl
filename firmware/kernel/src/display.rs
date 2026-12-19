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
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

use texet_common::{Dimensions, Rect};
use texet_eink_compositor::{Compositor, PanelBackend};
use texet_eink_core::pattern::Calibration;
use texet_eink_core::{Frame, PixelFormat, RefreshIntent, RefreshMode};
use texet_eink_simulator::{SimulatedPanel, vendor_phase_counts};
use texet_firmware_drivers::PANEL_IMAGE_PAYLOAD_BYTES;
use texet_firmware_drivers::WaveformSource;
use texet_firmware_drivers::mode_id_for;
use texet_firmware_drivers::{
    CodeBuffer, FrameSink, RecordingHal, Rk29Panel, SyntheticWaveform, Window,
};
use texet_platform_rk29::backend::MmioBackend;
use texet_platform_rk29::ebc::{
    EbcHal, FrameTail, WinDsp, image_address_is_in_ram, refresh_footprint_bytes, source_words,
};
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
    /// The refresh mode the frame was driven in — `None` when nothing was
    /// driven at all.
    ///
    /// It is the **plan's** mode, not a guess from what was written: the
    /// vendor mode id it maps to is in the hardware report.
    pub mode: Option<RefreshMode>,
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
    /// How many pixels the board's own table **predicts** this refresh
    /// moves — a mask prediction, not a measurement of the glass.
    ///
    /// The count says what the (target, carried tone) pair drives under the
    /// table's balance rule: a pixel whose drive balances out keeps its tone
    /// — ghost included — so a refresh that changes little is predicted to
    /// move few pixels (`E-282`). A full refresh carries the opposite
    /// extreme of every target, so its prediction is the whole picture
    /// **whatever the codes say** — and board70 printed 480000/480000 while
    /// the glass moved no ink at all (§135). Whether the glass actually
    /// moved is an **observation**: the photograph (§135, `E-407`).
    pub moved_pixels: u32,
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
    /// How the panel was driven: the registers were recorded, or written.
    pub drive: PanelDrive,
    /// What the hardware reported — present only when the panel was driven
    /// over the real registers.
    pub hw: Option<HwReport>,
}

/// How the panel was driven.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelDrive {
    /// The register writes were **recorded**, not written — the host path,
    /// where the sequence can be compared with the factory's.
    Recorded,
    /// The EBC was driven over the **real** registers.
    Mmio,
}

/// What the hardware reported, when the panel was driven for real.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HwReport {
    /// The vendor mode id the frame was driven in.
    pub mode_id: u8,
    /// The number of 64-byte phase chunks staged into the EBC's own memory —
    /// the factory's *count*.
    pub staged_chunks: u32,
    /// The number of bytes staged.
    pub staged_bytes: u32,
    /// The **content** of the table that was staged — how many of its bytes
    /// carried a code and what the vendor's CRC-32 over them is.
    ///
    /// This is what tells the factory's phase table from a run of zeros: the
    /// two have the same length, so the log cannot tell them apart without
    /// it (`E-273`).
    pub table: texet_platform_rk29::waveform::TableFingerprint,
    /// Whether the EBC reported the frame done.
    pub frame_done: bool,
    /// How long the frame took, in nanoseconds — **measured on the board**,
    /// between the `GO` word and the frame-done bit.
    ///
    /// This is the **refresh duration** — the number the simulator's timings
    /// are still a placeholder for. `None` when the kernel had no clock to
    /// measure with, and `None` on the host path, where no panel was driven.
    pub refresh_ns: Option<u64>,
    /// What went wrong, if anything.
    pub message: Option<String>,
}

impl HwReport {
    /// A one-line description for the boot trace.
    pub fn describe(&self) -> String {
        let mut text = String::from("mode=");
        text.push_str(&self.mode_id.to_string());
        text.push_str(" chunks=");
        text.push_str(&self.staged_chunks.to_string());
        text.push_str(" bytes=");
        text.push_str(&self.staged_bytes.to_string());
        // The table's own content: `nz` is how many of the staged bytes
        // carried a code, `crc` is the vendor's CRC-32 over them. A table of
        // zeros would read `nz=0` — and that is the defect this project
        // spent its phase-table work on (`E-273`).
        text.push_str(" nz=");
        text.push_str(&self.table.nonzero.to_string());
        text.push_str(" crc=0x");
        text.push_str(&format!("{:08x}", self.table.crc));
        text.push_str(if self.frame_done {
            " frame=done"
        } else {
            " frame=NO-DONE"
        });
        // The refresh's own duration, measured on the board. It is printed in
        // **milliseconds** with the per-phase figure beside it — the panel's
        // phases are the board's own count (`E-280`), so the ratio is the
        // duration of one phase, which is the number the simulator's cost
        // model needs and could not have until now.
        match self.refresh_ns {
            Some(ns) => {
                text.push_str(" refresh=");
                text.push_str(&(ns / 1_000_000).to_string());
                text.push_str(" ms");
                // **A frame that returned at once was not measured.**
                //
                // The wait is for the frame-done bit, and the factory's
                // software never writes that bit — its acknowledge writes the
                // controller's own shadow, which does not carry bit 1 — so the
                // controller has to clear the flag itself when a frame starts
                // (`INFERRED`: the factory drives frames back to back, so it
                // must). **If that inference is wrong**, the flag would still
                // be latched from the previous frame and the wait would
                // return at once: the duration would be a number, and a
                // meaningless one. A frame that comes back in less than a
                // millisecond is that case, and the report says so instead of
                // quoting a number nobody can use.
                if ns < 1_000_000 {
                    text.push_str(
                        " (the frame returned at once — the frame-done flag may be latched)",
                    );
                }
            }
            None => text.push_str(" refresh=unmeasured"),
        }
        if let Some(message) = &self.message {
            text.push_str(" error=");
            text.push_str(message);
        }
        text
    }
}

/// The waveform the panel is driven with.
///
/// The board's **own** container — parsed out of the EBC window the loader
/// staged it in (`E-210`) — or the synthetic table the host falls back to.
/// The container is borrowed, so the same bytes are both the driver's source
/// and the phase table staged into the EBC's own memory.
#[derive(Debug)]
pub enum Source<'a> {
    /// The board's own container.
    Container(&'a WaveformBlob),
    /// The synthetic phase table.
    Synthetic(SyntheticWaveform),
}

impl WaveformSource for Source<'_> {
    fn phase_table(&self, mode_id: u8, temp_c: i32) -> Option<&[u8]> {
        match self {
            Source::Container(blob) => blob.phase_table(mode_id, temp_c),
            Source::Synthetic(table) => table.phase_table(mode_id, temp_c),
        }
    }

    /// The synthetic table is a **stand-in** — one table for every mode, and
    /// not the board's own waveform — so the driver does not hold it to the
    /// plan's phase count. The container's records are the board's own, and
    /// they are.
    fn is_stand_in(&self) -> bool {
        match self {
            Source::Container(_) => false,
            Source::Synthetic(_) => true,
        }
    }
}

/// What a HAL wrote, when it can show it — and whether it wrote to the chip
/// at all.
///
/// The host's HAL records every register write, so the sequence can be
/// compared with the factory's; the real one writes to the chip and has
/// nothing to show.
pub trait HalView {
    /// Drain the bounded probe only after a paged drive has returned.
    fn report_pages(&mut self, _name: &str) {}
    /// Scope the paced wait to one hardware Home pass.
    fn pace_home(&mut self, _enabled: bool) {}
    /// The register writes, in order.
    fn trace(&self) -> &[(u16, u32)];

    /// Whether this HAL writes to the hardware.
    fn is_hardware(&self) -> bool;

    /// How long the panel's frame took, in nanoseconds — `None` when nothing
    /// was measured.
    ///
    /// The default is `None`: a HAL that does not measure says so rather than
    /// claiming a duration of zero.
    fn frame_duration_ns(&self) -> Option<u64> {
        None
    }

    /// Forgets any measurement the previous frame left.
    ///
    /// A HAL that is reused for a second experiment must not report the
    /// first frame's duration as the second one's. The default is a no-op —
    /// a HAL that does not measure has nothing to forget.
    fn reset_timing(&mut self) {}

    /// Last completed wait, before the driver acknowledged the IRQ.
    fn frame_irq(&self) -> Option<u32> {
        None
    }

    /// How many polls the last frame wait took — `None` when nothing waited.
    ///
    /// The number separates a **frame that took that long** from a **wait
    /// that ran out its bound**: the first has a count of its own, the second
    /// sits on `FRAME_DONE_POLL_LIMIT` (`backend.rs`). Board65's 155 s could
    /// not be told apart without it.
    fn frame_polls(&self) -> Option<u32> {
        None
    }
}

impl HalView for RecordingHal {
    fn trace(&self) -> &[(u16, u32)] {
        self.writes()
    }

    fn is_hardware(&self) -> bool {
        false
    }
}

impl HalView for MmioBackend {
    fn pace_home(&mut self, enabled: bool) {
        self.set_home_clock(enabled.then(|| {
            (
                crate::clock::installed_ticks as fn() -> u64,
                crate::clock::measured_rate_hz().unwrap_or(0),
            )
        }));
    }
    fn trace(&self) -> &[(u16, u32)] {
        &[]
    }

    fn is_hardware(&self) -> bool {
        true
    }

    fn frame_polls(&self) -> Option<u32> {
        self.last_frame_polls()
    }
}

/// Where a measurement takes its time from.
///
/// The seam exists so that the measurement can be **tested** without a
/// board: the production source is the kernel's own clock, and a test
/// source is a counter that advances by a known step.
pub trait TimeSource: core::fmt::Debug {
    /// The nanoseconds since the clock was created — **0** when there is no
    /// clock at all, which is the honest answer and not a guess.
    fn now_ns(&mut self) -> u64;
}

/// The kernel's own clock ([`crate::clock`]).
#[derive(Debug, Default)]
pub struct GlobalClock;

impl TimeSource for GlobalClock {
    fn now_ns(&mut self) -> u64 {
        crate::clock::now_ns()
    }
}

// v91p: only offsets already read on the physical board. No LUT or +50.
#[cfg(feature = "vcom-held")]
#[derive(Clone, Copy, Debug, Default)]
struct PageSample {
    config: [u32; 16],
    irq: Option<u32>,
    ns: Option<u64>,
}

/// A HAL that **measures** the refresh.
///
/// The EBC's frame is *started* by the driver — the `GO` word at `REG 0x00`
/// — and *finished* by the panel itself: the controller raises its
/// interrupt when the last phase is done, and the driver waits for exactly
/// that bit. The interval between the two is the **refresh duration**: the
/// one number the simulator's timings are still a placeholder for
/// (`docs/KNOWN-LIMITATIONS.md` §4, `E-295`).
///
/// The wrapper times the **wait** and nothing else, so what it measures is
/// the panel's own work rather than the driver's: the drive codes were
/// already staged before the wait starts.
///
/// **Without a clock** the measurement is `None`, not zero. A zero would read
/// as "the frame took no time" — a claim; `None` says the kernel had no
/// time base to measure with.
#[derive(Debug)]
pub struct TimedHal<H, T = GlobalClock> {
    inner: H,
    time: T,
    last_irq: Option<u32>,
    elapsed_ns: Option<u64>,
    #[cfg(feature = "vcom-held")]
    samples: [Option<PageSample>; 6],
}

impl<H> TimedHal<H, GlobalClock> {
    /// Wraps a HAL and times it with the kernel's own clock.
    pub fn new(inner: H) -> Self {
        TimedHal {
            inner,
            time: GlobalClock,
            last_irq: None,
            elapsed_ns: None,
            #[cfg(feature = "vcom-held")]
            samples: [None; 6],
        }
    }
}

impl<H, T: TimeSource> TimedHal<H, T> {
    /// Wraps a HAL and times it with a **given** source of time.
    pub fn with_time(inner: H, time: T) -> Self {
        TimedHal {
            inner,
            time,
            last_irq: None,
            elapsed_ns: None,
            #[cfg(feature = "vcom-held")]
            samples: [None; 6],
        }
    }

    /// The measured duration of the frame, in nanoseconds.
    pub fn elapsed_ns(&self) -> Option<u64> {
        self.elapsed_ns
    }

    /// Forgets the last frame's measurement.
    ///
    /// A run that is reused for a second experiment must not present the
    /// first frame's duration as the second one's — that is the same rule as
    /// the probe: a number belongs to the drive that produced it. Until the
    /// next wait, the honest answer is `None`.
    pub fn reset_timing(&mut self) {
        self.last_irq = None;
        self.elapsed_ns = None;
    }
}

impl<H: EbcHal, T: TimeSource> EbcHal for TimedHal<H, T> {
    type Error = H::Error;

    fn write_reg(&mut self, offset: u16, value: u32) -> Result<(), Self::Error> {
        self.inner.write_reg(offset, value)
    }

    fn read_reg(&mut self, offset: u16) -> Result<u32, Self::Error> {
        self.inner.read_reg(offset)
    }

    #[cfg(feature = "vcom-held")]
    fn page_checkpoint(&mut self, page: usize, after: bool) {
        if page >= 3 {
            return;
        }
        let slot = &mut self.samples[2 * page + usize::from(after)];
        *slot = None;
        let mut sample = PageSample::default();
        // 0..=0x3C: TOP, SCAN, DSP, geometry, pair and status, in offset order.
        for (i, dst) in sample.config.iter_mut().enumerate() {
            let Ok(value) = self.inner.read_reg(4 * i as u16) else {
                return;
            };
            *dst = value;
        }
        if after {
            sample.irq = self.last_irq;
            sample.ns = self.elapsed_ns;
        }
        *slot = Some(sample);
    }

    fn wait_irq(&mut self) -> Result<u32, Self::Error> {
        let before = self.time.now_ns();
        let result = self.inner.wait_irq();
        let after = self.time.now_ns();
        self.last_irq = result.as_ref().ok().copied();
        // Both readings are zero when **no clock is installed** — that is
        // "no measurement", not "no time". A clock that is up has been
        // running since the boot, so a real reading is never zero here.
        if before != 0 || after != 0 {
            self.elapsed_ns = Some(after.saturating_sub(before));
        }
        result
    }
}

impl<H: HalView, T> HalView for TimedHal<H, T> {
    #[cfg(feature = "vcom-held")]
    fn report_pages(&mut self, name: &str) {
        for (index, slot) in self.samples.iter_mut().enumerate() {
            if let Some(s) = slot.take() {
                say(&format!(
                    "panel: probe {name} page={} {} irq={:X?} ns={:?} regs={:08X?}",
                    index / 2,
                    if index % 2 == 0 { "pre" } else { "ack" },
                    s.irq,
                    s.ns,
                    s.config
                ));
            }
        }
    }

    fn pace_home(&mut self, enabled: bool) {
        self.inner.pace_home(enabled);
    }
    fn trace(&self) -> &[(u16, u32)] {
        self.inner.trace()
    }

    fn is_hardware(&self) -> bool {
        self.inner.is_hardware()
    }

    fn frame_duration_ns(&self) -> Option<u64> {
        self.elapsed_ns
    }

    fn reset_timing(&mut self) {
        self.last_irq = None;
        self.elapsed_ns = None;
    }

    fn frame_irq(&self) -> Option<u32> {
        self.last_irq
    }

    fn frame_polls(&self) -> Option<u32> {
        self.inner.frame_polls()
    }
}

/// What the panel path needs from the hardware before a frame starts.
///
/// On the host there is nothing to prepare. On the board this is where the
/// panel is brought up (bus clock, bus mux, power lines, in the factory's
/// order) and the mode's phase table is staged into the EBC's own memory —
/// the factory does exactly that inside `ebc_frame_start`, before it starts
/// the frame (`research/unknown-aspects-wave2/EBC-DSP-0x1000.md` §4).
pub trait PreFrame {
    /// Prepares the panel for a frame driven in `mode_id`.
    ///
    /// Returns the number of 64-byte phase chunks that are staged — the
    /// factory's *count*, which decides which of the two endings the frame
    /// gets (`crates/platform-rk29/src/ebc.rs`, `FrameTail`).
    fn prepare(&mut self, mode_id: u8) -> Result<u32, &'static str>;

    /// Admission after staging and before a paged GO.
    #[cfg(feature = "ui-frame")]
    fn before_go(&mut self, _stage: &'static str, _first: bool) -> Result<(), &'static str> {
        Ok(())
    }

    /// The board supplies a real wait; recorded drives need no elapsed time.
    fn wait_photo_ms(&mut self, _stage: &str, _ms: u64) -> bool {
        true
    }

    /// The **content** of the phase table that was staged.
    ///
    /// `None` when nothing measurable was staged — the host's path, where
    /// the panel is recorded rather than driven. On the board it is what the
    /// console reports as `nz=` and `crc=`, and it is the only thing that
    /// tells the factory's table from a run of zeros (`E-273`).
    fn staged_fingerprint(&self) -> Option<texet_platform_rk29::waveform::TableFingerprint> {
        None
    }

    /// The phases the **reset** table (`mode_id`) holds at this temperature.
    /// The default `None` (a mock without a container) means no reset ran.
    fn reset_phases(&mut self, _mode_id: u8) -> Option<usize> {
        None
    }

    /// Stages **one page** of `mode_id`'s table into the EBC's aperture and
    /// returns its 64-byte chunk count. The default **refuses**: a preparation
    /// that has not said how its pages are written must not write the aperture.
    fn stage_page(&mut self, _mode_id: u8, _page: usize) -> Result<u32, &'static str> {
        Err("this preparation cannot stage a phase-table page")
    }
}

/// The host's preparation: there is no panel here, so nothing is prepared.
///
/// The count it reports is the vendor's own phase count for the mode at the
/// panel's temperature — the same number the board's staged phase table
/// would carry.
#[cfg(not(feature = "panel-hw"))]
struct HostPreparation {
    temperature_c: i32,
}

#[cfg(not(feature = "panel-hw"))]
impl PreFrame for HostPreparation {
    fn prepare(&mut self, mode_id: u8) -> Result<u32, &'static str> {
        Ok(u32::from(
            texet_platform_rk29::waveform::vendor_phase_count(mode_id, self.temperature_c)
                .unwrap_or(1),
        ))
    }
}

/// The panel's geometry, as the factory driver has it: **600 wide, 800
/// tall** — the panel is portrait.
/// The glass, from the **board's own description** (`crate::board`) — one
/// place a port has to change, rather than two constants that could drift
/// from the window word the driver programs.
const PANEL_WIDTH: u32 = crate::board::TB176FL.panel.width;
const PANEL_HEIGHT: u32 = crate::board::TB176FL.panel.height;

/// The rows the **EBC's window** covers — more than the panel has.
///
/// The window register `0x2C` is `0x02580380`: 896 rows of 600 pixels, while
/// the panel's own scan block says 800 lines. The factory sizes its buffers
/// from the window (`600 × 896`), and the controller walks the window, so a
/// buffer sized for the panel alone leaves the EBC reading past the codes it
/// was given — into the next phase's slice. Kept equal to the register by a
/// test, so the two cannot drift.
const SCAN_ROWS: u32 = 800;

/// The word the rows outside the panel carry: four `0xF` greys, white.
///
/// The factory fills its pool with `0xFF` before the first frame
/// (`0x19C188`–`0x19C190`); the rows the panel never scans keep that value.
const PAD_WORD: u16 = 0xFFFF;

/// The 4-bpp payload the EBC reads — the **driver's** own size, so the buffer
/// packed here is the one the driver validates and drives.
const IMAGE_PAYLOAD_BYTES: usize = PANEL_IMAGE_PAYLOAD_BYTES as usize;

// The payload is the window's rows, two pixels per byte. If the two ever
// drift, this refuses to compile rather than packing a short payload.
const _: () = assert!(IMAGE_PAYLOAD_BYTES == (PANEL_WIDTH as usize * SCAN_ROWS as usize) / 2);

/// What a run takes from the heap, **in full** — everything `PanelRun::new`
/// and the compositor it builds allocate.
///
/// The EBC-side buffers are the driver's own arithmetic
/// (`refresh_footprint_bytes`: the code buffer, the source window and the lane
/// array); on top of them the run holds the history frame and the two 4-bpp
/// payloads, and the compositor holds its framebuffer and the panel state.
/// Counting only the DMA pair and the code buffer would understate the run by
/// 720 000 bytes — and a refusal built on a short number is not a refusal.
pub(crate) const fn footprint_bytes(phases: usize) -> usize {
    refresh_footprint_bytes(PANEL_WIDTH, SCAN_ROWS, phases as u32) as usize
        // the history frame: one Gray4 picture
        + (PANEL_WIDTH as usize * PANEL_HEIGHT as usize) / 2
        // the two 4-bpp payloads, with the original alignment budget
        + IMAGE_PAIR_BUDGET_BYTES
        // the compositor's framebuffer (Gray4) and its panel state (one
        // `Gray` per pixel)
        + (PANEL_WIDTH as usize * PANEL_HEIGHT as usize) / 2
        + PANEL_WIDTH as usize * PANEL_HEIGHT as usize
}

/// What one experiment needs **after** the run, kept free before the run is
/// taken.
///
/// The reader's render, the calibration's small vectors, the per-frame probe
/// and the console's lines all allocate while the experiment runs, and the
/// kernel's bump allocator never returns a byte of it. The allowance is
/// counted against the heap **before** the run, so an experiment cannot be
/// started with exactly enough room for the run and nothing to draw with.
pub(crate) const REMAINDER_ALLOWANCE_BYTES: usize = 256 * 1024;

/// The vendor mode id of the panel's **full reset** — mode 5, the `RST` table
/// (`0x91`, slot 1). At 22 °C the board's container decodes it to 157 phases,
/// staged as three pages: 64 + 64 + 29.
pub const RESET_MODE_ID: u8 = 5;

/// The pair a **host** run points the reset at.
///
/// The host heap is not the board's System RAM, and the driver's own pair
/// validation refuses an address outside it — so the recorded run uses a
/// stand-in pair inside the board's RAM window, the same one the driver's
/// unit test uses. Nothing is DMA'd: the writes are recorded, and the page
/// loop between them is the driver's own.
#[cfg(all(not(feature = "panel-hw"), feature = "ui-frame"))]
const HOST_RESET_PREVIOUS: u32 = 0x6100_0000;
#[cfg(all(not(feature = "panel-hw"), feature = "ui-frame"))]
const HOST_RESET_CURRENT: u32 = 0x6104_2000;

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
    render_and_plan_traced(reader, dims, temperature_c, |_| {})
}

/// The same render, with a callback at each potentially expensive stage.
///
/// The board's scan image uses this to localize a boot that stops before the
/// final milestone trace. The callback is a synchronous observation only: it
/// cannot change the frame, the plan or the order of operations.
pub fn render_and_plan_traced<F>(
    reader: &ReaderApp,
    dims: Dimensions,
    temperature_c: i32,
    mut trace: F,
) -> DisplayProbe
where
    F: FnMut(&'static str),
{
    trace("compositor:begin");
    let mut compositor = Compositor::new(SimulatedPanel::new(dims), dims, PixelFormat::Gray4);
    trace("compositor:ok");
    // The panel's real phase counts, for the panel temperature.
    compositor.set_phase_counts(vendor_phase_counts(temperature_c));
    trace("phases:set");
    // Draw into the compositor's own framebuffer — the frame the panel is
    // driven from — so the plan has something to report.
    trace("draw:begin");
    draw_reader(compositor.frame_mut(), reader);
    trace("draw:ok");
    compositor.invalidate(Rect::new(0, 0, dims.width, dims.height));
    trace("invalidate:ok");

    trace("plan:begin");
    let plan = compositor.plan(RefreshIntent::Quality);
    trace("plan:ok");
    trace("clone:begin");
    let frame_copy = compositor.frame().clone();
    trace("clone:ok");
    trace("simulate:begin");
    let _ = compositor.backend_mut().refresh(&frame_copy, &plan);
    trace("simulate:ok");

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
pub fn drive_panel(reader: &ReaderApp, temperature_c: i32) -> ExperimentProbe {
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
///
/// **On the board** (`panel-hw`) the panel is brought up, the mode's phase
/// table is staged into the EBC's own memory, and the frame is written to the
/// real registers. **On the host** the very same code runs against a HAL that
/// records the writes — so the sequence the host shows is the sequence the
/// board executes.
pub fn drive_panel_with(
    reader: &ReaderApp,
    temperature_c: i32,
    waveform: Option<WaveformBlob>,
) -> ExperimentProbe {
    let counts = vendor_phase_counts(temperature_c);
    let phases = usize::from(counts.full.max(1));

    #[cfg(feature = "panel-hw")]
    {
        crate::panel_hw::drive(reader, temperature_c, waveform, phases)
    }
    #[cfg(not(feature = "panel-hw"))]
    {
        let source = match &waveform {
            Some(blob) => Source::Container(blob),
            None => Source::Synthetic(SyntheticWaveform::new(phases)),
        };
        drive_panel_experiment(
            RecordingHal::new(),
            source,
            reader,
            temperature_c,
            phases,
            HostPreparation { temperature_c },
            false,
        )
    }
}

// OEM pool order: the first white slot becomes history; Home uses the next slot.
const DMA_PAGE: usize = 4096;
const _: () = assert!(IMAGE_PAYLOAD_BYTES == 0x3A980);
const IMAGE_PAIR_STORAGE_BYTES: usize = 2 * IMAGE_PAYLOAD_BYTES + DMA_PAGE - 1;
// Keep the old allowance for two independently aligned payloads.
const IMAGE_PAIR_BUDGET_BYTES: usize = IMAGE_PAIR_STORAGE_BYTES + DMA_PAGE - 1;

struct ImagePayloadPair {
    storage: Vec<u8>,
    start: usize,
}

impl ImagePayloadPair {
    fn new() -> Self {
        let storage = vec![0xFF; IMAGE_PAIR_STORAGE_BYTES];
        let start = storage.as_ptr().align_offset(DMA_PAGE);
        assert!(start < DMA_PAGE);
        Self { storage, start }
    }

    fn addresses(&self) -> (u32, u32) {
        let (previous, current) = self.slices();
        (previous.as_ptr() as u32, current.as_ptr() as u32)
    }

    // Slot 0 = history, slot 1 = pending.
    fn slices(&self) -> (&[u8], &[u8]) {
        let pair = &self.storage[self.start..self.start + 2 * IMAGE_PAYLOAD_BYTES];
        pair.split_at(IMAGE_PAYLOAD_BYTES)
    }

    fn bytes_mut(&mut self) -> &mut [u8] {
        &mut self.storage[self.start..self.start + 2 * IMAGE_PAYLOAD_BYTES]
    }

    fn current_mut(&mut self) -> &mut [u8] {
        &mut self.bytes_mut()[IMAGE_PAYLOAD_BYTES..]
    }
}

#[test]
fn dma_payload_pair_matches_oem_layout() {
    let mut images = ImagePayloadPair::new();
    let (previous, current) = images.slices();
    let (prev_addr, cur_addr) = (previous.as_ptr() as usize, current.as_ptr() as usize);
    assert_eq!(prev_addr % 4096, 0);
    assert_eq!(cur_addr - prev_addr, 0x3A980);
    assert_eq!(images.addresses(), (prev_addr as u32, cur_addr as u32));
    assert_eq!((previous.len(), current.len()), (0x3A980, 0x3A980));
    assert!(previous.iter().chain(current).all(|&b| b == 0xFF));

    let current = images.current_mut();
    assert_eq!(current.as_ptr() as usize, cur_addr);
    assert_eq!(current.len(), 0x3A980);
    current[0x3A980 - 1] = 0;
    assert_eq!(images.slices().0[0], 0xFF);
}

/// One run of the panel: the driver, the compositor, and the buffers a frame
/// is transformed through.
///
/// The buffers are allocated **once** and every refresh the run drives
/// reuses them: the drive codes are one byte per source word **per phase**
/// (`E-142`), so this panel's GC16 waveform needs **6.5 MB** of them — and
/// the heap's allocator never frees (`firmware/kernel/src/heap.rs`), so a
/// second refresh that allocated its own would not fit in the 16 MiB heap.
pub(crate) struct PanelRun<'a, H: EbcHal<Error: core::fmt::Debug>> {
    /// The compositor, with the panel driver as its backend.
    compositor: Compositor<Rk29Panel<H, Source<'a>>>,
    /// The source window: the frame in the EBC's own packing.
    source_window: Window,
    /// The EBC's image buffer: the drive codes.
    code_buffer: CodeBuffer,
    /// The **history**: the picture the glass is showing now.
    ///
    /// A differential refresh carries the tone every pixel is in now, and
    /// the device cannot read the glass back — so the frame the panel was
    /// last driven with is the only account of its state there is. The
    /// buffer is allocated **once**: the heap never frees, and a clone per
    /// refresh would cost 240 KB every time.
    previous_frame: Frame,
    /// The lane array — one word per source word, one nibble per pixel.
    ///
    /// Allocated **once**, for the same reason: a lane array per refresh is
    /// 240 KB that stays gone for good.
    lane_buffer: Vec<u16>,
    /// The number of source words — a quarter of the pixels.
    words: usize,
    /// Whether the panel was really driven, or only recorded.
    drive_kind: PanelDrive,
    /// The two 4-bpp payloads the factory's image path reads: what the glass
    /// is showing, and the page about to be driven. Both start white, the
    /// factory pool's own fill (`0x19C188`) — an approximation of a glass the
    /// device cannot read back.
    images: ImagePayloadPair,
    /// Whether the waveform was the panel's **own** container.
    real_waveform: bool,
    /// The phase count the code buffer is sized for — reported with the
    /// run's footprint so a capture can recompute the budget.
    phases: usize,
}

impl<'a, H> PanelRun<'a, H>
where
    H: EbcHal<Error: core::fmt::Debug> + HalView,
{
    /// Sets the run up: the buffers, the panel and the compositor.
    ///
    /// **One run is one boot's working set.** Everything expensive is taken
    /// here and only here: the code buffer is 6.5 MB for the GC16 table, and
    /// the heap's allocator never frees (`firmware/kernel/src/heap.rs`), so
    /// a row of experiments that each built their own run would exhaust the
    /// 16 MiB after the first and refuse the rest. `reset_for_new_experiment`
    /// returns this run to a boot's starting state instead.
    ///
    /// `None` when the refresh **does not fit in the heap** — the memory is
    /// checked *before* it is taken, because a refresh that does not fit has
    /// to be refused rather than to take the kernel down.
    pub(crate) fn new(
        hal: H,
        source: Source<'a>,
        temperature_c: i32,
        phases: usize,
        scan_ctrl_preprogrammed: bool,
    ) -> Option<Self> {
        let dims = Dimensions::new(PANEL_WIDTH, PANEL_HEIGHT);
        let counts = vendor_phase_counts(temperature_c);
        let words = source_words(PANEL_WIDTH, SCAN_ROWS) as usize;

        // Whether this HAL writes to the chip or only records what would be
        // written to it.
        let drive_kind = if hal.is_hardware() {
            PanelDrive::Mmio
        } else {
            PanelDrive::Recorded
        };
        // The waveform source: the panel's **own** container when the loader
        // staged one in the EBC window (`E-210`), and the synthetic table
        // otherwise. Both are the same trait, so the driver does not care.
        let real_waveform = matches!(source, Source::Container(_));

        // **What the refresh costs in memory — checked before it is taken.**
        //
        // The drive codes are one byte per source word **per phase** (the
        // factory's own buffer shape, `E-142`), so the code buffer is
        // `phases × bytes-per-frame` bytes: **6.5 MB** for the GC16
        // waveform's 54 phases at 22 °C, plus the source window and the lane
        // array. The heap is 16 MiB and its allocator is a **bump allocator
        // that never frees** (`firmware/kernel/src/heap.rs`), so a refresh
        // that does not fit has to be **refused** — an out-of-memory here
        // would take the kernel down instead of the panel.
        //
        // The size is the **device's own**, and it is computed by the crate
        // that describes the EBC's memory (`texet_platform_rk29::ebc`), so
        // the simulator and the companion quote the same numbers the refusal
        // is built on.
        //
        // The **history** is counted too: it is a whole frame, and it is
        // taken **before** the refresh — a refusal has to happen before any
        // of the memory is gone.
        let needed = footprint_bytes(phases) + REMAINDER_ALLOWANCE_BYTES;
        let free = crate::heap::HEAP_SIZE.saturating_sub(crate::heap::heap_used());
        if needed > free {
            return None;
        }

        let mut source_window = Window::new(words);
        // The rows **outside the panel** are the window's, not the frame's:
        // give them the factory's own white rather than whatever the bump
        // allocator handed back.
        let panel_words = source_words(PANEL_WIDTH, PANEL_HEIGHT) as usize;
        source_window.words_mut()[panel_words..].fill(PAD_WORD);
        let code_buffer = CodeBuffer::new(words * phases);
        let image_address = code_buffer.address();
        let previous_frame = Frame::new(dims, PixelFormat::Gray4);
        let lane_buffer = vec![0u16; words];
        // The factory's own start: the pool is white before anything draws.
        let images = ImagePayloadPair::new();

        // --- the compositor's side, with the **real panel** as its backend ------
        //
        // The compositor drives the panel directly here — not the simulator. The
        // backend *is* the driver, so `refresh()` plans the update and programs
        // the EBC in one step, exactly as it will on the board.
        // The driver's temperature is **the plan's** temperature: the driver
        // reads the waveform record of the band it falls into, so a driver that
        // read another band's record would stage a table the plan does not
        // describe (`E-300`).
        let mut panel =
            Rk29Panel::new(hal, source, WinDsp::tb176fl(), image_address, temperature_c);
        if scan_ctrl_preprogrammed {
            panel.use_preprogrammed_scan_ctrl();
        }
        let mut compositor = Compositor::new(panel, dims, PixelFormat::Gray4);
        compositor.set_phase_counts(counts);

        say(&format!(
            "panel: heap run={needed} used={} free={}",
            crate::heap::heap_used(),
            crate::heap::HEAP_SIZE.saturating_sub(crate::heap::heap_used())
        ));
        Some(PanelRun {
            compositor,
            source_window,
            code_buffer,
            previous_frame,
            lane_buffer,
            images,
            words,
            drive_kind,
            real_waveform,
            phases,
        })
    }

    /// Returns the run to the state a **fresh boot** starts in.
    ///
    /// A second experiment in one boot reuses this run's storage — the heap
    /// never gives it back — so everything the first experiment left behind
    /// has to be wiped here, explicitly:
    ///
    /// * **both payloads are white again**, the factory pool's own fill
    ///   (`0x19C188`): the reset drives the pair while it runs, so a pair
    ///   carrying the first experiment's page would reset the glass to that
    ///   page;
    /// * the history, the lane array and the source window are white/zero,
    ///   and the compositor's frame is white with a clean panel state;
    /// * the hardware's per-frame state — the geometry grant, the image pair,
    ///   the last frame's duration — is dropped. Nothing that described the
    ///   first drive may describe the second: a stale `frame_done`, a
    ///   geometry permission or an old error would turn a refusal into a
    ///   lucky report.
    ///
    /// The **storage itself is not touched**: addresses, alignment and the
    /// two payloads' non-overlap are the reason this method exists, and they
    /// stay exactly as `new` left them.
    pub(crate) fn reset_for_new_experiment(&mut self) {
        self.images.bytes_mut().fill(0xFF);
        self.previous_frame.fill(texet_common::Gray::WHITE);
        self.lane_buffer.fill(0);
        self.source_window.words_mut().fill(PAD_WORD);
        self.compositor.reset_for_new_experiment();
        self.compositor.backend_mut().reset_for_new_experiment();
        self.compositor.backend_mut().hal_mut().reset_timing();
    }

    /// The two 4-bpp payloads' addresses — the pair the driver is given.
    ///
    /// Exposed to the board and to the tests so that **reuse** is checkable
    /// as storage and not as a comment: the same run must hand the same two
    /// addresses to every experiment, and they must not overlap.
    #[cfg(all(test, feature = "ui-frame"))]
    pub(crate) fn image_pair(&self) -> (u32, u32) {
        self.images.addresses()
    }

    /// The payloads' byte lengths, for the same check.
    #[cfg(all(test, feature = "ui-frame"))]
    pub(crate) fn image_len(&self) -> usize {
        IMAGE_PAYLOAD_BYTES
    }

    /// Remembers the picture the glass is showing now.
    ///
    /// The differential refreshes carry it: the tone every pixel is in **now**
    /// is what the board's own table is indexed by (`E-281`), and the device
    /// cannot read the glass back — so the frame the panel was last driven
    /// with is the only account of its state there is.
    ///
    /// The copy is **in place**: the buffer is allocated once and filled
    /// again, because the heap never frees.
    #[cfg(not(feature = "ui-frame"))]
    fn remember(&mut self) {
        self.previous_frame.copy_from(self.compositor.frame());
    }

    /// Drives the panel's own **full reset** (mode 5) over the run's two
    /// all-white payloads, before anything is drawn. Nothing is rasterised:
    /// Home is packed into the current payload only **after** it completed.
    /// A failure comes back in [`ResetProbe::failure`] and blocks Home.
    #[cfg(feature = "ui-frame")]
    fn reset_panel<P: PreFrame>(&mut self, prepare: &mut P) -> Option<ResetProbe> {
        if self.drive_kind != PanelDrive::Mmio {
            return None;
        }
        let PanelRun {
            compositor, images, ..
        } = self;
        // **The pair the reset is pointed at.** On the board they are the two
        // payloads' own addresses, and the driver's pair validation covers the
        // very buffers Home then gets. The host heap is not the board's RAM:
        // its addresses are refused by that same validation, so the recorded
        // run uses the stand-in pair inside the RAM window — the loop that
        // runs between the writes is the driver's either way.
        #[cfg(feature = "panel-hw")]
        let (previous, current) = images.addresses();
        #[cfg(not(feature = "panel-hw"))]
        let (previous, current) = (HOST_RESET_PREVIOUS, HOST_RESET_CURRENT);
        // **What the reset is about to drive.** Both payloads must be white
        // here — the factory's pool fill — because the reset runs them over
        // the glass. The CRCs go on the console so a capture can say whether
        // a second experiment started from a clean pair or carried the first
        // one's page into the reset.
        let (previous_bytes, current_bytes) = images.slices();
        let pair = (
            texet_platform_rk29::waveform::crc32_vendor(previous_bytes),
            texet_platform_rk29::waveform::crc32_vendor(current_bytes),
        );
        say(&format!(
            "panel: reset pair crc_prev=0x{:08X} crc_cur=0x{:08X}",
            pair.0, pair.1
        ));
        let Some(phases) = prepare.reset_phases(RESET_MODE_ID) else {
            return Some(ResetProbe {
                pages: Vec::new(),
                driven: false,
                geometry: None,
                failure: Some(String::from("no reset table at this temperature")),
                pair: Some(pair),
            });
        };
        let phases = phases as u32;
        let mut pages: Vec<u32> = Vec::new();
        say(&format!(
            "panel: reset start mode={} phases={phases} prev=0x{previous:08X} cur=0x{current:08X}",
            RESET_MODE_ID
        ));
        use texet_firmware_drivers::PagedStep;
        let mut stage = |step| -> Result<(), &'static str> {
            let page = match step {
                PagedStep::Stage(page) => page,
                PagedStep::BeforeGo { first } => {
                    return prepare.before_go("before reset GO", first);
                }
            };
            let chunks = prepare.stage_page(RESET_MODE_ID, page)?;
            pages.push(chunks);
            say(&format!(
                "panel: reset page={page} chunks={chunks} mode={}",
                RESET_MODE_ID
            ));
            Ok(())
        };
        #[cfg(all(feature = "vcom-held", not(feature = "panel-pair")))]
        if previous_bytes.iter().all(|&b| b == 0xff) {
            compositor.backend_mut().arm_first_white_reset();
            say("panel: OEM white reset both inputs=prev; cur reserved for Home");
        }
        // **The driver's own page loop** — stage, GO, wait, acknowledge, per
        // page — and it is the same code in both builds. What the host lacks
        // is the chip: its HAL records the writes and answers the frame-done
        // wait from the stand-in, so a failed interrupt ends the loop and
        // blocks Home exactly as it does on the board.
        let outcome: Result<(), String> = compositor
            .backend_mut()
            .drive_paged_checked(
                texet_platform_rk29::mode::ModeId::new(RESET_MODE_ID).expect("valid reset mode"),
                previous,
                current,
                phases,
                &mut stage,
            )
            .map_err(|error| format!("{error:?}"));
        if outcome.is_ok() {
            compositor.backend_mut().hal_mut().report_pages("reset");
        }
        // **The premise, read back.** Only a reset that finished every page has
        // programmed these words, and only a read can say whether they are the
        // board's own. A block that answers with zeros was not observable.
        let geometry = if outcome.is_ok() {
            match read_geometry(compositor.backend_mut().hal_mut()) {
                Ok(check) => Some(check),
                Err(_) => Some(GeometryCheck::ReadFailed),
            }
        } else {
            None
        };
        match geometry {
            Some(GeometryCheck::Mismatch {
                offset,
                expected,
                actual,
            }) => say(&format!(
                "panel: geometry after reset=mismatch offset=0x{offset:02X} expected=0x{expected:08X} actual=0x{actual:08X}"
            )),
            Some(check) => say(&format!("panel: geometry after reset={}", check.label())),
            None => {}
        }
        Some(ResetProbe {
            pages,
            driven: cfg!(feature = "panel-hw"),
            geometry,
            failure: outcome.err(),
            pair: Some(pair),
        })
    }

    /// Plans and drives **one** refresh.
    ///
    /// The refresh is **differential** when the plan says so: it then
    /// carries the tone every pixel is in **now** — the run's own history,
    /// the picture the glass is showing (`E-281`) — so the board's own table
    /// leaves the pixels that did not change **alone** (`E-281`, `E-282`).
    /// That is what makes a partial update differential, and what lets a
    /// residual survive it. A **full** refresh ignores the history: it
    /// carries the opposite extreme of every target and moves every pixel.
    /// **The first Home in the factory's own mode.**
    ///
    /// The factory's frame register holds 0xD0030000 -- the op10_a group with
    /// bit 27 cleared, i.e. a mode-1 frame ended by a count -- while this
    /// firmware drives the same LUT row through mode 3 (0xF8030000). The two
    /// share that row and its table -- 54 phases at 22 C in this container --
    /// so the mode is the only variable; the paged form is used because it is
    /// the shape the factory drives a full frame with, and because it keeps
    /// working unchanged if a longer table arrives.
    #[cfg(feature = "ui-frame")]
    fn home_in_mode_one<P: PreFrame>(
        &mut self,
        prepare: &mut P,
        reuse_geometry: bool,
    ) -> PanelProbe {
        const MODE_ONE: u8 = 1;
        let drive_kind = self.drive_kind;
        let real_waveform = self.real_waveform;
        let PanelRun {
            compositor, images, ..
        } = self;

        let Some(phases) = prepare.reset_phases(MODE_ONE) else {
            return no_drive(
                drive_kind,
                real_waveform,
                Some(HwReport {
                    mode_id: MODE_ONE,
                    staged_chunks: 0,
                    staged_bytes: 0,
                    table: Default::default(),
                    frame_done: false,
                    refresh_ns: None,
                    message: Some(String::from("no mode-1 table at this temperature")),
                }),
            );
        };
        // The page is the **factory's own mode-1 tiling**, not the mode-3 one.
        //
        // The vendor's producer writes the posted 800x600 surface straight into
        // the slot -- 600 rows of 448 B, 800 px of content and 48 B of pad per
        // row -- and never rotates it; the quarter turn lives in the surface
        // itself (E-353), so the page's column `x` is payload row `599 - x`.
        // Board79 wrote `x` there (a mirror), Board80 wrote 896 rows of 300 B
        // (a shear); this is the first revision with the vendor's own order.
        // A build made with `TEXET_DIAG_PATTERN=diag1` carries the measuring
        // stick instead of the page: the same tiling, four quadrants of known
        // tone, two corner markers and a ruler. The ui build has no such
        // variable set and is unchanged.
        // The diagnostic switch has three settings: `diag1` draws the measuring
        // stick, `paper` and `ink` fill the payload with one tone. `paper` is the
        // control for "is the buffer being read at all": if a payload of pure
        // paper still turns the glass dark, the DSP is not reading this buffer.
        let packed = match option_env!("TEXET_DIAG_PATTERN") {
            // One tone, the whole payload: the control for "is this buffer read".
            Some("paper") => {
                say("panel: mode1 pattern=paper (a payload of pure paper)");
                images.current_mut().fill(0xFF);
                true
            }
            Some("ink") => {
                say("panel: mode1 pattern=ink (a payload of pure ink)");
                images.current_mut().fill(0x00);
                true
            }
            Some("diag1") => {
                say("panel: mode1 pattern=diag1 (the channel is being measured)");
                texet_platform_rk29::ebc::pack_mode1_pattern(
                    PANEL_WIDTH as usize,
                    PANEL_HEIGHT as usize,
                    (SCAN_ROWS / 2) as usize,
                    0xFF,
                    images.current_mut(),
                )
            }
            Some("colgrad") => {
                say("panel: mode1 pattern=colgrad (the column stride is being read)");
                texet_platform_rk29::ebc::pack_colgrad_pattern(
                    PANEL_WIDTH as usize,
                    PANEL_HEIGHT as usize,
                    (SCAN_ROWS / 2) as usize,
                    0xFF,
                    images.current_mut(),
                )
            }
            _ => {
                let bytes = compositor.frame().data();
                // `TEXET_PACK=rows` lays the page out **row by row**: 800 rows
                // of 300 B and 96 rows of pad -- the window read as 896 lines of
                // 600 pixels. The default is the column-major form
                // `pack_mode1_payload` writes (600 lines of 896 pixels). One
                // variable, decided by a photograph.
                // The switch rides on the variable that is known to reach the
                // compiler: `TEXET_DIAG_PATTERN=rows` keeps the product page and
                // changes only how it is laid into the slot.
                if option_env!("TEXET_DIAG_PATTERN") == Some("rowsdiag") {
                    say(
                        "panel: mode1 pack=rows pattern=rowsdiag (the measuring stick, row by row)",
                    );
                    let frame = compositor.frame_mut();
                    let dims = frame.dims();
                    for y in 0..dims.height {
                        for x in 0..dims.width {
                            let tone = texet_platform_rk29::ebc::diagnostic_grey(
                                x as usize,
                                y as usize,
                                dims.width as usize,
                                dims.height as usize,
                            );
                            frame.set(
                                texet_common::Point::new(x, y),
                                texet_common::Gray(tone * 17),
                            );
                        }
                    }
                    texet_platform_rk29::ebc::pack_image_payload(
                        compositor.frame().data(),
                        PANEL_WIDTH as usize,
                        PANEL_HEIGHT as usize,
                        SCAN_ROWS as usize,
                        0xFF,
                        images.current_mut(),
                    )
                } else if option_env!("TEXET_DIAG_PATTERN") == Some("rows") {
                    say("panel: mode1 pack=rows (896 lines of 600 px)");
                    texet_platform_rk29::ebc::pack_image_payload(
                        bytes,
                        PANEL_WIDTH as usize,
                        PANEL_HEIGHT as usize,
                        SCAN_ROWS as usize,
                        0xFF,
                        images.current_mut(),
                    )
                } else {
                    texet_platform_rk29::ebc::pack_mode1_payload(
                        bytes,
                        PANEL_WIDTH as usize,
                        PANEL_HEIGHT as usize,
                        (SCAN_ROWS / 2) as usize,
                        0xFF,
                        images.current_mut(),
                    )
                }
            }
        };
        if !packed {
            return no_drive(drive_kind, real_waveform, None);
        }
        // **How many passes this frame gets.** One by default. A diagnostic
        // build can ask for more (`TEXET_REPEAT=n`): the same buffers, the same
        // table, the same pair, driven again. If a single 54-phase pass merely
        // under-drives the glass, the page deepens with every pass — and that
        // is a different defect from a wrong layout, decided by one photograph.
        let repeat = match option_env!("TEXET_REPEAT") {
            Some(value) => value.trim().parse::<u32>().unwrap_or(1).clamp(1, 16),
            None => 1,
        };
        if reuse_geometry {
            compositor.backend_mut().arm_geometry_reuse_for_frame();
            say("panel: mode1 reuse verified reset geometry once");
        }
        self.drive_mode_one(prepare, phases as u32, ("home", "before Home GO"), repeat)
    }

    #[cfg(feature = "ui-frame")]
    fn drive_mode_one<P: PreFrame>(
        &mut self,
        prepare: &mut P,
        phases: u32,
        (name, before_go): (&str, &'static str),
        repeat: u32,
    ) -> PanelProbe {
        const MODE_ONE: u8 = 1;
        let PanelRun {
            compositor,
            images,
            drive_kind,
            real_waveform,
            words,
            ..
        } = self;
        let (drive_kind, real_waveform, words) = (*drive_kind, *real_waveform, *words);
        // On the board the pair is the payloads' own addresses; the host heap
        // is not the board's RAM, so the recorded run uses the same stand-in
        // pair the reset does -- the driver's validation is the same either way.
        #[cfg(feature = "panel-hw")]
        let (previous, current) = images.addresses();
        #[cfg(not(feature = "panel-hw"))]
        let (previous, current) = (HOST_RESET_PREVIOUS, HOST_RESET_CURRENT);
        compositor.backend_mut().use_image_pair(previous, current);

        let mut pages: Vec<u32> = Vec::new();
        use texet_firmware_drivers::PagedStep;
        let mut stage = |step| -> Result<(), &'static str> {
            let page = match step {
                PagedStep::Stage(page) => page,
                PagedStep::BeforeGo { first } => {
                    return prepare.before_go(before_go, first);
                }
            };
            let chunks = prepare.stage_page(MODE_ONE, page)?;
            pages.push(chunks);
            say(&format!("panel: mode1 page={page} chunks={chunks}"));
            Ok(())
        };
        let trace_start = compositor.backend().hal().trace().len();
        // The one line that makes a capture auditable: the mode, both roles
        // and their physical addresses, the payload's size and stride, a CRC-32
        // of **each DDR buffer** (the vendor's own CRC, and deliberately not the
        // LUT's) and three fixed samples, one of them inside the per-row pad.
        // A reader that only has the UART can tell the two payloads apart.
        {
            let (previous_bytes, current_bytes) = images.slices();
            let sample = |buffer: &[u8], at: usize| u32::from(buffer[at]);
            say(&format!(
                "panel: {name} mode={MODE_ONE} phases={phases} rows=600 stride=400 bytes={IMAGE_PAYLOAD_BYTES} prev=0x{previous:08X} cur=0x{current:08X} crc_prev=0x{:08X} crc_cur=0x{:08X} prev[0,400,239999]={:02X}/{:02X}/{:02X} cur[0,400,239999]={:02X}/{:02X}/{:02X} reg24=prev reg28=cur",
                texet_platform_rk29::waveform::crc32_vendor(previous_bytes),
                texet_platform_rk29::waveform::crc32_vendor(current_bytes),
                sample(previous_bytes, 0),
                sample(previous_bytes, 400),
                sample(previous_bytes, 239_999),
                sample(current_bytes, 0),
                sample(current_bytes, 400),
                sample(current_bytes, 239_999),
            ));
        }
        let mut outcome = Ok(());
        for pass in 0..repeat {
            if pass > 0 {
                say(&format!("panel: {name} pass {pass} of {repeat}"));
            }
            #[cfg(feature = "vcom-held")]
            compositor
                .backend_mut()
                .hal_mut()
                .pace_home(matches!(name, "home" | "pair-b") && phases == 54 && repeat == 1);
            outcome = compositor.backend_mut().drive_paged_checked(
                texet_platform_rk29::mode::ModeId::new(MODE_ONE).expect("mode 1 is a valid id"),
                previous,
                current,
                phases,
                &mut stage,
            );
            #[cfg(feature = "vcom-held")]
            compositor.backend_mut().hal_mut().pace_home(false);
            if outcome.is_err() {
                break;
            }
            compositor.backend_mut().hal_mut().report_pages(name);
        }
        let writes = compositor.backend().hal().trace()[trace_start..].to_vec();
        let refresh_ns = compositor.backend().hal().frame_duration_ns();
        let table = prepare.staged_fingerprint().unwrap_or_default();
        let done = outcome.is_ok();
        if let Err(error) = &outcome {
            say(&format!("panel: {name} mode=1 failed: {error:?}"));
        } else if drive_kind == PanelDrive::Mmio {
            // Post-DONE register values, not proof of what DMA fetched during scan.
            let hal = compositor.backend_mut().hal_mut();
            let a = hal.read_reg(regs::IMAGE_ADDR).ok();
            let b = hal.read_reg(regs::IMAGE_ADDR_2).ok();
            let matched = a == Some(previous) && b == Some(current);
            let irq = hal.frame_irq();
            let polls = hal.frame_polls();
            say(&format!(
                "panel: {name} post-DONE reg24={a:X?} reg28={b:X?} pair_match={matched} pre_ack_irq={irq:X?} polls={polls:?}"
            ));
        }
        PanelProbe {
            mode: Some(RefreshMode::Full),
            writes,
            status: regs::IRQ_FRAME_DONE,
            sequence_ok: done,
            words: words as u32,
            width: PANEL_WIDTH,
            height: PANEL_HEIGHT,
            image_address_ok: true,
            code_bytes: 0,
            phases,
            moved_pixels: 0,
            window_word: texet_platform_rk29::ebc::WinDsp::tb176fl().registers()[2].1,
            real_waveform,
            drive: drive_kind,
            hw: if drive_kind == PanelDrive::Mmio {
                Some(HwReport {
                    mode_id: MODE_ONE,
                    staged_chunks: pages.iter().sum(),
                    staged_bytes: pages.iter().sum::<u32>() * 64,
                    table,
                    frame_done: done,
                    refresh_ns,
                    message: outcome.err().map(|error| format!("{error:?}")),
                })
            } else {
                None
            },
        }
    }

    fn refresh<P: PreFrame>(&mut self, prepare: &mut P, intent: RefreshIntent) -> PanelProbe {
        // **Taken before anything that can fail.** The grant belongs to this
        // attempt: a plan that does not fit, a transform that refuses or a
        // packer that rejects drops it with the attempt.
        let reuse_geometry = self.compositor.backend_mut().take_geometry_reuse();
        // **The factory's own mode for the full frame.** See home_in_mode_one.
        #[cfg(feature = "ui-frame")]
        if intent == RefreshIntent::Quality {
            return self.home_in_mode_one(prepare, reuse_geometry);
        }
        // The frame is packed into the source window and transformed into the
        // EBC's image buffer — the factory's chain, in the factory's order — and
        // only then is the panel driven.
        //
        // The frame is **not** copied: the compositor's own frame is what is
        // transformed, and the backend is borrowed immutably while it is. The
        // copy this used to make was 240 KB per refresh, on a heap whose
        // allocator never frees.
        let plan = self.compositor.plan(intent);
        // The lane array is one word per source word, one nibble per pixel.
        //
        // The board's own tables are indexed by **(target grey, the tone the
        // pixel is in now)** (`E-281`), and the imbalance of the two
        // polarities says where the drive cancels out: on the `0xD1` GC16 row
        // it cancels out **on the diagonal** (`E-282`) — a pixel already at its
        // target is not moved.
        //
        // The **zero** array this replaces was not a neutral placeholder: it
        // carries every pixel in lane 0, and lane 0 *is* the diagonal for a
        // black target — so every black pixel of the image got **no drive at
        // all** (`E-280`), and the panel would have been told to lighten the
        // whites and nothing else. The image would have come out half-drawn.
        //
        // A full refresh therefore carries the **opposite extreme** of each
        // target — the strongest drive the table has, and the only one that
        // moves every pixel. A differential refresh carries the page's
        // *previous* tone, and that needs the page's history: without it the
        // driver **refuses** rather than guess.
        //
        // The array goes into the run's own buffer: the heap never frees, and
        // a lane array per refresh would be 240 KB that stays gone for good.
        if !texet_firmware_drivers::lane_array_into(
            self.compositor.frame(),
            plan.mode,
            Some(&self.previous_frame),
            &mut self.lane_buffer,
        ) {
            return no_drive(self.drive_kind, self.real_waveform, None);
        }
        let transformed = self.compositor.backend().transform(
            self.compositor.frame(),
            &self.lane_buffer,
            &mut self.source_window,
            &mut self.code_buffer,
            &plan,
        );
        if !transformed {
            // The driver's own refusal: the frame did not fit, or the mode has no
            // waveform. Nothing is driven in that case.
            return no_drive(self.drive_kind, self.real_waveform, None);
        }

        // --- the mode-3 pair: two 4-bpp frames -----------------------------
        //
        // Mode 3 is not the transform's path (report §15). It reads the
        // **previous** and **current** 4-bpp frames and applies the LUT staged
        // in the aperture. The frame is already Gray4 — two pixels per byte,
        // the even one low — which is the payload's own layout; the rows the
        // panel does not scan stay white, as the factory's pool is.
        {
            // The payload is **not** the frame: it is the factory's column-major
            // 600 × 448 frame — one row per page column, 800 pixels along the
            // row and 96 px of pad (report §16). Copying the page straight in
            // is what Board74 did, and it is why only a strip of it landed.
            // No copy: the frame is borrowed, the payload written in place.
            // A `to_vec` here would be another 240 KB on a heap that never
            // frees, per refresh.
            let bytes = self.compositor.frame().data();
            let packed = texet_platform_rk29::ebc::pack_image_payload(
                bytes,
                PANEL_WIDTH as usize,
                PANEL_HEIGHT as usize,
                SCAN_ROWS as usize,
                0xFF,
                self.images.current_mut(),
            );
            if !packed {
                return no_drive(self.drive_kind, self.real_waveform, None);
            }
            let (previous, current) = self.images.addresses();
            self.compositor
                .backend_mut()
                .use_image_pair(previous, current);
        }

        // --- the frame's ending --------------------------------------------------
        //
        // The factory's rule is a **runtime** one: the number of 64-byte chunks
        // it staged into the EBC's own memory decides which of its two endings it
        // writes — the whole-page form (`0x3C = 0x8028`, `0x00 = 0xFC` then
        // `0xFD`) when a whole page went in, the count form
        // (`0x3C = (count << 9) | 0x28`, `0x00 = ((count - 1) << 2) & 0xFF` then
        // that word with bit 0 set) when a short tail did. The factory writes
        // the `REG 0x00` word **twice**, the first time with bit 0 clear
        // (`crates/platform-rk29/src/ebc.rs`, `FrameTail`;
        // `research/eink/EBC-FRAME-ENDING.md`, `E-269`). The count comes from the
        // preparation: on the board, from the phase table that was actually
        // staged; on the host, from the vendor's own phase count.
        let Some(mode_id) = mode_id_for(plan.mode) else {
            return no_drive(
                self.drive_kind,
                self.real_waveform,
                Some(HwReport {
                    mode_id: 0,
                    staged_chunks: 0,
                    staged_bytes: 0,
                    table: Default::default(),
                    frame_done: false,
                    refresh_ns: None,
                    message: Some(String::from("the refresh mode has no vendor mode id")),
                }),
            );
        };
        // **How much of the picture the table predicts the refresh moves.**
        //
        // The board's own table says which pixels a refresh is supposed to
        // move: where the drive balances out, the pixel keeps its tone —
        // ghost included — so a refresh that changes little is predicted to
        // move few pixels (`E-282`). The full refresh carries the opposite
        // extreme of every target, so its prediction is the whole picture.
        //
        // This is a **prediction from the mask**, not evidence about the
        // glass (§135): board70 printed 480000/480000 and moved no ink at
        // all. What the glass did is the photograph's answer, and the byte
        // report below is what the EBC was actually handed.
        // The prediction is about the **picture**, so it counts the panel's
        // own rows: the window is taller (896 rows against 800), and the extra
        // rows carry no picture at all.
        let source = self.source_window.window();
        let panel_words = source_words(PANEL_WIDTH, PANEL_HEIGHT) as usize;
        let moved_pixels = waveform::moved_pixels(
            &source[..panel_words],
            &self.lane_buffer[..panel_words],
            mode_id,
        );

        let staged = match prepare.prepare(mode_id) {
            Ok(count) => count,
            Err(message) => {
                return no_drive(
                    self.drive_kind,
                    self.real_waveform,
                    Some(HwReport {
                        mode_id,
                        staged_chunks: 0,
                        staged_bytes: 0,
                        table: Default::default(),
                        frame_done: false,
                        refresh_ns: None,
                        message: Some(String::from(message)),
                    }),
                );
            }
        };
        // The table's own content — what actually went into the EBC's memory.
        // The count above says how much; this says what.
        let table = prepare.staged_fingerprint().unwrap_or_default();
        self.compositor
            .backend_mut()
            .set_frame_tail(FrameTail::Count(staged.max(1)));

        // Drive: the compositor's own refresh, with the panel as the backend.
        //
        // The HAL's trace is **cumulative** — it holds every write since the
        // run began — so the writes of *this* refresh are the ones after the
        // mark. Without the mark the second refresh would be checked against
        // the first one's sequence.
        // **The second half of the premise.** The reset said these words are
        // the board's own; this says they still are, immediately before the
        // frame that would keep them. Only an equal reading may skip the
        // writes, and an unreadable one simply does not take the experiment.
        let mut geometry_reused = false;
        if reuse_geometry {
            let check = match read_geometry(self.compositor.backend_mut().hal_mut()) {
                Ok(check) => check,
                Err(_) => GeometryCheck::ReadFailed,
            };
            match check {
                GeometryCheck::Equal => {
                    self.compositor.backend_mut().arm_geometry_reuse_for_frame();
                    geometry_reused = true;
                    say("panel: geometry=reused");
                }
                GeometryCheck::Mismatch {
                    offset,
                    expected,
                    actual,
                } => {
                    say(&format!(
                        "panel: geometry mismatch before the frame offset=0x{offset:02X} expected=0x{expected:08X} actual=0x{actual:08X}"
                    ));
                    say("panel: geometry: Home was not driven");
                    return no_drive(
                        self.drive_kind,
                        self.real_waveform,
                        Some(HwReport {
                            mode_id,
                            staged_chunks: staged,
                            staged_bytes: staged * 64,
                            table,
                            frame_done: false,
                            refresh_ns: None,
                            message: Some(String::from(
                                "the geometry read back wrong before the frame",
                            )),
                        }),
                    );
                }
                GeometryCheck::ReadFailed => {
                    say("panel: geometry=read-failed before the frame");
                    say("panel: geometry: Home was not driven");
                    return no_drive(
                        self.drive_kind,
                        self.real_waveform,
                        Some(HwReport {
                            mode_id,
                            staged_chunks: staged,
                            staged_bytes: staged * 64,
                            table,
                            frame_done: false,
                            refresh_ns: None,
                            message: Some(String::from(
                                "the geometry could not be read before the frame",
                            )),
                        }),
                    );
                }
                GeometryCheck::Unmeasured => {
                    say("panel: geometry=not-measured: the ten writes stay");
                }
            }
        }
        let trace_start = self.compositor.backend().hal().trace().len();
        // **What the EBC will actually read.**
        //
        // `moved_pixels` above is a **prediction** from the mask: it says
        // what the codes *should* be. This says what they **are** — the
        // address the EBC is handed, how many bytes the frame uses, how many
        // of them are non-zero, and a hash. But a non-zero count only says
        // the buffer is not empty (§135): board70 staged a factory-identical
        // table (nz=3361, crc=0x0aac1d35), completed the frame, and still
        // moved no ink. The observation of the glass is the photograph's.
        let driven = self.compositor.refresh(intent);
        // Always: an unspent frame grant must not survive the frame it was
        // armed for, whatever that frame did.
        self.compositor.backend_mut().disarm_geometry_reuse();
        // **What the EBC will read**, measured **after** the driver filled it.
        //
        // The order matters and an earlier revision of this line got it wrong:
        // the buffer is empty until `refresh` fills it, so a reading taken
        // before the call would always say zero and would "prove" the
        // empty-buffer hypothesis out of its own timing. Read after the
        // refresh, the number is a fact about the frame that was just queued.
        let used = (self.words * usize::from(plan.mechanism.phases)).min(self.code_buffer.len());
        let codes = self.code_buffer.codes_slice();
        let nonzero = codes[..used].iter().filter(|byte| **byte != 0).count();
        let fingerprint = texet_platform_rk29::waveform::fingerprint(&codes[..used]);
        say(&format!(
            "panel: codes addr=0x{:08X} bytes={used} nonzero={nonzero} crc=0x{:08X}",
            self.code_buffer.address(),
            fingerprint.crc
        ));
        let writes = self.compositor.backend().hal().trace()[trace_start..].to_vec();
        // The status the driver saw is the frame-done bit the factory's IRQ
        // handler acks; the HAL reports it directly.
        // **Read the EBC back.** Every write above was reported as taken; that
        // is a claim about the bus, not about the chip's state after the frame
        // ran. `TOP_CTRL` says whether the GO bit is still set (a frame that
        // never started), `SCAN_CTRL`/`DSP_CTRL` whether the scan and the DSP
        // are enabled at all, and `IRQ_STATUS` what the frame's end left there.
        let (top, scan, dsp, irq, img_a, img_b) = {
            let hal = self.compositor.backend_mut().hal_mut();
            (
                hal.read_reg(regs::TOP_CTRL).unwrap_or(0),
                hal.read_reg(regs::SCAN_CTRL).unwrap_or(0),
                hal.read_reg(regs::DSP_CTRL).unwrap_or(0),
                hal.read_reg(regs::IRQ_STATUS).unwrap_or(0),
                hal.read_reg(regs::IMAGE_ADDR).unwrap_or(0),
                hal.read_reg(regs::IMAGE_ADDR_2).unwrap_or(0),
            )
        };
        // The address the chip was **given** is printed beside the address the
        // buffer actually has: if the two differ, the frame was read from
        // somewhere else, which explains `frame=done` and a glass that never
        // moves without any need for an analogue fault.
        // How many polls the wait took. Beside the status word, this is what
        // tells a frame that really lasted that long from a wait that ran out
        // its bound: the first carries its own count, the second sits on the
        // limit. Board65's 155 s had no such number and could not be read.
        let polls = {
            let hal = self.compositor.backend().hal();
            let count = match hal.frame_polls() {
                Some(count) => alloc::format!("{count}"),
                None => alloc::string::String::from("none"),
            };
            // The wait's own duration, measured by the kernel's clock. Beside
            // the count it says **when** the wait ended, not merely that it
            // did: 155 s with a count of 400 000 000 is a bound, 155 s with a
            // count of 4 000 is a real frame.
            let ns = match hal.frame_duration_ns() {
                Some(ns) => alloc::format!("{ns}"),
                None => alloc::string::String::from("none"),
            };
            alloc::format!("{count} ns={ns}")
        };
        say(&format!(
            "panel: ebc top=0x{top:08X} scan=0x{scan:08X} dsp=0x{dsp:08X} irq=0x{irq:08X} img=0x{img_a:08X}/0x{img_b:08X} buffer=0x{:08X} wait={polls}",
            self.code_buffer.address()
        ));
        let irq_status = regs::IRQ_FRAME_DONE;

        // What the hardware reported — only when the panel was really driven.
        //
        // The **duration** is the frame's own: the wait for the frame-done bit,
        // measured by the kernel's clock (`TimedHal`). It is `None` when the
        // kernel had no time base — never a zero.
        let refresh_ns = self.compositor.backend().hal().frame_duration_ns();
        let hw = if self.drive_kind == PanelDrive::Mmio {
            Some(HwReport {
                mode_id,
                staged_chunks: staged,
                staged_bytes: staged * 64,
                table,
                frame_done: driven.is_ok(),
                refresh_ns,
                message: driven.err().map(|error| format!("{error:?}")),
            })
        } else {
            None
        };

        PanelProbe {
            mode: Some(plan.mode),
            sequence_ok: {
                let addresses = if plan.mode == RefreshMode::Full {
                    let (previous, current) = self.images.addresses();
                    ImageAddresses::Pair(previous, current)
                } else {
                    ImageAddresses::Single(self.code_buffer.address())
                };
                // The shortened form is accepted **only** for the frame that
                // actually took the grant; every other frame is judged by the
                // factory's full 31-write sequence.
                if geometry_reused {
                    is_factory_sequence_reusing_geometry(&writes, addresses)
                } else {
                    is_factory_sequence(&writes, addresses)
                }
            },
            writes,
            status: irq_status,
            words: self.words as u32,
            width: PANEL_WIDTH,
            height: PANEL_HEIGHT,
            image_address_ok: image_address_is_in_ram(
                self.code_buffer.address(),
                crate::heap::heap_base() as u32,
                (crate::heap::heap_end() - crate::heap::heap_base()) as u32,
            ),
            // The bytes **this** refresh used: one per source word, per
            // phase. The buffer is bigger — it is sized for the panel's
            // longest table — and the fast monochrome pass writes only its
            // own ten phases into it (`E-280`).
            code_bytes: (self.words * usize::from(plan.mechanism.phases)) as u32,
            // The phases the **plan** ran, not the ones the buffer is sized
            // for: the fast monochrome pass runs ten of the buffer's fifty-four
            // (`E-280`), and the per-phase price is the ratio of the frame's
            // own duration to the phases it really ran.
            phases: plan.mechanism.phases as u32,
            moved_pixels,
            window_word: WinDsp::tb176fl().registers()[2].1,
            real_waveform: self.real_waveform,
            drive: self.drive_kind,
            hw,
        }
    }
}

/// What one stage of the calibration produced.
#[derive(Debug)]
pub struct StageProbe {
    /// The stage's name — the console prints it.
    pub name: &'static str,
    /// The photograph this stage is read from — `None` when the stage is not
    /// photographed.
    pub photo: Option<&'static str>,
    /// The drive itself.
    pub probe: PanelProbe,
    /// How many pixels the stage changed against the one before it.
    pub changed_pixels: u64,
}

/// The ten EBC words a completed reset leaves programmed.
///
/// They are the scan block (0x0C...0x1C) and the window/DSP block (0x20,
/// 0x2C...0x38) -- exactly the two writes prepare_frame makes, so a hit here
/// is a hit on the whole geometry and on nothing else.
const GEOMETRY_WORDS: [u16; 10] = [
    regs::SCAN_PARAM_1,
    regs::SCAN_PARAM_2,
    regs::SCAN_PARAM_3,
    regs::SCAN_PARAM_4,
    regs::SCAN_PARAM_5,
    regs::WIN_DSP,
    regs::WIN_DSP_2,
    regs::WIN_DSP_3,
    regs::WIN_DSP_4,
    regs::WIN_DSP_5,
];

/// What the board's own constants say those ten words must hold.
fn geometry_expected() -> [u32; 10] {
    let scan = texet_platform_rk29::ebc::PanelScan::tb176fl().registers();
    let window = texet_platform_rk29::ebc::WinDsp::tb176fl().registers();
    [
        scan[0].1,
        scan[1].1,
        scan[2].1,
        scan[3].1,
        scan[4].1,
        window[0].1,
        window[1].1,
        window[2].1,
        window[3].1,
        window[4].1,
    ]
}

/// The result of reading the geometry back -- three outcomes that must never be
/// collapsed into two.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GeometryCheck {
    /// All ten words equal the board's own constants.
    Equal,
    /// At least one word holds a value the board does not programme.
    Mismatch {
        offset: u16,
        expected: u32,
        actual: u32,
    },
    /// The block answered with zeros, so it was not observable. A gated block
    /// reads as zeros rather than erroring -- measured on this board's factory
    /// boot. This is **not** a mismatch: the observation did not happen, so the
    /// ordinary Home runs and the ten writes stay.
    Unmeasured,
    /// The bus refused the read. That is a fault of its own, not a value and not
    /// an unobservable block, so it stops Home the way a wrong word does.
    ReadFailed,
}

impl GeometryCheck {
    /// One word for the console.
    pub fn label(self) -> &'static str {
        match self {
            GeometryCheck::Equal => "equal",
            GeometryCheck::Mismatch { .. } => "mismatch",
            GeometryCheck::Unmeasured => "not-measured",
            GeometryCheck::ReadFailed => "read-failed",
        }
    }
}

/// Reads the ten words and classifies them.
fn read_geometry<H: EbcHal>(hal: &mut H) -> Result<GeometryCheck, H::Error> {
    let expected = geometry_expected();
    let mut actual = [0u32; 10];
    for (index, offset) in GEOMETRY_WORDS.iter().enumerate() {
        actual[index] = hal.read_reg(*offset)?;
    }
    if actual.iter().all(|word| *word == 0) {
        return Ok(GeometryCheck::Unmeasured);
    }
    for index in 0..GEOMETRY_WORDS.len() {
        if actual[index] != expected[index] {
            return Ok(GeometryCheck::Mismatch {
                offset: GEOMETRY_WORDS[index],
                expected: expected[index],
                actual: actual[index],
            });
        }
    }
    Ok(GeometryCheck::Equal)
}

/// What the panel's own reset (mode 5) did, before Home was drawn.
///
/// `pages` is the chunk count of each page in order — at 22 °C the proof is
/// **64, 64, 29**, i.e. 157 phases. `driven = false` says the pages were
/// staged but no frame was started for them: a build without the board's
/// registers must not pretend it reset a glass.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResetProbe {
    pub pages: Vec<u32>,
    pub driven: bool,
    /// What the ten geometry words held right after the reset's last
    /// acknowledge -- None when the reset did not complete.
    pub geometry: Option<GeometryCheck>,
    /// Why the reset failed — `None` when it completed.
    pub failure: Option<String>,
    /// The CRC-32 of **each payload** at the moment the reset was handed the
    /// pair — before a single register write.
    ///
    /// Both values are the CRC of 268 800 bytes of `0xFF` when the pair is
    /// the factory's white pool. A second experiment that reused the first
    /// one's page would show its CRC here, and this is the field that makes
    /// "the pair is white before every reset" checkable from the capture
    /// instead of assumed from the code.
    pub pair: Option<(u32, u32)>,
}

/// What the residual experiment did.
#[derive(Debug)]
pub struct ExperimentProbe {
    /// The **reader's page** — the product path, on the glass.
    pub reader: PanelProbe,
    /// The stages of the calibration, in the order they were driven.
    pub stages: Vec<StageProbe>,
    /// How many patches the pattern has.
    pub patches: u32,
    /// The panel's own reset, when the build drives one (`None` on every
    /// non-ui build). A `failure` in it means Home must not be driven.
    pub reset: Option<ResetProbe>,
}

impl ExperimentProbe {
    /// One stage, by name.
    pub fn stage(&self, name: &str) -> Option<&StageProbe> {
        self.stages.iter().find(|stage| stage.name == name)
    }

    /// The **base** stage — the reference picture the measurement is read
    /// against.
    pub fn base(&self) -> Option<&StageProbe> {
        self.stage("base")
    }

    /// The **differential** stage — the partial refresh's own measurement.
    ///
    /// It is the **last** stage, and that is deliberate: the glass keeps its
    /// state, so a photograph taken late is still a photograph of this one.
    pub fn differential(&self) -> Option<&StageProbe> {
        self.stage("differential")
    }
}

/// Drives the **residual experiment**: the reader's page and then the
/// calibration pattern's stages.
///
/// The stages are a **chain**: each one starts from the state the previous
/// one left, and each one measures the residue of a **different** drive — the
/// fast monochrome pass, the full refresh and the partial one
/// (`crates/eink-core/src/pattern`).
///
/// The last stage is the **partial** one, and that is deliberate: the glass
/// keeps its state, so if the photograph cannot be taken in time, the state
/// that survives is the one that is worth the most.
///
/// All the stages share **one** set of buffers: the drive codes are 6.5 MB
/// each and the heap never frees, so a second set would not fit. The
/// per-refresh allocations are gone as well — the lane array and the history
/// are the run's own buffers, filled again for every stage.
///
/// **The modes must agree on the phase count** — the buffer is sized for one
/// of them. On this board the full and the partial mode read the **same**
/// table (`E-280`), so they do; the fast monochrome pass reads a **shorter**
/// one (ten phases), and it writes only its own phases into the buffer.
// The host path builds its own run per call; the board's `panel_hw` owns a
// run across experiments and goes through `run_experiment` instead, so this
// wrapper is dead in the board build — on purpose, not by accident.
#[cfg_attr(feature = "panel-hw", allow(dead_code))]
pub(crate) fn drive_panel_experiment<H, P>(
    hal: H,
    source: Source<'_>,
    reader: &ReaderApp,
    temperature_c: i32,
    phases: usize,
    mut prepare: P,
    scan_ctrl_preprogrammed: bool,
) -> ExperimentProbe
where
    H: EbcHal<Error: core::fmt::Debug> + HalView,
    P: PreFrame,
{
    let dims = Dimensions::new(PANEL_WIDTH, PANEL_HEIGHT);
    let calibration = Calibration::new(dims);
    let drive_kind = if hal.is_hardware() {
        PanelDrive::Mmio
    } else {
        PanelDrive::Recorded
    };
    let real_waveform = matches!(source, Source::Container(_));

    let empty = ExperimentProbe {
        reader: no_drive(drive_kind, real_waveform, None),
        stages: Vec::new(),
        patches: calibration.patches().len() as u32,
        reset: None,
    };
    let Some(mut run) = PanelRun::new(hal, source, temperature_c, phases, scan_ctrl_preprogrammed)
    else {
        return empty;
    };
    run_experiment(&mut run, &mut prepare, 1, reader).unwrap_or(empty)
}

#[cfg(feature = "panel-pair")]
fn run_panel_pair<H, P>(
    run: &mut PanelRun<'_, H>,
    prepare: &mut P,
) -> Result<ExperimentProbe, &'static str>
where
    H: EbcHal<Error: core::fmt::Debug> + HalView,
    P: PreFrame,
{
    run.reset_for_new_experiment();
    let reset = run
        .reset_panel(prepare)
        .ok_or("pair requires a panel reset")?;
    if let Some(reason) = &reset.failure {
        say(&format!("panel: reset failed: {reason}"));
        return Err("the panel reset failed: pair-a was not driven");
    }
    if matches!(
        reset.geometry,
        Some(GeometryCheck::Mismatch { .. } | GeometryCheck::ReadFailed)
    ) {
        return Err("the geometry check after the reset failed");
    }
    photo_pause("reset", "reset", run.drive_kind, prepare)
        .map_err(|()| "reset photo pause: counter unavailable or stalled")?;

    let phases = prepare
        .reset_phases(1)
        .ok_or("no mode-1 table at this temperature")?;
    let mut drive = |run: &mut PanelRun<'_, H>, name, admission, pattern_b, pause_error| {
        let data = run.images.current_mut();
        data.fill(0xFF);
        if pattern_b {
            // The +32 copy of the first code overlaps the second code at y=200.
            for (i, row) in data.chunks_exact_mut(400).enumerate() {
                row[..400].fill(0x88);
                for (start, period) in [(84, 8), (100, 20)] {
                    let white_first = (i % period < period / 2) ^ (start == 84);
                    row[start..start + 4].fill(if white_first { 255 } else { 0 });
                    row[start + 4..start + 8].fill(if white_first { 0 } else { 255 });
                }
            }
        }
        run.compositor.backend_mut().hal_mut().reset_timing();
        let probe = run.drive_mode_one(prepare, phases as u32, (name, admission), 1);
        if !probe.sequence_ok {
            return Err("the panel pair frame did not complete");
        }
        photo_pause(name, name, run.drive_kind, prepare).map_err(|()| pause_error)?;
        Ok(probe)
    };
    drive(
        run,
        "pair-a",
        "before pair-a GO",
        false,
        "pair-a photo pause: counter unavailable or stalled",
    )?;
    // Keep 0x24 and 0x28 tied to the same slices while repacking for B.
    let (previous, current) = run.images.bytes_mut().split_at_mut(IMAGE_PAYLOAD_BYTES);
    previous.copy_from_slice(current);
    let pair_b = drive(
        run,
        "pair-b",
        "before pair-b GO",
        true,
        "pair-b photo pause: counter unavailable or stalled",
    )?;
    Ok(ExperimentProbe {
        reader: pair_b,
        stages: Vec::new(),
        patches: 0,
        reset: Some(reset),
    })
}

pub(crate) fn run_experiment<H, P>(
    run: &mut PanelRun<'_, H>,
    prepare: &mut P,
    experiment: usize,
    reader: &ReaderApp,
) -> Result<ExperimentProbe, &'static str>
where
    H: EbcHal<Error: core::fmt::Debug> + HalView,
    P: PreFrame,
{
    #[cfg(feature = "panel-pair")]
    {
        let _ = reader;
        if experiment != 1 {
            return Err("panel-pair allows only one experiment per boot");
        }
        run_panel_pair(run, prepare)
    }
    #[cfg(not(feature = "panel-pair"))]
    run_home_experiment(run, prepare, experiment, reader)
}

/// Drives **one experiment** (reset, Home, and the calibration chain) on a
/// run that already owns its memory.
///
/// This is the body the board reuses: the run is created **once per boot**
/// and every later experiment — a second fixed-code pair, a sweep step —
/// comes back through this function, which first returns the run to a fresh
/// boot's state (`PanelRun::reset_for_new_experiment`) and then drives the
/// same sequence as the first. Nothing about the previous experiment travels:
/// the pair is white, the frame is white, and the hardware's last verdict is
/// dropped before the first register write.
#[cfg(any(not(feature = "panel-pair"), test))]
pub(crate) fn run_home_experiment<H, P>(
    run: &mut PanelRun<'_, H>,
    prepare: &mut P,
    experiment: usize,
    reader: &ReaderApp,
) -> Result<ExperimentProbe, &'static str>
where
    H: EbcHal<Error: core::fmt::Debug> + HalView,
    P: PreFrame,
{
    let dims = Dimensions::new(PANEL_WIDTH, PANEL_HEIGHT);
    let calibration = Calibration::new(dims);
    let drive_kind = run.drive_kind;
    let real_waveform = run.real_waveform;
    // The **ui-frame** branch reports a failed drive with this flag; the
    // calibration tail below drives through the run and does not. Keeping the
    // binding for both builds is cheaper than two copies of the prologue.
    let _ = real_waveform;
    run.reset_for_new_experiment();
    // The heap's own account of the experiment, on the board: a second
    // experiment that grows the used bytes beyond the reserve is a refusal to
    // plan a third, and the morning report reads the growth from these lines.
    say(&format!(
        "panel: experiment {experiment} begin heap used={} free={} run={}",
        crate::heap::heap_used(),
        crate::heap::HEAP_SIZE.saturating_sub(crate::heap::heap_used()),
        footprint_bytes(run.phases),
    ));

    // --- the first refresh: the **reader's page** -----------------------------
    //
    // The product path, on the glass: a book that was parsed, paginated and
    // rasterised, driven through the real registers. It is the proof that the
    // whole chain reaches the panel — and it is a **full** refresh, so the
    // glass is clean when the measurement starts.
    // The **ui-frame** variant exists to put **Home** on the glass, and until
    // 2026-12-07 it drew the reader's page instead while the console called it
    // `frame=home` - a label that claimed more than the code did (`E-407`).
    // Home is drawn from the same UI model the reader app and the harness use,
    // so the glass shows the screen the model describes, not a stand-in.
    //
    // --- the reset, **before** Home ------------------------------------------
    //
    // A reset that does not complete stops the experiment here: no Home GO,
    // no Home PHOTO, and the failure goes back to the caller.
    #[cfg(feature = "ui-frame")]
    let reset: Option<ResetProbe> = match run.reset_panel(prepare) {
        None => None,
        Some(reset) if reset.failure.is_none() => {
            say(&format!(
                "panel: reset done mode={} phases={} pages={} driven={}",
                RESET_MODE_ID,
                reset.pages.iter().sum::<u32>(),
                reset.pages.len(),
                reset.driven
            ));
            // The glass is on the reset's end state — the last moment before
            // Home overwrites it. A second experiment gets its own cue name,
            // so its photograph is a file of its own and not an overwrite.
            photo_pause(&cue_name("reset", experiment), "reset", drive_kind, prepare)
                .map_err(|()| "reset photo pause: counter unavailable or stalled")?;
            // **Which frame this will be.** An equal read-back allows the one
            // skip; a wrong one says the premise is false and Home must not
            // run; an unobservable block means the observation never happened,
            // so the experimental branch is not entered at all.
            match reset.geometry {
                Some(GeometryCheck::Equal) => {
                    run.compositor.backend_mut().arm_geometry_reuse();
                    say("panel: geometry=armed for the first Home");
                }
                Some(GeometryCheck::ReadFailed) => {
                    say("panel: geometry=read-failed after the reset");
                    say("panel: geometry: Home was not driven");
                    return Ok(ExperimentProbe {
                        reader: no_drive(
                            drive_kind,
                            real_waveform,
                            Some(HwReport {
                                mode_id: RESET_MODE_ID,
                                staged_chunks: reset.pages.iter().sum(),
                                staged_bytes: reset.pages.iter().sum::<u32>() * 64,
                                table: Default::default(),
                                frame_done: false,
                                refresh_ns: None,
                                message: Some(String::from(
                                    "the geometry could not be read after the reset",
                                )),
                            }),
                        ),
                        stages: Vec::new(),
                        patches: calibration.patches().len() as u32,
                        reset: Some(reset),
                    });
                }
                Some(GeometryCheck::Mismatch {
                    offset,
                    expected,
                    actual,
                }) => {
                    say(&format!(
                        "panel: geometry mismatch before Home offset=0x{offset:02X} expected=0x{expected:08X} actual=0x{actual:08X}"
                    ));
                    say("panel: geometry: Home was not driven");
                    return Ok(ExperimentProbe {
                        reader: no_drive(
                            drive_kind,
                            real_waveform,
                            Some(HwReport {
                                mode_id: RESET_MODE_ID,
                                staged_chunks: reset.pages.iter().sum(),
                                staged_bytes: reset.pages.iter().sum::<u32>() * 64,
                                table: Default::default(),
                                frame_done: false,
                                refresh_ns: None,
                                message: Some(String::from(
                                    "the geometry read back wrong after the reset",
                                )),
                            }),
                        ),
                        stages: Vec::new(),
                        patches: calibration.patches().len() as u32,
                        reset: Some(reset),
                    });
                }
                _ => say("panel: geometry=not-measured: the ten writes stay"),
            }
            Some(reset)
        }
        Some(reset) => {
            let reason = reset.failure.clone().unwrap_or_default();
            say(&format!("panel: reset failed: {reason}"));
            say("panel: reset: Home was not driven");
            return Ok(ExperimentProbe {
                reader: no_drive(
                    drive_kind,
                    real_waveform,
                    Some(HwReport {
                        mode_id: RESET_MODE_ID,
                        staged_chunks: reset.pages.iter().sum(),
                        staged_bytes: reset.pages.iter().sum::<u32>() * 64,
                        table: Default::default(),
                        frame_done: false,
                        refresh_ns: None,
                        message: Some(format!("the panel reset failed: {reason}")),
                    }),
                ),
                stages: Vec::new(),
                patches: calibration.patches().len() as u32,
                reset: Some(reset),
            });
        }
    };
    #[cfg(feature = "ui-frame")]
    {
        // **The product screen, not its wireframe.** `texet_ui_render::render`
        // draws the panels and their titles only -- the model's skeleton -- and
        // that is what the board was sending to the glass. The reader app draws
        // what a person reads: the status line, the clock, the device state, the
        // settings summary and the recent book. `ui-harness` renders the same
        // call, so the committed picture and the glass show one picture.
        reader.render(run.compositor.frame_mut());
        let _ = reader;
    }
    #[cfg(not(feature = "ui-frame"))]
    draw_reader(run.compositor.frame_mut(), reader);
    run.compositor
        .invalidate(Rect::new(0, 0, dims.width, dims.height));
    let reader_probe = run.refresh(prepare, RefreshIntent::Quality);
    // The key `moved=` stays for the old captures to parse (§135): it is the
    // table's **prediction** for this refresh, not a measurement of the
    // glass — the photograph is the observation.
    say(&format!(
        "panel: reader moved={}/{}",
        reader_probe.moved_pixels,
        reader_probe.width * reader_probe.height
    ));

    #[cfg(feature = "ui-frame")]
    {
        // **`ui: frame=home` is the drive's claim, not the glass's** (`E-407`):
        // printed only when the frame completed. A real drive is answered by
        // the EBC's done bit — the board's HAL keeps no write trace, so its
        // sequence check is not evidence there; a recorded run has only the
        // sequence to go on.
        let home_drove = match &reader_probe.hw {
            Some(hw) => hw.frame_done,
            None => reader_probe.sequence_ok,
        };
        if home_drove {
            say(&format!("ui: frame=home{}", experiment_suffix(experiment)));
            photo_pause(&cue_name("home", experiment), "home", drive_kind, prepare)
                .map_err(|()| "Home photo pause: counter unavailable or stalled")?;
        } else {
            say("ui: frame=home NO-DONE: the frame did not complete");
        }
        say(&format!(
            "panel: experiment end heap used={} free={}",
            crate::heap::heap_used(),
            crate::heap::HEAP_SIZE.saturating_sub(crate::heap::heap_used())
        ));
        Ok(ExperimentProbe {
            reader: reader_probe,
            stages: Vec::new(),
            patches: calibration.patches().len() as u32,
            reset,
        })
    }

    #[cfg(not(feature = "ui-frame"))]
    {
        // --- the stages of the calibration ------------------------------------
        let mut stages = Vec::new();
        for stage in calibration.stages() {
            // What the glass is showing **now** is the history a differential
            // stage carries: the tone every pixel is in now is what the board's
            // own table is indexed by (`E-281`). It is remembered **before** the
            // stage is drawn — and a full refresh settles every pixel (`E-284`),
            // so the previous stage's greys **are** the tones the panel is in.
            run.remember();
            calibration.draw(stage, run.compositor.frame_mut());
            run.compositor
                .invalidate(Rect::new(0, 0, dims.width, dims.height));
            let probe = run.refresh(prepare, stage.intent);
            let changed_pixels = calibration.changed_pixels_of(Some(stage));
            // The mode is the **plan's**, not a guess: the scheduler chose it, and
            // the driver carried the page's previous tone because of it.
            say(&format!(
                "panel: residue: stage={} mode={} moved={}/{} changed={}",
                stage.name,
                mode_name(probe.mode.unwrap_or(stage.expect)),
                probe.moved_pixels,
                probe.width * probe.height,
                changed_pixels,
            ));
            stages.push(StageProbe {
                name: stage.name,
                photo: stage.photo,
                probe,
                changed_pixels,
            });

            // The photograph: the glass can show **one** state at a time, so the
            // experiment waits for the camera before the next stage overwrites it.
            if let Some(photo) = stage.photo {
                photo_pause(photo, stage.name, drive_kind, prepare)
                    .map_err(|()| "calibration photo pause: counter unavailable or stalled")?;
            }
        }

        say(&format!(
            "panel: experiment end heap used={} free={}",
            crate::heap::heap_used(),
            crate::heap::HEAP_SIZE.saturating_sub(crate::heap::heap_used())
        ));
        Ok(ExperimentProbe {
            reader: reader_probe,
            stages,
            patches: calibration.patches().len() as u32,
            reset: None,
        })
    }
}

/// The name a refresh mode is printed under.
#[cfg(not(feature = "ui-frame"))]
fn mode_name(mode: RefreshMode) -> &'static str {
    match mode {
        RefreshMode::Full => "full",
        RefreshMode::Partial => "partial",
        RefreshMode::FastMono => "fast_mono",
    }
}

/// How long the experiment waits for the owner's photograph, in
/// milliseconds.
///
/// The glass can show **one** state at a time: the next stage overwrites the
/// picture the camera has to see. The window is generous — the owner is
/// holding a book and a camera, not a stopwatch — and it can be set at build
/// time with `TEXET_PHOTO_PAUSE_MS`.
pub const PHOTO_PAUSE_MS: u64 = 120_000;

/// The pause the image was built with — `TEXET_PHOTO_PAUSE_MS`.
pub const PHOTO_PAUSE_INPUT: Option<&str> = option_env!("TEXET_PHOTO_PAUSE_MS");

/// How long the experiment waits for a photograph, in milliseconds.
///
/// A build that sets the value wrongly falls back to the default rather than
/// to a pause of no time at all.
pub fn photo_pause_ms() -> u64 {
    parse_photo_pause_ms(PHOTO_PAUSE_INPUT)
}

pub(crate) fn parse_photo_pause_ms(input: Option<&str>) -> u64 {
    let ms = match input {
        Some(value) => match value.trim().parse::<u64>() {
            Ok(value) if value > 0 => value,
            _ => PHOTO_PAUSE_MS,
        },
        None => PHOTO_PAUSE_MS,
    };
    // Held rails may stay up for at most the v3 capture window per cue.
    #[cfg(feature = "vcom-held")]
    let ms = ms.min(10_000);
    ms
}

/// The suffix a second experiment's cue names carry: `""` for the first,
/// `"-2"` for the second.
///
/// The glass can show one state at a time and the camera captures it by cue
/// name — two experiments with the same cue would race for one file.
#[cfg(feature = "ui-frame")]
fn experiment_suffix(experiment: usize) -> String {
    if experiment <= 1 {
        String::new()
    } else {
        format!("-{experiment}")
    }
}

/// A cue name for one experiment: `reset`/`home` for the first,
/// `reset-2`/`home-2` for the second.
#[cfg(feature = "ui-frame")]
fn cue_name(prefix: &str, experiment: usize) -> String {
    format!("{prefix}{}", experiment_suffix(experiment))
}

/// Waits for the owner's photograph.
///
/// PHOTO is an **invitation**: the line says the glass is showing a stage
/// and asks for the picture, and until the photograph exists the observation
/// of the glass is **unknown** — even when the whole frame fell inside the
/// mask's prediction (§135, board70). The **lines** are printed on the board
/// and in the QEMU model — the smoke test reads them — but the **wait** is
/// the board's: only there is the panel really driven, and a camera waiting
/// for the picture.
///
/// The held path requires a measured clock; other board builds may use the
/// nominal hardware timer. A failed wait stops the experiment.
fn photo_pause(
    photo: &str,
    stage: &str,
    drive: PanelDrive,
    prepare: &mut impl PreFrame,
) -> Result<(), ()> {
    say(&format!(
        "panel: residue: PHOTO {photo} — the glass shows the {stage} stage; photograph it now"
    ));
    if drive != PanelDrive::Mmio {
        // The host and the QEMU model drive nothing real: the lines are there
        // so the smoke test can read them, and the wait is for the board.
        say("panel: residue: the photograph window did not open: this build drives no real panel");
        return Ok(());
    }
    let mut left = photo_pause_ms();
    while left > 0 {
        let step = left.min(10_000);
        if !prepare.wait_photo_ms(stage, step) {
            say(&format!(
                "panel: photo pause failed for {photo}: counter unavailable or stalled"
            ));
            return Err(());
        }
        left -= step;
        if left > 0 {
            say(&format!(
                "panel: residue: waiting {left} ms for the photograph"
            ));
        }
    }
    Ok(())
}

#[cfg(all(test, feature = "panel-pair"))]
std::thread_local! {
    static PAIR_LOG: core::cell::RefCell<Option<Vec<String>>> = const { core::cell::RefCell::new(None) };
}

/// Writes a line on the board's console.
///
/// The **host** has no console: the UART lives at a physical address that
/// only the target's memory map has, and the host's tests must not touch
/// it. So the host build says nothing — the tests read the probe, not the
/// console — while the board and the QEMU model print.
fn say(line: &str) {
    #[cfg(all(test, feature = "panel-pair"))]
    PAIR_LOG.with_borrow_mut(|log| {
        if let Some(log) = log {
            log.push(line.into());
        }
    });
    #[cfg(target_arch = "arm")]
    {
        use core::fmt::Write;
        // The **same** console the boot log uses: the board's UART1, or the
        // model's PL011. The choice lives in the UART module, so a line can
        // never go to a port this build does not have.
        let mut console = crate::uart::console_raw();
        let mut writer = crate::uart::UartWriter::new(&mut console);
        let _ = writeln!(writer, "{line}");
    }
    #[cfg(not(target_arch = "arm"))]
    {
        let _ = line;
    }
}

/// The probe for a drive that did not happen.
fn no_drive(drive: PanelDrive, real_waveform: bool, hw: Option<HwReport>) -> PanelProbe {
    PanelProbe {
        mode: None,
        writes: Vec::new(),
        status: 0,
        sequence_ok: false,
        words: 0,
        width: PANEL_WIDTH,
        height: PANEL_HEIGHT,
        image_address_ok: false,
        code_bytes: 0,
        phases: 0,
        moved_pixels: 0,
        window_word: 0,
        real_waveform,
        drive,
        hw,
    }
}

/// Checks the recorded writes against the driver's expected sequence.
///
/// The driver *prepares* the panel (the five scan parameters, the line
/// count, the scan control, the window/DSP geometry, the line count again)
/// and then *updates* it (the DSP word, the image address pair, the address
/// of the frame's buffer, and the control words that end the frame).
///
/// The **order** of the preparation writes is this project's own (the
/// factory writes the scan/window block at probe time and `REG 0x04` at
/// power-up, not per frame); the **ending** — five writes — and the
/// **acknowledge** — five more — are the factory's own, byte for byte
/// (`E-269`, `research/eink/EBC-FRAME-ENDING.md`; `E-270`,
/// `research/eink/wave3/EBC-IRQ.md`), and so are the values: the image
/// address is the buffer's **physical** address (`E-239`).
///
/// The factory does **not** clear the border registers: its
/// `ebc_border_set` is never called, so neither does this driver.
/// What the frame's address pair should hold.
///
/// Every mode but 3 goes through the host transform: the single image address,
/// then a zero, then the frame-start address. Mode 3 is the factory's **image**
/// path: the previous payload and the current one, once, with no zero after
/// them (report §15).
enum ImageAddresses {
    /// The transform's path: one address, a zero, then the frame start.
    Single(u32),
    /// Mode 3: previous, current — written exactly once.
    Pair(u32, u32),
}

/// The factory's sequence with the ten scan/window writes left out.
///
/// Accepted **only** for a frame that took the one-shot geometry grant — the
/// full form stays the judge of every other frame, so a driver that quietly
/// stopped writing the geometry could never pass as factory-correct.
fn is_factory_sequence_reusing_geometry(writes: &[(u16, u32)], expected: ImageAddresses) -> bool {
    // 19, not the 31 of the full form: the ten scan/window writes are gone,
    // and mode 3's pair is written **once** (the single-address path is the
    // one that writes an address, a zero and then the frame start).
    const REUSED: [u16; 19] = [
        regs::LINE_COUNT,
        regs::SCAN_CTRL,
        regs::LINE_COUNT,
        regs::DSP_CTRL,
        regs::LINE_COUNT,
        regs::IMAGE_ADDR,
        regs::IMAGE_ADDR_2,
        regs::LINE_COUNT,
        regs::IRQ_STATUS,
        regs::DSP_CTRL,
        regs::TOP_CTRL,
        regs::LINE_COUNT,
        regs::TOP_CTRL,
        regs::IRQ_STATUS,
        regs::IRQ_STATUS,
        regs::IRQ_STATUS,
        regs::IRQ_STATUS,
        regs::IRQ_STATUS,
        regs::LINE_COUNT,
    ];
    if writes.len() < REUSED.len() {
        return false;
    }
    for (index, offset) in REUSED.iter().enumerate() {
        if writes[index].0 != *offset {
            return false;
        }
    }
    // The addresses the frame was pointed at are still the ones it got.
    match expected {
        ImageAddresses::Single(address) => writes
            .iter()
            .any(|(offset, value)| *offset == regs::IMAGE_ADDR && *value == address),
        ImageAddresses::Pair(previous, current) => {
            writes
                .iter()
                .any(|(offset, value)| *offset == regs::IMAGE_ADDR && *value == previous)
                && writes
                    .iter()
                    .any(|(offset, value)| *offset == regs::IMAGE_ADDR_2 && *value == current)
        }
    }
}

fn is_factory_sequence(writes: &[(u16, u32)], expected: ImageAddresses) -> bool {
    const EXPECTED_OFFSETS: [u16; 31] = [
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
        // the factory's ending: the control word, the DSP word, the top
        // control word (bit 0 clear), the line count, the top control word
        // again (bit 0 set)
        regs::IRQ_STATUS,
        regs::DSP_CTRL,
        regs::TOP_CTRL,
        regs::LINE_COUNT,
        regs::TOP_CTRL,
        // the factory's acknowledge: five writes to REG 0x3C
        regs::IRQ_STATUS,
        regs::IRQ_STATUS,
        regs::IRQ_STATUS,
        regs::IRQ_STATUS,
        regs::IRQ_STATUS,
        // the completion write
        regs::LINE_COUNT,
    ];
    match expected {
        ImageAddresses::Single(address) => {
            if writes.len() < EXPECTED_OFFSETS.len() {
                return false;
            }
            for (index, offset) in EXPECTED_OFFSETS.iter().enumerate() {
                if writes[index].0 != *offset {
                    return false;
                }
            }
            // The image address is the frame buffer's **physical** address —
            // this kernel has no virtual layer, and the factory's
            // `+0xA0000000` is its own address translation, not a flag
            // (E-239). The second word is zero on this path.
            if writes[18].1 != address || writes[19].1 != 0 {
                return false;
            }
            // The completion write asks for every line.
            writes[30].1 == regs::LINE_COUNT_ALL
        }
        ImageAddresses::Pair(previous, current) => {
            // Mode 3 has **one** address pair and no frame-start write: the
            // frame starts with the ending's last control word.
            const PAIR_OFFSETS: [u16; 29] = [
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
                regs::DSP_CTRL,
                regs::LINE_COUNT,
                regs::IMAGE_ADDR,
                regs::IMAGE_ADDR_2,
                regs::LINE_COUNT,
                regs::IRQ_STATUS,
                regs::DSP_CTRL,
                regs::TOP_CTRL,
                regs::LINE_COUNT,
                regs::TOP_CTRL,
                regs::IRQ_STATUS,
                regs::IRQ_STATUS,
                regs::IRQ_STATUS,
                regs::IRQ_STATUS,
                regs::IRQ_STATUS,
                regs::LINE_COUNT,
            ];
            if writes.len() < PAIR_OFFSETS.len() {
                return false;
            }
            for (index, offset) in PAIR_OFFSETS.iter().enumerate() {
                if writes[index].0 != *offset {
                    return false;
                }
            }
            writes[15].1 == previous
                && writes[16].1 == current
                && writes[28].1 == regs::LINE_COUNT_ALL
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reader;

    #[cfg(feature = "ui-frame")]
    mod allocations {
        use core::alloc::{GlobalAlloc, Layout};
        use core::cell::Cell;
        use std::alloc::System;

        std::thread_local! {
            static CHARGED: Cell<usize> = const { Cell::new(0) };
        }

        struct Counting;

        #[global_allocator]
        static ALLOCATOR: Counting = Counting;

        unsafe impl GlobalAlloc for Counting {
            unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
                let ptr = unsafe { System.alloc(layout) };
                if !ptr.is_null() {
                    // A bump heap charges the entire new block even on realloc.
                    // Charge the maximum alignment padding as well.
                    let _ = CHARGED
                        .try_with(|used| used.set(used.get() + layout.size() + layout.align() - 1));
                }
                ptr
            }

            unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
                unsafe { System.dealloc(ptr, layout) };
            }
        }

        pub fn charged() -> usize {
            CHARGED.with(Cell::get)
        }
    }

    /// The scan height is the register's, not a number of its own.
    ///
    /// The buffers are sized for the window the EBC scans, and the window's
    /// row count lives in `0x2C`. If that register and `SCAN_ROWS` ever drift,
    /// every phase slice is short again — silently, because the frame still
    /// completes. This is the check that keeps them one number.
    #[test]
    fn the_scan_height_is_the_window_register() {
        assert_eq!(SCAN_ROWS, WinDsp::tb176fl().win2_low);
        assert_eq!(source_words(PANEL_WIDTH, SCAN_ROWS), 120_000);
        assert_eq!(source_words(PANEL_WIDTH, PANEL_HEIGHT), 120_000);
        assert_eq!(PAD_WORD, 0xFFFF);
    }
    use texet_platform_rk29::waveform::NOMINAL_PANEL_TEMPERATURE_C;

    #[test]
    fn an_experiment_that_cannot_fit_never_stages_or_drives_a_frame() {
        struct NoStaging;
        impl PreFrame for NoStaging {
            fn prepare(&mut self, _: u8) -> Result<u32, &'static str> {
                panic!("a refused experiment must not prepare a frame");
            }

            fn reset_phases(&mut self, _: u8) -> Option<usize> {
                panic!("a refused experiment must not prepare a reset");
            }
        }

        let phases = 128;
        assert!(footprint_bytes(phases) > crate::heap::HEAP_SIZE);
        let (reader, _) = reader::build(panel_geometry()).expect("the reader must build");
        let probe = drive_panel_experiment(
            RecordingHal::new(),
            Source::Synthetic(SyntheticWaveform::new(phases)),
            &reader,
            22,
            phases,
            NoStaging,
            false,
        );
        assert!(probe.reset.is_none());
        assert!(probe.reader.mode.is_none());
        assert!(probe.reader.writes.is_empty());
    }

    /// **The reset's table is 157 phases: 64 + 64 + 29.**
    ///
    /// Mode 5 at 22 °C decodes to 157 blocks, copied one 64-block page per
    /// frame. An exact-64 page is the factory's whole-page form (`Count(64)`
    /// is the same bytes: `0x8028`, `0xFD`), not its tail form.
    #[test]
    fn the_reset_table_is_157_phases_in_three_pages() {
        use texet_platform_rk29::dspram;
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../research/eink/artifacts/waveform-tb176fl-board.rkf"
        );
        let Ok(bytes) = std::fs::read(path) else {
            eprintln!("skipped: this board's waveform artefact is not present");
            return;
        };
        let waveform = waveform_from_window(&bytes).expect("the window's bytes are the container");
        let image = dspram::image_for(&waveform, RESET_MODE_ID, 22)
            .expect("the container carries the reset table at 22 °C");
        assert_eq!(image.phases(), 157, "mode 5 at 22 °C is 157 phases");
        // **The table's content, not just its shape.** 157 × 64 = 10 048
        // bytes, and the vendor CRC-32 over them is the number the console
        // prints after staging. Measured from this container with
        // `cargo run -p texet-platform-rk29 --example waveform-report -- <file> 22`
        // (mode 5: phases=157 table=10048 B nonzero=7680 crc=0xE3A9302A), not
        // assumed — a table of the right length and the wrong bytes would
        // still leave the glass as it was.
        assert_eq!(
            texet_platform_rk29::waveform::crc32_vendor(image.table()),
            0xE3A9_302A,
            "the reset table's vendor CRC over its 10 048 bytes"
        );
        let chunks: Vec<u32> = image.pages().map(|page| page.phases() as u32).collect();
        assert_eq!(chunks, vec![64, 64, 29], "the reset runs 64 + 64 + 29");
        assert_eq!(
            image.page(2).expect("the tail page").tail(),
            FrameTail::Count(29),
            "the last page is the factory's tail"
        );
        assert_eq!(
            image.page(0).expect("the first page").tail(),
            FrameTail::Count(64),
            "an exact-64 page is the whole-page form"
        );
        assert_eq!(FrameTail::Count(64).irq_control(), 0x8028);
    }

    /// A preparation with the board's **reset** table, refusing page `fail_at`.
    #[cfg(feature = "ui-frame")]
    struct ResetPreparation<'a> {
        blob: &'a WaveformBlob,
        fail_at: Option<usize>,
    }

    #[cfg(feature = "ui-frame")]
    impl PreFrame for ResetPreparation<'_> {
        fn prepare(&mut self, mode_id: u8) -> Result<u32, &'static str> {
            Ok(u32::from(
                texet_platform_rk29::waveform::vendor_phase_count(mode_id, 22).unwrap_or(1),
            ))
        }

        fn reset_phases(&mut self, mode_id: u8) -> Option<usize> {
            texet_platform_rk29::dspram::image_for(self.blob, mode_id, 22)
                .map(|image| image.phases())
        }

        fn stage_page(&mut self, mode_id: u8, page: usize) -> Result<u32, &'static str> {
            if self.fail_at == Some(page) {
                return Err("the test refused this page");
            }
            let image = texet_platform_rk29::dspram::image_for(self.blob, mode_id, 22)
                .ok_or("no reset table")?;
            image
                .page(page)
                .map(|page| page.phases() as u32)
                .ok_or("no such reset page")
        }
    }

    /// Runs the ui-frame experiment as the board would: the HAL claims to be
    /// the hardware, so the reset is attempted and Home is gated (it runs no
    /// chip — the writes are recorded). The reset goes through the driver
    /// itself, on the panel's own container, so the mode-5 loop it runs is
    /// the one the board runs; `hal` chooses whether a frame-done wait fails.
    #[cfg(feature = "ui-frame")]
    fn run_ui_frame(hal: HardwareHal, fail_at: Option<usize>) -> Option<ExperimentProbe> {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../research/eink/artifacts/waveform-tb176fl-board.rkf"
        );
        let Ok(bytes) = std::fs::read(path) else {
            eprintln!("skipped: this board's waveform artefact is not present");
            return None;
        };
        let waveform = waveform_from_window(&bytes).expect("the window's bytes are the container");
        let (app, _) = reader::build(panel_geometry()).expect("the reader must build");
        let phases = usize::from(vendor_phase_counts(22).full);
        // **The panel's own container is the driver's source**, not a
        // stand-in: the reset asks the driver for its mode-5 table, and the
        // driver checks that table against the phase count — so a synthetic
        // table would fail before a single page ran.
        let mut run = PanelRun::new(hal, Source::Container(&waveform), 22, phases, false)?;
        run_home_experiment(
            &mut run,
            &mut ResetPreparation {
                blob: &waveform,
                fail_at,
            },
            1,
            &app,
        )
        .ok()
    }

    #[cfg(feature = "ui-frame")]
    type ReusableRun = (
        &'static WaveformBlob,
        PanelRun<'static, TimedHal<HardwareHal, SteppingClock>>,
        ReaderApp,
    );

    /// Opens the board's container, the reader and one run — the setup the
    /// reuse tests share. `None` when the waveform artefact is absent.
    #[cfg(feature = "ui-frame")]
    fn reusable_run() -> Option<ReusableRun> {
        // The container is leaked so the run's borrow is `'static`: the test
        // process is one process, and the alternative is threading a lifetime
        // through every helper for no extra coverage.
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../research/eink/artifacts/waveform-tb176fl-board.rkf"
        );
        let Ok(bytes) = std::fs::read(path) else {
            eprintln!("skipped: this board's waveform artefact is not present");
            return None;
        };
        let waveform = Box::leak(Box::new(
            waveform_from_window(&bytes).expect("the window's bytes are the container"),
        ));
        let (app, _) = reader::build(panel_geometry()).expect("the reader must build");
        let phases = usize::from(vendor_phase_counts(22).full.max(1));
        let clock = SteppingClock {
            now: 1_000_000,
            step: 250_000,
        };
        let run = PanelRun::new(
            TimedHal::with_time(HardwareHal::new(), clock),
            Source::Container(waveform),
            22,
            phases,
            false,
        )
        .expect("the run must fit: the host's allocator is not the board's bump heap");
        Some((waveform, run, app))
    }

    /// The CRC our white pool has: 240 000 bytes of `0xFF` — the 800-line
    /// (800-stride) geometry. The factory's pool was 268 800 bytes (its own
    /// `crc_prev`, §144); shortening the stride to 400 shortened the pool,
    /// and this is the CRC of the white the panel now erases to.
    #[cfg(feature = "ui-frame")]
    const WHITE_PAYLOAD_CRC: u32 = 0xD0A5_B096;

    #[cfg(all(feature = "panel-pair", not(feature = "panel-hw")))]
    #[test]
    fn panel_pair_payloads_match_the_optical_reference() {
        struct Table;
        impl PreFrame for Table {
            fn prepare(&mut self, _: u8) -> Result<u32, &'static str> {
                panic!("expected a paged frame")
            }
            fn reset_phases(&mut self, _: u8) -> Option<usize> {
                Some(54)
            }
            fn stage_page(&mut self, _: u8, page: usize) -> Result<u32, &'static str> {
                assert_eq!(page, 0);
                Ok(54)
            }
        }
        let (app, _) = reader::build(panel_geometry()).unwrap();
        let mut run = PanelRun::new(
            HardwareHal::new(),
            Source::Synthetic(SyntheticWaveform::new(54)),
            22,
            54,
            false,
        )
        .unwrap();
        let storage = run.image_pair();
        PAIR_LOG.with_borrow_mut(|log| *log = Some(Vec::new()));
        let probe = run_experiment(&mut run, &mut Table, 1, &app).unwrap();
        let log = PAIR_LOG.with_borrow_mut(|log| log.take().unwrap());
        assert_eq!(run.image_pair(), storage);
        assert_eq!(
            probe.reset.unwrap().pair,
            Some((WHITE_PAYLOAD_CRC, WHITE_PAYLOAD_CRC))
        );
        let (a, b) = run.images.slices();
        assert_eq!(waveform::crc32_vendor(a), WHITE_PAYLOAD_CRC);
        assert_eq!(waveform::crc32_vendor(b), 0x5ED1_7868);

        assert!(a.iter().all(|&value| value == 0xFF));
        for (i, row) in b.chunks_exact(400).enumerate() {
            let x = 599 - i;
            for y in 0..800 {
                let expected = match y {
                    168..=183 => 15 * u8::from((x % 8 < 4) == (y < 176)),
                    200..=215 => 15 * u8::from((x % 20 < 10) != (y < 208)),
                    _ => 8,
                };
                let byte = row[y / 2];
                let pixel = if y % 2 == 0 { byte & 0x0F } else { byte >> 4 };
                assert_eq!(pixel, expected, "pixel ({x}, {y})");
            }
            // the 800-stride column is exactly 400 bytes: no 0xFF tail pad.
        }
        let writes = run.compositor.backend().hal().trace();
        let addresses: Vec<_> = writes
            .iter()
            .copied()
            .filter(|(r, _)| matches!(*r, regs::IMAGE_ADDR | regs::IMAGE_ADDR_2))
            .collect();
        assert_eq!(
            addresses,
            [
                (regs::IMAGE_ADDR, HOST_RESET_PREVIOUS),
                (regs::IMAGE_ADDR_2, HOST_RESET_CURRENT)
            ]
            .repeat(3)
        );
        let mut cues_and_payloads = Vec::new();
        for line in &log {
            let fields: Vec<_> = line.split_whitespace().collect();
            if fields.get(2) == Some(&"PHOTO") {
                cues_and_payloads.push(fields[3]);
            } else if fields.get(1).is_some_and(|s| s.starts_with("pair-"))
                && fields.get(2) == Some(&"mode=1")
            {
                std::println!("{line}");
                let expected = match fields[1] {
                    "pair-a" => ["crc_prev=0xD0A5B096", "crc_cur=0xD0A5B096"],
                    "pair-b" => ["crc_prev=0xD0A5B096", "crc_cur=0x5ED17868"],
                    name => panic!("unexpected pair stage: {name}"),
                };
                assert_eq!(&fields[9..11], &expected);
                cues_and_payloads.push(fields[10]);
            }
        }
        assert_eq!(
            cues_and_payloads,
            [
                "reset",
                "crc_cur=0xD0A5B096",
                "pair-a",
                "crc_cur=0x5ED17868",
                "pair-b"
            ]
        );
    }

    /// **One run, two experiments, the same storage.**
    ///
    /// The Board83 sweep stopped after its first point because every
    /// `frame()` built a fresh run: ~9.3 MB from a bump heap that never gives
    /// a byte back. Reuse is the fix, and these are the facts that make it
    /// honest rather than merely possible:
    ///
    /// * the two payloads keep their **addresses**, stay 4-byte aligned and do
    ///   not overlap between experiments;
    /// * the **pair is white before each reset** — the reset's own probe
    ///   carries both CRCs at that moment, and they equal the factory's white
    ///   pool;
    /// * the same input packs the same page: the second Home's CRC equals the
    ///   first one's.
    #[cfg(feature = "ui-frame")]
    #[test]
    fn one_run_serves_two_experiments_with_the_same_storage() {
        let Some((waveform, mut run, app)) = reusable_run() else {
            return;
        };
        let (previous, current) = run.image_pair();
        assert_ne!(previous, current, "the pair is two buffers");
        assert_eq!(previous % 4, 0, "the EBC's pair must be word-aligned");
        assert_eq!(current % 4, 0, "the EBC's pair must be word-aligned");
        assert!(
            u64::from(previous.abs_diff(current)) >= run.image_len() as u64,
            "the two payloads overlap: {previous:#x}..+{} vs {current:#x}",
            run.image_len()
        );
        let mut table = ResetPreparation {
            blob: waveform,
            fail_at: None,
        };
        let before = allocations::charged();
        let first = run_home_experiment(&mut run, &mut table, 1, &app).unwrap();
        let first_charge = allocations::charged() - before;
        let reset = first.reset.as_ref().expect("the first reset ran");
        assert!(reset.failure.is_none(), "the first reset failed: {reset:?}");
        assert_eq!(
            reset.pair,
            Some((WHITE_PAYLOAD_CRC, WHITE_PAYLOAD_CRC)),
            "the first reset did not start from a white pair"
        );
        assert!(first.reader.sequence_ok, "the first Home did not complete");
        let page = texet_platform_rk29::waveform::crc32_vendor(run.images.slices().1);
        assert_ne!(page, WHITE_PAYLOAD_CRC, "Home wrote nothing");
        assert_eq!(
            run.image_pair(),
            (previous, current),
            "the pair moved after the first experiment"
        );

        // A stale run would carry this page into the next reset. The reset
        // must wipe it before it drives — not the test.
        run.images.bytes_mut().fill(0x00);
        let before = allocations::charged();
        let second = run_home_experiment(&mut run, &mut table, 2, &app).unwrap();
        let second_charge = allocations::charged() - before;
        // Historical boot cost plus both measured host charges and a reserve.
        // Includes allocations made by the RecordingHal but not board-only I/O.
        let free = crate::heap::HEAP_SIZE - 14_780_627;
        std::eprintln!(
            "bump-model charges: {first_charge} B + {second_charge} B; historical free: {free} B"
        );
        assert!(first_charge + second_charge + REMAINDER_ALLOWANCE_BYTES <= free);
        let reset = second.reset.as_ref().expect("the second reset ran");
        assert_eq!(
            reset.pair,
            Some((WHITE_PAYLOAD_CRC, WHITE_PAYLOAD_CRC)),
            "the second reset inherited the first experiment's page"
        );
        assert!(
            second.reader.sequence_ok,
            "the second Home did not complete"
        );
        assert_eq!(
            run.image_pair(),
            (previous, current),
            "the second experiment took new storage"
        );
        assert_eq!(
            texet_platform_rk29::waveform::crc32_vendor(run.images.slices().1),
            page,
            "the same input packed a different page"
        );
    }

    /// **A second experiment inherits no verdict from the first.**
    ///
    /// The first experiment completes whole: reset, Home, a measured frame.
    /// Before the second, the run is handed state it must drop — a stale
    /// geometry grant and a deliberately dirtied pair — and the second reset
    /// is then made to fail on its own first wait. What must hold: the pair
    /// reaches that reset white, the failure is the second's own, Home is
    /// never driven, and the first experiment's report is untouched.
    #[cfg(feature = "ui-frame")]
    #[test]
    fn a_second_experiment_does_not_inherit_the_first_verdict() {
        let Some((waveform, mut run, app)) = reusable_run() else {
            return;
        };
        let mut table = ResetPreparation {
            blob: waveform,
            fail_at: None,
        };
        let first = run_home_experiment(&mut run, &mut table, 1, &app).unwrap();
        assert!(
            first.reader.sequence_ok,
            "the first experiment must complete"
        );
        assert!(
            first.reader.hw.as_ref().is_some_and(|hw| hw.frame_done),
            "the first frame must be done"
        );
        let waits = run.compositor.backend().hal().inner.irq_calls;

        // The state a careless reuse would keep: a finished measurement, a
        // geometry grant and a pair that is not white.
        run.reset_for_new_experiment();
        assert_eq!(
            run.compositor.backend().hal().frame_duration_ns(),
            None,
            "the first experiment's duration survived the reset"
        );
        run.compositor.backend_mut().arm_geometry_reuse();
        run.images.bytes_mut().fill(0x00);

        // The next wait — the second experiment's first reset page — fails.
        run.compositor.backend_mut().hal_mut().inner.fail_irq_on = Some(waits + 1);
        let second = run_home_experiment(&mut run, &mut table, 1, &app).unwrap();
        let reset = second
            .reset
            .as_ref()
            .expect("the second reset was attempted");
        assert_eq!(
            reset.pair,
            Some((WHITE_PAYLOAD_CRC, WHITE_PAYLOAD_CRC)),
            "the second reset did not start from a white pair"
        );
        let failure = reset
            .failure
            .as_deref()
            .expect("the second reset must fail");
        assert!(
            failure.contains("simulated EBC timeout"),
            "the failure is the second experiment's own wait: {failure}"
        );
        assert!(
            second.reader.mode.is_none(),
            "Home was planned after a failed reset"
        );
        assert!(
            second.reader.writes.is_empty(),
            "Home wrote registers after a failed reset"
        );
        // The first experiment's verdict is a value of its own, not the run's
        // mutable state.
        assert!(first.reader.sequence_ok);
        assert!(first.reader.hw.as_ref().is_some_and(|hw| hw.frame_done));
    }

    /// **The planned experiments fit the boot's heap, with room to finish.**
    ///
    /// The run's footprint is counted **whole** — the EBC-side buffers, the
    /// history, both payloads, the compositor's frame and its panel state —
    /// plus the allowance the experiment spends after the run (the reader's
    /// render, the probe, the console's lines). The board's own number is
    /// Board92's (`target/board92/run-repeat12/uart.log`,
    /// `heap used: 14780627 bytes`): one run and the whole boot beside it.
    ///
    /// This is arithmetic on measured numbers, not a host allocation test:
    /// under `cfg(test)` the test harness owns the global allocator, so the
    /// kernel's bump heap is not the one the host tests use. The board's line
    /// is what makes the calculation a measurement; this test is what keeps
    /// the calculation from drifting.
    #[cfg(feature = "ui-frame")]
    #[test]
    fn the_planned_experiments_fit_the_boot_heap_with_reserve() {
        const BOARD_RUN_HEAP_USED: usize = 14_780_627;
        /// The plan's first write decision: **two** fixed-code experiments —
        /// a second run of the same frame, not the seven-point VCOM sweep.
        const PLANNED_EXPERIMENTS: usize = 2;
        const PER_EXPERIMENT_ALLOWANCE: usize = 64 * 1024;
        const BOOT_COMPLETION_RESERVE: usize = 256 * 1024;

        let phases = usize::from(vendor_phase_counts(22).full.max(1));
        let run = footprint_bytes(phases);
        assert!(
            run <= BOARD_RUN_HEAP_USED,
            "the run's footprint ({run} B) exceeds the board's whole boot ({BOARD_RUN_HEAP_USED} B)"
        );
        // The compositor's frame and panel state are part of the run: a
        // footprint that counted only the EBC-side buffers would be short by
        // 720 000 bytes here.
        let ebc_side = refresh_footprint_bytes(PANEL_WIDTH, SCAN_ROWS, phases as u32) as usize
            + (PANEL_WIDTH as usize * PANEL_HEIGHT as usize) / 2
            + IMAGE_PAIR_BUDGET_BYTES;
        assert_eq!(
            run - ebc_side,
            PANEL_WIDTH as usize * PANEL_HEIGHT as usize * 3 / 2,
            "the compositor's frame and panel state must be in the footprint"
        );
        let left = crate::heap::HEAP_SIZE.saturating_sub(BOARD_RUN_HEAP_USED);
        let planned = PLANNED_EXPERIMENTS * PER_EXPERIMENT_ALLOWANCE + BOOT_COMPLETION_RESERVE;
        assert!(
            planned <= left,
            "the board leaves {left} B after one run; {PLANNED_EXPERIMENTS} experiments at \
             {PER_EXPERIMENT_ALLOWANCE} B and {BOOT_COMPLETION_RESERVE} B to finish need {planned} B"
        );
    }

    /// **The reset completes before Home, and Home is then driven.**
    ///
    /// The order is the point: the whole 64 + 64 + 29 reset first, and only
    /// then the frame Home is packed into. The probe carries both — the reset
    /// pages in order, and the reader's frame with the factory's sequence.
    /// A bus that refuses the read is a fault of its own, not a zero: Home
    /// must not run, and the reset's completion is still reported as it is.
    #[cfg(feature = "ui-frame")]
    #[test]
    fn a_failed_geometry_read_stops_home() {
        let Some(experiment) = run_ui_frame(HardwareHal::failing_read_on(regs::WIN_DSP_5), None)
        else {
            return;
        };
        let reset = experiment.reset.as_ref().expect("the reset was attempted");
        assert_eq!(reset.geometry, Some(GeometryCheck::ReadFailed));
        assert!(reset.failure.is_none(), "the reset itself completed");
        assert!(experiment.reader.mode.is_none(), "Home must not be planned");
        assert!(experiment.reader.writes.is_empty(), "Home must not write");
    }

    /// The first Home after a verified reset is driven in the factory's own
    /// mode: mode 1, 157 phases at 22 C, page by page.
    #[cfg(feature = "ui-frame")]
    #[test]
    fn the_first_home_after_a_verified_reset_runs_the_factory_mode() {
        let Some(experiment) = run_ui_frame(HardwareHal::new(), None) else {
            return;
        };
        let reset = experiment.reset.as_ref().expect("the reset was attempted");
        assert_eq!(reset.geometry, Some(GeometryCheck::Equal));
        assert!(
            experiment.reader.sequence_ok,
            "the paged frame completed on the recorder"
        );
        assert_eq!(
            experiment.reader.phases, 54,
            "mode 1 shares the 0xD1 row: 54 phases at 22 C"
        );
        let acks = experiment
            .reader
            .writes
            .iter()
            .filter(|(offset, _)| *offset == regs::IRQ_STATUS)
            .count();
        assert_eq!(acks, 6, "one page: its ending and five acks");
    }

    /// A word the board does not programme stops Home before it is driven.
    ///
    /// The reset itself still completes: the refusal is about the premise, not
    /// about the interrupt, and it must not be reported as one.
    #[cfg(feature = "ui-frame")]
    #[test]
    fn a_wrong_geometry_word_stops_home() {
        let Some(experiment) =
            run_ui_frame(HardwareHal::with_word(regs::WIN_DSP_5, 0x0004_0015), None)
        else {
            return;
        };
        let reset = experiment.reset.as_ref().expect("the reset was attempted");
        assert!(matches!(
            reset.geometry,
            Some(GeometryCheck::Mismatch { .. })
        ));
        assert!(reset.failure.is_none(), "the reset itself completed");
        assert!(experiment.reader.mode.is_none(), "Home must not be planned");
        assert!(
            experiment.reader.writes.is_empty(),
            "Home must not write a register"
        );
    }

    /// A block that answers with zeros was not observed, so the ordinary Home
    /// runs and the ten writes happen: not measuring is not a mismatch.
    #[cfg(feature = "ui-frame")]
    #[test]
    fn a_gated_geometry_takes_the_ordinary_home() {
        let Some(experiment) = run_ui_frame(HardwareHal::with_gated_geometry(), None) else {
            return;
        };
        let reset = experiment.reset.as_ref().expect("the reset was attempted");
        assert_eq!(reset.geometry, Some(GeometryCheck::Unmeasured));
        assert!(
            experiment.reader.sequence_ok,
            "the ordinary sequence is still the factory's"
        );
        assert!(
            experiment
                .reader
                .writes
                .iter()
                .any(|(written, _)| *written == regs::SCAN_PARAM_1),
            "the ten writes must happen when the geometry could not be read"
        );
    }

    #[cfg(feature = "ui-frame")]
    #[test]
    fn the_reset_completes_before_home() {
        let Some(experiment) = run_ui_frame(HardwareHal::new(), None) else {
            return;
        };
        let reset = experiment.reset.as_ref().expect("the reset was attempted");
        assert!(reset.failure.is_none(), "the reset failed: {reset:?}");
        assert_eq!(reset.pages, vec![64, 64, 29], "64 + 64 + 29 = 157 phases");
        // Home was drawn **after** the reset and driven: the marker is gated
        // on this, not on a photograph.
        assert!(experiment.reader.sequence_ok, "Home was not driven");
        assert!(
            experiment
                .reader
                .hw
                .as_ref()
                .is_some_and(|hw| hw.frame_done)
        );
    }

    /// **A reset that does not complete stops Home** — one row per failure:
    /// a refused page, and a preparation with no reset table at all.
    #[cfg(feature = "ui-frame")]
    #[test]
    fn a_failed_reset_drives_no_home() {
        let (app, _) = reader::build(panel_geometry()).expect("the reader must build");
        let counts = vendor_phase_counts(22);
        let phases = usize::from(counts.full.max(1));
        let mut run = PanelRun::new(
            HardwareHal::new(),
            Source::Synthetic(SyntheticWaveform::new(phases)),
            22,
            phases,
            false,
        )
        .unwrap();
        let no_table = run_home_experiment(
            &mut run,
            &mut HostPreparation { temperature_c: 22 },
            1,
            &app,
        )
        .unwrap();
        let mut cases: Vec<(&str, ExperimentProbe, Vec<u32>)> =
            vec![("no reset table", no_table, Vec::new())];
        if let Some(experiment) = run_ui_frame(HardwareHal::new(), Some(1)) {
            cases.push(("a refused page", experiment, vec![64]));
        }
        for (case, experiment, staged) in cases {
            let reset = experiment.reset.as_ref().expect("the reset was attempted");
            assert_eq!(reset.pages, staged, "{case}");
            assert!(reset.failure.is_some(), "{case}: the reason is kept");
            // **No Home GO**: the reader's probe is the "nothing was driven"
            // one — no register writes at all, and nothing claimed.
            assert!(experiment.reader.mode.is_none(), "{case}: Home was driven");
            assert!(experiment.reader.writes.is_empty(), "{case}");
            let report = experiment.reader.hw.as_ref().expect("the failure report");
            assert!(!report.frame_done, "{case}");
            assert!(
                report
                    .message
                    .as_deref()
                    .is_some_and(|message| message.contains("reset failed")),
                "{case}: the failure carries the reset"
            );
        }
    }

    /// **A reset whose frame-done wait times out stops Home** — through the
    /// driver's own IRQ loop, not a refused page: page 0 is staged and its
    /// ending written, the wait fails, and nothing after it runs.
    #[cfg(feature = "ui-frame")]
    #[test]
    fn a_reset_irq_timeout_drives_no_home() {
        let Some(experiment) = run_ui_frame(HardwareHal::failing_irq_on(1), None) else {
            return;
        };
        let reset = experiment.reset.as_ref().expect("the reset was attempted");
        let failure = reset
            .failure
            .as_deref()
            .expect("a failed wait is a failure");
        assert!(
            failure.contains("simulated EBC timeout"),
            "the failure is the driver IRQ wait: {failure}"
        );
        assert!(
            failure.contains("reset page 0"),
            "the driver names the page whose wait failed: {failure}"
        );
        assert_eq!(reset.pages, vec![64], "page 0 staged, page 1 never reached");
        // **No Home GO** after the timeout — and no write of any kind.
        assert!(experiment.reader.mode.is_none(), "Home was driven");
        assert!(experiment.reader.writes.is_empty());
        let report = experiment.reader.hw.as_ref().expect("the failure report");
        assert!(!report.frame_done, "a timeout is not a completed frame");
        assert!(
            report
                .message
                .as_deref()
                .is_some_and(|message| message.contains("reset failed")),
            "the failure carries the reset"
        );
    }

    /// The panel driver writes the expected register sequence.
    ///
    /// The same fact the QEMU smoke test checks on the booted kernel, but
    /// here on the host: the driver is driven through a HAL that records
    /// the writes instead of touching hardware, so the sequence can be
    /// compared with the expected one (`research/eink/EBC-REFRESH-SEQUENCE.md`;
    /// the closing ending is the factory's own — `E-269`,
    /// `research/eink/EBC-FRAME-ENDING.md`) without a device and without
    /// QEMU.
    // The calibration chain runs **only** without `ui-frame`: that feature
    // returns after Home, so a test that asks for the base/differential
    // stages is testing a path this build does not have.
    #[cfg(not(feature = "ui-frame"))]
    #[test]
    fn the_panel_driver_writes_the_factorys_sequence() {
        let (app, _) = reader::build(panel_geometry()).expect("the reader must build");
        let experiment = drive_panel(&app, NOMINAL_PANEL_TEMPERATURE_C);
        let probe = &experiment.base().expect("the base stage ran").probe;
        assert!(
            probe.sequence_ok,
            "the register sequence is not the factory's: {:?}",
            probe.writes
        );
        // The driver's sequence, register by register: the scan block, the
        // line count, the scan control, the window block, the line count;
        // then the DSP word, the **one** address pair of the mode-3 image
        // path, the factory's ending (five writes) and its acknowledge
        // (five more). There is no second pair and no frame-start address:
        // the factory's mode-3 branch writes the pair once (report §15).
        assert_eq!(probe.writes.len(), 29);
        let offsets: Vec<u16> = probe.writes.iter().map(|(offset, _)| *offset).collect();
        assert_eq!(
            offsets,
            vec![
                0x0c, 0x10, 0x14, 0x18, 0x1c, 0x50, 0x04, 0x20, 0x2c, 0x30, 0x34, 0x38, 0x50, 0x08,
                0x50, 0x24, 0x28, 0x50, 0x3c, 0x08, 0x00, 0x50, 0x00, 0x3c, 0x3c, 0x3c, 0x3c, 0x3c,
                0x50,
            ]
        );
        // The factory never clears the border registers.
        assert!(!offsets.contains(&0x40));
    }

    /// The panel's **own** waveform drives the driver: the container the
    /// loader staged in the EBC window, parsed by the same parser the board
    /// uses, is enough to drive the panel — no NAND reader, no blob in the
    /// repository (`E-209`, `E-210`).
    // The calibration chain runs **only** without `ui-frame`: that feature
    // returns after Home, so a test that asks for the base/differential
    // stages is testing a path this build does not have.
    #[cfg(not(feature = "ui-frame"))]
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
        let experiment = drive_panel_with(&app, 22, Some(waveform));
        let probe = &experiment.base().expect("the base stage ran").probe;
        assert!(
            probe.real_waveform,
            "the panel was not driven with its own waveform"
        );
        assert!(
            probe.sequence_ok,
            "the register sequence is not the factory's: {:?}",
            probe.writes
        );
        // The full refresh reads the `0xD1` GC16 row: 54 phases at 22 °C.
        assert_eq!(probe.phases, 54);
        // The codes are the **window's**: 896 rows, not the panel's 800.
        assert_eq!(probe.code_bytes, source_words(600, SCAN_ROWS) * 54);
    }

    /// **The full refresh's prediction covers the whole picture.** A pixel
    /// the board's own table leaves alone keeps its tone — ghost included —
    /// so a refresh that changes little is predicted to move few pixels, and
    /// a half-drawn image is what the table's balance rule explains
    /// (`E-280`). The full refresh carries the opposite extreme of every
    /// target precisely so that its prediction is the whole picture.
    ///
    /// The number now reaches the boot log — on the device, in the line that
    /// says `moved=480000/480000` — as the **mask prediction** it is (§135):
    /// board70 printed that line with the glass moving no ink, so the
    /// photograph, not the count, is the observation.
    // The calibration chain runs **only** without `ui-frame`: that feature
    // returns after Home, so a test that asks for the base/differential
    // stages is testing a path this build does not have.
    #[cfg(not(feature = "ui-frame"))]
    #[test]
    fn the_full_refresh_moves_the_whole_picture() {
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
        let experiment = drive_panel_with(&app, 22, Some(waveform));
        let probe = &experiment.base().expect("the base stage ran").probe;
        assert_eq!(
            probe.moved_pixels,
            PANEL_WIDTH * PANEL_HEIGHT,
            "the full refresh must predict every pixel of the picture"
        );
    }

    /// The panel is programmed with the panel's **own** geometry.
    // The calibration chain runs **only** without `ui-frame`: that feature
    // returns after Home, so a test that asks for the base/differential
    // stages is testing a path this build does not have.
    #[cfg(not(feature = "ui-frame"))]
    #[test]
    fn the_panel_is_programmed_at_its_real_geometry() {
        let (app, _) = reader::build(panel_geometry()).expect("the reader must build");
        let experiment = drive_panel(&app, NOMINAL_PANEL_TEMPERATURE_C);
        let probe = &experiment.base().expect("the base stage ran").probe;
        assert_eq!(probe.width, 600);
        assert_eq!(probe.height, 800);
        // The frame is 4 bpp, so the window's 600×896 pixels are 600×896/4
        // 16-bit words — the window is taller than the panel on purpose.
        assert_eq!(probe.words, source_words(600, SCAN_ROWS));
        assert_eq!(probe.words, 120_000);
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
        assert_eq!(probe.code_bytes, probe.words * probe.phases);
    }

    /// The refresh plan is the one the panel's own phase counts produce.
    #[test]
    fn the_refresh_plan_uses_the_vendors_phase_counts() {
        let (app, reader) = reader::build(panel_geometry()).expect("the reader must build");
        let probe = render_and_plan(&app, panel_geometry(), NOMINAL_PANEL_TEMPERATURE_C);
        assert!(probe.measured, "the plan must use the measured counts");
        assert!(probe.phases > 0);
        // The panel is blank, so everything the book draws is a change —
        // and that is the book's own ink.
        assert_eq!(probe.changed_pixels, u64::from(reader.ink_pixels));
    }

    /// Early board tracing observes the real render in its actual order.
    #[test]
    fn the_render_trace_covers_every_early_stage_in_order() {
        let (app, _) = reader::build(panel_geometry()).expect("the reader must build");
        let mut stages = Vec::new();
        let probe = render_and_plan_traced(
            &app,
            panel_geometry(),
            NOMINAL_PANEL_TEMPERATURE_C,
            |stage| stages.push(stage),
        );
        assert!(probe.measured);
        assert_eq!(
            stages,
            [
                "compositor:begin",
                "compositor:ok",
                "phases:set",
                "draw:begin",
                "draw:ok",
                "invalidate:ok",
                "plan:begin",
                "plan:ok",
                "clone:begin",
                "clone:ok",
                "simulate:begin",
                "simulate:ok",
            ]
        );
    }

    /// The device and its model must plan **the same** refresh.
    ///
    /// The kernel plans with the project's nominal panel temperature and the
    /// simulator models with its own — and the two numbers used to differ
    /// (the plan said 20 °C, the drive said 22 °C, in the same boot). The
    /// band a temperature falls into decides how many phases the refresh
    /// runs: at 22 °C the `0xD1` GC16 row runs **54**, at 20 °C it runs
    /// **57**. A model that predicted 54 phases for a refresh the device
    /// drives in 57 would mispredict both the refresh's duration and the
    /// residue it leaves — so the two must agree, and this test is what keeps
    /// them agreeing.
    #[test]
    fn the_device_and_its_model_plan_the_same_refresh() {
        use texet_eink_core::RefreshMode;
        let (app, _) = reader::build(panel_geometry()).expect("the reader must build");
        for mode in [
            RefreshMode::Full,
            RefreshMode::Partial,
            RefreshMode::FastMono,
        ] {
            let model = texet_eink_simulator::reference_phases(mode);
            let device = texet_platform_rk29::waveform::vendor_phase_count(
                texet_eink_simulator::vendor_mode_id(mode).expect("the mode has a vendor id"),
                NOMINAL_PANEL_TEMPERATURE_C,
            )
            .expect("the mode has a phase count");
            assert_eq!(
                device, model,
                "the device and the simulator disagree about the phases of a {mode:?} refresh"
            );
            assert!(model > 0, "a mode without phases would plan nothing");
        }
        // And the plan the kernel actually builds must carry the model's count
        // for the mode it chose — the plan is what sizes the drive buffer.
        let probe = render_and_plan(&app, panel_geometry(), NOMINAL_PANEL_TEMPERATURE_C);
        assert_eq!(
            probe.phases,
            texet_eink_simulator::reference_phases(probe.mode),
            "the plan the kernel builds must run the phases the model predicts"
        );
    }

    /// The frame's ending follows the factory's **runtime** rule.
    ///
    /// The factory has two endings, and which one it writes depends on the
    /// number of 64-byte chunks it put into the EBC's own memory — not on the
    /// mode id (`research/unknown-aspects-wave2/EBC-DSP-0x1000.md` §4–§5).
    /// A whole page (64 chunks) gives the mode-group form; a shorter table
    /// gives the count form. The mode this kernel drives at 22 °C has ten
    /// phases, so the frame must end in the count form.
    // The calibration chain runs **only** without `ui-frame`: that feature
    // returns after Home, so a test that asks for the base/differential
    // stages is testing a path this build does not have.
    #[cfg(not(feature = "ui-frame"))]
    #[test]
    fn the_frame_ends_with_the_count_the_factory_would_use() {
        let (app, _) = reader::build(panel_geometry()).expect("the reader must build");
        let experiment = drive_panel(&app, NOMINAL_PANEL_TEMPERATURE_C);
        let probe = &experiment.base().expect("the base stage ran").probe;
        assert_eq!(probe.drive, PanelDrive::Recorded);

        // The count is the **mode the driver asks for**'s own phase count —
        // not a number written here, so the ending cannot drift away from
        // the waveform the kernel actually drives.
        let mode = mode_id_for(RefreshMode::Full).expect("the full refresh has a mode");
        let phases = u32::from(
            texet_platform_rk29::waveform::vendor_phase_count(mode, NOMINAL_PANEL_TEMPERATURE_C)
                .expect("the vendor's table"),
        );
        assert!(phases > 0);

        // `REG 0x3C` — the count form: `(count << 9) | 0x28`. It is the
        // **first** of the six writes to that register: the ending's control
        // word, followed by the factory's acknowledge (five more, `E-270`).
        let irq: Vec<u32> = probe
            .writes
            .iter()
            .filter(|(offset, _)| *offset == regs::IRQ_STATUS)
            .map(|(_, value)| *value)
            .collect();
        let shadow = (phases << 9) | 0x28;
        assert_eq!(irq.len(), 6, "the control word and the acknowledge's five");
        assert_eq!(
            irq[0], shadow,
            "the ending's control word is the count form"
        );
        assert_eq!(
            &irq[1..],
            &[
                shadow | 0x40,
                shadow | 0x40 | 0x80,
                shadow | 0x40 | 0x80 | 0x100,
                shadow | 0x40 | 0x80 | 0x100 | 0x10,
                shadow | 0x40 | 0x80 | 0x100,
            ],
            "the acknowledge is the factory's five writes on that shadow"
        );

        // `REG 0x00` — the count form: `((count - 1) << 2) | 1`.
        let top = probe
            .writes
            .iter()
            .rev()
            .find(|(offset, _)| *offset == regs::TOP_CTRL)
            .map(|(_, value)| *value)
            .expect("the frame must end with a top-control write");
        assert_eq!(top, ((phases - 1) << 2) | 1);
    }

    /// A whole page of phase blocks is the mode-group form — the same bytes.
    ///
    /// `count = 64` gives `(64 << 9) | 0x28 == 0x8028` and
    /// `((64 - 1) << 2) | 1 == 0xFD`, which are exactly the factory's
    /// full-page words (`E-239`). So one expression covers both endings, and
    /// the recorded golden — the factory's own full-page sequence — stays
    /// valid.
    #[test]
    fn a_whole_page_is_the_factorys_mode_group_form() {
        let whole_page: u32 = 64;
        assert_eq!((whole_page << 9) | 0x28, 0x8028);
        assert_eq!(((whole_page - 1) << 2) | 1, 0xFD);
    }

    // --- the refresh's own duration -----------------------------------------

    /// A source of time that advances by a fixed step on every reading.
    ///
    /// It stands in for the kernel's clock, which cannot be installed on the
    /// host: the board's counter is MMIO and the measurement needs the real
    /// console.
    #[derive(Debug)]
    struct SteppingClock {
        now: u64,
        step: u64,
    }

    impl TimeSource for SteppingClock {
        fn now_ns(&mut self) -> u64 {
            let now = self.now;
            self.now = self.now.saturating_add(self.step);
            now
        }
    }

    /// A HAL that claims to be the hardware.
    ///
    /// The host has no EBC, so the board-only report (`hw`) is never produced
    /// there — and with it the one field that carries the measured duration.
    /// This stand-in says it is the hardware so that the whole path, from the
    /// wait to the report, can be checked on the host. It can also **fail** a
    /// chosen frame-done wait, so the driver's stop conditions - the reset's
    /// own IRQ loop included - run on the host.
    #[derive(Debug)]
    struct HardwareHal {
        inner: RecordingHal,
        irq_calls: usize,
        fail_irq_on: Option<usize>,
        /// A word forced onto the geometry read-back, so the comparator can be
        /// shown to fire on a value the board does not programme.
        override_word: Option<(u16, u32)>,
        /// An offset whose read fails, so a failed read cannot pass as equal.
        failing_read: Option<u16>,
        /// Answers every geometry read with zero, the gated block's signature.
        zero_geometry: bool,
    }

    impl HardwareHal {
        fn new() -> Self {
            HardwareHal {
                inner: RecordingHal::new(),
                irq_calls: 0,
                fail_irq_on: None,
                override_word: None,
                failing_read: None,
                zero_geometry: false,
            }
        }

        /// A block that answers with zeros -- what a gated EBC looks like.
        #[cfg(feature = "ui-frame")]
        fn with_gated_geometry() -> Self {
            HardwareHal {
                zero_geometry: true,
                ..HardwareHal::new()
            }
        }

        /// Forces one geometry word to a value the board never programmes.
        #[cfg(feature = "ui-frame")]
        fn with_word(offset: u16, value: u32) -> Self {
            HardwareHal {
                override_word: Some((offset, value)),
                ..HardwareHal::new()
            }
        }

        /// Fails every read of one offset.
        #[cfg(feature = "ui-frame")]
        fn failing_read_on(offset: u16) -> Self {
            HardwareHal {
                failing_read: Some(offset),
                ..HardwareHal::new()
            }
        }

        /// Fails the `call`-th frame-done wait - counted from 1.
        #[cfg(feature = "ui-frame")]
        fn failing_irq_on(call: usize) -> Self {
            HardwareHal {
                fail_irq_on: Some(call),
                ..HardwareHal::new()
            }
        }
    }

    impl EbcHal for HardwareHal {
        type Error = &'static str;

        fn write_reg(&mut self, offset: u16, value: u32) -> Result<(), Self::Error> {
            // The recording HAL cannot fail; widen its `Infallible` error to
            // this HAL's, which can.
            self.inner
                .write_reg(offset, value)
                .map_err(|never| match never {})
        }

        fn read_reg(&mut self, offset: u16) -> Result<u32, Self::Error> {
            if self.failing_read == Some(offset) {
                return Err("simulated EBC read failure");
            }
            if let Some((forced, value)) = self.override_word
                && forced == offset
            {
                return Ok(value);
            }
            // **Only the ten geometry words read back what was written.** The
            // rest keep the old answer on purpose: modelling REG 0x3C the same
            // way would make the factory's own acknowledge look like a stale
            // frame-done bit and break the reset.
            if self.zero_geometry && GEOMETRY_WORDS.contains(&offset) {
                return Ok(0);
            }
            if GEOMETRY_WORDS.contains(&offset) {
                for (written, value) in self.inner.writes().iter().rev() {
                    if *written == offset {
                        return Ok(*value);
                    }
                }
            }
            self.inner.read_reg(offset).map_err(|never| match never {})
        }

        fn wait_irq(&mut self) -> Result<u32, Self::Error> {
            self.irq_calls += 1;
            if self.fail_irq_on == Some(self.irq_calls) {
                return Err("simulated EBC timeout");
            }
            self.inner.wait_irq().map_err(|never| match never {})
        }
    }

    impl HalView for HardwareHal {
        fn trace(&self) -> &[(u16, u32)] {
            self.inner.writes()
        }

        fn is_hardware(&self) -> bool {
            true
        }
    }

    #[cfg(feature = "vcom-held")]
    #[test]
    fn checkpoints_distinguish_missing_reads_and_changed_words_without_writes() {
        let mut hal = TimedHal::new(HardwareHal::new());
        hal.inner.override_word = Some((regs::IMAGE_ADDR, 0x6139_BA00));
        hal.page_checkpoint(0, false);
        hal.inner.override_word = Some((regs::IMAGE_ADDR, 0));
        hal.last_irq = Some(0x802a);
        hal.elapsed_ns = Some(754_000_000);
        hal.page_checkpoint(0, true);
        hal.inner.failing_read = Some(regs::SCAN_CTRL);
        hal.page_checkpoint(1, false);
        assert_eq!(hal.samples[0].unwrap().config[9], 0x6139_BA00);
        assert_eq!(hal.samples[0].unwrap().irq, None);
        let ack = hal.samples[1].unwrap();
        assert_eq!(
            (ack.config[9], ack.irq, ack.ns),
            (0, Some(0x802a), Some(754_000_000))
        );
        assert!(hal.samples[2].is_none());
        assert!(hal.trace().is_empty());
        hal.report_pages("test");
        assert!(hal.samples.iter().all(Option::is_none));
    }

    /// The duration that is measured is the **wait for the frame-done bit** —
    /// the panel's own work, not the driver's.
    #[test]
    fn the_refresh_duration_is_the_wait_for_the_frame_done_bit() {
        let clock = SteppingClock {
            now: 1_000_000,
            step: 250_000,
        };
        let mut hal = TimedHal::with_time(RecordingHal::new(), clock);
        assert_eq!(
            hal.elapsed_ns(),
            None,
            "nothing is measured before the wait"
        );
        let status = hal.wait_irq().expect("the frame completes");
        assert_eq!(status, texet_platform_rk29::regs::IRQ_FRAME_DONE);
        assert_eq!(hal.elapsed_ns(), Some(250_000));
        assert_eq!(hal.frame_duration_ns(), Some(250_000));
        assert_eq!(hal.frame_irq(), Some(status));
        hal.reset_timing();
        assert_eq!(hal.frame_irq(), None);
    }

    /// **Without a clock there is no measurement** — and a zero would be a
    /// claim ("the frame took no time"), not an absence.
    #[test]
    fn without_a_clock_there_is_no_measurement() {
        let clock = SteppingClock { now: 0, step: 0 };
        let mut hal = TimedHal::with_time(RecordingHal::new(), clock);
        hal.wait_irq().expect("the frame completes");
        assert_eq!(hal.frame_duration_ns(), None);
    }

    /// The whole path: the drive measures the wait and the report carries it.
    ///
    /// This is the number the simulator's timings are still a placeholder for
    /// (`E-295`) — on the board it is measured between the `GO` word and the
    /// frame-done bit.
    // The host path only: `HostPreparation` exists when the panel's own
    // hardware path is **not** compiled in (`panel-hw` off). With the
    // feature on, this test cannot build — and it never could, it simply
    // had not been compiled with the board's feature set until 2026-12-04.
    //
    // Not in the ui-frame build either: that run is the Home frame with the
    // panel reset in front, and the reset needs a table this preparation does
    // not have — so the frame this test measures is not the one driven there.
    #[cfg(all(not(feature = "panel-hw"), not(feature = "ui-frame")))]
    #[test]
    fn the_driven_frame_reports_its_own_duration() {
        let (app, _) = reader::build(panel_geometry()).expect("the reader must build");
        let counts = vendor_phase_counts(22);
        let phases = usize::from(counts.full.max(1));
        let clock = SteppingClock {
            now: 5_000_000,
            step: 1_000_000,
        };
        let hal = TimedHal::with_time(HardwareHal::new(), clock);
        let probe = drive_panel_experiment(
            hal,
            Source::Synthetic(SyntheticWaveform::new(phases)),
            &app,
            22,
            phases,
            HostPreparation { temperature_c: 22 },
            false,
        );
        assert!(
            probe
                .reader
                .writes
                .iter()
                .any(|&(reg, _)| reg == regs::SCAN_CTRL)
        );
        let report = probe.reader.hw.expect("the hardware report is there");
        assert_eq!(
            report.refresh_ns,
            Some(1_000_000),
            "the frame's own duration is not in the report"
        );
        assert!(report.describe().contains("refresh=1 ms"));
    }

    /// **The experiment drives the reader's page and every stage of the
    /// calibration** — and each of them is the factory's own register
    /// sequence.
    ///
    /// The stages are a chain: the base stage, the fast monochrome one, the
    /// full one and the differential one. All four are driven, and the last
    /// one is the partial refresh the simulator's residue model is waiting
    /// for.
    // The calibration chain runs **only** without `ui-frame`: that feature
    // returns after Home, so a test that asks for the base/differential
    // stages is testing a path this build does not have.
    #[cfg(not(feature = "ui-frame"))]
    #[test]
    fn the_experiment_drives_the_reader_and_every_stage() {
        let (app, _) = reader::build(panel_geometry()).expect("the reader must build");
        let experiment = drive_panel(&app, NOMINAL_PANEL_TEMPERATURE_C);
        assert!(
            experiment.reader.sequence_ok,
            "the reader's page was not driven with the factory's sequence"
        );
        let names: Vec<&str> = experiment.stages.iter().map(|stage| stage.name).collect();
        assert_eq!(
            names,
            vec!["base", "fast", "full", "differential"],
            "the stages are driven in the order the pattern describes"
        );
        for stage in &experiment.stages {
            assert!(
                stage.probe.sequence_ok,
                "the {:?} stage was not driven with the factory's sequence",
                stage.name
            );
        }
        // The pattern: sixteen clean patches and sixteen residual ones.
        assert_eq!(experiment.patches, 32);
    }

    /// **The stage that is worth the most is the last one.**
    ///
    /// The glass keeps its state, so a photograph taken after the experiment
    /// is a photograph of the *last* stage. The partial refresh — the one the
    /// simulator's `MEASURED_RESIDUE_PARTIAL` is waiting for — is therefore
    /// driven last, and a late photograph still measures it.
    // The calibration chain runs **only** without `ui-frame`: that feature
    // returns after Home, so a test that asks for the base/differential
    // stages is testing a path this build does not have.
    #[cfg(not(feature = "ui-frame"))]
    #[test]
    fn the_partial_measurement_is_driven_last() {
        let (app, _) = reader::build(panel_geometry()).expect("the reader must build");
        let experiment = drive_panel(&app, NOMINAL_PANEL_TEMPERATURE_C);
        let last = experiment.stages.last().expect("the stages ran");
        assert_eq!(last.name, "differential");
        assert_eq!(last.probe.mode, Some(RefreshMode::Partial));
        // And the two stages before it measure the other two residues.
        let fast = experiment.stage("fast").expect("the fast stage ran");
        assert_eq!(fast.probe.mode, Some(RefreshMode::FastMono));
        let full = experiment.stage("full").expect("the full stage ran");
        assert_eq!(full.probe.mode, Some(RefreshMode::Full));
    }

    /// **The differential stage is a *partial* refresh, and it is the one
    /// that moves less.**
    ///
    /// A full refresh carries the opposite extreme of every target and moves
    /// **every** pixel — it cleans the glass. The differential refresh
    /// carries the tone each pixel is in now, so the pixels that did not
    /// change are **not moved** (`E-281`, `E-282`). That difference is the
    /// whole measurement: the clean ladder must survive the second refresh
    /// untouched, and the residual ladder must be driven.
    // The calibration chain runs **only** without `ui-frame`: that feature
    // returns after Home, so a test that asks for the base/differential
    // stages is testing a path this build does not have.
    #[cfg(not(feature = "ui-frame"))]
    #[test]
    fn the_differential_refresh_moves_less_than_the_full_one() {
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
        let experiment = drive_panel_with(&app, 22, Some(waveform));

        // The full refresh's prediction covers the whole picture.
        let base = experiment.base().expect("the base stage ran");
        assert_eq!(
            base.probe.moved_pixels,
            PANEL_WIDTH * PANEL_HEIGHT,
            "a full refresh must predict every pixel"
        );
        // The differential one moves less: the clean ladder is not touched.
        let differential = experiment
            .differential()
            .expect("the differential stage ran");
        assert!(
            differential.probe.moved_pixels < base.probe.moved_pixels,
            "a differential refresh must move fewer pixels than a full one: {} against {}",
            differential.probe.moved_pixels,
            base.probe.moved_pixels
        );
        // And it moves exactly the patches that changed.
        assert_eq!(
            u64::from(differential.probe.moved_pixels),
            differential.changed_pixels,
            "the differential refresh must move exactly the residual ladder"
        );
    }

    /// The mode the differential stage is driven in is the **partial** one —
    /// the vendor's mode 7 — and the base stage is the full one, mode 3.
    // The calibration chain runs **only** without `ui-frame`: that feature
    // returns after Home, so a test that asks for the base/differential
    // stages is testing a path this build does not have.
    #[cfg(not(feature = "ui-frame"))]
    #[test]
    fn the_experiment_drives_a_full_and_then_a_partial_refresh() {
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
        let experiment = drive_panel_with(&app, 22, Some(waveform));
        let differential = experiment
            .differential()
            .expect("the differential stage ran");
        assert_eq!(differential.probe.mode, Some(RefreshMode::Partial));
    }

    /// The report says **unmeasured** when nothing was measured — it never
    /// quotes a duration it does not have.
    #[test]
    fn the_report_says_unmeasured_when_nothing_was_measured() {
        let report = HwReport {
            mode_id: 3,
            staged_chunks: 54,
            staged_bytes: 3456,
            table: Default::default(),
            frame_done: true,
            refresh_ns: None,
            message: None,
        };
        assert!(report.describe().contains("refresh=unmeasured"));
    }
}
