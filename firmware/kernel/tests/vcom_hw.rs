//! The kernel's VCOM rail: the **order** it runs in, and the voltage's
//! arithmetic.
//!
//! These are **host** tests: the rail and the panel are fakes that record
//! what they were asked to do, and nothing here touches MMIO — so nothing
//! here can touch the board.
//!
//! # How this file is compiled
//!
//! The file is a **module of the library**, not a standalone integration
//! test: `src/vcom_hw.rs` pulls it in with
//! `#[path = "../tests/vcom_hw.rs"]`, so `cargo test --lib` — the gate that
//! actually runs (`scripts/check-kernel-tests.sh`) — executes it.
//!
//! The reason is mechanical. As a standalone integration test the file
//! cannot be built for the host:
//!
//! * cargo builds the package's binary targets for an integration test, and
//!   `tb176fl-kernel` is ARMv7-A code — it does not compile for
//!   `aarch64-apple-darwin`;
//! * and the library, compiled as a *dependency*, installs the bare-metal
//!   bump allocator as the global allocator (`src/heap.rs`), whose 16-byte
//!   alignment ceiling the host's own allocator cannot live with.
//!
//! Inside the library's own test build both problems are gone: `cfg(test)`
//! brings in `std` and leaves the global allocator to the test harness.

use crate::uart::Uart;
use crate::vcom_hw::{
    BusReport, EDGE_SETTLE_MS, I2C_SOURCE_HZ_DEFAULT, I2C_TARGET_HZ, I2C1_FUNCTION, I2C1_SCL_PIN,
    I2C1_SDA_PIN, PANEL_VCOM_MV_MAX, PANEL_VCOM_MV_MIN, PadState, ProbeRail, SCL_LADDER_HZ,
    VCOM_MEASUREMENT, VCOM_MV, VCOM_MV_DEFAULT, VCOM_MV_INPUT, VCOM_MV_MAX, VcomHw, VcomHwError,
    drive_with_rail, mux_i2c1_pads, open_i2c1_clock_gate, spin_iterations, vcom_code, vcom_hold,
    vcom_level, vcom_probe,
};
use texet_platform_rk29::bringup::{self, Block};
use texet_platform_rk29::i2c::{I2cSnapshot, clock_divider, scl_hz};
use texet_platform_rk29::iomux;
use texet_platform_rk29::vcom::{
    Delay, VCOM_WATCH_MS, VcomRail, VcomWatch, vcom_code as factory_vcom_code,
};

use std::cell::RefCell;
use std::rc::Rc;
use std::string::String;
use std::vec::Vec;

/// One recorded step of the panel's power path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    /// The board's **power state** was established — the factory's own boot
    /// state, before the chip is asked anything.
    BoardState,
    /// EBC clocks and scan timing were prepared without the panel GPIOs.
    ControllerPrepared,
    /// The rail's **power edge** was applied — the enable line low, then
    /// high, which is the part's power-on (`E-291`). Without it the chip's
    /// I²C interface is dead and its first transaction is a `NACK` (`E-400`).
    PowerEdge,
    /// The factory's gap was held between the edge and the first transaction,
    /// in milliseconds (`E-394`, `E-404`).
    EdgeSettled(u32),
    /// The rail was brought up.
    RailUp,
    /// The VCOM voltage was programmed, in the factory's signed millivolts.
    VcomProgrammed(i32),
    /// The chip was asked for its **rails**, and where in the sequence it
    /// happened: 1 after `power_on`, 2 after the VCOM program, 3 before the
    /// frame. A reading taken at the wrong moment is a different measurement.
    RailsAsked(u8),
    /// The chip's VCOM registers were read back: VCOM1 and VCOM2.
    VcomReadback(u8, u8),
    /// The panel's own power lines came up.
    PanelPowerUp,
    /// The frame was driven.
    Frame,
    /// The panel's own power lines went down.
    PanelPowerDown,
    /// The rail was taken down.
    RailDown,
}

/// The log both fakes write into.
type Log = Rc<RefCell<Vec<Step>>>;

/// The board's **power state**, as a fake: it records that the state was
/// established, so the **order** — the state before the chip is asked — is
/// something the host can check (`E-309`).
#[derive(Debug)]
struct RecordingState {
    log: Log,
}

impl crate::vcom_hw::BoardState for RecordingState {
    fn establish(&mut self) {
        self.log.borrow_mut().push(Step::BoardState);
    }
}

/// A board state that records into `log` — the short way to hand the
/// sequence its first step.
fn state_for(log: &Log) -> RecordingState {
    RecordingState {
        log: Rc::clone(log),
    }
}

/// A rail that records what it was asked to do.
#[derive(Debug)]
struct RecordingRail {
    log: Log,
    /// The chip id the rail's probe read.
    chip_id: Option<u8>,
    /// The chip's VCOM registers, as the read-back finds them.
    echoed: (u8, u8),
    /// The chip's VCOM registers **before** this kernel wrote anything.
    ///
    /// The real chip keeps its registers across a power cycle of the SoC, so
    /// what is in them is the factory's last programmed voltage — or the
    /// chip's own reset default. The default here is that reset default:
    /// nothing programmed, so nothing to read.
    before: (u8, u8),
    /// Whether the VCOM has been programmed yet — what tells the two reads
    /// apart.
    programmed: bool,
    /// Whether the rail's power-on is the step that fails.
    power_on_fails: bool,
    /// The rate of the controller's `"i2c"` clock — the source the divider
    /// was computed from. The **nominal** by default; the measured one when
    /// a test says so (`E-322`).
    source_hz: u32,
    /// Whether that source is a measurement or the nominal.
    source_measured: bool,
    /// The speeds the rail may be asked at — empty means **one speed only**,
    /// which is what a rail without a bus of its own says.
    ladder: &'static [u32],
    /// The speed at which the chip answers. `None` = it answers at none.
    answers_at_hz: Option<u32>,
    /// Every speed the probe asked at, in order.
    tried: Vec<u32>,
}

impl RecordingRail {
    /// A rail that comes up, probes the chip and answers the read-back.
    fn new(log: Log) -> Self {
        RecordingRail {
            log,
            chip_id: Some(0x1A),
            // The chip holds the code the factory's program writes for
            // 1500 mV: VCOM1 = 0x96 and VCOM2 = the factory's own update
            // bit (this code's bit 8 is clear).
            echoed: (0x96, 0x40),
            // Before anything is written, the chip holds its reset default.
            before: (0x00, 0x00),
            programmed: false,
            power_on_fails: false,
            source_hz: I2C_SOURCE_HZ_DEFAULT,
            source_measured: false,
            ladder: &[],
            answers_at_hz: None,
            tried: Vec::new(),
        }
    }
}

impl VcomRail for RecordingRail {
    type Error = &'static str;

    fn power_edge(&mut self) -> Result<(), Self::Error> {
        self.log.borrow_mut().push(Step::PowerEdge);
        Ok(())
    }

    fn edge_settle_ms(&mut self, ms: u32) -> Result<(), Self::Error> {
        self.log.borrow_mut().push(Step::EdgeSettled(ms));
        Ok(())
    }

    fn power_on(&mut self) -> Result<(), Self::Error> {
        if self.power_on_fails {
            return Err("the chip did not acknowledge");
        }
        self.log.borrow_mut().push(Step::RailUp);
        Ok(())
    }

    fn power_off(&mut self) -> Result<(), Self::Error> {
        self.log.borrow_mut().push(Step::RailDown);
        Ok(())
    }

    fn program_vcom(&mut self, level: i32) -> Result<(), Self::Error> {
        self.log.borrow_mut().push(Step::VcomProgrammed(level));
        self.programmed = true;
        Ok(())
    }
}

/// The rail, as the **probe** sees it: the chip's id and its VCOM registers.
impl ProbeRail for RecordingRail {
    /// The watched program — see [`ProbeRail::watch_vcom_program`].
    ///
    /// It records the write the way the strict path does and answers with a
    /// sample set whose ready bit **never** sets, which is what the board did
    /// (`E-401`).
    fn watch_vcom_program(&mut self, level: i32) -> Option<Result<VcomWatch, Self::Error>> {
        self.log.borrow_mut().push(Step::VcomProgrammed(level));
        self.programmed = true;
        let mut watch = VcomWatch {
            samples: [(0, 0, 0); VCOM_WATCH_MS.len()],
            count: 0,
        };
        for &at in VCOM_WATCH_MS.iter() {
            watch.samples[watch.count] = (at, 0x00, 0x00);
            watch.count += 1;
        }
        Some(Ok(watch))
    }

