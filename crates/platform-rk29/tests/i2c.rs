//! The RK29 I²C controller, checked the way the silicon will see it.
//!
//! `crates/platform-rk29/src/i2c.rs` carries the controller's register
//! map and its transfer sequence; this file drives that sequence against a
//! **fake register file** that records every access the driver makes, so
//! the exact traffic of a write and of a read can be read out of the log.
//! No memory is touched, no board is needed.
//!
//! What is checked:
//!
//! * the **bases** — the four controllers at the addresses the running
//!   kernel reports;
//! * the **bring-up** — the reset, the divider, the masked interrupts and
//!   the cleared state, in the factory's order;
//! * the **write** — `S 0x68 <reg> <val> P` as the factory's register
//!   traffic: the address byte, the address phase, the data phase per
//!   byte, the STOP;
//! * the **read** — `S 0x68 <reg> Sr 0x68 <byte> P` as **one** transaction:
//!   the address byte goes out twice (`0xD0`, then `0xD1`) and the STOP
//!   comes only at the end — that is the repeated START;
//! * the **failures** — a client that does not answer, a bus that never
//!   goes idle and a phase that never ends are reported, not waited on;
//! * the **clock divider** — the factory's own search.

use std::cell::RefCell;
use std::rc::Rc;

use texet_platform_rk29::i2c::{
    BOARD_SCL_HZ, CMD_ADDRESS, CMD_DATA, CMD_DONE, CMD_STOP, CTRL_ENABLE, CTRL_MODE, CTRL_STOP,
    DEFAULT_POLL_BUDGET, DEFAULT_SCL_HZ, EVENT_ADDRESS_DONE, EVENT_DATA_DONE, I2C0_IRQ,
    I2C0_PHYS_BASE, I2C1_IRQ, I2C1_PHYS_BASE, I2C2_IRQ, I2C2_PHYS_BASE, I2C3_IRQ, I2C3_PHYS_BASE,
    I2cController, I2cError, REG_CMD, REG_CTRL, REG_DATA_IN, REG_DATA_OUT, REG_ENABLE, REG_EVENTS,
    REG_INT_EN, REG_STATUS, RegisterBus, clock_divider, scl_hz,
};
use texet_platform_rk29::touch::I2cHal;

/// One register access.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Access {
    /// A write: the offset and the value.
    Write(u16, u32),
    /// A read: the offset.
    Read(u16),
}

/// The log of the fake register file, shared between the fake and the test.
type RegLog = Rc<RefCell<Vec<Access>>>;

/// A host-side I²C controller: a register file plus a log of every access.
///
/// The fake answers the way the silicon does: a phase command sets the
/// event bit that says the phase ended, the STOP command sets bit 1 of
/// the command register, and the data register hands out the bytes the
/// client was scripted to answer with.
#[derive(Debug)]
struct FakeController {
    regs: [u32; 16],
    events: u32,
    log: RegLog,
    /// The bytes the client answers a read with.
    rx: Vec<u8>,
    rx_pos: usize,
    /// Whether the client refuses to acknowledge the address.
    nack: bool,
    /// How many more status reads say "the bus is busy".
    busy_reads: u32,
    /// Whether the controller ever ends a phase.
    completes: bool,
}

impl FakeController {
    fn new(log: RegLog) -> Self {
        FakeController {
            regs: [0; 16],
            events: 0,
            log,
            rx: Vec::new(),
            rx_pos: 0,
            nack: false,
            busy_reads: 0,
            completes: true,
        }
    }

    fn index(offset: u16) -> usize {
        (offset / 4) as usize
    }
}

impl RegisterBus for FakeController {
    fn read32(&mut self, offset: u16) -> u32 {
        self.log.borrow_mut().push(Access::Read(offset));
        match offset {
            REG_EVENTS => self.events,
            REG_STATUS => {
                let mut status = 0;
                if self.busy_reads > 0 {
                    self.busy_reads -= 1;
                    status |= 1; // the bus is busy
                }
                if self.nack {
                    status |= 2; // the client did not acknowledge
                }
                status
            }
            REG_DATA_IN => {
                let byte = self.rx.get(self.rx_pos).copied().unwrap_or(0xFF);
                self.rx_pos += 1;
                byte as u32
            }
            _ => self.regs[Self::index(offset)],
        }
    }

    fn write32(&mut self, offset: u16, value: u32) {
        self.log.borrow_mut().push(Access::Write(offset, value));
        match offset {
            REG_EVENTS => self.events = value,
            REG_CMD => {
                self.regs[Self::index(offset)] = value;
                if !self.completes {
                    return;
                }
                match value {
                    CMD_ADDRESS => self.events |= EVENT_ADDRESS_DONE,
                    CMD_DATA => self.events |= EVENT_DATA_DONE,
                    CMD_STOP => self.regs[Self::index(offset)] |= CMD_DONE,
                    _ => {}
                }
            }
            _ => self.regs[Self::index(offset)] = value,
        }
    }
}

/// The fake, borrowed by the driver so that the test keeps the log.
impl RegisterBus for &mut FakeController {
    fn read32(&mut self, offset: u16) -> u32 {
        RegisterBus::read32(&mut **self, offset)
    }

