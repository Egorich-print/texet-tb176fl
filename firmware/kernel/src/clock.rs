//! The kernel's **clock**: a real time base, measured on the board.
//!
//! # The problem this solves
//!
//! The kernel had **no tick source**. Every delay was a spin loop
//! calibrated with the *factory's* `LOOPS_PER_USEC 13` — a number that
//! belongs to the factory's own loop body, on a CPU clock nobody ever
//! measured. On the real board a nominal **40 ms** pause took **8.3 s**:
//! the delay was **~208× too long**. That broke the simulator's refresh
//! timings (the durations it prints are placeholders, because the real
//! duration of a phase was never measured) and it ate the boot: ~72 s of a
//! 100 s boot was spin loops.
//!
//! # What this module does
//!
//! 1. brings a **counter** up — the board's **timer 3** where the build
//!    has the board, otherwise the CPU's **cycle counter**;
//! 2. **measures** how fast that counter ticks, using the only reference
//!    on this board that needs no assumption about the CPU: **the
//!    console's bit rate**;
//! 3. installs the result as the kernel's clock, so that `now_ns()`,
//!    `sleep_ms()` and `sleep_us()` mean what they say;
//! 4. **checks itself**: it sleeps for 100 ms and reports, in parts per
//!    million, how far off it was.
//!
//! # The reference, and what it assumes
//!
//! The console runs at **115200 8N1**, so one byte is exactly **ten bit
//! times** — 86.8 µs at the nominal rate. The measurement writes a burst of
//! bytes to the console and counts the counter's ticks across it.
//!
//! ⚠ **The premise**, stated plainly: the console's "the transmitter is
//! ready" bit must mean **the shift register is empty**, so that a byte
//! really does take ten bit times to leave the transmitter. If the bit
//! means "the holding register has room" (or "the FIFO is not full"), the
//! burst does not block at all, the measured rate collapses towards zero,
//! and the measurement **fails loudly** instead of returning a wrong
//! number. Which of the two it is on this board is `UNKNOWN` — see
//! `research/boot/CLOCK.md`.
//!
//! # The numbers this module prints
//!
//! * the **measured** rate — never a nominal one;
//! * the **spread** of the per-byte intervals, in parts per million: the
//!   measurement's own jitter;
//! * the factory's **nominal** rate for the same clock, and the deviation
//!   from it, as a **cross-check**. The nominal rate comes from the
//!   factory kernel's own boot log
//!   (`research/boot/live/factory-boot-20261109.txt`, line 31) and is
//!   labelled as nominal everywhere it appears.
//!
//! # The old path
//!
//! [`crate::vcom_hw::BoardDelay`] still spins. The **one-line** change that
//! makes it use this clock is in `research/boot/CLOCK.md`; until it is made,
//! the spin stays what it always was — a nominal wait, not a measured one.

use core::cell::UnsafeCell;
use core::fmt::{self, Write};

use texet_platform_rk29::clock as rk29_clock;

use crate::uart::{Uart, UartWriter};

// ---------------------------------------------------------------------------
// The reference
// ---------------------------------------------------------------------------

/// The console's **bit rate** — the reference the clock is measured against.
///
/// `VERIFIED` — the factory kernel's command line names the console
/// `console=ttyS1,115200n8n` (`research/boot/live/factory-boot-20261109.txt`,
/// line 36), and the loader writes the divisor 13 for it.
pub const REFERENCE_BAUD: u64 = 115_200;

/// The **bit times** in one 8N1 byte: a start bit, eight data bits and a
/// stop bit.
///
/// `VERIFIED` — the console is 8N1 (the same log line).
pub const BITS_PER_BYTE: u64 = 10;

/// The byte the calibration writes to the console.
///
/// A **space**: the calibration has to put real bytes on the wire, and a
/// space is the least intrusive thing to do to a boot log.
const FILLER: u8 = b' ';

/// How many bytes the calibration writes **before** it starts measuring.
///
/// Two: the first one may have to wait for the console to finish whatever
/// it was sending, and the second one then waits for the first — so when
/// the measured burst starts, the transmitter is busy and every byte of
/// the burst waits for exactly one byte time.
const WARMUP_BYTES: u32 = 2;

