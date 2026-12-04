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
    BOARD_SCL_HZ, CMD_ADDRESS, CMD_DATA, CMD_DONE, CMD_STOP, CRU_CLKGATE2_OFFSET, CTRL_ENABLE,
    CTRL_MODE, CTRL_STOP, DEFAULT_POLL_BUDGET, DEFAULT_SCL_HZ, EVENT_ERROR, EVENT_RX_DONE,
    EVENT_TX_DONE, I2C0_IRQ, I2C0_PHYS_BASE, I2C1_CLOCK_GATE_BIT, I2C1_IRQ, I2C1_PHYS_BASE,
    I2C1_SOURCE_HZ, I2C2_IRQ, I2C2_PHYS_BASE, I2C3_IRQ, I2C3_PHYS_BASE, I2cController, I2cError,
    INT_ENABLE_PHASE, REG_CMD, REG_CTRL, REG_DATA_IN, REG_DATA_OUT, REG_ENABLE, REG_EVENTS,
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
///
/// ⚠ **The event bit follows the direction of the phase**, not the kind of
/// phase it is: a byte going **out** ends the phase with the *transmit*
/// event (bit 0), a byte coming **in** with the *receive* event (bit 1).
/// That is what the factory's own wait codes say (`E-279`): the address
/// phase and every written byte wait for the code 1, a read byte for the
/// code 2. A fake that raised the same bit for every phase hid the bug
/// that kept the rail down.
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
    /// Whether the controller raises its error event instead of ending
    /// the phase.
    error: bool,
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
            error: false,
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
                if self.error {
                    // The controller's own error (file 0x287EFC).
                    self.events |= EVENT_ERROR;
                    return;
                }
                match value {
                    CMD_ADDRESS => self.events |= EVENT_TX_DONE,
                    CMD_DATA => {
                        // The direction decides which event ends the phase:
                        // a byte going out is the transmit event, a byte
                        // coming in is the receive one.
                        if self.regs[Self::index(REG_CTRL)] & CTRL_MODE != 0 {
                            self.events |= EVENT_TX_DONE;
                        } else {
                            self.events |= EVENT_RX_DONE;
                        }
                    }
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
        ctl.init(I2C1_SOURCE_HZ, BOARD_SCL_HZ)
            .expect("the controller comes up");
    }

    // The reset and its release, the divider, the masked interrupts, the
    // cleared state, and the controller running (files 0x2873C0 - 0x287410).
    assert_eq!(
        logs.writes(),
        vec![
            (REG_ENABLE, 0x80), // the reset
            (REG_ENABLE, 0x00), // the reset released
            (REG_ENABLE, 0x21), // the divider for 400 kHz from 36 MHz
            (REG_INT_EN, 0x00), // the interrupts off
            (REG_CMD, 0x00),    // the state cleared
            (REG_CMD, 0x00),
            (REG_ENABLE, 0x61), // the controller runs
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
    //
    // Each phase is bracketed by the factory's own arming of the
    // interrupts (file 0x2874E4) and the masking of them again (file
    // 0x287FE0).
    assert_eq!(
        logs.writes(),
        vec![
            (REG_EVENTS, 0x00),                  // the event flags cleared
            (REG_CTRL, CTRL_ENABLE | CTRL_MODE), // the controller on, writing
            (REG_DATA_OUT, 0xD0),                // the address byte: 0x68, write
            (REG_CTRL, CTRL_ENABLE | CTRL_MODE), // the STOP bit off
            (REG_CMD, CMD_ADDRESS),              // the address phase
            (REG_INT_EN, INT_ENABLE_PHASE),      // the interrupts armed
            (REG_EVENTS, 0x00),                  // the phase ended
            (REG_INT_EN, 0x00),                  // the interrupts off again
            (REG_CTRL, CTRL_ENABLE | CTRL_MODE), // the direction: write
            (REG_DATA_OUT, 0x07),                // the register number
            (REG_CTRL, CTRL_ENABLE | CTRL_MODE), // the STOP bit off
            (REG_CMD, CMD_DATA),                 // the data phase
            (REG_INT_EN, INT_ENABLE_PHASE),      // the interrupts armed
            (REG_EVENTS, 0x00),                  // the phase ended
            (REG_INT_EN, 0x00),                  // the interrupts off again
            (REG_DATA_OUT, 0xAF),                // the value
            (REG_CTRL, CTRL_ENABLE | CTRL_MODE), // the STOP bit off
            (REG_CMD, CMD_DATA),                 // the data phase
            (REG_INT_EN, INT_ENABLE_PHASE),      // the interrupts armed
            (REG_EVENTS, 0x00),                  // the phase ended
            (REG_INT_EN, 0x00),                  // the interrupts off again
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
    // **BusBusy, not Timeout**: no phase was started, so nothing timed out —
    // the controller never found the bus idle. The two are different facts
    // about the board, and the reports were reading them as one.
    assert_eq!(err, I2cError::BusBusy);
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
fn the_poll_budget_is_the_factory_s_own_bound() {
    // The factory's phase wait is bounded by **100 ms** — the 100 000 µs at
    // `dev->[0x128]` (file 0x28778C) — and this driver's polls need a bound
    // of their own. At the SDK's own calibration (13 polls per µs) two
    // million polls are a little over 100 ms.
    //
    // The **old** bound was 1000 polls — about 77 µs, three times the ~25 µs
    // a phase takes at 360 kHz. It was enough for a bus that answers at
    // once and for nothing else.
    let budget = DEFAULT_POLL_BUDGET;
    assert!(budget > 0);
    assert!(budget >= 100_000, "the bound must outlast a slow phase");
}

#[test]
fn a_written_byte_ends_on_the_transmit_event_and_a_read_on_the_receive_one() {
    // The silicon raises the event that matches the **direction** of the
    // phase: a byte going out ends it with bit 0, a byte coming in with
    // bit 1. The fake models exactly that, so a driver that waits for the
    // wrong bit waits forever — which is what kept the rail down (`E-279`).
    let mut f = Fixture::new();
    f.fake.rx = vec![0x65];
    let mut byte = [0u8; 1];
    {
        let mut ctl = f.controller();
        ctl.write(0x68, &[0x07, 0xAF])
            .expect("the write ends on the transmit event");
        ctl.transfer(0x68, &[&[0x07]], &mut byte)
            .expect("the read ends on the receive event");
    }
    assert_eq!(byte[0], 0x65);
}

#[test]
fn a_controller_error_is_reported_as_an_error_and_not_as_a_timeout() {
    // The controller's own error is bit 7 of the event register (file
    // 0x287EFC); the factory's handler makes the device's status an error
    // out of it (file 0x287FF04). A driver that does not look at the bit
    // waits for a phase that will never end, and reports a timeout.
    let mut f = Fixture::new();
    f.fake.error = true;
    let mut ctl = f.controller().with_poll_budget(8);
    let err = ctl
        .write(0x68, &[0x07])
        .expect_err("the controller said no");
    assert_eq!(err, I2cError::BusError);
}

#[test]
fn the_bus_is_waited_for_before_every_message() {
    // The factory waits for the bus before **every** message (file
    // 0x287844), not only before the first one — the second message of a
    // repeated START waits too.
    let mut f = Fixture::new();
    f.fake.rx = vec![0x65];
    let mut byte = [0u8; 1];
    {
        let mut ctl = f.controller();
        ctl.transfer(0x68, &[&[0x07]], &mut byte)
            .expect("the client answers");
    }
    // The status is read for the idle wait before the write message, again
    // before the read message, and once after each phase.
    let statuses = f
        .logs()
        .reads()
        .iter()
        .filter(|offset| **offset == REG_STATUS)
        .count();
    assert_eq!(statuses, 5, "two idle waits and three acknowledge checks");
}

#[test]
fn the_divider_is_the_factory_s_search() {
    // `i2c-1` runs off `pclk_periph` — 36 MHz on the live board — and the
    // board's own target is 400 kHz: exp = 1, rem = 4.
    let divider = clock_divider(I2C1_SOURCE_HZ, BOARD_SCL_HZ).expect("a divider");
    assert_eq!(divider, 0x21, "exp = 1 (bits 2:0), rem = 4 (bits 5:3)");
    assert_eq!(scl_hz(I2C1_SOURCE_HZ, divider), 360_000);

    // 100 kHz from the same clock: exp = 3, rem = 4.
    let divider = clock_divider(I2C1_SOURCE_HZ, DEFAULT_SCL_HZ).expect("a divider");
    assert_eq!(divider, 0x23);
    assert_eq!(scl_hz(I2C1_SOURCE_HZ, divider), 90_000);

    // A rate the clock cannot reach: the factory clamps the divider.
    assert_eq!(clock_divider(2_000_000_000, 100_000), Some(0x3F));
    assert_eq!(clock_divider(I2C1_SOURCE_HZ, 0), None);
}

#[test]
fn the_divider_field_is_the_layout_the_factory_writes() {
    // The exponent is in the LOW bits and the count is shifted up by three
    // (the factory's `orr r5, r5, r2` / `orr r7, r5, r7, lsl #3`, files
    // 0x287330 and 0x287334). The other way round was self-consistent and
    // wrong: `0x0C` reads as exp 4 / rem 1 on the real chip.
    let divider = clock_divider(I2C1_SOURCE_HZ, BOARD_SCL_HZ).expect("a divider");
    assert_eq!(divider & 0x07, 1, "the exponent is in bits 2:0");
    assert_eq!(divider >> 3, 4, "the count is in bits 5:3");
    assert_eq!(scl_hz(I2C1_SOURCE_HZ, 0x0C), 112_500);
}

#[test]
fn the_clock_gate_is_the_cru_s_clkgate2_bit_twelve() {
    // The `i2c1` clock's gate id is 76: (76 >> 5) * 4 + 0x5C = 0x64, and
    // 76 & 0x1F = 12.
    assert_eq!(CRU_CLKGATE2_OFFSET, 0x64);
    assert_eq!(I2C1_CLOCK_GATE_BIT, 1 << 12);
}