    fn chip_id(&self) -> Option<u8> {
        self.chip_id
    }

    fn read_vcom_registers(&mut self) -> Result<(u8, u8), Self::Error> {
        // Before the write, the chip still holds what it held before this
        // kernel touched it; after it, what was written.
        let registers = if self.programmed {
            self.echoed
        } else {
            self.before
        };
        self.log
            .borrow_mut()
            .push(Step::VcomReadback(registers.0, registers.1));
        Ok(registers)
    }

    /// The bus's own state, as the failure report carries it.
    fn bus_report(&mut self) -> Option<BusReport> {
        Some(BusReport {
            pads: PadState {
                sda_before: 0,
                scl_before: 0,
                sda_after: I2C1_FUNCTION,
                scl_after: I2C1_FUNCTION,
            },
            registers: I2cSnapshot {
                enable: 0x0000_0021,
                status: 0x0000_0002,
                events: 0x0000_0080,
                cmd: 0x0000_0000,
                ctrl: 0x0000_0000,
            },
            pins: None,
            source_hz: self.source_hz,
            source_measured: self.source_measured,
        })
    }

    /// The speeds this rail may be asked at.
    fn speed_ladder(&self) -> &'static [u32] {
        self.ladder
    }

    /// The chip answers at **one** speed, and the probe has to find it.
    fn ask_at_speed(&mut self, target_hz: u32) -> Result<(), &'static str> {
        self.tried.push(target_hz);
        if self.answers_at_hz == Some(target_hz) {
            Ok(())
        } else {
            Err("timeout")
        }
    }
}

/// A delay that records what it was asked to wait for, and waits for
/// nothing — the host has no tick to wait on.
#[derive(Debug, Default)]
struct FakeDelay {
    /// Every wait, in order.
    slept_ms: Vec<u32>,
}

impl Delay for FakeDelay {
    type Error = &'static str;

    fn sleep_ms(&mut self, ms: u32) -> Result<(), Self::Error> {
        self.slept_ms.push(ms);
        Ok(())
    }
}

/// A panel that records what it was asked to do.
///
/// The panel fake belongs to the **panel drive path**: in the probe mode
/// (`vcom-probe`) the panel is never driven at all.
#[cfg(not(feature = "vcom-probe"))]
#[derive(Debug)]
struct RecordingPanel {
    log: Log,
    prepare_fails: bool,
    /// Whether the frame is the step that fails.
    frame_fails: bool,
    /// Whether the panel's own bring-up is the step that fails.
    power_up_fails: bool,
}

#[cfg(not(feature = "vcom-probe"))]
impl RecordingPanel {
    fn new(log: Log) -> Self {
        RecordingPanel {
            log,
            prepare_fails: false,
            frame_fails: false,
            power_up_fails: false,
        }
    }
}

#[cfg(not(feature = "vcom-probe"))]
impl crate::vcom_hw::PowerPath for RecordingPanel {
    type Error = &'static str;

    fn prepare_controller(&mut self) -> Result<(), Self::Error> {
        self.log.borrow_mut().push(Step::ControllerPrepared);
        if self.prepare_fails {
            return Err("the scan control did not match");
        }
        Ok(())
    }

    fn power_up(&mut self) -> Result<(), Self::Error> {
        self.log.borrow_mut().push(Step::PanelPowerUp);
        if self.power_up_fails {
            return Err("the panel's power lines did not come up");
        }
        Ok(())
    }

    fn frame(&mut self) -> Result<(), Self::Error> {
        self.log.borrow_mut().push(Step::Frame);
        if self.frame_fails {
            return Err("the frame did not finish");
        }
        Ok(())
    }

    fn power_down(&mut self) -> Result<(), Self::Error> {
        self.log.borrow_mut().push(Step::PanelPowerDown);
        Ok(())
    }

    /// The rail readings the drive asks for, recorded by **where they happen**:
    /// the chip is read after `power_on`, again after the VCOM program, and a
    /// third time after the panel's own power lines — and those three moments
    /// are as much a part of the sequence as the writes are.
    fn rail_ready<R: texet_platform_rk29::vcom::VcomRail>(&mut self, _rail: &mut R, stage: &str) {
        let at = match stage {
            "after power_on" => 1,
            "after program" => 2,
            "before frame" => 3,
            _ => 4,
        };
        self.log.borrow_mut().push(Step::RailsAsked(at));
    }
}

/// Runs the power path against the two fakes and hands back the log.
#[cfg(not(feature = "vcom-probe"))]
fn run(frame_fails: bool, power_up_fails: bool) -> (Vec<Step>, Result<(), &'static str>) {
    let log: Log = Rc::new(RefCell::new(Vec::new()));
    let mut rail = RecordingRail::new(Rc::clone(&log));
    let mut panel = RecordingPanel::new(Rc::clone(&log));
    let mut state = RecordingState {
        log: Rc::clone(&log),
    };
    panel.frame_fails = frame_fails;
    panel.power_up_fails = power_up_fails;

    let outcome =
        drive_with_rail(&mut rail, &mut state, &mut panel, VCOM_MV_DEFAULT).map_err(|error| {
            match error {
                crate::vcom_hw::DriveError::Rail(message) => message,
                crate::vcom_hw::DriveError::Panel(message) => message,
                // The series is refused before its first frame; the rail and
                // the panel's lines still come down through the same path.
                crate::vcom_hw::DriveError::Sweep(reason) => reason,
                #[cfg(feature = "vcom-held")]
                crate::vcom_hw::DriveError::Held(_, _) => "held VCOM check refused",
            }
        });

    let steps = log.borrow().clone();
    (steps, outcome)
}

/// The factory's own order: the rail first on **both** edges.
#[cfg(not(feature = "vcom-probe"))]
#[test]
fn the_rail_comes_up_before_the_panel_and_goes_down_before_it() {
    let (steps, outcome) = run(false, false);
    outcome.expect("the power path runs");

    assert_eq!(
        steps,
        vec![
            Step::BoardState,
            Step::ControllerPrepared,
            Step::PowerEdge,
            Step::EdgeSettled(EDGE_SETTLE_MS),
            Step::RailUp,
            Step::RailsAsked(1),
            Step::VcomProgrammed(vcom_level(VCOM_MV_DEFAULT)),
            Step::RailsAsked(2),
            Step::PanelPowerUp,
            Step::RailsAsked(3),
            Step::EdgeSettled(EDGE_SETTLE_MS),
            Step::RailsAsked(4),
            Step::Frame,
            Step::RailDown,
            Step::PanelPowerDown,
        ]
    );

    // The two relations the order is about, stated on their own.
    let index = |step: Step| steps.iter().position(|s| *s == step).expect("the step ran");
    assert!(
        index(Step::PowerEdge) < index(Step::RailUp),
        "the rail's power edge comes before it is brought up — a chip that was never \
         powered answers its first transaction with a NACK (E-400)"
    );
    // The factory's gap, held: its panel power line comes up at 0.563 s and
    // it first reads the chip at 1.105 s (E-394). The drive path did not hold
    // it, and Board44 is the run that put the difference on the table (E-404).
    assert!(
        index(Step::EdgeSettled(EDGE_SETTLE_MS)) < index(Step::RailUp),
        "the factory's edge gap is held before the chip's first transaction"
    );
    assert!(index(Step::RailUp) < index(Step::PanelPowerUp));
    assert!(index(Step::RailDown) < index(Step::PanelPowerDown));
}

/// The board's **power state** comes before the chip is asked anything.
///
/// This is the order that was missing when the probe asked a TPS65185 for its
/// id on a board whose panel rail was not powered and whose bus mux was not
/// set: the chip did not answer, and the driver reported a timeout with the
/// controller **busy** and **no** NACK (`st=0x01`, `ev=0x00`, `E-309`).
///
/// The state is a **step of the sequence**, so the order is a fact the host
/// checks — and not a fact the next visit to the book finds out.
/// The probe **watches** the chip while the code settles instead of only
/// timing out: the status and the power-good register, at the moments the
/// driver names (`E-401`).
#[test]
fn the_probe_prints_what_the_chip_said_while_the_code_settled() {
    let log: Log = Rc::new(RefCell::new(Vec::new()));
    let mut rail = RecordingRail::new(Rc::clone(&log));
    let mut state = RecordingState {
        log: Rc::clone(&log),
    };
    let mut delay = FakeDelay::default();
    let mut out = String::new();

    vcom_probe(&mut rail, &mut state, &mut delay, &mut out, VCOM_MV_DEFAULT)
        .expect("the probe runs");

    assert!(
        out.contains("vcom-probe: watched: INT_STATUS1 and power-good"),
        "the probe says it is watching: {out}"
    );
    assert!(
        out.contains("watch +0ms int=0x00 pg=0x00 ready=0"),
        "the first sample is taken at once: {out}"
    );
    assert!(
        out.contains("watch +5000ms int=0x00 pg=0x00 ready=0"),
        "and the last says whether the flag was merely late: {out}"
    );
}