/// How many bytes one measurement burst is.
///
/// Sixteen: long enough that the per-byte jitter averages out, short
/// enough that the calibration costs well under a millisecond.
const BURST_BYTES: u32 = 16;

/// The lowest rate a measurement is accepted at — **1 MHz**.
///
/// A counter on this SoC runs off the CRU's clock tree; the factory's own
/// boot log puts the peripheral domain at 24–144 MHz. A measured rate
/// below a megahertz is not a clock — it is a measurement that went wrong.
pub const MIN_ACCEPTED_HZ: u64 = 1_000_000;

/// The highest rate a measurement is accepted at — **1 GHz**.
///
/// The same reasoning, the other way: nothing on this SoC ticks at a
/// gigahertz.
pub const MAX_ACCEPTED_HZ: u64 = 1_000_000_000;

// ---------------------------------------------------------------------------
// The counter
// ---------------------------------------------------------------------------

/// A monotonic counter the clock can read.
pub trait Counter {
    /// The counter's **raw** 32-bit value.
    ///
    /// The value must rise within its range and wrap when it runs out.
    fn raw(&self) -> u32;
}

/// The board's **timer 3** is a counter.
///
/// The platform crate owns the register map; this is the one line that
/// makes it usable as the clock's counter.
impl Counter for rk29_clock::Timer {
    fn raw(&self) -> u32 {
        self.ticks()
    }
}

/// Where the clock's ticks come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// The board's **timer 3** — a hardware counter fed by `pclk_periph`.
    ///
    /// The rate does not depend on the CPU's clock, which is why it is
    /// tried first.
    Timer3,
    /// The CPU's **cycle counter** — CP15's `PMCCNTR`.
    ///
    /// Its rate is the **CPU clock**, and the public RK2918 tree has a
    /// `cpufreq` driver, so the rate can change under a running kernel.
    CycleCounter,
}

impl Source {
    /// The name the boot line prints.
    pub const fn name(self) -> &'static str {
        match self {
            Source::Timer3 => "timer3",
            Source::CycleCounter => "ccnt",
        }
    }

    /// The **nominal** rate of this source, from the factory's own boot log.
    ///
    /// ⚠ **Nominal**, never measured by this kernel. It is the cross-check
    /// the measured rate is compared against — nothing more.
    pub const fn nominal_hz(self) -> u64 {
        match self {
            Source::Timer3 => rk29_clock::TIMER3_NOMINAL_HZ,
            Source::CycleCounter => rk29_clock::CORE_CLOCK_HZ,
        }
    }
}

/// Extends a wrapping 32-bit counter to a monotonic 64-bit one.
#[derive(Debug, Clone, Copy, Default)]
pub struct Extender {
    last: u32,
    epoch: u64,
}

impl Extender {
    /// A fresh extender.
    pub const fn new() -> Self {
        Extender { last: 0, epoch: 0 }
    }

    /// The counter's value, as a 64-bit number that only grows.
    ///
    /// A value **below** the previous one means the counter went round, and
    /// the epoch moves on by `2^32`. Two rounds between two reads would be
    /// lost — at the timer's nominal 36 MHz that is nearly two minutes.
    pub fn extend(&mut self, raw: u32) -> u64 {
        if raw < self.last {
            self.epoch = self.epoch.wrapping_add(1u64 << 32);
        }
        self.last = raw;
        self.epoch.wrapping_add(raw as u64)
    }
}

// ---------------------------------------------------------------------------
// The measurement
// ---------------------------------------------------------------------------

/// What one calibration found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Calibration {
    /// Which counter was measured.
    pub source: Source,
    /// The **measured** rate, in Hz.
    pub rate_hz: u64,
    /// The **spread** of the per-byte intervals, in parts per million of
    /// the mean interval — the measurement's own jitter.
    pub spread_ppm: u64,
    /// How many bytes the burst was.
    pub bytes: u32,
}

/// Why a measurement could not be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeasureError {
    /// The counter did not advance at all.
    ///
    /// The clock is not running — the gate is shut, or the clock source is
    /// not what the kernel expects.
    CounterStalled,
    /// The measured rate is outside the plausible band.
    ///
    /// The usual cause is the console's "transmitter ready" bit not
    /// meaning "the shift register is empty": the burst then does not
    /// block, and the rate that comes out is far too small.
    Implausible(u64),
}

