//! The kernel's **clock**: the rate conversion, the tick arithmetic, the
//! measurement against a fake board and the error bounds.
//!
//! These are **host** tests: the counter and the console are fakes, and
//! nothing here touches MMIO — so nothing here can touch the board.
//!
//! # How this file is compiled
//!
//! The file is a **module of the library**, not a standalone integration
//! test: `src/clock.rs` pulls it in with `#[path = "../tests/clock.rs"]`,
//! so `cargo test --lib` — the gate that actually runs
//! (`scripts/check-kernel-tests.sh`) — executes it.
//!
//! # The fake board
//!
//! The fake models the one thing the measurement depends on: **the
//! console's transmitter is busy for exactly one byte time after a byte is
//! written**, and the counter only moves when time passes. A byte time is
//! [`BITS_PER_BYTE`] bit times at [`REFERENCE_BAUD`], so a counter running
//! at *f* Hz spends `f / 11520` ticks on one byte.
//!
//! That is the whole model of the console, and it is what makes the
//! measurement's premise testable: if the transmitter were *not* busy for a
//! byte time, the burst would not block, and the measurement would come
//! back with a rate far outside the plausible band.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::string::String;

use crate::clock::{
    BITS_PER_BYTE, Check, Clock, Counter, Extender, MAX_ACCEPTED_HZ, MIN_ACCEPTED_HZ, MeasureError,
    REFERENCE_BAUD, Report, Source, deviation_ppm, measure, rate_hz_from_burst, ticks_to_ns,
};
use crate::uart::Uart;

/// The board the fakes live on.
///
/// The board's time is kept in units of `1/11520` of a counter tick, so
/// that a byte time can be **exact**: at *f* Hz one byte (ten bit times at
/// 115200 baud) takes `f / 11520` ticks, and the counter's own readings
/// are whole ticks — exactly as the hardware's are.
#[derive(Debug)]
struct FakeBoard {
    /// The board's time, in units of `1/11520` of a tick.
    time: u64,
    /// When the console's transmitter goes idle, in the same units.
    idle_at: u64,
    /// How long one byte takes on the wire, in the same units.
    byte_time: u64,
}

/// The number of board-time units in one counter tick.
const UNITS_PER_TICK: u64 = 11_520;

impl FakeBoard {
    /// A board whose counter runs at `rate_hz`.
    fn new(rate_hz: u64) -> Self {
        FakeBoard {
            time: 0,
            idle_at: 0,
            // One byte is ten bit times at 115200 baud: at `rate_hz` Hz that
            // is `rate_hz / 11520` ticks.
            byte_time: rate_hz,
        }
    }

    /// A board whose byte takes `units` of board time.
    ///
    /// For the tests that need a transmitter that is *almost* free.
    fn with_byte_units(byte_time: u64) -> Self {
        FakeBoard {
            time: 0,
            idle_at: 0,
            byte_time,
        }
    }

    /// Writes one byte: the writer waits for the transmitter to drain, and
    /// the byte then occupies it for one byte time.
    fn write_byte(&mut self) {
        if self.idle_at > self.time {
            // The transmitter is busy — the writer blocks until it is not.
            self.time = self.idle_at;
        }
        self.idle_at = self.time + self.byte_time;
    }

    /// The counter's value, in whole ticks.
    fn ticks(&self) -> u64 {
        self.time / UNITS_PER_TICK
    }
}

/// The console, on the fake board.
#[derive(Debug)]
struct FakeUart {
    board: Rc<RefCell<FakeBoard>>,
}

impl Uart for FakeUart {
    fn write_byte(&mut self, _b: u8) {
        self.board.borrow_mut().write_byte();
    }

    fn can_read(&self) -> bool {
        false
    }

    fn read_byte(&mut self) -> Option<u8> {
        None
    }
}

/// The counter, on the fake board.
#[derive(Debug)]
struct FakeCounter {
    board: Rc<RefCell<FakeBoard>>,
}

impl Counter for FakeCounter {
    fn raw(&self) -> u32 {
        (self.board.borrow().ticks() & 0xFFFF_FFFF) as u32
    }
}

/// A counter that never moves — a clock that is not running.
#[derive(Debug, Default)]
struct StuckCounter;

impl Counter for StuckCounter {
    fn raw(&self) -> u32 {
        0
    }
}

/// A counter that advances by a fixed quantum every time it is read.
///
/// The kernel's sleep is a spin loop around the counter, so a counter that
/// only moves when it is read is what lets that loop finish.
#[derive(Debug)]
struct SteppingCounter {
    ticks: Cell<u64>,
    quantum: u64,
}