#[test]
fn the_board_state_comes_before_the_chip_is_asked() {
    let log: Log = Rc::new(RefCell::new(Vec::new()));
    let mut rail = RecordingRail::new(Rc::clone(&log));
    let mut state = RecordingState {
        log: Rc::clone(&log),
    };
    let mut delay = FakeDelay::default();
    let mut out = String::new();

    vcom_probe(&mut rail, &mut state, &mut delay, &mut out, VCOM_MV_DEFAULT)
        .expect("the probe runs");

    let steps = log.borrow().clone();
    let index = |step: Step| steps.iter().position(|s| *s == step).expect("the step ran");
    assert!(
        index(Step::BoardState) < index(Step::RailUp),
        "the board's power state is established before the rail — and so before the chip"
    );
}

/// The same order in the **panel drive**: the chip is addressed with the
/// board in the state the factory's chip was in, and the panel's own power
/// lines come up after the rail — the factory's order (`E-252`).
#[cfg(not(feature = "vcom-probe"))]
#[test]
fn the_board_state_comes_before_the_rail_in_the_panel_drive() {
    let (steps, outcome) = run(false, false);
    outcome.expect("the power path runs");

    let index = |step: Step| steps.iter().position(|s| *s == step).expect("the step ran");
    assert!(
        index(Step::BoardState) < index(Step::RailUp),
        "the board's power state is established before the rail"
    );
    assert!(
        index(Step::BoardState) < index(Step::PanelPowerUp),
        "the board's power state is established before the panel's power lines"
    );
}

#[cfg(not(feature = "vcom-probe"))]
#[test]
fn the_vcom_voltage_is_programmed_before_the_panel_is_powered() {
    let (steps, _) = run(false, false);
    let index = |step: Step| steps.iter().position(|s| *s == step).expect("the step ran");
    assert!(index(Step::VcomProgrammed(vcom_level(VCOM_MV_DEFAULT))) < index(Step::PanelPowerUp));
}

#[cfg(not(feature = "vcom-probe"))]
#[test]
fn a_failed_frame_still_brings_the_panel_and_the_rail_down() {
    let (steps, outcome) = run(true, false);
    assert_eq!(outcome, Err("the frame did not finish"));
    assert_eq!(
        steps,
        vec![
            Step::BoardState,
            Step::ControllerPrepared,
            Step::PowerEdge,
            Step::EdgeSettled(EDGE_SETTLE_MS),
            Step::RailUp,
            Step::RailsAsked(1),
            Step::VcomProgrammed(vcom_level(VCOM_MV_DEFAULT)),
            Step::RailsAsked(2),
            Step::PanelPowerUp,
            Step::RailsAsked(3),
            Step::EdgeSettled(EDGE_SETTLE_MS),
            Step::RailsAsked(4),
            Step::Frame,
            Step::RailDown,
            Step::PanelPowerDown,
        ]
    );
}

#[cfg(not(feature = "vcom-probe"))]
#[test]
fn a_failed_bring_up_still_brings_the_rail_down() {
    // The high voltage must not be left on when the panel's own power lines
    // did not even come up.
    let (steps, outcome) = run(false, true);
    assert_eq!(outcome, Err("the panel's power lines did not come up"));
    assert_eq!(
        steps,
        vec![
            Step::BoardState,
            Step::ControllerPrepared,
            Step::PowerEdge,
            Step::EdgeSettled(EDGE_SETTLE_MS),
            Step::RailUp,
            Step::RailsAsked(1),
            Step::VcomProgrammed(vcom_level(VCOM_MV_DEFAULT)),
            Step::RailsAsked(2),
            Step::PanelPowerUp,
            Step::RailDown,
            Step::PanelPowerDown,
        ]
    );
}

#[cfg(not(feature = "vcom-probe"))]
#[test]
fn a_failed_scan_control_check_never_enables_the_rail() {
    let log: Log = Rc::new(RefCell::new(Vec::new()));
    let mut rail = RecordingRail::new(Rc::clone(&log));
    let mut panel = RecordingPanel::new(Rc::clone(&log));
    panel.prepare_fails = true;
    let error = drive_with_rail(&mut rail, &mut state_for(&log), &mut panel, VCOM_MV_DEFAULT);
    assert_eq!(
        error,
        Err(crate::vcom_hw::DriveError::Panel(
            "the scan control did not match"
        ))
    );
    assert_eq!(
        *log.borrow(),
        [
            Step::BoardState,
            Step::ControllerPrepared,
            Step::PanelPowerDown
        ]
    );
}

/// A **fake** CRU: it records what the gate write reads and writes.
///
/// The gate write is an MMIO write, so it is checked against a fake bus and
/// not against the real address — nothing here can touch the board.
#[derive(Debug, Default)]
struct FakeCru {
    /// The value the CRU's gate register holds.
    gate: u32,
    /// Every access, in order: the block and the offset.
    accesses: Vec<(Block, u16)>,
    /// What was written, if anything.
    written: Option<u32>,
}

impl FakeCru {
    /// A CRU whose gate register holds `gate`.
    fn new(gate: u32) -> Self {
        FakeCru {
            gate,
            accesses: Vec::new(),
            written: None,
        }
    }
}

impl bringup::Bus for FakeCru {
    fn read32(&mut self, block: Block, offset: u16) -> u32 {
        self.accesses.push((block, offset));
        self.gate
    }

    fn write32(&mut self, block: Block, offset: u16, value: u32) {
        self.accesses.push((block, offset));
        self.written = Some(value);
    }
}

#[test]
fn the_board_path_opens_the_i2c1_clock_gate() {
    // The gate is **active low**: opening it *clears* bit 12 of the CRU's
    // `CLKGATE2_CON` (the factory's `bic`, file `0x34974`).
    let mut cru = FakeCru::new(0xFFFF_FFFF);
    open_i2c1_clock_gate(&mut cru);

    // The write is a read-modify-write on the CRU's `CLKGATE2_CON`
    // (offset 0x64) and it touches that bit only.
    assert_eq!(cru.accesses, vec![(Block::Cru, 0x64), (Block::Cru, 0x64)]);
    assert_eq!(cru.written, Some(!(1u32 << 12)));
}

#[test]
fn the_gate_write_leaves_the_other_gates_alone() {
    // `CLKGATE2_CON` holds every gate the tree's enum puts at ids 64…95
    // (`I2C1`…`I2C3`, `GPIO1`…`GPIO6`, `UART1`, `SPI1`, `WDT`, …): a literal
    // write would close all of them.
    let mut cru = FakeCru::new(0xA5A5_1234);
    open_i2c1_clock_gate(&mut cru);

    let written = cru.written.expect("the gate was written");
    assert_eq!(written & (1 << 12), 0, "the i2c-1 gate is open");
    assert_eq!(written & !(1 << 12), 0xA5A5_1234 & !(1 << 12));
}

#[cfg(not(feature = "panel-hw"))]
#[test]
fn the_host_path_fails_closed_without_a_cru_to_write() {
    // The host and the QEMU model have no CRU: a write to `0x2000_0064`
    // there would fault instead of reaching a chip, so the driver reports
    // the missing clock instead of touching the controller.
    assert_eq!(
        VcomHw::require_i2c_clock(),
        Err(VcomHwError::I2cClockNotRunning)
    );
}