impl MeasureError {
    /// The reason, in words.
    pub const fn reason(self) -> &'static str {
        match self {
            MeasureError::CounterStalled => "the counter did not advance",
            MeasureError::Implausible(_) => "the measured rate is not plausible",
        }
    }
}

/// The counter's rate in Hz, from the ticks a burst of bytes took.
///
/// A burst of `bytes` bytes at [`REFERENCE_BAUD`] in 8N1 takes
/// `bytes * BITS_PER_BYTE / REFERENCE_BAUD` seconds, so the counter's rate
/// is `ticks * REFERENCE_BAUD / (bytes * BITS_PER_BYTE)`.
pub const fn rate_hz_from_burst(ticks: u64, bytes: u32) -> u64 {
    let denominator = (bytes as u128) * (BITS_PER_BYTE as u128);
    if denominator == 0 {
        // A burst of no bytes is not a measurement.
        return 0;
    }
    let numerator = (ticks as u128) * (REFERENCE_BAUD as u128);
    let value = numerator / denominator;
    if value > u64::MAX as u128 {
        u64::MAX
    } else {
        value as u64
    }
}

/// Measures the counter against the console's bit rate.
///
/// See the module's documentation for the shape of the burst and for the
/// premise the measurement rests on.
pub fn measure<C: Counter, U: Uart>(
    counter: &C,
    uart: &mut U,
    source: Source,
) -> Result<Calibration, MeasureError> {
    // The warm-up: two bytes, so the transmitter is busy when the burst
    // starts and no unknown delay lands in the measurement.
    for _ in 0..WARMUP_BYTES {
        uart.write_byte(FILLER);
    }

    let mut extender = Extender::new();
    let mut previous = extender.extend(counter.raw());
    let mut total: u64 = 0;
    let mut lowest: u64 = u64::MAX;
    let mut highest: u64 = 0;

    for _ in 0..BURST_BYTES {
        uart.write_byte(FILLER);
        let now = extender.extend(counter.raw());
        let interval = now - previous;
        previous = now;
        total = total.saturating_add(interval);
        if interval < lowest {
            lowest = interval;
        }
        if interval > highest {
            highest = interval;
        }
    }

    if total == 0 {
        return Err(MeasureError::CounterStalled);
    }

    let rate_hz = rate_hz_from_burst(total, BURST_BYTES);
    if !(MIN_ACCEPTED_HZ..=MAX_ACCEPTED_HZ).contains(&rate_hz) {
        return Err(MeasureError::Implausible(rate_hz));
    }

    let mean = total / BURST_BYTES as u64;
    let spread_ppm = (highest - lowest)
        .saturating_mul(1_000_000)
        .checked_div(mean)
        .unwrap_or(0);

    Ok(Calibration {
        source,
        rate_hz,
        spread_ppm,
        bytes: BURST_BYTES,
    })
}

// ---------------------------------------------------------------------------
// The clock
// ---------------------------------------------------------------------------

/// The nanoseconds `ticks` ticks are worth at `rate_hz`.
pub fn ticks_to_ns(ticks: u64, rate_hz: u64) -> u64 {
    if rate_hz == 0 {
        return 0;
    }
    let value = (ticks as u128 * 1_000_000_000u128) / rate_hz as u128;
    if value > u64::MAX as u128 {
        u64::MAX
    } else {
        value as u64
    }
}

/// The kernel's clock: a counter and the rate it was measured at.
#[derive(Debug)]
pub struct Clock<C: Counter> {
    counter: C,
    extender: Extender,
    origin: u64,
    rate_hz: u64,
    source: Source,
}

impl<C: Counter> Clock<C> {
    /// A clock over `counter`, running at `rate_hz`.
    ///
    /// The rate is **not** checked here: it is what
    /// [`measure`] produced, and the caller is the one that measured it.
    pub fn new(counter: C, source: Source, rate_hz: u64) -> Self {
        let mut extender = Extender::new();
        let origin = extender.extend(counter.raw());
        Clock {
            counter,
            extender,
            origin,
            rate_hz,
            source,
        }
    }

    /// Where the ticks come from.
    pub const fn source(&self) -> Source {
        self.source
    }