    fn write32(&mut self, offset: u16, value: u32) {
        RegisterBus::write32(&mut **self, offset, value);
    }
}

/// The log, cloned out of the fixture so the test can read it while the
/// driver holds the fake.
#[derive(Debug, Clone)]
struct Logs {
    regs: RegLog,
}

impl Logs {
    /// Only the writes, in order.
    fn writes(&self) -> Vec<(u16, u32)> {
        self.regs
            .borrow()
            .iter()
            .filter_map(|a| match a {
                Access::Write(offset, value) => Some((*offset, *value)),
                Access::Read(_) => None,
            })
            .collect()
    }

    /// The offsets that were read, in order.
    fn reads(&self) -> Vec<u16> {
        self.regs
            .borrow()
            .iter()
            .filter_map(|a| match a {
                Access::Read(offset) => Some(*offset),
                Access::Write(_, _) => None,
            })
            .collect()
    }

    /// How many times the STOP command was issued.
    fn stops(&self) -> usize {
        self.writes()
            .iter()
            .filter(|(offset, value)| *offset == REG_CMD && *value == CMD_STOP)
            .count()
    }

    /// The bytes that went out of the data register.
    fn bytes_out(&self) -> Vec<u32> {
        self.writes()
            .into_iter()
            .filter(|(offset, _)| *offset == REG_DATA_OUT)
            .map(|(_, value)| value)
            .collect()
    }
}

/// The controller under test, plus the fake behind it.
struct Fixture {
    fake: FakeController,
    logs: Logs,
}

impl Fixture {
    fn new() -> Self {
        let reg_log: RegLog = Rc::new(RefCell::new(Vec::new()));
        Fixture {
            fake: FakeController::new(Rc::clone(&reg_log)),
            logs: Logs { regs: reg_log },
        }
    }

    /// The controller over the fixture's fake.
    fn controller(&mut self) -> I2cController<&mut FakeController> {
        I2cController::new(&mut self.fake)
    }

    /// The log, cloned out so the driver can hold the fake.
    fn logs(&self) -> Logs {
        self.logs.clone()
    }
}

#[test]
fn the_four_controllers_sit_where_the_running_kernel_says() {
    // /proc/iomem and /proc/interrupts, read live (E-181).
    assert_eq!(I2C0_PHYS_BASE, 0x2002_C000);
    assert_eq!(I2C1_PHYS_BASE, 0x2005_4000);
    assert_eq!(I2C2_PHYS_BASE, 0x2005_8000);
    assert_eq!(I2C3_PHYS_BASE, 0x2005_C000);
    assert_eq!((I2C0_IRQ, I2C1_IRQ, I2C2_IRQ, I2C3_IRQ), (72, 73, 74, 75));
}

#[test]
fn the_bring_up_is_the_factory_s_order() {
    let mut f = Fixture::new();
    let logs = f.logs();
    {
        let mut ctl = f.controller();
        ctl.init(37_000_000, BOARD_SCL_HZ)
            .expect("the controller comes up");
    }

    // The reset and its release, the divider, the masked interrupts, the
    // cleared state, and the controller running (files 0x2873C0 - 0x287410).
    assert_eq!(
        logs.writes(),
        vec![
            (REG_ENABLE, 0x80), // the reset
            (REG_ENABLE, 0x00), // the reset released
            (REG_ENABLE, 0x0C), // the divider for 400 kHz from 37 MHz
            (REG_INT_EN, 0x00), // the interrupts off
            (REG_CMD, 0x00),    // the state cleared
            (REG_CMD, 0x00),
            (REG_ENABLE, 0x4C), // the controller runs
        ]
    );
}

#[test]
fn a_write_is_the_factory_s_register_traffic() {
    let mut f = Fixture::new();
    let logs = f.logs();
    {
        let mut ctl = f.controller();
        ctl.write(0x68, &[0x07, 0xAF]).expect("the client answers");
    }

    // The address byte (0x68 << 1), the address phase, one data phase per
    // byte, and the STOP at the end (files 0x2878B8 - 0x287A80).
    assert_eq!(
        logs.writes(),
        vec![
            (REG_EVENTS, 0x00),                  // the event flags cleared
            (REG_CTRL, CTRL_ENABLE | CTRL_MODE), // the controller on, writing
            (REG_DATA_OUT, 0xD0),                // the address byte: 0x68, write
            (REG_CTRL, CTRL_ENABLE | CTRL_MODE), // the STOP bit off
            (REG_CMD, CMD_ADDRESS),              // the address phase
            (REG_EVENTS, 0x00),                  // the phase ended
            (REG_CTRL, CTRL_ENABLE | CTRL_MODE), // the direction: write
            (REG_DATA_OUT, 0x07),                // the register number
            (REG_CTRL, CTRL_ENABLE | CTRL_MODE), // the STOP bit off
            (REG_CMD, CMD_DATA),                 // the data phase
            (REG_EVENTS, 0x00),                  // the phase ended
            (REG_DATA_OUT, 0xAF),                // the value
            (REG_CTRL, CTRL_ENABLE | CTRL_MODE), // the STOP bit off
            (REG_CMD, CMD_DATA),                 // the data phase
            (REG_EVENTS, 0x00),                  // the phase ended
            (REG_CMD, CMD_STOP),                 // the STOP
            (REG_EVENTS, 0x00),                  // the event flags cleared again
            (REG_INT_EN, 0x00),                  // the interrupts off again
        ]
    );

    // The status is read before the first phase (the bus must be idle) and
    // after every phase (the client must have answered).
    let status_reads = logs.reads().iter().filter(|r| **r == REG_STATUS).count();
    assert_eq!(status_reads, 4, "one before, one after each phase");
}