#[test]
fn the_probe_reads_the_chip_back_and_holds_the_rail_up() {
    // The probe: the rail up, the VCOM programmed, the chip read back, the
    // rail held up, the rail down — and **the panel is not part of it**.
    let log: Log = Rc::new(RefCell::new(Vec::new()));
    let mut rail = RecordingRail::new(Rc::clone(&log));
    let mut state = RecordingState {
        log: Rc::clone(&log),
    };
    let mut delay = FakeDelay::default();
    let mut out = String::new();

    vcom_probe(&mut rail, &mut state, &mut delay, &mut out, VCOM_MV_DEFAULT)
        .expect("the probe runs");

    // The sequence — and no panel step anywhere in it.
    assert_eq!(
        log.borrow().clone(),
        vec![
            // The board's **power state** comes first: the chip is asked
            // only after the board is in the state the factory's chip was in
            // (`E-309`).
            Step::BoardState,
            Step::PowerEdge,
            Step::RailUp,
            // The chip is read **before** this kernel writes anything: what
            // it holds is the factory's last programmed voltage, or its own
            // reset default.
            Step::VcomReadback(0x00, 0x00),
            Step::VcomProgrammed(vcom_level(VCOM_MV_DEFAULT)),
            Step::VcomReadback(0x96, 0x40),
            Step::RailDown,
        ]
    );

    // The measurement window: six five-second steps.
    assert_eq!(delay.slept_ms, vec![5_000; 6]);

    let voltage_line = expected_voltage_line(150, 150);

    // What it says — the literal lines the owner reads on the console. The
    // voltage line is the one **this build** renders: the measurement it
    // carries, or the project's own unconfirmed default.
    assert_eq!(
        out,
        format!(
            "vcom-probe: rail up (ENABLE 0x20 → 0xAF)\n\
vcom-probe: chip id=0x1A\n\
vcom: i2c1 scl=360000 Hz div=0x21\n\
vcom: i2c1 src=36000000 Hz nominal\n\
vcom-probe: chip held code=0 (0 mV) before this kernel wrote anything\n\
vcom-probe: watched: INT_STATUS1 and power-good while the code settled\n\
vcom-probe: watch +0ms int=0x00 pg=0x00 ready=0\n\
vcom-probe: watch +50ms int=0x00 pg=0x00 ready=0\n\
vcom-probe: watch +100ms int=0x00 pg=0x00 ready=0\n\
vcom-probe: watch +150ms int=0x00 pg=0x00 ready=0\n\
vcom-probe: watch +200ms int=0x00 pg=0x00 ready=0\n\
vcom-probe: watch +1000ms int=0x00 pg=0x00 ready=0\n\
vcom-probe: watch +2000ms int=0x00 pg=0x00 ready=0\n\
vcom-probe: watch +5000ms int=0x00 pg=0x00 ready=0\n\
vcom-probe: chip echoed vcom1=0x96 vcom2=0x40 → code=150\n\
{voltage_line}\
vcom-probe: holding the rail up ~30 s (a calibrated spin: the window is approximate — INFERRED)\n\
vcom-probe: ... ~30 s left\n\
vcom-probe: ... ~25 s left\n\
vcom-probe: ... ~20 s left\n\
vcom-probe: ... ~15 s left\n\
vcom-probe: ... ~10 s left\n\
vcom-probe: ... ~5 s left\n\
vcom-probe: rail down\n"
        )
    );
}

/// The chip answers at **one** speed — and the rail's voltage is the one
/// number the simulator cannot do without (`E-261`). So a wrong guess about
/// the bus's speed must not cost the owner a visit: the probe walks a short
/// ladder until the chip answers.
#[test]
fn the_probe_walks_the_speed_ladder_until_the_chip_answers() {
    let log: Log = Rc::new(RefCell::new(Vec::new()));
    let mut rail = RecordingRail::new(Rc::clone(&log));
    let mut state = RecordingState {
        log: Rc::clone(&log),
    };
    // A chip that answers at the **second** rate of the ladder and nowhere
    // else.
    rail.ladder = &[100_000, 400_000];
    rail.answers_at_hz = Some(400_000);
    let mut delay = FakeDelay::default();
    let mut out = String::new();

    vcom_probe(&mut rail, &mut state, &mut delay, &mut out, VCOM_MV_DEFAULT)
        .expect("the probe runs");

    // The ladder was walked in order, and it stopped where the chip answered.
    assert_eq!(rail.tried, vec![100_000, 400_000]);
    // The console says what happened at each rate — and it says the **rate
    // the bus ran at**, not the target: at the nominal source the 100 kHz
    // target comes out as 90 kHz (`E-322`'s arithmetic).
    assert!(out.contains("vcom-probe: no answer at 90000 Hz"), "{out}");
    assert!(out.contains("vcom-probe: the chip answered"), "{out}");
    // And the probe carried on: the rail came up and the chip was read back.
    assert!(log.borrow().contains(&Step::RailUp));
}

/// Every rate the ladder can produce is one the chip is specified for.
///
/// The TPS65185 answers at 100 kHz (standard mode) and 400 kHz (fast mode),
/// and the ladder's rates are the factory's own divider search — which
/// *undershoots* the target, so the rate that comes out is below the one
/// that was asked for. The check is that no rate of the ladder ever leaves
/// the chip's own range.
#[test]
fn every_rate_the_ladder_produces_is_one_the_chip_is_specified_for() {
    // The board's **measured** source (`E-322`) and the nominal one.
    for source in [74_856_240u32, 36_000_000] {
        for target in SCL_LADDER_HZ {
            let divider = clock_divider(source, target).expect("a divider");
            let rate = scl_hz(source, divider);
            assert!(rate <= 400_000, "{rate} Hz is past the chip's fast mode");
            assert!(rate >= 40_000, "{rate} Hz is not a bus a chip answers on");
        }
    }
}

#[test]
fn the_probe_fails_closed_when_the_rail_does_not_come_up() {
    // The chip does not answer: the probe says so loudly, leaves the rail
    // down and reports the error.
    let log: Log = Rc::new(RefCell::new(Vec::new()));
    let mut rail = RecordingRail::new(Rc::clone(&log));
    let mut state = RecordingState {
        log: Rc::clone(&log),
    };
    rail.power_on_fails = true;
    let mut delay = FakeDelay::default();
    let mut out = String::new();

    let error = vcom_probe(&mut rail, &mut state, &mut delay, &mut out, VCOM_MV_DEFAULT)
        .expect_err("the rail did not come up");
    assert_eq!(error, "the chip did not acknowledge");

    // The rail is down again, and nothing was programmed. The board's power
    // state was established first — the chip was asked in the state the
    // factory's chip was in, and it still did not answer.
    // The edge and the board state came first, so the failure is the chip's
    // answer and not a part that was never powered (E-291).
    assert_eq!(
        log.borrow().clone(),
        vec![Step::BoardState, Step::PowerEdge, Step::RailDown]
    );
    assert_eq!(delay.slept_ms, Vec::<u32>::new());
    assert_eq!(
        out,
        "vcom-probe: FAILED: the rail did not come up: \"the chip did not acknowledge\"\n\
vcom: pads sda=1 scl=1\n\
vcom: pads0 sda=0 scl=0\n\
vcom: en=0x21 b6run d=divider\n\
vcom: i2c1 scl=360000 Hz div=0x21\n\
vcom: i2c1 src=36000000 Hz nominal\n\
vcom: st=0x02 b0busy b1nack\n\
vcom: ev=0x80 b0tx b1rx b7err\n\
vcom: cmd=0x00 5addr 4data 6stop\n\
vcom: ctrl=0x00 b2on b3dir b4stop\n\
vcom-probe: rail down\n"
    );
}

/// The failure report says **what** failed: the pads' functions and the
/// controller's own registers.
#[test]
fn the_failure_report_carries_the_pads_and_the_controllers_registers() {
    let log: Log = Rc::new(RefCell::new(Vec::new()));
    let mut rail = RecordingRail::new(Rc::clone(&log));
    let mut state = RecordingState {
        log: Rc::clone(&log),
    };
    rail.power_on_fails = true;
    let mut delay = FakeDelay::default();
    let mut out = String::new();

    vcom_probe(&mut rail, &mut state, &mut delay, &mut out, VCOM_MV_DEFAULT)
        .expect_err("the rail failed");

    // The pads: before and after the mux — so the reader can tell whether
    // they were ever muxed to I²C1.
    assert!(
        out.contains("vcom: pads sda=1 scl=1"),
        "the pads are reported: {out}"
    );
    assert!(
        out.contains("vcom: pads0 sda=0 scl=0"),
        "the pads before the mux are reported: {out}"
    );
    // The controller: the status bit 1 is the NACK bit — the bus reached the
    // chip and the chip refused — and the event bit 7 is the error.
    assert!(
        out.contains("vcom: st=0x02"),
        "the controller's status is reported: {out}"
    );
    assert!(
        out.contains("vcom: ev=0x80"),
        "the controller's events are reported: {out}"
    );
    // The bus's own clock — from the divider this kernel wrote, and the
    // source it computed that divider from. The source is **named as the
    // nominal** here, because the host has no clock: a number nobody
    // measured must not be printed as one (`E-322`).
    assert!(
        out.contains("vcom: i2c1 scl=360000 Hz div=0x21"),
        "the bus's clock is reported: {out}"
    );
    assert!(
        out.contains("vcom: i2c1 src=36000000 Hz nominal"),
        "the bus's source is named as the nominal: {out}"
    );
    // Every line of the **report** is short: the console's adapter drops the
    // tail of a long burst, and the sixth image's one-line report lost
    // 100 bytes of itself (E-279).
    for line in out.lines().filter(|line| line.starts_with("vcom: ")) {
        assert!(
            line.len() < 40,
            "the report's lines stay short: {line:?} is {} bytes",
            line.len()
        );
    }
}