    /// The **measured** rate, in Hz.
    pub const fn rate_hz(&self) -> u64 {
        self.rate_hz
    }

    /// The counter's value as a 64-bit number that only grows.
    pub fn ticks(&mut self) -> u64 {
        self.extender.extend(self.counter.raw())
    }

    /// The nanoseconds since the clock was created.
    pub fn now_ns(&mut self) -> u64 {
        let ticks = self.ticks().saturating_sub(self.origin);
        ticks_to_ns(ticks, self.rate_hz)
    }

    /// Sleeps until the counter has advanced by `ticks`.
    pub fn sleep_ticks(&mut self, ticks: u64) {
        let target = self.ticks().saturating_add(ticks);
        while self.ticks() < target {
            core::hint::spin_loop();
        }
    }

    /// Sleeps for `us` microseconds.
    pub fn sleep_us(&mut self, us: u64) {
        let ticks = (us as u128 * self.rate_hz as u128 / 1_000_000u128) as u64;
        self.sleep_ticks(ticks);
    }

    /// Sleeps for `ms` milliseconds.
    pub fn sleep_ms(&mut self, ms: u64) {
        self.sleep_us(ms.saturating_mul(1000));
    }

    /// Sleeps for `ms` and **checks the clock against the counter**.
    ///
    /// The check re-derives the elapsed time from the counter's own ticks,
    /// independently of the arithmetic the sleep used, and reports the
    /// difference in parts per million. It verifies the clock's
    /// **arithmetic**; the **rate** itself is what the calibration against
    /// the console established.
    pub fn self_check(&mut self, ms: u64) -> Check {
        let requested_ns = ms.saturating_mul(1_000_000);
        let before = self.ticks();
        self.sleep_ms(ms);
        let after = self.ticks();
        let elapsed_ns = ticks_to_ns(after.saturating_sub(before), self.rate_hz);
        let error_ppm = if requested_ns == 0 {
            0
        } else {
            (((elapsed_ns as i128) - (requested_ns as i128)) * 1_000_000 / (requested_ns as i128))
                as i64
        };
        Check {
            requested_ns,
            elapsed_ns,
            error_ppm,
        }
    }
}

/// What the clock's own check found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Check {
    /// The sleep that was asked for, in nanoseconds.
    pub requested_ns: u64,
    /// What the counter says the sleep took, in nanoseconds.
    pub elapsed_ns: u64,
    /// The error, in parts per million — negative when the sleep was short.
    pub error_ppm: i64,
}

impl Check {
    /// Writes the check's line.
    pub fn write_line(&self, out: &mut impl Write) -> fmt::Result {
        write!(
            out,
            "clock: check sleep({} ms) elapsed={}.{:06} ms error={} ppm",
            self.requested_ns / 1_000_000,
            self.elapsed_ns / 1_000_000,
            self.elapsed_ns % 1_000_000,
            self.error_ppm
        )
    }
}

// ---------------------------------------------------------------------------
// The CPU's cycle counter
// ---------------------------------------------------------------------------

/// The CPU's **cycle counter** — CP15's `PMCCNTR`.
///
/// `VERIFIED` — the Cortex-A8 Technical Reference Manual, §3.2.48 ("c9,
/// Cycle Count Register"): the register counts the processor's clock cycles
/// and is read with `MRC p15, 0, <Rd>, c9, c13, 0`; the control register
/// `c9, c12, 0` carries the enable bit. The ARMv7-A architecture reference
/// gives the same two encodings.
///
/// ⚠ The counter counts **processor clock cycles**, so its rate is the CPU
/// clock — 300 MHz at boot — but the public RK2918 tree has a `cpufreq`
/// driver, so the rate can change under a running kernel. The **timer**
/// does not have that problem, which is why the timer is tried first.
#[derive(Debug, Clone, Copy, Default)]
pub struct CycleCounter;

impl CycleCounter {
    /// Enables the cycle counter.
    ///
    /// `PMCR` bit 0 enables the counters and bit 5 would make the counter
    /// count every 64th cycle; this clears bit 5 so that it counts every
    /// cycle.
    pub fn enable() -> Self {
        let mut control = cp15::pmcr();
        control &= !(1 << 5);
        control |= 1;
        cp15::set_pmcr(control);
        cp15::isb();
        CycleCounter
    }
}