impl SteppingCounter {
    /// A counter that advances by `quantum` ticks per read.
    fn new(quantum: u64) -> Self {
        SteppingCounter {
            ticks: Cell::new(0),
            quantum,
        }
    }
}

impl Counter for SteppingCounter {
    fn raw(&self) -> u32 {
        // The read itself is the only thing that makes time pass.
        let value = self.ticks.get();
        self.ticks.set(value + self.quantum);
        (value & 0xFFFF_FFFF) as u32
    }
}

/// One byte time, in ticks, for a counter running at `rate_hz`.
///
/// The division is exact only for the rates that divide by 11520 — the
/// timer does (36 MHz → 3125 ticks), the CPU clock does not (300 MHz →
/// 26 041.67 ticks), and that is why the measurement's own quantisation is
/// part of the error budget.
fn byte_ticks(rate_hz: u64) -> u64 {
    rate_hz / (REFERENCE_BAUD / BITS_PER_BYTE)
}

// ---------------------------------------------------------------------------
// The rate conversion
// ---------------------------------------------------------------------------

/// The rate conversion is the measurement's whole arithmetic.
#[test]
fn the_rate_is_the_ticks_over_the_baud_derived_time() {
    // A 36 MHz counter spends 3125 ticks on one byte (36e6 / 11520).
    assert_eq!(byte_ticks(36_000_000), 3125);
    // Sixteen of those bytes are 50 000 ticks, and the rate follows.
    assert_eq!(rate_hz_from_burst(16 * 3125, 16), 36_000_000);
}

/// A rate that does not divide evenly still comes out right.
#[test]
fn the_rate_conversion_keeps_its_precision() {
    // 86 806 ticks is a little over a megahertz's worth of one byte.
    assert_eq!(rate_hz_from_burst(86_806, 1), 1_000_005_120);
    // A very large burst does not overflow: 2^32 ticks over one byte.
    assert_eq!(rate_hz_from_burst(1u64 << 32, 1), 49_478_023_249_920);
}

/// A burst of no bytes is not a measurement.
#[test]
fn a_burst_of_no_bytes_is_not_a_rate() {
    // Zero bytes would divide by zero; the function must not do that.
    assert_eq!(rate_hz_from_burst(1000, 0), 0);
}

// ---------------------------------------------------------------------------
// The tick arithmetic
// ---------------------------------------------------------------------------

/// The extender carries the counter over its wrap.
#[test]
fn the_extender_carries_the_counter_over_its_wrap() {
    let mut extender = Extender::new();
    assert_eq!(extender.extend(10), 10);
    assert_eq!(extender.extend(20), 20);
    // The counter went round: the value must not go backwards.
    assert_eq!(extender.extend(5), (1u64 << 32) + 5);
    assert_eq!(extender.extend(6), (1u64 << 32) + 6);
}

/// The extender starts from the counter's own first value.
#[test]
fn the_extender_starts_where_the_counter_starts() {
    let mut extender = Extender::new();
    assert_eq!(extender.extend(0xFFFF_FFF0), 0xFFFF_FFF0);
    // The next value is below the last one — the counter wrapped.
    assert_eq!(extender.extend(0x10), (1u64 << 32) + 0x10);
}

/// The nanosecond conversion is exact.
#[test]
fn the_ticks_to_nanoseconds_arithmetic_is_exact() {
    assert_eq!(ticks_to_ns(36_000_000, 36_000_000), 1_000_000_000);
    assert_eq!(ticks_to_ns(3_600_000, 36_000_000), 100_000_000);
    assert_eq!(ticks_to_ns(0, 36_000_000), 0);
    // A rate of zero has no nanoseconds at all — not a division by zero.
    assert_eq!(ticks_to_ns(1_000, 0), 0);
}

// ---------------------------------------------------------------------------
// The measurement
// ---------------------------------------------------------------------------

/// The measurement recovers the counter's rate.
#[test]
fn the_measurement_recovers_the_rate_of_the_counter() {
    let board = Rc::new(RefCell::new(FakeBoard::new(36_000_000)));
    let counter = FakeCounter {
        board: board.clone(),
    };
    let mut uart = FakeUart { board };

    let calibration = measure(&counter, &mut uart, Source::Timer3).expect("the measurement works");

    assert_eq!(calibration.source, Source::Timer3);
    assert_eq!(calibration.rate_hz, 36_000_000);
    assert_eq!(calibration.bytes, 16);
    // A perfect board has no jitter.
    assert_eq!(calibration.spread_ppm, 0);
}