/// The report names the source it used — and says whether that source is a
/// **measurement** or the nominal (`E-322`).
#[test]
fn the_report_names_the_measured_source_and_the_speed_it_gave() {
    let log: Log = Rc::new(RefCell::new(Vec::new()));
    let mut rail = RecordingRail::new(Rc::clone(&log));
    let mut state = RecordingState {
        log: Rc::clone(&log),
    };
    // The tree's **measured** rate: 74 856 240 Hz (`E-322`).
    rail.source_hz = 74_856_240;
    rail.source_measured = true;
    rail.power_on_fails = true;
    let mut delay = FakeDelay::default();
    let mut out = String::new();

    vcom_probe(&mut rail, &mut state, &mut delay, &mut out, VCOM_MV_DEFAULT)
        .expect_err("the rail failed");

    assert!(
        out.contains("vcom: i2c1 src=74856240 Hz measured"),
        "the source is named as a measurement: {out}"
    );
    // And the speed follows **that** source — not the 360 kHz the nominal
    // would have claimed. (The fake's divider is the factory's `0x21`.)
    assert!(
        out.contains("vcom: i2c1 scl=748562 Hz div=0x21"),
        "the speed is the one the source gives: {out}"
    );
}

/// The divider this kernel writes — for the tree's **measured** rate and for
/// the nominal — and the speed that comes out of each.
#[test]
fn the_divider_the_measured_rate_gives_is_a_standard_mode_one() {
    // The measured rate, the safe target, and the divider the factory's own
    // search picks for them (`E-322`).
    let divider = clock_divider(74_856_240, I2C_TARGET_HZ).expect("a divider");
    assert_eq!(divider, 0x24);
    assert_eq!(scl_hz(74_856_240, divider), 93_570);
    // And the **nominal**, for the build with no clock: a different divider,
    // the same speed.
    let nominal = clock_divider(I2C_SOURCE_HZ_DEFAULT, I2C_TARGET_HZ).expect("a divider");
    assert_eq!(nominal, 0x23);
    assert_eq!(scl_hz(I2C_SOURCE_HZ_DEFAULT, nominal), 90_000);
    // Both are standard mode, and both are far below the rail's chip's Fast
    // mode (400 kHz) — which the **factory's** 400 kHz target would have
    // exceeded at the measured rate.
    assert!(scl_hz(74_856_240, divider) <= 400_000);
    assert!(scl_hz(I2C_SOURCE_HZ_DEFAULT, nominal) <= 400_000);
    // The factory's own target at the measured rate: over the chip's max.
    assert!(scl_hz(74_856_240, 0x21) > 400_000);
}

/// The GRF, as a fake: the mux write is an MMIO write, so it is checked
/// against a fake register file and not against the real address.
#[derive(Debug, Default)]
struct FakeGrf {
    /// The registers, by offset.
    registers: std::collections::BTreeMap<u16, u32>,
    /// Every access, in order.
    accesses: Vec<u16>,
}

impl iomux::GrfBus for FakeGrf {
    fn read32(&mut self, offset: u16) -> u32 {
        self.accesses.push(offset);
        self.registers.get(&offset).copied().unwrap_or(0)
    }

    fn write32(&mut self, offset: u16, value: u32) {
        self.accesses.push(offset);
        self.registers.insert(offset, value);
    }
}

/// The I²C1 pads are muxed the way the factory muxes them — and the mux is
/// the one thing the kernel was not doing at all.
#[test]
fn the_i2c1_pads_are_muxed_the_way_the_factory_muxes_them() {
    // The GRF's GPIO1L_CON, with both pads at their reset function (GPIO).
    let mut grf = FakeGrf::default();
    let pads = mux_i2c1_pads(&mut grf);

    // What they were: GPIOs — the factory muxes them, and this kernel did
    // not, so the controller drove pads that were not connected to the chip.
    assert_eq!(pads.sda_before, 0);
    assert_eq!(pads.scl_before, 0);
    // What they became: function 1 — I²C1.
    assert_eq!(pads.sda_after, I2C1_FUNCTION);
    assert_eq!(pads.scl_after, I2C1_FUNCTION);

    // The register is the factory's own: the GRF's GPIO1L_CON at +0x50, and
    // the two fields at bits 12 (pin 6) and 14 (pin 7).
    let register = grf.registers[&0x50];
    assert_eq!((register >> 12) & 0x3, 1, "SDA's field");
    assert_eq!((register >> 14) & 0x3, 1, "SCL's field");
}

/// The mux is a read-modify-write: the other pads in the same register keep
/// their functions.
#[test]
fn the_mux_leaves_the_other_pads_of_the_register_alone() {
    let mut grf = FakeGrf::default();
    // Pin 0 of the same register already carries function 2.
    grf.registers.insert(0x50, 2);
    mux_i2c1_pads(&mut grf);

    let register = grf.registers[&0x50];
    assert_eq!(register & 0x3, 2, "the other pad keeps its function");
    assert_eq!((register >> 12) & 0x3, 1);
    assert_eq!((register >> 14) & 0x3, 1);
}

/// The pads are the factory's: `gpio1a6_i2c1sda` and `gpio1a7_i2c1scl`
/// (the factory's `rk29_i2c1_io_init`, kernel file `0x40518`).
#[test]
fn the_pads_are_the_ones_the_factory_names() {
    assert_eq!(I2C1_SDA_PIN, 6, "GPIO1_A6 is the factory's SDA");
    assert_eq!(I2C1_SCL_PIN, 7, "GPIO1_A7 is the factory's SCL");
    assert_eq!(I2C1_FUNCTION, 1, "the factory's first alternative");
}

#[test]
fn the_probe_says_when_the_chip_does_not_hold_the_code_that_was_written() {
    // The write did not take: the probe says so loudly, and still measures
    // what the chip really holds — the code it echoes is the one it prints.
    let log: Log = Rc::new(RefCell::new(Vec::new()));
    let mut rail = RecordingRail::new(Rc::clone(&log));
    // A chip that holds a different code: VCOM1 = 0x10, VCOM2 = 0x00.
    rail.echoed = (0x10, 0x00);
    let mut delay = FakeDelay::default();
    let mut out = String::new();

    vcom_probe(
        &mut rail,
        &mut state_for(&log),
        &mut delay,
        &mut out,
        VCOM_MV_DEFAULT,
    )
    .expect("the probe runs");

    // The mismatch is loud, and the printed code is the one the chip holds.
    assert!(
        out.contains(
            "vcom-probe: WARNING: the chip holds code 16, not the 150 that was written — the I2C write did not take"
        ),
        "the mismatch is reported: {out}"
    );
    assert!(
        out.contains(
            "vcom-probe: code=16 (160 mV — the rail reads −0.160 V against GND, UNCONFIRMED) — rail up, measure now"
        ),
        "the chip's own code is the one that is printed: {out}"
    );
}