impl Counter for CycleCounter {
    fn raw(&self) -> u32 {
        cp15::pmccntr()
    }
}

/// The CP15 accesses the cycle counter needs.
#[cfg(target_arch = "arm")]
mod cp15 {
    /// Reads the cycle counter — `PMCCNTR`.
    pub fn pmccntr() -> u32 {
        let value: u32;
        // SAFETY: `mrc p15` reads a coprocessor register. It touches no
        // memory and cannot fault on a core that implements the PMU.
        unsafe { core::arch::asm!("mrc p15, 0, {0}, c9, c13, 0", out(reg) value) };
        value
    }

    /// Reads the performance-monitor control register — `PMCR`.
    pub fn pmcr() -> u32 {
        let value: u32;
        // SAFETY: as above.
        unsafe { core::arch::asm!("mrc p15, 0, {0}, c9, c12, 0", out(reg) value) };
        value
    }

    /// Writes the performance-monitor control register — `PMCR`.
    pub fn set_pmcr(value: u32) {
        // SAFETY: as above.
        unsafe { core::arch::asm!("mcr p15, 0, {0}, c9, c12, 0", in(reg) value) };
    }

    /// An instruction-synchronisation barrier.
    pub fn isb() {
        // SAFETY: `isb` only flushes the pipeline; it touches no memory.
        unsafe { core::arch::asm!("isb", options(nostack, preserves_flags)) };
    }
}

/// The CP15 accesses the cycle counter needs — a stub off the target.
#[cfg(not(target_arch = "arm"))]
mod cp15 {
    /// Reads the cycle counter — always zero off the target.
    pub fn pmccntr() -> u32 {
        0
    }

    /// Reads the control register — always zero off the target.
    pub fn pmcr() -> u32 {
        0
    }

    /// Writes the control register — a no-op off the target.
    pub fn set_pmcr(_value: u32) {}

    /// An instruction-synchronisation barrier — a no-op off the target.
    pub fn isb() {}
}

// ---------------------------------------------------------------------------
// The installed clock
// ---------------------------------------------------------------------------

/// The counter the installed clock reads.
#[derive(Debug)]
enum KernelCounter {
    /// The board's timer 3.
    ///
    /// Only a **board** build has one: the host and the QEMU model have no
    /// timer at this address, so the variant is never constructed there.
    #[cfg_attr(not(feature = "rk2918"), allow(dead_code))]
    Timer3(rk29_clock::Timer),
    /// The CPU's cycle counter.
    CycleCounter(CycleCounter),
}

impl Counter for KernelCounter {
    fn raw(&self) -> u32 {
        match self {
            KernelCounter::Timer3(timer) => timer.ticks(),
            KernelCounter::CycleCounter(counter) => counter.raw(),
        }
    }
}

/// The clock the whole kernel uses.
///
/// The kernel has no scheduler and no interrupt handler that touches the
/// clock, so the cell is only ever entered from one context at a time.
struct Installed {
    inner: UnsafeCell<Option<Clock<KernelCounter>>>,
}

// SAFETY: the kernel is single-threaded — there is no scheduler, and no
// interrupt handler reads the clock — so the `UnsafeCell` is only ever
// entered from one context at a time.
unsafe impl Sync for Installed {}

static INSTALLED: Installed = Installed {
    inner: UnsafeCell::new(None),
};

/// Runs `f` over the installed clock, if there is one.
fn with_installed<R>(f: impl FnOnce(&mut Clock<KernelCounter>) -> R) -> Option<R> {
    // SAFETY: the kernel is single-threaded, so nothing else can be inside
    // this cell at the same time.
    unsafe { (&mut *INSTALLED.inner.get()).as_mut().map(f) }
}

/// Installs the clock — the one [`now_ns`], [`sleep_ms`] and [`sleep_us`]
/// use.
fn install(clock: Clock<KernelCounter>) {
    // SAFETY: the kernel is single-threaded, so nothing else can be inside
    // this cell at the same time.
    unsafe { *INSTALLED.inner.get() = Some(clock) };
}