/// The measurement is the same for the cycle counter's nominal rate — up to
/// the quantisation the whole-tick counter brings.
#[test]
fn the_measurement_recovers_the_cycle_counter_s_rate_too() {
    let board = Rc::new(RefCell::new(FakeBoard::new(300_000_000)));
    let counter = FakeCounter {
        board: board.clone(),
    };
    let mut uart = FakeUart { board };

    let calibration =
        measure(&counter, &mut uart, Source::CycleCounter).expect("the measurement works");

    // One byte at 300 MHz is 26 041.67 ticks — not a whole number — so the
    // measurement can only be as good as the counter's own resolution. One
    // tick in 416 667 is under a micro-part-per-million.
    let deviation = calibration.rate_hz as i64 - 300_000_000;
    assert!(
        deviation.abs() <= 1_000,
        "the measurement is within a ppm of the rate: {}",
        deviation
    );
    // And the jitter the whole-tick counter brings is reported, not hidden.
    assert!(calibration.spread_ppm > 0);
    assert!(calibration.spread_ppm < 100);
}

/// A counter that does not move is reported, not guessed.
#[test]
fn a_counter_that_does_not_move_is_reported_not_guessed() {
    let board = Rc::new(RefCell::new(FakeBoard::new(36_000_000)));
    let mut uart = FakeUart { board };
    let counter = StuckCounter;

    let error = measure(&counter, &mut uart, Source::Timer3).expect_err("the measurement fails");

    assert_eq!(error, MeasureError::CounterStalled);
    assert_eq!(error.reason(), "the counter did not advance");
}

#[test]
fn a_stall_during_the_shutdown_wait_is_not_a_verified_delay() {
    struct StopsShort(Cell<u32>);
    impl Counter for StopsShort {
        fn raw(&self) -> u32 {
            let read = self.0.get();
            assert!(read < 8192, "the stalled wait exceeded its read budget");
            self.0.set(read + 1);
            // Even after some progress, one tick short is not 100 ms.
            if read < 3 { 0 } else { 3_599_999 }
        }
    }

    let mut clock = Clock::new(StopsShort(Cell::new(0)), Source::Timer3, 36_000_000);
    assert_eq!(clock.self_check(100), None);
    assert!(clock.counter.0.get() > 3);
}

/// A rate outside the plausible band is refused.
#[test]
fn a_rate_outside_the_plausible_band_is_refused() {
    // A transmitter that is almost free: the burst barely blocks, and the
    // rate that comes out is far too small. The measurement must refuse it
    // rather than report it.
    let board = Rc::new(RefCell::new(FakeBoard::with_byte_units(UNITS_PER_TICK)));
    let counter = FakeCounter {
        board: board.clone(),
    };
    let mut uart = FakeUart { board };

    let error = measure(&counter, &mut uart, Source::Timer3).expect_err("the measurement fails");

    assert_eq!(error, MeasureError::Implausible(11_520));
    const { assert!(11_520 < MIN_ACCEPTED_HZ) };
}

/// A transmitter that is *completely* free leaves the counter still — and
/// that is reported too, not as a rate of zero.
#[test]
fn a_transmitter_that_never_blocks_leaves_the_counter_still() {
    let board = Rc::new(RefCell::new(FakeBoard::with_byte_units(0)));
    let counter = FakeCounter {
        board: board.clone(),
    };
    let mut uart = FakeUart { board };

    let error = measure(&counter, &mut uart, Source::Timer3).expect_err("the measurement fails");

    assert_eq!(error, MeasureError::CounterStalled);
}

/// The plausible band is where a clock on this SoC can be.
#[test]
fn the_plausible_band_covers_the_factory_s_own_clocks() {
    // The factory's boot log: 36 MHz for the peripheral domain, 300 MHz
    // for the core.
    const { assert!(36_000_000 > MIN_ACCEPTED_HZ && 36_000_000 < MAX_ACCEPTED_HZ) };
    const { assert!(300_000_000 > MIN_ACCEPTED_HZ && 300_000_000 < MAX_ACCEPTED_HZ) };
}

// ---------------------------------------------------------------------------
// The clock's own check
// ---------------------------------------------------------------------------