/// The build-time voltage is the one the build was given — and a voltage
/// and a measurement always come together.
#[test]
fn the_build_time_voltage_is_the_measured_one_or_the_unconfirmed_default() {
    match VCOM_MV_INPUT {
        // No build-time voltage: the project's own **unconfirmed** default,
        // and no measurement — which is what the probe image is.
        None => {
            assert_eq!(VCOM_MV, VCOM_MV_DEFAULT);
            assert_eq!(VCOM_MV, 1500);
            assert!(VCOM_MEASUREMENT.is_none());
        }
        // A build-time voltage: exactly what the build gave, a whole
        // number of the chip's 10 mV steps inside the part's range, and a
        // measurement that names it.
        Some(raw) => {
            let millivolts: u16 = raw.parse().expect("the build-time voltage is a number");
            assert_eq!(VCOM_MV, millivolts);
            assert_eq!(VCOM_MV % 10, 0, "the code is the voltage in units of 10 mV");
            assert!(
                (10..=5110).contains(&VCOM_MV),
                "the TPS65185's VCOM amplifier spans 10 – 5110 mV"
            );
            let measurement = VCOM_MEASUREMENT.expect("a measured voltage has a measurement");
            assert!(!measurement.is_empty(), "the measurement names the voltage");
        }
    }
}

/// The voltage line **this build** renders.
///
/// It is written out here rather than taken from the kernel, so the test
/// says what the line must be and not what the code happens to produce.
/// The measurement is the build's own: a build that carries one says
/// `MEASURED <what>`, a build without one says `UNCONFIRMED` — and a chip
/// that holds another code is not at the measured voltage, so it says
/// `UNCONFIRMED` either way.
fn expected_voltage_line(echoed: u16, written: u16) -> String {
    let measurement = if echoed == written {
        VCOM_MEASUREMENT
    } else {
        None
    };
    match measurement {
        Some(measurement) => format!(
            "vcom-probe: code={echoed} ({} mV — the rail reads −{}.{:03} V against GND, \
             MEASURED {measurement}) — rail up, measure now\n",
            echoed * 10,
            (echoed * 10) / 1000,
            (echoed * 10) % 1000
        ),
        None => format!(
            "vcom-probe: code={echoed} ({} mV — the rail reads −{}.{:03} V against GND, \
             UNCONFIRMED) — rail up, measure now\n",
            echoed * 10,
            (echoed * 10) / 1000,
            (echoed * 10) % 1000
        ),
    }
}

/// The voltage's own line is truthful: it names the measurement **this
/// build** carries, and it claims none it does not have.
#[test]
fn the_voltage_line_says_whether_the_voltage_was_measured() {
    let log: Log = Rc::new(RefCell::new(Vec::new()));
    let mut rail = RecordingRail::new(Rc::clone(&log));
    let mut delay = FakeDelay::default();
    let mut out = String::new();

    vcom_probe(
        &mut rail,
        &mut state_for(&log),
        &mut delay,
        &mut out,
        VCOM_MV_DEFAULT,
    )
    .expect("the probe runs");

    // The line is the one this build's own measurement renders.
    assert!(
        out.contains(&expected_voltage_line(150, 150)),
        "the line names the build's own measurement: {out}"
    );

    // A measured voltage is never called unconfirmed, and an unmeasured one
    // never claims a measurement.
    if VCOM_MEASUREMENT.is_some() {
        assert!(
            !out.contains("UNCONFIRMED"),
            "a measured voltage is not called unconfirmed: {out}"
        );
    } else {
        assert!(
            !out.contains("MEASURED"),
            "an unmeasured voltage claims no measurement: {out}"
        );
    }
}

/// A chip that holds another code is **not** at the measured voltage — so
/// no measurement is claimed for it.
#[test]
fn a_chip_that_holds_another_code_is_not_at_the_measured_voltage() {
    let log: Log = Rc::new(RefCell::new(Vec::new()));
    let mut rail = RecordingRail::new(Rc::clone(&log));
    // A chip that holds a different code: VCOM1 = 0x10, VCOM2 = 0x00.
    rail.echoed = (0x10, 0x00);
    let mut delay = FakeDelay::default();
    let mut out = String::new();

    vcom_probe(
        &mut rail,
        &mut state_for(&log),
        &mut delay,
        &mut out,
        VCOM_MV_DEFAULT,
    )
    .expect("the probe runs");

    // The write did not take: the rail is at whatever the chip holds, not
    // at the voltage this image was built with — so the line must not
    // claim the measurement for it, in a measured build as much as in an
    // unmeasured one.
    assert!(
        out.contains("vcom-probe: code=16 (160 mV — the rail reads −0.160 V against GND, UNCONFIRMED) — rail up, measure now"),
        "the rail is not at the measured voltage, so no measurement is claimed: {out}"
    );
}

#[test]
fn the_voltage_is_the_code_the_factory_computes() {
    // ⚠ The default is the project's own **candidate** — an unconfirmed
    // default, not a factory value: the factory's voltage is not a constant
    // in the factory kernel and stays UNKNOWN.
    assert_eq!(VCOM_MV_DEFAULT, 1500);

    // ⚠ And it is inside the **panel's** range: E Ink's ED060 datasheet
    // gives the common voltage as −2.5 … −0.3 V, i.e. a magnitude of
    // 300 – 2500 mV. The old candidate (4700 mV) was outside it — the chip
    // could hold it, the glass could not.
    // Compile-time facts, not runtime assertions: the default must sit
    // inside the panel's own range, and that is a property of the constants.
    const { assert!(PANEL_VCOM_MV_MIN <= VCOM_MV_DEFAULT) };
    const { assert!(VCOM_MV_DEFAULT <= PANEL_VCOM_MV_MAX) };

    // The factory's arithmetic: the code is the voltage in units of 10 mV,
    // and the factory's own signed argument gives the same code.
    assert_eq!(vcom_code(VCOM_MV_DEFAULT), 150);
    assert_eq!(vcom_level(VCOM_MV_DEFAULT), -1500);
    assert_eq!(
        factory_vcom_code(vcom_level(VCOM_MV_DEFAULT)),
        vcom_code(VCOM_MV_DEFAULT)
    );

    // The two registers the factory writes: VCOM1 is the low byte, VCOM2
    // carries bit 8.
    let code = vcom_code(VCOM_MV_DEFAULT);
    assert_eq!((code & 0xFF) as u8, 0x96);
    assert_eq!(((code >> 8) & 0x01) as u8, 0x00);

    // The part's amplifier spans codes 0 – 511, i.e. 0 – 5110 mV — which is
    // **wider** than the panel's range, and that is the whole point: what the
    // chip can hold and what the glass can take are two different questions.
    assert_eq!(vcom_code(0), 0);
    assert_eq!(vcom_code(5110), 511);
    const { assert!(VCOM_MV_MAX > PANEL_VCOM_MV_MAX) };
}

#[test]
fn the_source_clock_is_a_parameter_and_the_divider_follows_from_it() {
    // The board asks its controllers for 400 kHz — a **factory fact** — but
    // this driver asks for less, because the divider it writes comes from a
    // rate it cannot read (`E-322`).
    assert_eq!(I2C_TARGET_HZ, 100_000);
    assert_eq!(texet_platform_rk29::i2c::BOARD_SCL_HZ, 400_000);
    // `i2c-1` runs off `pclk_periph` — 36 MHz on the live board — not
    // `pclk_cpu` (37 MHz), which is `i2c-0`'s parent.
    assert_eq!(I2C_SOURCE_HZ_DEFAULT, 36_000_000);
    // The divider this driver writes for the nominal: exp 3 (bits 2:0) and
    // rem 4 (bits 5:3) ⇒ 0x23, and the rate that comes out of it — standard
    // mode, not the factory's 360 kHz.
    let divider = clock_divider(I2C_SOURCE_HZ_DEFAULT, I2C_TARGET_HZ).expect("a divider");
    assert_eq!(divider, 0x23);
    assert_eq!(scl_hz(I2C_SOURCE_HZ_DEFAULT, divider), 90_000);
    // The **factory's** own divider — 400 kHz from the nominal — is `0x21`,
    // and it means 360 kHz at 36 MHz and **748 kHz** at the tree's measured
    // rate: past the rail's chip. That is the whole reason for the target.
    let factory = clock_divider(I2C_SOURCE_HZ_DEFAULT, 400_000).expect("a divider");
    assert_eq!(factory, 0x21);
    assert_eq!(scl_hz(I2C_SOURCE_HZ_DEFAULT, factory), 360_000);
    assert!(scl_hz(74_856_240, factory) > 400_000);
}

#[test]
fn the_delay_is_a_spin_that_is_never_shorter_than_the_factory_s_calibration() {
    // The SDK's calibration is 13 iterations per microsecond; the spin
    // multiplies it by the safety factor, so a millisecond is at least
    // 13 000 iterations of the loop.
    assert!(spin_iterations(1) >= 13_000);
    assert_eq!(spin_iterations(0), 0);
    assert_eq!(spin_iterations(2), 2 * spin_iterations(1));
}