/// The nanoseconds since the installed clock was created.
///
/// **0** when no clock is installed — the honest answer, not a guess.
pub fn now_ns() -> u64 {
    with_installed(|clock| clock.now_ns()).unwrap_or(0)
}

/// Sleeps for `ms` milliseconds.
///
/// With no clock installed this is the **nominal spin** the kernel has
/// always used — the same calibrated wait, and no more accurate than it
/// was.
pub fn sleep_ms(ms: u64) {
    if with_installed(|clock| clock.sleep_ms(ms)).is_none() {
        nominal_spin_ms(ms);
    }
}

/// Whether a clock is installed.
///
/// The answer is what a caller needs before it starts a wait that is
/// measured: with a clock, the wait is a **measurement**; without one, it is
/// the nominal spin — and the nominal spin on this board was measured at
/// **~208× too long**, so a wait of minutes under it would be hours.
pub fn is_up() -> bool {
    with_installed(|_| ()).is_some()
}

/// The clock's **measured** rate, in hertz.
///
/// The rate is a **measurement**: the counter's own ticks counted against
/// the console's bit rate ([`REFERENCE_BAUD`]). On this board it came out at
/// **74 856 240 Hz** — the tree the **loader** left, which is **2.08×** the
/// factory's nominal 36 MHz (`research/boot/live/probe-fail-clock-20261111.txt`,
/// `E-322`).
///
/// `None` when no clock is installed — the host and the QEMU model. The
/// answer is then **not** a number: a caller that needs the tree's rate
/// says so rather than assuming one.
pub fn measured_rate_hz() -> Option<u64> {
    with_installed(|clock| clock.rate_hz())
}

/// Waits for about `ms` milliseconds.
///
/// The **measured** clock is used when there is one. When there is not, the
/// board's **timer** is used at its **nominal** rate — the timer is a
/// hardware counter that runs whether or not the console calibration
/// succeeded, and a photograph's window does not need to be exact.
///
/// Returns `false` when there is no time base at all — the host and the
/// QEMU model without a clock — and the caller must say so rather than
/// pretend it waited.
pub fn wait_about_ms(ms: u64) -> bool {
    if with_installed(|clock| clock.sleep_ms(ms)).is_some() {
        return true;
    }
    #[cfg(feature = "rk2918")]
    {
        wait_on_timer_ms(ms);
        true
    }
    #[cfg(not(feature = "rk2918"))]
    {
        let _ = ms;
        false
    }
}

/// Waits on the board's **timer** at its **nominal** rate.
///
/// The count register is **not** reloaded: the installed clock reads the same
/// counter, and a reload would look to it like the counter had gone
/// backwards — and its own measurements would be nonsense afterwards.
#[cfg(feature = "rk2918")]
fn wait_on_timer_ms(ms: u64) {
    let timer = timer3_block();
    let hz = Source::Timer3.nominal_hz();
    if hz == 0 {
        return;
    }
    let ticks = (ms as u128 * hz as u128 / 1000) as u64;
    let start = timer.ticks();
    loop {
        // The counter wraps; the subtraction is done in 32 bits, so it stays
        // right across the wrap.
        let elapsed = timer.ticks().wrapping_sub(start) as u64;
        if elapsed >= ticks {
            return;
        }
        core::hint::spin_loop();
    }
}

/// Sleeps for `us` microseconds.
///
/// With no clock installed this is the **nominal spin**. The nominal spin's
/// granularity is a millisecond, so a shorter wait is rounded **up** to one
/// — the long side is the safe one for a settle delay.
pub fn sleep_us(us: u64) {
    if with_installed(|clock| clock.sleep_us(us)).is_none() {
        nominal_spin_ms(us.div_ceil(1000).max(1));
    }
}

/// The nominal spin: the kernel's own calibrated wait.
///
/// It is the same wait the kernel has always used, and it is **not** a
/// measurement — the factory's calibration belongs to the factory's loop
/// body, and this board's CPU clock was never measured.
fn nominal_spin_ms(ms: u64) {
    let ms = u32::try_from(ms).unwrap_or(u32::MAX);
    for _ in 0..crate::vcom_hw::spin_iterations(ms) {
        core::hint::spin_loop();
    }
}

// ---------------------------------------------------------------------------
// The bring-up
// ---------------------------------------------------------------------------

