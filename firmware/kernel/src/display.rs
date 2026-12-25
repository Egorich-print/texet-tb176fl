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
const SCAN_ROWS: u32 = 896;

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
const _: () = {
    let window = WinDsp::tb176fl();
    assert!(window.win2_low == SCAN_ROWS && window.win2_high == PANEL_WIDTH);
    assert!(SCAN_ROWS.is_multiple_of(2));
    assert!(IMAGE_PAYLOAD_BYTES == PANEL_WIDTH as usize * (SCAN_ROWS as usize / 2));
};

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
const _: () = assert!(IMAGE_PAYLOAD_BYTES == 0x41A00);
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
    assert_eq!(cur_addr - prev_addr, 0x41A00);
    assert_eq!(images.addresses(), (prev_addr as u32, cur_addr as u32));
    assert_eq!((previous.len(), current.len()), (0x41A00, 0x41A00));
    assert!(previous.iter().chain(current).all(|&b| b == 0xFF));

    let current = images.current_mut();
    assert_eq!(current.as_ptr() as usize, cur_addr);
    assert_eq!(current.len(), 0x41A00);
    current[0x41A00 - 1] = 0;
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
}

#[cfg(feature = "ui-frame")]
mod home;
mod refresh;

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

mod geometry;
#[cfg(test)]
use geometry::GEOMETRY_WORDS;
pub use geometry::GeometryCheck;
use geometry::read_geometry;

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
            let stride = (SCAN_ROWS as usize) / 2;
            for (i, row) in data.chunks_exact_mut(stride).enumerate() {
                row[..stride].fill(0x88);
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
        // Never reuse the image buffers while the previous DMA is unconfirmed.
        let check_frame = |name: &str, probe: &PanelProbe| {
            if let Some(hw) = &probe.hw
                && !hw.frame_done
            {
                say(&format!("panel: NO-DONE stage={name} {}", hw.describe()));
                return false;
            }
            true
        };
        if !check_frame("reader", &reader_probe) {
            return Err("reader NO-DONE: calibration skipped");
        }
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
            if !check_frame(stage.name, &probe) {
                return Err("calibration frame did not complete");
            }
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

#[cfg(test)]
std::thread_local! {
    static PANEL_LOG: core::cell::RefCell<Option<Vec<String>>> = const { core::cell::RefCell::new(None) };
}

/// Writes a line on the board's console.
///
/// The **host** has no console: the UART lives at a physical address that
/// only the target's memory map has, and the host's tests must not touch
/// it. So the host build says nothing — the tests read the probe, not the
/// console — while the board and the QEMU model print.
fn say(line: &str) {
    #[cfg(test)]
    PANEL_LOG.with_borrow_mut(|log| {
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

mod sequence;
use sequence::{ImageAddresses, is_factory_sequence, is_factory_sequence_reusing_geometry};

/// Whether a tour step's DMA has settled — i.e. whether it is safe to reclaim the
/// step's frame/code buffers.
///
/// `None` (host/QEMU stand-in, no panel driven) → settled: there is no DMA to wait for,
/// so the reset always fires. On the board it is `Some(report)`: settled only when
/// `frame_done` — the EBC has confirmed the frame, so the code/payload buffers are no
/// longer being fetched. On NO-DONE / a timeout this is false, and the tour must abort
/// (no reset, no re-drive) rather than cut a live DMA or stack a new frame on buffers the
/// EBC is still reading.
pub fn tour_dma_settled(hw: Option<&HwReport>) -> bool {
    hw.is_none_or(|hw| hw.frame_done)
}

#[cfg(test)]
mod tests;