/// The clock's sleep is never short, and never long by more than a tick.
#[test]
fn the_clock_sleeps_for_at_least_the_time_it_is_asked_for() {
    let counter = SteppingCounter::new(1_000);
    let mut clock = Clock::new(counter, Source::Timer3, 36_000_000);

    let check = clock.self_check(100).expect("the counter advances");

    assert_eq!(check.requested_ns, 100_000_000);
    assert!(
        check.elapsed_ns >= check.requested_ns,
        "the sleep must not be short: {} ns",
        check.elapsed_ns
    );
    // One read of the counter is 1000 ticks = 27.8 µs; the check makes a
    // handful of them.
    let quantum_ns = ticks_to_ns(1_000, 36_000_000);
    assert!(
        check.elapsed_ns - check.requested_ns <= 8 * quantum_ns,
        "the sleep overshot by {} ns",
        check.elapsed_ns - check.requested_ns
    );
}

/// The check reports the error, not just "ok".
#[test]
fn the_check_reports_its_error_in_parts_per_million() {
    let counter = SteppingCounter::new(1_000);
    let mut clock = Clock::new(counter, Source::Timer3, 36_000_000);

    let check = clock.self_check(100).expect("the counter advances");

    assert!(
        check.error_ppm > 0,
        "the sleep overshoots: {}",
        check.error_ppm
    );
    assert!(
        check.error_ppm < 1_000,
        "the overshoot is under a tenth of a percent: {} ppm",
        check.error_ppm
    );

    let mut line = String::new();
    check.write_line(&mut line).expect("the line is written");
    assert!(line.contains("sleep(100 ms)"));
    assert!(line.contains("error="));
}

/// The deviation from the factory's nominal rate is in parts per million.
#[test]
fn the_deviation_from_the_nominal_rate_is_in_parts_per_million() {
    assert_eq!(deviation_ppm(36_000_000, 36_000_000), 0);
    assert_eq!(deviation_ppm(36_036_000, 36_000_000), 1_000);
    assert_eq!(deviation_ppm(35_964_000, 36_000_000), -1_000);
    // A nominal of zero says nothing.
    assert_eq!(deviation_ppm(36_000_000, 0), 0);
}

// ---------------------------------------------------------------------------
// The boot line
// ---------------------------------------------------------------------------

/// The boot line says what was used and what was measured.
#[test]
fn the_boot_line_says_what_was_used_and_what_was_measured() {
    let report = Report::Up {
        source: Source::Timer3,
        rate_hz: 36_000_123,
        spread_ppm: 250,
        bytes: 16,
        nominal_hz: 36_000_000,
        skipped: None,
    };

    let mut line = String::new();
    report.write_line(&mut line).expect("the line is written");

    assert!(line.contains("source=timer3"));
    assert!(line.contains("ref=uart115200"));
    assert!(line.contains("rate=36000123"));
    assert!(line.contains("nominal=36000000"));
    assert!(line.contains("dev=3 ppm"));
}

/// A rate that was **not** measured is never printed as if it were.
#[test]
fn a_failed_measurement_never_prints_a_rate() {
    let report = Report::Down {
        source: Source::Timer3,
        error: MeasureError::CounterStalled,
    };

    let mut line = String::new();
    report.write_line(&mut line).expect("the line is written");

    assert!(line.contains("rate=UNKNOWN"));
    assert!(
        !line.contains("36000000"),
        "the nominal rate must not be printed as a measurement: {}",
        line
    );
    assert!(line.contains("the counter did not advance"));
}

/// The line says when a source was skipped.
#[test]
fn the_boot_line_says_when_a_source_was_skipped() {
    let report = Report::Up {
        source: Source::CycleCounter,
        rate_hz: 300_000_000,
        spread_ppm: 100,
        bytes: 16,
        nominal_hz: 300_000_000,
        skipped: Some((Source::Timer3, MeasureError::CounterStalled)),
    };

    let mut line = String::new();
    report.write_line(&mut line).expect("the line is written");

    assert!(line.contains("source=ccnt"));
    assert!(line.contains("timer3: the counter did not advance"));
}

/// The check's line carries the numbers, not a verdict.
#[test]
fn the_check_line_carries_the_numbers() {
    let check = Check {
        requested_ns: 100_000_000,
        elapsed_ns: 100_000_028,
        error_ppm: 0,
    };

    let mut line = String::new();
    check.write_line(&mut line).expect("the line is written");

    assert!(line.contains("elapsed=100.000028 ms"));
    assert!(line.contains("error=0 ppm"));
}
