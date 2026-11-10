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

use crate::vcom_hw::{
    I2C_SOURCE_HZ_DEFAULT, I2C_TARGET_HZ, VCOM_MV_DEFAULT, VcomHw, VcomHwError, drive_with_rail,
    open_i2c1_clock_gate, spin_iterations, vcom_code, vcom_level,
};
use texet_platform_rk29::bringup::{self, Block};
use texet_platform_rk29::i2c::{clock_divider, scl_hz};
use texet_platform_rk29::vcom::{VcomRail, vcom_code as factory_vcom_code};

use std::cell::RefCell;
use std::rc::Rc;
use std::vec::Vec;

/// One recorded step of the panel's power path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    /// The rail was brought up.
    RailUp,
    /// The VCOM voltage was programmed, in the factory's signed millivolts.
    VcomProgrammed(i32),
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

/// A rail that records what it was asked to do.
#[derive(Debug)]
struct RecordingRail {
    log: Log,
}

impl VcomRail for RecordingRail {
    type Error = &'static str;

    fn power_on(&mut self) -> Result<(), Self::Error> {
        self.log.borrow_mut().push(Step::RailUp);
        Ok(())
    }

    fn power_off(&mut self) -> Result<(), Self::Error> {
        self.log.borrow_mut().push(Step::RailDown);
        Ok(())
    }

    fn program_vcom(&mut self, level: i32) -> Result<(), Self::Error> {
        self.log.borrow_mut().push(Step::VcomProgrammed(level));
        Ok(())
    }
}

/// A panel that records what it was asked to do.
#[derive(Debug)]
struct RecordingPanel {
    log: Log,
    /// Whether the frame is the step that fails.
    frame_fails: bool,
    /// Whether the panel's own bring-up is the step that fails.
    power_up_fails: bool,
}

impl RecordingPanel {
    fn new(log: Log) -> Self {
        RecordingPanel {
            log,
            frame_fails: false,
            power_up_fails: false,
        }
    }
}

impl crate::vcom_hw::PowerPath for RecordingPanel {
    type Error = &'static str;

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
}

/// Runs the power path against the two fakes and hands back the log.
fn run(frame_fails: bool, power_up_fails: bool) -> (Vec<Step>, Result<(), &'static str>) {
    let log: Log = Rc::new(RefCell::new(Vec::new()));
    let mut rail = RecordingRail {
        log: Rc::clone(&log),
    };
    let mut panel = RecordingPanel::new(Rc::clone(&log));
    panel.frame_fails = frame_fails;
    panel.power_up_fails = power_up_fails;

    let outcome =
        drive_with_rail(&mut rail, &mut panel, VCOM_MV_DEFAULT).map_err(|error| match error {
            crate::vcom_hw::DriveError::Rail(message) => message,
            crate::vcom_hw::DriveError::Panel(message) => message,
        });

    let steps = log.borrow().clone();
    (steps, outcome)
}

/// The factory's own order: the rail first on **both** edges.
#[test]
fn the_rail_comes_up_before_the_panel_and_goes_down_before_it() {
    let (steps, outcome) = run(false, false);
    outcome.expect("the power path runs");

    assert_eq!(
        steps,
        vec![
            Step::RailUp,
            Step::VcomProgrammed(vcom_level(VCOM_MV_DEFAULT)),
            Step::PanelPowerUp,
            Step::Frame,
            Step::RailDown,
            Step::PanelPowerDown,
        ]
    );

    // The two relations the order is about, stated on their own.
    let index = |step: Step| steps.iter().position(|s| *s == step).expect("the step ran");
    assert!(index(Step::RailUp) < index(Step::PanelPowerUp));
    assert!(index(Step::RailDown) < index(Step::PanelPowerDown));
}

#[test]
fn the_vcom_voltage_is_programmed_before_the_panel_is_powered() {
    let (steps, _) = run(false, false);
    let index = |step: Step| steps.iter().position(|s| *s == step).expect("the step ran");
    assert!(index(Step::VcomProgrammed(vcom_level(VCOM_MV_DEFAULT))) < index(Step::PanelPowerUp));
}

#[test]
fn a_failed_frame_still_brings_the_panel_and_the_rail_down() {
    let (steps, outcome) = run(true, false);
    assert_eq!(outcome, Err("the frame did not finish"));
    assert_eq!(
        steps,
        vec![
            Step::RailUp,
            Step::VcomProgrammed(vcom_level(VCOM_MV_DEFAULT)),
            Step::PanelPowerUp,
            Step::Frame,
            Step::RailDown,
            Step::PanelPowerDown,
        ]
    );
}

#[test]
fn a_failed_bring_up_still_brings_the_rail_down() {
    // The high voltage must not be left on when the panel's own power lines
    // did not even come up.
    let (steps, outcome) = run(false, true);
    assert_eq!(outcome, Err("the panel's power lines did not come up"));
    assert_eq!(
        steps,
        vec![
            Step::RailUp,
            Step::VcomProgrammed(vcom_level(VCOM_MV_DEFAULT)),
            Step::PanelPowerUp,
            Step::RailDown,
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
    assert_eq!(cru.written, Some(0xFFFF_FFFF & !(1 << 12)));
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
fn the_voltage_is_the_code_the_factory_computes() {
    // ⚠ The default is the project's own **candidate** — an unconfirmed
    // default, not a factory value: the factory's voltage is not a constant
    // in the factory kernel and stays UNKNOWN.
    assert_eq!(VCOM_MV_DEFAULT, 4700);

    // The factory's arithmetic: the code is the voltage in units of 10 mV,
    // and the factory's own signed argument gives the same code.
    assert_eq!(vcom_code(VCOM_MV_DEFAULT), 470);
    assert_eq!(vcom_level(VCOM_MV_DEFAULT), -4700);
    assert_eq!(
        factory_vcom_code(vcom_level(VCOM_MV_DEFAULT)),
        vcom_code(VCOM_MV_DEFAULT)
    );

    // The two registers the factory writes: VCOM1 is the low byte, VCOM2
    // carries bit 8.
    let code = vcom_code(VCOM_MV_DEFAULT);
    assert_eq!((code & 0xFF) as u8, 0xD6);
    assert_eq!(((code >> 8) & 0x01) as u8, 0x01);

    // The part's amplifier spans codes 0 – 511, i.e. 0 – 5110 mV.
    assert_eq!(vcom_code(0), 0);
    assert_eq!(vcom_code(5110), 511);
}

#[test]
fn the_source_clock_is_a_parameter_and_the_divider_follows_from_it() {
    // The board asks its controllers for 400 kHz.
    assert_eq!(I2C_TARGET_HZ, 400_000);
    // `i2c-1` runs off `pclk_periph` — 36 MHz on the live board — not
    // `pclk_cpu` (37 MHz), which is `i2c-0`'s parent.
    assert_eq!(I2C_SOURCE_HZ_DEFAULT, 36_000_000);
    // The divider the factory would have computed: exp 1 (bits 2:0) and
    // rem 4 (bits 5:3) ⇒ 0x21, and the rate that comes out of it.
    let divider = clock_divider(I2C_SOURCE_HZ_DEFAULT, I2C_TARGET_HZ).expect("a divider");
    assert_eq!(divider, 0x21);
    assert_eq!(scl_hz(I2C_SOURCE_HZ_DEFAULT, divider), 360_000);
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