/// What the bring-up found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Report {
    /// The clock is up and installed.
    Up {
        /// Which counter was measured.
        source: Source,
        /// The **measured** rate, in Hz.
        rate_hz: u64,
        /// The measurement's own jitter, in parts per million.
        spread_ppm: u64,
        /// How many bytes the burst was.
        bytes: u32,
        /// The factory's **nominal** rate for the same clock.
        nominal_hz: u64,
        /// Why the source before this one was skipped, if it was.
        skipped: Option<(Source, MeasureError)>,
    },
    /// No clock could be brought up.
    Down {
        /// The source that was tried last.
        source: Source,
        /// Why it failed.
        error: MeasureError,
    },
}

impl Report {
    /// Whether the clock is up.
    pub const fn is_up(&self) -> bool {
        matches!(self, Report::Up { .. })
    }

    /// Writes the boot line.
    ///
    /// The line says what was used and what was measured. A rate that was
    /// **not** measured is never printed as if it were: when the bring-up
    /// failed, the line says `rate=UNKNOWN`.
    pub fn write_line(&self, out: &mut impl Write) -> fmt::Result {
        match self {
            Report::Up {
                source,
                rate_hz,
                spread_ppm,
                bytes,
                nominal_hz,
                skipped,
            } => {
                write!(
                    out,
                    "clock: source={} ref=uart{} rate={} Hz (+/-{} ppm spread over {} bytes)",
                    source.name(),
                    REFERENCE_BAUD,
                    rate_hz,
                    spread_ppm,
                    bytes
                )?;
                if *nominal_hz != 0 {
                    let deviation = deviation_ppm(*rate_hz, *nominal_hz);
                    write!(out, " nominal={} Hz dev={} ppm", nominal_hz, deviation)?;
                }
                if let Some((skipped_source, error)) = skipped {
                    write!(out, " ({}: {})", skipped_source.name(), error.reason())?;
                }
                Ok(())
            }
            Report::Down { source, error } => {
                write!(
                    out,
                    "clock: source={} ref=uart{} rate=UNKNOWN ({})",
                    source.name(),
                    REFERENCE_BAUD,
                    error.reason()
                )
            }
        }
    }
}

/// The deviation of a measured rate from a nominal one, in parts per
/// million — positive when the measurement is above the nominal.
pub fn deviation_ppm(measured_hz: u64, nominal_hz: u64) -> i64 {
    if nominal_hz == 0 {
        return 0;
    }
    let difference = measured_hz as i128 - nominal_hz as i128;
    (difference * 1_000_000 / nominal_hz as i128) as i64
}

/// Brings the clock up, measures it against the console, installs it and
/// **prints the boot line**.
///
/// The one-line change the owner makes in `main.rs`:
///
/// ```text
/// crate::clock::bring_up(&mut console);
/// ```
///
/// It also runs the clock's own check — a 100 ms sleep, verified against
/// the counter — and prints that too.
pub fn bring_up(uart: &mut impl Uart) -> Report {
    let report = measure_and_install(uart);

    let mut out = UartWriter::new(uart);
    let _ = report.write_line(&mut out);
    let _ = writeln!(out);
    if report.is_up()
        && let Some(check) = self_check(100)
    {
        let _ = check.write_line(&mut out);
        let _ = writeln!(out);
    }
    report
}

/// The clock's own check — a `ms` sleep, verified against the counter.
pub fn self_check(ms: u64) -> Option<Check> {
    with_installed(|clock| clock.self_check(ms))
}

/// Brings a counter up and measures it, trying the sources in order.
///
/// The **timer** comes first: its rate is the CRU's, and it does not move
/// when the CPU's clock does. The **cycle counter** is the fallback.
#[cfg(feature = "rk2918")]
fn measure_and_install(uart: &mut impl Uart) -> Report {
    match bring_up_timer3(uart) {
        Ok((calibration, timer)) => {
            let clock = Clock::new(
                KernelCounter::Timer3(timer),
                Source::Timer3,
                calibration.rate_hz,
            );
            install(clock);
            Report::Up {
                source: Source::Timer3,
                rate_hz: calibration.rate_hz,
                spread_ppm: calibration.spread_ppm,
                bytes: calibration.bytes,
                nominal_hz: Source::Timer3.nominal_hz(),
                skipped: None,
            }
        }
        Err(error) => install_cycle_counter(uart, Some((Source::Timer3, error))),
    }
}