// ---------------------------------------------------------------------------
// The hold
// ---------------------------------------------------------------------------

/// A console that records what was written to it and hands out a scripted
/// line — the owner's `vcom release`.
#[derive(Debug, Default)]
struct ScriptedConsole {
    /// Everything the kernel wrote.
    written: String,
    /// The bytes the console hands out, in order.
    to_read: Vec<u8>,
}

impl Uart for ScriptedConsole {
    fn write_byte(&mut self, byte: u8) {
        self.written.push(byte as char);
    }

    fn can_read(&self) -> bool {
        !self.to_read.is_empty()
    }

    fn read_byte(&mut self) -> Option<u8> {
        if self.to_read.is_empty() {
            None
        } else {
            Some(self.to_read.remove(0))
        }
    }
}

/// What the chip held **before** this kernel wrote anything is a fact about
/// the device — and the closest thing to the factory's voltage that can be
/// read without a meter.
///
/// The console says what it is: the register says what the chip was *told*,
/// not what it puts out (`E-252`), and a code that was already there may be
/// the factory's voltage or a leftover of an earlier run.
#[test]
fn the_chip_says_what_it_held_before_the_kernel_wrote_anything() {
    let log: Log = Rc::new(RefCell::new(Vec::new()));
    let mut rail = RecordingRail::new(Rc::clone(&log));
    // The chip already holds the code this kernel is about to write: the
    // factory programmed this voltage. VCOM1 = 0x96, VCOM2 = 0x40 (the
    // factory's update bit) ⇒ code 150 ⇒ 1500 mV — inside the panel's
    // range, so this is a voltage the glass could take.
    rail.before = (0x96, 0x40);
    let mut delay = FakeDelay::default();
    let mut out = String::new();

    vcom_probe(
        &mut rail,
        &mut state_for(&log),
        &mut delay,
        &mut out,
        VCOM_MV_DEFAULT,
    )
    .expect("the probe runs");

    assert!(
        out.contains("chip held code=150 (1500 mV) before this kernel wrote anything"),
        "the console must say what the chip held: {out}"
    );
    assert!(
        out.contains("NOTE: the chip already held code 150 before this kernel wrote it"),
        "the console must say that the code was already there: {out}"
    );

    // And the other way round: a chip that holds something else says so, and
    // the line does NOT claim it is the factory's voltage.
    let log: Log = Rc::new(RefCell::new(Vec::new()));
    let mut rail = RecordingRail::new(Rc::clone(&log));
    rail.before = (0x10, 0x00);
    let mut delay = FakeDelay::default();
    let mut out = String::new();
    vcom_probe(
        &mut rail,
        &mut state_for(&log),
        &mut delay,
        &mut out,
        VCOM_MV_DEFAULT,
    )
    .expect("the probe runs");
    assert!(
        out.contains("chip held code=16 (160 mV) before this kernel wrote anything"),
        "the console must say what the chip held: {out}"
    );
    assert!(
        !out.contains("NOTE: the chip already held code"),
        "a chip that held another code must not be reported as the factory's: {out}"
    );
}

/// The probe **keeps** the voltage the chip already holds, when the panel
/// could take it — that code is the last voltage this unit was told to use,
/// and overwriting it would throw away the best answer the hardware has.
///
/// A code the panel could **not** take is not a lot's voltage: it is the
/// chip's reset default or a leftover of an earlier run of this project's own
/// image, and the project's own candidate is programmed instead.
#[test]
fn the_probe_keeps_the_voltage_the_chip_already_holds_when_the_panel_could_take_it() {
    // A chip that holds the factory's own code: 1500 mV, inside the panel's
    // range.
    let log: Log = Rc::new(RefCell::new(Vec::new()));
    let mut rail = RecordingRail::new(Rc::clone(&log));
    rail.before = (0x96, 0x40);
    let mut delay = FakeDelay::default();
    let mut out = String::new();

    vcom_probe(
        &mut rail,
        &mut state_for(&log),
        &mut delay,
        &mut out,
        VCOM_MV_DEFAULT,
    )
    .expect("the probe runs");

    assert!(
        out.contains("keeping the chip's own code 150 (1500 mV)"),
        "the probe must keep the voltage the chip already holds: {out}"
    );
    assert!(
        log.borrow()
            .contains(&Step::VcomProgrammed(vcom_level(1500))),
        "the rail is programmed at the code the chip already held: {out}"
    );

    // A chip that holds nothing (the reset default) gets the project's own
    // candidate — and the console says which one it is.
    let log: Log = Rc::new(RefCell::new(Vec::new()));
    let mut rail = RecordingRail::new(Rc::clone(&log));
    rail.before = (0x00, 0x00);
    let mut delay = FakeDelay::default();
    let mut out = String::new();

    vcom_probe(
        &mut rail,
        &mut state_for(&log),
        &mut delay,
        &mut out,
        VCOM_MV_DEFAULT,
    )
    .expect("the probe runs");

    assert!(
        !out.contains("keeping the chip's own code"),
        "a chip that holds nothing has nothing to keep: {out}"
    );
    assert!(
        log.borrow()
            .contains(&Step::VcomProgrammed(vcom_level(VCOM_MV_DEFAULT))),
        "the project's own candidate is programmed instead: {out}"
    );

    // And a code the panel could not take — the old 4700 mV candidate, left
    // over from an earlier run of this project's own image — is not kept
    // either: the glass could not take it.
    let log: Log = Rc::new(RefCell::new(Vec::new()));
    let mut rail = RecordingRail::new(Rc::clone(&log));
    rail.before = (0xD6, 0x41);
    let mut delay = FakeDelay::default();
    let mut out = String::new();

    vcom_probe(
        &mut rail,
        &mut state_for(&log),
        &mut delay,
        &mut out,
        VCOM_MV_DEFAULT,
    )
    .expect("the probe runs");

    assert!(
        !out.contains("keeping the chip's own code"),
        "a voltage the panel could not take must not be kept: {out}"
    );
    assert!(
        log.borrow()
            .contains(&Step::VcomProgrammed(vcom_level(VCOM_MV_DEFAULT))),
        "the project's own candidate is programmed instead: {out}"
    );
}

#[test]
fn the_hold_keeps_the_rail_up_until_the_owner_says_stop() {
    let log: Log = Rc::new(RefCell::new(Vec::new()));
    let mut rail = RecordingRail::new(log.clone());
    let mut delay = FakeDelay::default();
    // The owner's line, with the newline that confirms the word.
    let mut console = ScriptedConsole {
        to_read: b"vcom release\n".to_vec(),
        ..Default::default()
    };

    vcom_hold(
        &mut rail,
        &mut state_for(&log),
        &mut delay,
        &mut console,
        VCOM_MV_DEFAULT,
    )
    .expect("the hold runs");

    // The rail went up, was programmed, and came back down.
    let steps = log.borrow();
    assert!(steps.contains(&Step::RailUp));
    assert!(steps.contains(&Step::VcomProgrammed(vcom_level(VCOM_MV_DEFAULT))));
    assert!(steps.contains(&Step::RailDown));
    drop(steps);

    // The console says what the owner has to do, and what the rail carries.
    assert!(console.written.contains("vcom: holding the rail"));
    assert!(console.written.contains("VCOM against GND"));
    assert!(console.written.contains("vcom: rail down"));
    // The voltage is named, and it is named as what it is: a **measurement**
    // when the build carries one, the project's own default when it does
    // not.
    //
    // The gate runs these tests **twice** — once without a measured voltage
    // and once with one (`scripts/check-kernel-tests.sh`) — so the assertion
    // follows the build instead of one of the two states.
    assert!(console.written.contains(&format!("{} mV", VCOM_MV_DEFAULT)));
    if VCOM_MEASUREMENT.is_some() {
        assert!(
            console.written.contains("MEASURED"),
            "the line must name the measurement it carries"
        );
    } else {
        assert!(
            console.written.contains("UNCONFIRMED"),
            "the line must say that the voltage is the project's own default"
        );
    }
}