#[test]
fn a_read_is_one_transaction_with_a_repeated_start() {
    let mut f = Fixture::new();
    f.fake.rx = vec![0x65];
    let logs = f.logs();
    let mut byte = [0u8; 1];
    {
        let mut ctl = f.controller();
        // The shape the VCOM driver uses to read a register: the register
        // number goes out, the byte comes back, one transaction.
        ctl.transfer(0x68, &[&[0x07]], &mut byte)
            .expect("the client answers");
    }
    assert_eq!(byte[0], 0x65, "the byte came back");

    // The address byte goes out twice: once for the write (0xD0), once for
    // the read (0xD1) — the repeated START (file 0x287828).
    assert_eq!(logs.bytes_out(), vec![0xD0, 0x07, 0xD1]);
    assert_eq!(logs.stops(), 1, "the STOP comes only at the end");

    // The direction: the control register's bit 3 is set for the write and
    // cleared for the read (files 0x287604 and 0x287560); the STOP bit
    // goes on with the last byte read (file 0x2875B8).
    let ctrl = logs
        .writes()
        .into_iter()
        .filter(|(offset, _)| *offset == REG_CTRL)
        .map(|(_, value)| value)
        .collect::<Vec<u32>>();
    assert!(ctrl.contains(&(CTRL_ENABLE | CTRL_MODE)));
    assert!(
        ctrl.contains(&CTRL_ENABLE),
        "the read direction clears bit 3"
    );
    assert!(
        ctrl.contains(&(CTRL_ENABLE | CTRL_STOP)),
        "the STOP bit goes on with the last byte"
    );
}

#[test]
fn a_read_without_a_pointer_still_addresses_the_client() {
    let mut f = Fixture::new();
    f.fake.rx = vec![0x5A];
    let logs = f.logs();
    let mut byte = [0u8; 1];
    {
        let mut ctl = f.controller();
        ctl.read(0x68, &mut byte).expect("the client answers");
    }
    assert_eq!(byte[0], 0x5A);
    assert_eq!(logs.bytes_out(), vec![0xD1], "the read address byte alone");
    assert_eq!(logs.stops(), 1);
}

#[test]
fn a_client_that_does_not_answer_is_reported() {
    let mut f = Fixture::new();
    f.fake.nack = true;
    let mut ctl = f.controller();
    let err = ctl
        .write(0x68, &[0x07, 0xAF])
        .expect_err("the client is silent");
    assert_eq!(err, I2cError::Nack);
}

#[test]
fn a_bus_that_never_goes_idle_times_out_instead_of_waiting_forever() {
    let mut f = Fixture::new();
    f.fake.busy_reads = u32::MAX;
    let mut ctl = f.controller().with_poll_budget(8);
    let err = ctl.write(0x68, &[0x07]).expect_err("the bus never frees");
    assert_eq!(err, I2cError::Timeout);
}

#[test]
fn a_phase_that_never_ends_times_out_instead_of_waiting_forever() {
    let mut f = Fixture::new();
    f.fake.completes = false;
    let mut ctl = f.controller().with_poll_budget(8);
    let err = ctl.write(0x68, &[0x07]).expect_err("the phase never ends");
    assert_eq!(err, I2cError::Timeout);
}

#[test]
fn the_poll_budget_is_bounded() {
    // The factory's phase wait is not bounded at all (it waits for the
    // interrupt); this driver's polls are.
    let budget = DEFAULT_POLL_BUDGET;
    assert!(budget > 0);
    assert!(budget <= 4096);
}

#[test]
fn the_divider_is_the_factory_s_search() {
    // 37 MHz — the board's pclk_cpu — and the board's own 400 kHz.
    let divider = clock_divider(37_000_000, BOARD_SCL_HZ).expect("a divider");
    assert_eq!(divider, 0x0C, "hi = 1, lo = 4");
    assert_eq!(scl_hz(37_000_000, divider), 370_000);

    // 100 kHz from the same clock: hi = 3, lo = 4.
    let divider = clock_divider(37_000_000, DEFAULT_SCL_HZ).expect("a divider");
    assert_eq!(divider, 0x1C);
    assert_eq!(scl_hz(37_000_000, divider), 92_500);

    // A rate the clock cannot reach: the factory clamps the divider.
    assert_eq!(clock_divider(2_000_000_000, 100_000), Some(0x3F));
    assert_eq!(clock_divider(37_000_000, 0), None);
}