/// Brings a counter up and measures it — the builds with **no board timer**.
///
/// The host and the QEMU model have no timer at this address, so the cycle
/// counter is the only candidate.
#[cfg(not(feature = "rk2918"))]
fn measure_and_install(uart: &mut impl Uart) -> Report {
    install_cycle_counter(uart, None)
}

/// Brings the CPU's cycle counter up, measures it and installs it.
fn install_cycle_counter(uart: &mut impl Uart, skipped: Option<(Source, MeasureError)>) -> Report {
    let counter = CycleCounter::enable();
    match measure(&counter, uart, Source::CycleCounter) {
        Ok(calibration) => {
            let clock = Clock::new(
                KernelCounter::CycleCounter(counter),
                Source::CycleCounter,
                calibration.rate_hz,
            );
            install(clock);
            Report::Up {
                source: Source::CycleCounter,
                rate_hz: calibration.rate_hz,
                spread_ppm: calibration.spread_ppm,
                bytes: calibration.bytes,
                nominal_hz: Source::CycleCounter.nominal_hz(),
                skipped,
            }
        }
        Err(error) => Report::Down {
            source: Source::CycleCounter,
            error,
        },
    }
}

/// The board's **timer 3**, clocked and free-running.
///
/// The clock gate is opened first: the gate is **active low**, so opening
/// it *clears* bit 5 of `CLKGATE2_CON` — the factory's own `gate_mode`
/// (file `0x34930`) does exactly this.
///
/// The factory masks the IRQ around that write (file `0x34954`); this
/// kernel never enables an interrupt — there is no interrupt controller
/// wired up — so there is nothing to mask.
#[cfg(feature = "rk2918")]
fn timer3() -> rk29_clock::Timer {
    let timer = timer3_block();
    timer.start_free_running();
    timer
}

/// The board's **timer 3**'s block, with its clock gate opened.
///
/// The count register is **not** reloaded here: the installed clock reads
/// this very counter, and a reload would look to it like the counter had
/// gone backwards.
#[cfg(feature = "rk2918")]
fn timer3_block() -> rk29_clock::Timer {
    use texet_platform_rk29::backend::MmioBus;
    use texet_platform_rk29::bringup::{Block, Op};
    use texet_platform_rk29::mmio::MmioWindow;

    // SAFETY: the CRU is mapped on this board — the factory kernel and the
    // loader both address it at exactly this physical base, and this
    // kernel runs without an MMU, so the address is the address.
    let mut bus = unsafe { MmioBus::new() };
    Op::ClearBits {
        block: Block::Cru,
        offset: rk29_clock::CRU_CLKGATE2_OFFSET,
        bits: rk29_clock::TIMER3_CLOCK_GATE_BIT,
    }
    .apply(&mut bus);

    // SAFETY: timer 3's block is mapped on this board — the factory's own
    // iomap table puts it at exactly this physical base, and the factory
    // driver programs exactly these registers.
    let timer = rk29_clock::Timer::new(unsafe {
        MmioWindow::with_size(rk29_clock::TIMER3_BASE, rk29_clock::TIMER_SIZE)
    });
    timer.start_free_running();
    timer
}

/// Brings the board's timer 3 up and measures it.
///
/// The timer is returned with the calibration: it is the **same** timer the
/// measurement ran on, so the clock's origin is the counter the measurement
/// used.
#[cfg(feature = "rk2918")]
fn bring_up_timer3(uart: &mut impl Uart) -> Result<(Calibration, rk29_clock::Timer), MeasureError> {
    let timer = timer3();
    let calibration = measure(&timer, uart, Source::Timer3)?;
    Ok((calibration, timer))
}

// ---------------------------------------------------------------------------
// The host tests
// ---------------------------------------------------------------------------

/// The **host** tests of this module.
///
/// The test file lives in `tests/` — next to the crate's other test files —
/// and is pulled in here as a **module**, so that the gate that actually
/// runs (`cargo test --lib`, `scripts/check-kernel-tests.sh`) executes it.
#[cfg(test)]
#[path = "../tests/clock.rs"]
mod clock_tests;