#[test]
fn the_hold_never_drives_the_panel() {
    // The rail is a measurement surface: the glass is not excited, and the
    // panel's own power lines never come up (`E-252`).
    let log: Log = Rc::new(RefCell::new(Vec::new()));
    let mut rail = RecordingRail::new(log.clone());
    let mut delay = FakeDelay::default();
    let mut console = ScriptedConsole {
        to_read: b"vcom release\n".to_vec(),
        ..Default::default()
    };

    let _ = vcom_hold(
        &mut rail,
        &mut state_for(&log),
        &mut delay,
        &mut console,
        VCOM_MV_DEFAULT,
    );

    let steps = log.borrow();
    assert!(!steps.contains(&Step::PanelPowerUp));
    assert!(!steps.contains(&Step::Frame));
    assert!(!steps.contains(&Step::PanelPowerDown));
}

// The held-path seam records the actual operations requested by the drive
// sequence. It is intentionally not an I2C controller: VcomHw is MMIO-bound.
#[cfg(feature = "vcom-held")]
mod held_drive_tests {
    use super::*;
    use crate::vcom_hw::{DriveError, HeldError, HeldRail, PowerPath, drive_with_held_rail};

    #[derive(Debug, Clone, PartialEq, Eq)]
    enum Op {
        Edge,
        Settle,
        On,
        Read(u8),
        Program,
        Off,
        Emergency,
        PanelUp,
        PanelDown,
        Go(&'static str),
    }

    #[derive(Debug)]
    struct Rail {
        ops: Rc<RefCell<Vec<Op>>>,
        read_values: [u8; 3],
        reads: usize,
        fail_read: Option<usize>,
        settle_calls: usize,
        fail_settle: Option<usize>,
        fail_start: Option<Op>,
        fail_off: bool,
    }

    impl Rail {
        fn new(ops: Rc<RefCell<Vec<Op>>>) -> Self {
            Self {
                ops,
                read_values: [0xAD, 0, 0xFA],
                reads: 0,
                fail_read: None,
                settle_calls: 0,
                fail_settle: None,
                fail_start: None,
                fail_off: false,
            }
        }
        fn record(&self, op: Op) {
            self.ops.borrow_mut().push(op);
        }
    }

    impl VcomRail for Rail {
        type Error = &'static str;
        fn power_edge(&mut self) -> Result<(), Self::Error> {
            self.record(Op::Edge);
            if self.fail_start == Some(Op::Edge) {
                return Err("edge");
            }
            Ok(())
        }
        fn edge_settle_ms(&mut self, _: u32) -> Result<(), Self::Error> {
            self.settle_calls += 1;
            self.record(Op::Settle);
            if self.fail_settle == Some(self.settle_calls) {
                Err("settle")
            } else {
                Ok(())
            }
        }
        fn power_on(&mut self) -> Result<(), Self::Error> {
            self.record(Op::On);
            if self.fail_start == Some(Op::On) {
                return Err("on");
            }
            Ok(())
        }
        fn power_off(&mut self) -> Result<(), Self::Error> {
            self.record(Op::Off);
            if self.fail_off { Err("off") } else { Ok(()) }
        }
        fn program_vcom(&mut self, _: i32) -> Result<(), Self::Error> {
            self.record(Op::Program);
            Ok(())
        }
    }

    impl HeldRail for Rail {
        fn read_held(&mut self, register: u8) -> Result<u8, Self::Error> {
            self.reads += 1;
            self.record(Op::Read(register));
            if self.fail_read == Some(self.reads) {
                return Err("read");
            }
            Ok(self.read_values[(self.reads - 1) % 3])
        }
        fn emergency_power_off(&mut self) -> Result<(), Self::Error> {
            self.record(Op::Emergency);
            Ok(())
        }
    }

    #[derive(Debug)]
    struct Panel {
        ops: Rc<RefCell<Vec<Op>>>,
    }
    impl PowerPath for Panel {
        type Error = &'static str;
        fn prepare_controller(&mut self) -> Result<(), Self::Error> {
            Ok(())
        }
        fn power_up(&mut self) -> Result<(), Self::Error> {
            self.ops.borrow_mut().push(Op::PanelUp);
            Ok(())
        }
        fn frame(&mut self) -> Result<(), Self::Error> {
            Ok(())
        }
        fn power_down(&mut self) -> Result<(), Self::Error> {
            self.ops.borrow_mut().push(Op::PanelDown);
            Ok(())
        }
    }

    fn setup() -> (Rc<RefCell<Vec<Op>>>, Rail, RecordingState, Panel) {
        let ops = Rc::new(RefCell::new(Vec::new()));
        (
            ops.clone(),
            Rail::new(ops.clone()),
            RecordingState {
                log: Rc::new(RefCell::new(Vec::new())),
            },
            Panel { ops },
        )
    }
    fn drive(
        ops: &Rc<RefCell<Vec<Op>>>,
        rail: &mut Rail,
        state: &mut RecordingState,
        panel: &mut Panel,
    ) -> Result<(), DriveError<&'static str, &'static str>> {
        drive_with_held_rail(rail, state, panel, |_, check| {
            for stage in ["reset GO", "Home GO"] {
                check(stage)?;
                ops.borrow_mut().push(Op::Go(stage));
            }
            Ok(())
        })
    }

    #[test]
    fn held_drive_checks_before_power_and_each_go_without_programming() {
        use Op::*;
        let (ops, mut rail, mut state, mut panel) = setup();
        drive(&ops, &mut rail, &mut state, &mut panel).unwrap();
        assert_eq!(
            ops.borrow().as_slice(),
            &[
                Edge,
                Settle,
                On,
                Read(3),
                Read(4),
                Read(15),
                PanelUp,
                Settle,
                Read(3),
                Read(4),
                Read(15),
                Go("reset GO"),
                Read(3),
                Read(4),
                Read(15),
                Go("Home GO"),
                Off,
                PanelDown,
            ]
        );
    }

    #[test]
    fn each_read_failure_stops_the_next_go_and_shuts_down() {
        for i in 0..9 {
            let (ops, mut rail, mut state, mut panel) = setup();
            rail.fail_read = Some(i + 1);
            let stage = ["before panel power-up", "reset GO", "Home GO"][i / 3];
            assert_eq!(
                drive(&ops, &mut rail, &mut state, &mut panel),
                Err(DriveError::Held(
                    stage,
                    HeldError::Read {
                        register: [3, 4, 15][i % 3],
                        error: "read"
                    }
                ))
            );
            let ops = ops.borrow();
            assert_eq!(
                ops.iter().filter(|x| matches!(x, Op::Go(_))).count(),
                usize::from(i >= 6)
            );
            assert_eq!(ops.contains(&Op::PanelUp), i >= 3);
            assert!(ops.ends_with(&[Op::Off, Op::PanelDown]));
            assert!(!ops.contains(&Op::Program));
        }
    }

    #[test]
    fn invalid_code_pgood_and_settle_each_prevent_go() {
        for kind in 0..5 {
            let (ops, mut rail, mut state, mut panel) = setup();
            match kind {
                0 => rail.read_values[0] = 0xAC,
                1 => rail.read_values[1] = 1,
                2 => rail.read_values[2] = 0xF8,
                _ => rail.fail_settle = Some(kind - 2),
            }
            assert!(drive(&ops, &mut rail, &mut state, &mut panel).is_err());
            let ops = ops.borrow();
            assert!(!ops.iter().any(|x| matches!(x, Op::Go(_) | Op::Program)));
            assert!(ops.ends_with(&[Op::Off, Op::PanelDown]));
        }
    }

    #[test]
    fn partial_start_preserves_error_and_cuts_power_before_panel_teardown() {
        use Op::*;
        for (start, cause) in [(Edge, "edge"), (On, "on")] {
            let (ops, mut rail, mut state, mut panel) = setup();
            rail.fail_start = Some(start);
            rail.fail_off = true;
            assert_eq!(
                drive(&ops, &mut rail, &mut state, &mut panel),
                Err(DriveError::Rail(cause))
            );
            let ops = ops.borrow();
            assert!(ops.ends_with(&[Off, Emergency, PanelDown]));
            assert!(!ops.iter().any(|op| matches!(op, PanelUp | Go(_) | Program)));
        }
    }

    #[test]
    fn failed_rail_shutdown_uses_emergency_and_keeps_primary_frame_error() {
        let (ops, mut rail, mut state, mut panel) = setup();
        rail.fail_off = true;
        let result = drive_with_held_rail(&mut rail, &mut state, &mut panel, |_, check| {
            check("reset GO")?;
            Err("frame failed")
        });
        assert_eq!(result, Err(DriveError::Panel("frame failed")));
        let ops = ops.borrow();
        assert!(ops.contains(&Op::Emergency));
        assert!(ops.contains(&Op::PanelDown));
    }
}
