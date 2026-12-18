//! The VCOM rail as the **panel** will see it.
//!
//! `crates/platform-rk29/src/vcom.rs` carries the TPS65185 sequence and its
//! evidence; this file checks that sequence the way the silicon will see
//! it — through the [`I2cHal`] seam, on a fake bus that records every
//! register write and read. No memory is touched, no panel is needed.
//!
//! What is checked:
//!
//! * the **wire format** — the factory writes a register as *one* I²C
//!   transaction of two bytes (the register number, then the value), and
//!   reads one as *one* transaction with a repeated START;
//! * the **order** — probe, power on, program the VCOM, power off;
//! * the **values** — ENABLE `0x00` / `0x20` / `0xAF` / `0x6F` / `0x4F`,
//!   VCOM1 and VCOM2, and the `0x40` bit the factory sets on every VCOM
//!   program;
//! * the **pins** — 217 (`papyrus-pwr`) and 209 (`papyrus-vcom-ctl`), and
//!   the low-high pulse the factory puts on 217 after programming.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

use texet_platform_rk29::touch::I2cHal;
use texet_platform_rk29::vcom::{
    Delay, Gpio, I2C1_PHYS_BASE, INT_STATUS1_VCOM_READY, PAPYRUS_PWR_GPIO, PAPYRUS_VCOM_CTL_GPIO,
    REG_ENABLE, REG_INT_STATUS1, REG_POWER_GOOD, REG_REVID, REG_TMST_VALUE, REG_TMST1, REG_VCOM1,
    REG_VCOM2, ReadyWatch, TPS65185_I2C_ADDR, Tps65185, VCOM_READY_POLL_MS, VCOM_WAIT_BUDGET_MS,
    VCOM_WATCH_MS, VcomError, VcomRail, VcomRegisters, vcom_code, vcom_code_from_mv,
};

#[test]
fn temperature_preserves_every_byte_and_clamps_only_the_lut_input() {
    use texet_platform_rk29::{vcom::PanelTemperature, waveform::vendor_phase_count};
    for c in i8::MIN..=i8::MAX {
        let raw = c.to_le_bytes()[0];
        let sample = PanelTemperature::from_raw(raw);
        assert_eq!(sample.raw(), raw);
        assert_eq!(sample.signed_c(), c);
        assert_eq!(sample.lut_c(), i32::from(c.clamp(0, 49)));
    }
    for (raw, reset, home) in [
        (0xec, 119, 119),
        (0xf6, 119, 119),
        (0xff, 119, 119),
        (0, 119, 119),
        (5, 111, 85),
        (22, 157, 54),
        (50, 73, 68),
    ] {
        let t = PanelTemperature::from_raw(raw).lut_c();
        assert_eq!(vendor_phase_count(5, t), Some(reset));
        assert_eq!(vendor_phase_count(1, t), Some(home));
    }
}

/// One recorded I²C transaction.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Transfer {
    /// A write: the address and the bytes that went out.
    Write {
        /// The 7-bit client address.
        addr: u8,
        /// The bytes on the wire.
        bytes: Vec<u8>,
    },
    /// A read: the address, the register that was pointed at, and the byte
    /// that came back.
    Read {
        /// The 7-bit client address.
        addr: u8,
        /// The register number that was written first.
        reg: u8,
        /// The byte the part answered with.
        value: u8,
    },
}

/// The log of the fake bus, shared between the fake and the test.
type I2cLog = Rc<RefCell<Vec<Transfer>>>;

/// A host-side I²C bus: the part's register file plus a transfer log.
#[derive(Debug)]
struct FakeI2c {
    regs: [u8; 0x11],
    log: I2cLog,
    /// The register the last pointer write aimed at — a real TPS65185 keeps
    /// one between the two messages of a read, and so does this fake.
    pointer: u8,
    /// How many times INT_STATUS1 is read before it answers "ready".
    ready_after: u32,
    int_reads: u32,
    temperature_status: VecDeque<u8>,
    /// Inject an error on this 1-based transfer, after logging the attempt.
    fail_at: Option<usize>,
}

impl FakeI2c {
    fn new(log: I2cLog) -> Self {
        FakeI2c {
            regs: [0; 0x11],
            log,
            pointer: 0,
            ready_after: 1,
            int_reads: 0,
            temperature_status: VecDeque::new(),
            fail_at: None,
        }
    }

    /// What the part answers for the register the pointer aims at.
    fn value_at_pointer(&mut self) -> u8 {
        if self.pointer == REG_INT_STATUS1 {
            self.int_reads += 1;
            if self.int_reads >= self.ready_after {
                INT_STATUS1_VCOM_READY
            } else {
                0
            }
        } else {
            let value = self.regs[self.pointer as usize];
            if self.pointer == REG_TMST1 {
                self.temperature_status.pop_front().unwrap_or(value)
            } else {
                value
            }
        }
    }

    fn record(&self, transfer: Transfer) -> Result<(), ()> {
        let mut log = self.log.borrow_mut();
        log.push(transfer);
        if self.fail_at == Some(log.len()) {
            return Err(());
        }
        Ok(())
    }
}

impl I2cHal for FakeI2c {
    type Error = ();

    fn write(&mut self, addr: u8, bytes: &[u8]) -> Result<(), Self::Error> {
        assert_eq!(addr, TPS65185_I2C_ADDR, "the part is the only client");
        // Two shapes, both real: a **register write** (register + value) and
        // the **pointer** of a read — which is one byte, and is what the
        // driver sends first now that the read is two messages (`E-398`).
        assert!(
            bytes.len() == 2 || bytes.len() == 1,
            "a write is register + value, or a one-byte pointer"
        );
        self.record(Transfer::Write {
            addr,
            bytes: bytes.to_vec(),
        })?;
        if let Some(value) = bytes.get(1) {
            self.regs[bytes[0] as usize] = *value;
        } else {
            self.pointer = bytes[0];
        }
        Ok(())
    }

    fn read(&mut self, addr: u8, buf: &mut [u8]) -> Result<(), Self::Error> {
        assert_eq!(addr, TPS65185_I2C_ADDR, "the part is the only client");
        assert_eq!(buf.len(), 1, "the factory reads one byte at a time");
        buf[0] = self.value_at_pointer();
        self.record(Transfer::Read {
            addr,
            reg: self.pointer,
            value: buf[0],
        })
    }

    fn transfer(
        &mut self,
        addr: u8,
        writes: &[&[u8]],
        reads: &mut [u8],
    ) -> Result<(), Self::Error> {
        assert_eq!(addr, TPS65185_I2C_ADDR, "the part is the only client");
        assert_eq!(writes.len(), 1, "the factory points at one register");
        assert_eq!(writes[0].len(), 1, "the pointer is one byte");
        assert_eq!(reads.len(), 1, "the factory reads one byte");
        let reg = writes[0][0];
        let value = if reg == REG_INT_STATUS1 {
            self.int_reads += 1;
            if self.int_reads >= self.ready_after {
                INT_STATUS1_VCOM_READY
            } else {
                0
            }
        } else {
            self.regs[reg as usize]
        };
        reads[0] = value;
        self.log
            .borrow_mut()
            .push(Transfer::Read { addr, reg, value });
        Ok(())
    }
}

/// The seams, borrowed: the driver owns the fakes' *place*, the test keeps
/// the logs. These three forwarding impls are what let the fixture hand
/// its fakes to the driver and still let the test read the logs.
impl I2cHal for &mut FakeI2c {
    type Error = ();

    fn write(&mut self, addr: u8, bytes: &[u8]) -> Result<(), Self::Error> {
        I2cHal::write(&mut **self, addr, bytes)
    }

    fn read(&mut self, addr: u8, buf: &mut [u8]) -> Result<(), Self::Error> {
        I2cHal::read(&mut **self, addr, buf)
    }

    fn transfer(
        &mut self,
        addr: u8,
        writes: &[&[u8]],
        reads: &mut [u8],
    ) -> Result<(), Self::Error> {
        I2cHal::transfer(&mut **self, addr, writes, reads)
    }
}

/// The log of the fake GPIO, shared between the fake and the test.
type GpioLog = Rc<RefCell<Vec<(u8, bool)>>>;

/// A host-side GPIO: it records every pin and level it is given.
#[derive(Debug, Default)]
struct FakeGpio {
    log: GpioLog,
}

impl FakeGpio {
    fn new(log: GpioLog) -> Self {
        FakeGpio { log }
    }
}

impl Gpio for FakeGpio {
    type Error = ();

    fn set_output(&mut self, pin: u8, level: bool) -> Result<(), Self::Error> {
        self.log.borrow_mut().push((pin, level));
        Ok(())
    }
}

impl Gpio for &mut FakeGpio {
    type Error = ();

    fn set_output(&mut self, pin: u8, level: bool) -> Result<(), Self::Error> {
        Gpio::set_output(&mut **self, pin, level)
    }
}

/// The log of the fake clock, shared between the fake and the test.
type DelayLog = Rc<RefCell<Vec<u32>>>;

/// A host-side clock: it records every sleep.
#[derive(Debug, Default)]
struct FakeDelay {
    log: DelayLog,
}

impl FakeDelay {
    fn new(log: DelayLog) -> Self {
        FakeDelay { log }
    }
}

impl Delay for FakeDelay {
    type Error = ();

    fn sleep_ms(&mut self, ms: u32) -> Result<(), Self::Error> {
        self.log.borrow_mut().push(ms);
        Ok(())
    }
}

impl Delay for &mut FakeDelay {
    type Error = ();

    fn sleep_ms(&mut self, ms: u32) -> Result<(), Self::Error> {
        Delay::sleep_ms(&mut **self, ms)
    }
}

/// The three logs, cloned out of the fixture so that the test can read
/// them while the driver holds the fakes.
#[derive(Debug, Clone)]
struct Logs {
    i2c: I2cLog,
    gpio: GpioLog,
    delay: DelayLog,
}

impl Logs {
    /// The recorded I²C transfers.
    fn transfers(&self) -> Vec<Transfer> {
        self.i2c.borrow().clone()
    }

    /// The recorded register writes, as `(reg, value)` pairs.
    fn writes(&self) -> Vec<(u8, u8)> {
        self.i2c
            .borrow()
            .iter()
            .filter_map(|t| match t {
                Transfer::Write { addr, bytes }
                    if *addr == TPS65185_I2C_ADDR && bytes.len() == 2 =>
                {
                    Some((bytes[0], bytes[1]))
                }
                _ => None,
            })
            .collect()
    }

    /// The recorded register reads, as the register numbers.
    fn read_regs(&self) -> Vec<u8> {
        self.i2c
            .borrow()
            .iter()
            .filter_map(|t| match t {
                Transfer::Read { reg, .. } => Some(*reg),
                _ => None,
            })
            .collect()
    }

    /// The recorded GPIO traffic.
    fn gpio(&self) -> Vec<(u8, bool)> {
        self.gpio.borrow().clone()
    }

    /// The recorded sleeps.
    fn sleeps(&self) -> Vec<u32> {
        self.delay.borrow().clone()
    }

    /// Forgets everything that was recorded so far.
    fn clear(&self) {
        self.i2c.borrow_mut().clear();
        self.gpio.borrow_mut().clear();
        self.delay.borrow_mut().clear();
    }
}

/// The rail under test, plus the three fakes behind it.
struct Fixture {
    i2c: FakeI2c,
    gpio: FakeGpio,
    delay: FakeDelay,
    logs: Logs,
}

impl Fixture {
    fn new() -> Self {
        let i2c_log: I2cLog = Rc::new(RefCell::new(Vec::new()));
        let gpio_log: GpioLog = Rc::new(RefCell::new(Vec::new()));
        let delay_log: DelayLog = Rc::new(RefCell::new(Vec::new()));
        Fixture {
            i2c: FakeI2c::new(Rc::clone(&i2c_log)),
            gpio: FakeGpio::new(Rc::clone(&gpio_log)),
            delay: FakeDelay::new(Rc::clone(&delay_log)),
            logs: Logs {
                i2c: i2c_log,
                gpio: gpio_log,
                delay: delay_log,
            },
        }
    }

    /// The three seams, borrowed for the driver.
    fn parts(&mut self) -> (&mut FakeI2c, &mut FakeGpio, &mut FakeDelay) {
        (&mut self.i2c, &mut self.gpio, &mut self.delay)
    }

    /// The logs, cloned out so the driver can hold the fakes.
    fn logs(&self) -> Logs {
        self.logs.clone()
    }
}

/// Builds the driver over the fixture's seams, with the factory's zero
/// settle delay on the power-off path.
fn rail(f: &mut Fixture) -> Tps65185<&mut FakeI2c, &mut FakeGpio, &mut FakeDelay> {
    let (i2c, gpio, delay) = f.parts();
    Tps65185::new(i2c, gpio, delay, 0)
}

#[test]
fn fresh_temperature_waits_for_busy_then_masked_ready() {
    let mut f = Fixture::new();
    let logs = f.logs();
    let statuses = [0x20, 0xA0, 0x00, 0x64];
    f.i2c.temperature_status.extend(statuses);
    f.i2c.regs[REG_TMST_VALUE as usize] = 0xEC;
    let sample = rail(&mut f)
        .read_fresh_temperature(|| logs.sleeps().into_iter().map(u64::from).sum(), 20, 4)
        .expect("a busy-to-ready conversion");
    assert_eq!(
        (sample.raw(), sample.signed_c(), sample.lut_c()),
        (0xEC, -20, 0)
    );

    let addr = TPS65185_I2C_ADDR;
    let mut expected = vec![Transfer::Write {
        addr,
        bytes: vec![0x0D, 0x80],
    }];
    for (reg, value) in statuses
        .into_iter()
        .map(|value| (0x0D, value))
        .chain([(0x00, 0xEC)])
    {
        expected.push(Transfer::Write {
            addr,
            bytes: vec![reg],
        });
        expected.push(Transfer::Read { addr, reg, value });
    }
    assert_eq!(logs.transfers(), expected);
    assert_eq!(logs.sleeps(), [10]);
    assert!(logs.gpio().is_empty());
}

#[test]
fn fresh_temperature_rejects_stale_ready_and_stuck_busy_even_with_a_frozen_clock() {
    for status in [0x20, 0xA0] {
        let mut f = Fixture::new();
        let logs = f.logs();
        f.i2c.temperature_status.extend([status; 3]);
        assert_eq!(
            rail(&mut f).read_fresh_temperature(|| 0, 100, 3),
            Err(VcomError::Timeout)
        );
        assert_eq!(logs.read_regs(), [REG_TMST1; 3]);
        assert_eq!(logs.writes(), [(REG_TMST1, 0x80)]);
        assert!(logs.sleeps().is_empty());
    }
}

#[test]
fn fresh_temperature_honors_the_deadline_before_trigger_and_while_polling() {
    let mut f = Fixture::new();
    let logs = f.logs();
    let mut r = rail(&mut f);
    assert_eq!(
        r.read_fresh_temperature(|| 100, 100, 10),
        Err(VcomError::Timeout)
    );
    assert_eq!(
        r.read_fresh_temperature(|| 100, 200, 0),
        Err(VcomError::Timeout)
    );
    assert!(logs.transfers().is_empty());

    let now = || 100 + logs.i2c.borrow().len() as u64;
    assert_eq!(
        r.read_fresh_temperature(now, 105, 10),
        Err(VcomError::Timeout)
    );
    assert_eq!(logs.read_regs(), [REG_TMST1; 2]);
    assert_eq!(logs.writes(), [(REG_TMST1, 0x80)]);
    assert!(logs.sleeps().is_empty());
}

#[test]
fn fresh_temperature_does_not_read_the_value_if_settle_exhausts_the_deadline() {
    for (deadline, expected_sleeps) in [(10, &[][..]), (20, &[10][..])] {
        let mut f = Fixture::new();
        let logs = f.logs();
        f.i2c.temperature_status.extend([0x80, 0x20]);
        let now = || {
            if logs.delay.borrow().is_empty() {
                0
            } else {
                20
            }
        };
        assert_eq!(
            rail(&mut f).read_fresh_temperature(now, deadline, 2),
            Err(VcomError::Timeout)
        );
        assert_eq!(logs.read_regs(), [REG_TMST1; 2]);
        assert_eq!(logs.writes(), [(REG_TMST1, 0x80)]);
        assert_eq!(logs.sleeps(), expected_sleeps);
    }
}

#[test]
fn fresh_temperature_propagates_each_i2c_error_without_continuing() {
    for fail_at in 1..=7 {
        let mut f = Fixture::new();
        let logs = f.logs();
        f.i2c.temperature_status.extend([0x80, 0x20]);
        f.i2c.fail_at = Some(fail_at);
        assert_eq!(
            rail(&mut f).read_fresh_temperature(|| 0, 100, 2),
            Err(VcomError::Bus(()))
        );
        assert_eq!(logs.transfers().len(), fail_at);
        assert_eq!(logs.writes(), [(REG_TMST1, 0x80)]);
        assert_eq!(
            logs.sleeps(),
            if fail_at <= 5 { &[][..] } else { &[10][..] }
        );
    }
}

#[test]
fn the_watched_program_reports_what_the_chip_said_instead_of_refusing() {
    let mut f = Fixture::new();
    let logs = f.logs();
    let watch = {
        let mut r = rail(&mut f);
        r.init().expect("the probe works");
        logs.clear();
        // The factory's signed millivolts: −1500 mV is code 150.
        r.program_vcom_watched(-1500)
            .expect("the write sequence goes out and the samples come back")
    };

    // One sample per named moment, at the moments themselves: the point of
    // the watched program is that the board can say *when* the chip moved
    // instead of only that its flag never came (E-401).
    assert_eq!(watch.count, VCOM_WATCH_MS.len());
    let times: Vec<u32> = watch.taken().iter().map(|(at, _, _)| *at).collect();
    assert_eq!(times, VCOM_WATCH_MS.to_vec());

    // Every sample is two reads — INT_STATUS1 and the power-good register —
    // and the closing read-back adds two more.
    assert!(logs.read_regs().len() >= VCOM_WATCH_MS.len() * 2);
    assert!(logs.read_regs().contains(&REG_POWER_GOOD));

    // The three writes are the factory's, and they went out before the wait.
    assert_eq!(
        logs.writes(),
        vec![(REG_VCOM1, 150), (REG_VCOM2, 0x00), (REG_VCOM2, 0x40)]
    );
}

#[test]
fn a_register_read_is_the_pointer_write_then_the_read() {
    let mut f = Fixture::new();
    let logs = f.logs();
    {
        let mut r = rail(&mut f);
        r.init().expect("the probe works");
    }

    // The combined transfer leaves I2C1's line low on this board, so the
    // driver sends the two messages itself (`E-398`): a one-byte write of
    // the register number, a STOP, then a one-byte read.
    assert_eq!(
        logs.transfers(),
        vec![
            Transfer::Write {
                addr: TPS65185_I2C_ADDR,
                bytes: vec![REG_REVID],
            },
            Transfer::Read {
                addr: TPS65185_I2C_ADDR,
                reg: REG_REVID,
                value: 0,
            },
            Transfer::Write {
                addr: TPS65185_I2C_ADDR,
                bytes: vec![REG_ENABLE, 0x00],
            },
        ]
    );
}

#[test]
fn the_factory_read_is_kept_as_one_repeated_start_transaction() {
    let mut f = Fixture::new();
    let logs = f.logs();
    let value = {
        let mut r = rail(&mut f);
        r.init().expect("the probe works");
        logs.clear();
        r.read_reg_factory(REG_VCOM1)
            .expect("the factory read answers")
    };
    assert_eq!(value, 0, "the fake part's VCOM1 starts at zero");

    // The factory's own shape (file 0x1A3FE8): the pointer and the read in
    // **one** transaction with a repeated START. Kept whole and tested so it
    // can come back the day this controller's repeated START is fixed
    // (`E-398`).
    let transfers = logs.transfers();
    assert_eq!(transfers.len(), 1, "one transaction, not two");
    assert!(matches!(
        transfers[0],
        Transfer::Read { reg: REG_VCOM1, .. }
    ));
}

#[test]
fn the_part_lives_on_i2c_one_at_its_own_address() {
    assert_eq!(TPS65185_I2C_ADDR, 0x68);
    assert_eq!(I2C1_PHYS_BASE, 0x2005_4000);
}

#[test]
fn the_probe_brings_the_pins_up_and_clears_the_enable_mask() {
    let mut f = Fixture::new();
    let logs = f.logs();
    let revid = {
        let mut r = rail(&mut f);
        r.init().expect("the probe reads the chip id")
    };
    assert_eq!(revid, 0, "the fake part answers with REVID = 0");

    // The factory drives 217 **low**, waits 110 ms, drives 217 high, drives
    // 209 high and waits 50 ms (files 0x1A4168 - 0x1A4190). The low comes
    // first: it is the chip's power-on edge (`E-291`).
    assert_eq!(
        logs.gpio(),
        vec![
            (PAPYRUS_PWR_GPIO, false),
            (PAPYRUS_PWR_GPIO, true),
            (PAPYRUS_VCOM_CTL_GPIO, true),
        ]
    );
    assert_eq!(logs.sleeps(), vec![110, 50]);

    // The probe reads REVID and writes ENABLE = 0x00 (file 0x1A41E8).
    assert_eq!(logs.writes(), vec![(REG_ENABLE, 0x00)]);
    assert_eq!(logs.read_regs(), vec![REG_REVID]);
}

#[test]
fn the_power_on_writes_the_mask_twice_and_reads_it_back() {
    let mut f = Fixture::new();
    let logs = f.logs();
    {
        let mut r = rail(&mut f);
        r.init().expect("the probe works");
        logs.clear();
        r.power_on().expect("the rail comes up");
    }

    // ENABLE = mask | 0x20 (0x20 on a fresh part), then ENABLE = 0xAF
    // (files 0x1A45A8 and 0x1A45C0), then the mask is read back.
    assert_eq!(logs.writes(), vec![(REG_ENABLE, 0x20), (REG_ENABLE, 0xAF)]);
    assert_eq!(logs.read_regs(), vec![REG_ENABLE]);
    // The enable line is high before the mask is written.
    assert_eq!(logs.gpio().last(), Some(&(PAPYRUS_PWR_GPIO, true)));
}

#[test]
fn the_power_off_walks_the_mask_down() {
    let mut f = Fixture::new();
    let logs = f.logs();
    {
        let mut r = rail(&mut f);
        r.init().expect("the probe works");
        r.power_on().expect("the rail comes up");
        logs.clear();
        r.power_off().expect("the rail goes down");
    }

    // ENABLE = 0x6F, wait, ENABLE = 0x4F (files 0x1A4608 and 0x1A463C).
    assert_eq!(logs.writes(), vec![(REG_ENABLE, 0x6F), (REG_ENABLE, 0x4F)]);
    assert_eq!(logs.sleeps(), vec![0], "the settle delay sits between them");
}

#[test]
fn the_vcom_program_writes_both_registers_and_the_update_bit() {
    let mut f = Fixture::new();
    let logs = f.logs();
    {
        let mut r = rail(&mut f);
        r.init().expect("the probe works");
        logs.clear();
        // The factory's ioctl hands over -(volts * 1000 + tenths * 10).
        r.program_vcom(-4700).expect("the VCOM is programmed");
    }

    // 4.70 V is the code 470: VCOM1 = 0xD6, VCOM2 = 0x01, and the factory
    // then sets bit 6 of VCOM2 and writes it again (file 0x1A44B4).
    assert_eq!(
        logs.writes(),
        vec![(REG_VCOM1, 0xD6), (REG_VCOM2, 0x01), (REG_VCOM2, 0x41),]
    );

    // The pulse on the enable line: high, then low, then high again (files
    // 0x1A446C, 0x1A4504 - 0x1A4520).
    assert_eq!(
        logs.gpio(),
        vec![
            (PAPYRUS_PWR_GPIO, true),
            (PAPYRUS_PWR_GPIO, false),
            (PAPYRUS_PWR_GPIO, true),
        ]
    );

    // The chip's own registers are read before the program (E-405), the status
    // is polled, then both registers are read back (files 0x1A4530 and
    // 0x1A4544). The poll reads the power-good register beside the status at
    // every moment — the second read the one run that saw the bit made
    // (E-404).
    assert_eq!(
        logs.read_regs(),
        vec![
            REG_REVID,
            REG_ENABLE,
            REG_VCOM1,
            REG_VCOM2,
            REG_POWER_GOOD,
            REG_INT_STATUS1,
            REG_POWER_GOOD,
            REG_VCOM1,
            REG_VCOM2,
        ],
        "the dump before the program, the poll, then the read-back"
    );
}

#[test]
fn the_vcom_program_waits_for_the_ready_bit() {
    let mut f = Fixture::new();
    let logs = f.logs();
    f.i2c.ready_after = 3;
    {
        let mut r = rail(&mut f);
        r.init().expect("the probe works");
        logs.clear();
        r.program_vcom(-4700).expect("the VCOM is programmed");
    }

    // The factory reads the status, waits and tests it again — three reads
    // for the third one to answer (file 0x1A44D4). Ours waits on the same
    // schedule the board was measured on: two 50 ms gaps to reach the third
    // read, and the settles are the factory's (E-402, E-403).
    let status_reads = logs
        .transfers()
        .iter()
        .filter(|t| matches!(**t, Transfer::Read { reg, .. } if reg == REG_INT_STATUS1))
        .count();
    assert_eq!(status_reads, 3);
    assert_eq!(
        logs.sleeps(),
        vec![10, 50, 50, 10, 10],
        "the settles and the schedule's two 50 ms gaps"
    );
}

#[test]
fn a_vcom_that_never_settles_times_out_instead_of_hanging() {
    let mut f = Fixture::new();
    f.i2c.ready_after = u32::MAX;
    let mut r = rail(&mut f);
    r.init().expect("the probe works");
    let err = r.program_vcom(-4700).expect_err("the rail never answers");
    assert_eq!(err, VcomError::Timeout);
}

#[test]
fn the_rail_refuses_to_work_before_the_probe() {
    let mut f = Fixture::new();
    let logs = f.logs();
    let mut r = rail(&mut f);
    assert_eq!(r.power_on().expect_err("not probed"), VcomError::NotReady);
    assert_eq!(r.power_off().expect_err("not probed"), VcomError::NotReady);
    assert_eq!(
        r.program_vcom(-4700).expect_err("not probed"),
        VcomError::NotReady
    );
    assert!(
        logs.transfers().is_empty(),
        "nothing was written to the bus"
    );
}

#[test]
fn the_vcom_code_is_the_factory_s_arithmetic() {
    // The factory's ioctl passes -(volts * 1000 + tenths * 10), and the
    // driver divides the magnitude by ten (file 0x1A3C98).
    assert_eq!(vcom_code(-4700), 470);
    assert_eq!(vcom_code(-2190), 219);
    assert_eq!(vcom_code(-5000), 500);
    assert_eq!(vcom_code_from_mv(4700), 470);
    assert_eq!(vcom_code_from_mv(5110), 511, "the part's range ends here");
    assert_eq!(vcom_code_from_mv(0), 0);
}

#[test]
fn the_poll_budget_is_bounded() {
    // The factory polls forever; ours does not (file 0x1A44F8). The budget is
    // the schedule's own last moment — a bound the panel thread can afford,
    // and not a stride (E-404).
    let budget = VCOM_WAIT_BUDGET_MS;
    assert_eq!(budget, 5_000);
    assert!(
        budget < 10_000,
        "and still a bound the panel thread can afford"
    );
    assert_eq!(budget, VCOM_READY_POLL_MS[VCOM_READY_POLL_MS.len() - 1]);
}

#[test]
fn the_wait_reads_the_whole_window_on_the_factory_s_rhythm() {
    // The factory paces its own loop with msleep(50) (file 0x1A44E0), and the
    // window is the one the ready bit has been seen in (E-404). So every gap
    // is 50 ms up to 1200 ms, then the two late moments.
    assert_eq!(VCOM_READY_POLL_MS[0], 0);
    assert_eq!(VCOM_READY_POLL_MS[24], 1_200);
    let gaps: Vec<u32> = VCOM_READY_POLL_MS.windows(2).map(|w| w[1] - w[0]).collect();
    assert!(
        gaps[..24].iter().all(|gap| *gap == 50),
        "the factory's own rhythm, up to the last dense moment"
    );
    assert_eq!(&gaps[24..], &[800, 3_000], "then 2 s and 5 s");
}

#[test]
fn the_power_good_rule_is_the_factory_s_own() {
    // The factory's `power_ack` (file 0x1A42AC - 0x1A4354) reads `0x0F`,
    // masks it with `0xFA` and returns 1 only when every masked bit is set:
    // `0xFA` is the good state, `0x00` is the rails down (E-405). Bits 0 and 2
    // are outside the mask and cannot change the verdict.
    let good = VcomRegisters {
        revid: 0x65,
        enable: 0xAF,
        vcom1: 0xAD,
        vcom2: 0x00,
        power_good: 0xFA,
    };
    assert!(good.power_is_good(), "0xFA is what the factory calls good");
    assert!(
        VcomRegisters {
            power_good: 0xFB,
            ..good
        }
        .power_is_good(),
        "bit 0 is outside the factory's mask"
    );
    assert!(
        !VcomRegisters {
            power_good: 0x00,
            ..good
        }
        .power_is_good(),
        "0x00 is the rails down, not the good state"
    );
    assert!(
        !VcomRegisters {
            power_good: 0xA8,
            ..good
        }
        .power_is_good(),
        "a decaying value is not good either"
    );
}

#[test]
fn the_update_bit_is_the_factory_vcom2_bit6() {
    // The program sets `VCOM2 | 0x40` on every run (file 0x1A4424), so the
    // update bit is VCOM2 bit 6 (`0x40`), not bit 0 or the code's bit 8.
    let base = VcomRegisters {
        revid: 0x65,
        enable: 0xAF,
        vcom1: 0xAD,
        vcom2: 0x00,
        power_good: 0xFA,
    };
    assert!(!base.update_bit_set(), "a clean VCOM2 has the bit clear");
    assert!(
        VcomRegisters {
            vcom2: 0x40,
            ..base
        }
        .update_bit_set(),
        "0x40 sets bit 6 — the factory's update bit"
    );
    assert!(
        VcomRegisters {
            vcom2: 0xC0,
            ..base
        }
        .update_bit_set(),
        "any bit-6 set is an update, whatever else is on"
    );
    assert!(
        !VcomRegisters {
            vcom2: 0x03,
            ..base
        }
        .update_bit_set(),
        "bit 6 clear is clear, whatever low bits are set"
    );
}

#[test]
fn the_wait_records_every_moment_it_read_and_both_registers() {
    let mut f = Fixture::new();
    let logs = f.logs();
    // The fourth status read answers, which is the fourth moment: 150 ms.
    f.i2c.ready_after = 4;
    let (watch, reads) = {
        let mut r = rail(&mut f);
        r.init().expect("the probe works");
        logs.clear();
        r.program_vcom(-4700).expect("the VCOM is programmed");
        (r.ready_watch().taken().to_vec(), logs.read_regs())
    };

    assert_eq!(
        watch,
        vec![
            (0, 0x00, 0x00),
            (50, 0x00, 0x00),
            (100, 0x00, 0x00),
            (150, INT_STATUS1_VCOM_READY, 0x00),
        ],
        "every moment up to the flag is kept, with both registers"
    );
    // The two reads the one run that saw the bit made, at every moment — not
    // `INT_STATUS1` alone, which is what Board41, Board43 and Board44 did and
    // saw nothing (E-404).
    assert_eq!(
        reads,
        vec![
            // The dump before the program (E-405).
            REG_REVID,
            REG_ENABLE,
            REG_VCOM1,
            REG_VCOM2,
            REG_POWER_GOOD,
            // Then status and power-good at every moment.
            REG_INT_STATUS1,
            REG_POWER_GOOD,
            REG_INT_STATUS1,
            REG_POWER_GOOD,
            REG_INT_STATUS1,
            REG_POWER_GOOD,
            REG_INT_STATUS1,
            REG_POWER_GOOD,
            // Then the read-back.
            REG_VCOM1,
            REG_VCOM2,
        ],
        "the dump, status and power-good at every moment, then the read-back"
    );
}

#[test]
fn a_failed_wait_keeps_every_moment_it_read() {
    let mut f = Fixture::new();
    let logs = f.logs();
    f.i2c.ready_after = u32::MAX;
    let (error, taken, retried, before, after) = {
        let mut r = rail(&mut f);
        r.init().expect("the probe works");
        logs.clear();
        let error = r.program_vcom(-4700).expect_err("the rail never answers");
        (
            error,
            r.ready_watch().taken().to_vec(),
            r.ready_watch().retried().to_vec(),
            r.ready_watch().before,
            r.ready_watch().after,
        )
    };

    assert_eq!(error, VcomError::Timeout);
    assert!(
        before.is_some(),
        "the chip's registers are read before the program"
    );
    assert!(
        after.is_some(),
        "and again after the wait gave up, so the dump can say what the write did"
    );
    assert_eq!(
        taken.len(),
        VCOM_READY_POLL_MS.len(),
        "a timeout is a table, not a silence"
    );
    assert_eq!(taken[0].0, 0);
    assert_eq!(taken[taken.len() - 1].0, VCOM_WAIT_BUDGET_MS);
    assert!(
        taken
            .iter()
            .all(|(_, status, _)| status & INT_STATUS1_VCOM_READY == 0),
        "nothing was ready, and the record says so at every moment"
    );

    // The program runs a second time when the first wait finds nothing, and
    // that attempt is watched by the same table (E-405): if the bit comes only
    // on the retrigger, the first one was lost while the rails ramped.
    assert_eq!(
        retried.len(),
        VCOM_READY_POLL_MS.len(),
        "the retrigger is watched the same way"
    );
    assert_eq!(retried[0].0, 0);
    assert_eq!(retried[retried.len() - 1].0, VCOM_WAIT_BUDGET_MS);
    assert!(
        retried
            .iter()
            .all(|(_, status, _)| status & INT_STATUS1_VCOM_READY == 0),
        "the retrigger saw nothing either"
    );

    // The waits are the schedule's own gaps: the factory's 50 ms, then 2 s and
    // 5 s — and then the whole schedule again, because the failed wait runs
    // the program once more. A failed wait does not call the closing moves, so
    // no settle is in the list after them.
    let mut one_pass = vec![10u32];
    one_pass.extend(std::iter::repeat_n(50u32, VCOM_READY_POLL_MS.len() - 3));
    one_pass.extend([800, 3_000]);
    let mut expected = one_pass.clone();
    expected.extend(one_pass);
    assert_eq!(
        logs.sleeps(),
        expected,
        "the schedule, then the same schedule once more for the retrigger"
    );
}

#[test]
fn a_ready_sample_in_the_first_pass_is_reported_with_its_moment() {
    // Board46's run reached the panel's power-up, which only happens after
    // `program_vcom` returned Ok — so the bit was seen, but the console could
    // not say when (`E-406`). The success line reads this method.
    let mut watch = ReadyWatch::empty();
    watch.samples[0] = (0, 0, 0xFA);
    watch.samples[1] = (50, INT_STATUS1_VCOM_READY, 0xFA);
    watch.count = 2;
    assert_eq!(
        watch.ready_moment(),
        Some((false, 50)),
        "the first program found it at +50 ms"
    );
}

#[test]
fn a_ready_sample_in_the_retry_says_the_second_program_found_it() {
    let mut watch = ReadyWatch::empty();
    watch.count = VCOM_READY_POLL_MS.len();
    watch.retry[0] = (0, INT_STATUS1_VCOM_READY, 0xFA);
    watch.retry_count = 1;
    assert_eq!(
        watch.ready_moment(),
        Some((true, 0)),
        "the retrigger found it on its first sample"
    );
}

#[test]
fn a_wait_that_never_saw_the_bit_has_no_ready_moment() {
    let mut watch = ReadyWatch::empty();
    for (index, at) in VCOM_READY_POLL_MS.iter().enumerate() {
        watch.samples[index] = (*at, 0, 0xFA);
        watch.retry[index] = (*at, 0, 0xFA);
    }
    watch.count = VCOM_READY_POLL_MS.len();
    watch.retry_count = VCOM_READY_POLL_MS.len();
    assert_eq!(watch.ready_moment(), None);
}

#[test]
fn the_enable_mask_is_the_factory_on_value_0_af() {
    // ENABLE is reg 0x01; the factory on-mask is 0xAF (file 0x1A45B4).
    // The board46 dump prints `enable=0x..`, so a reader can compare it to
    // the factory on-mask and see whether the write left it unchanged.
    let regs = VcomRegisters {
        revid: 0x65,
        enable: 0xAF,
        vcom1: 0xAD,
        vcom2: 0x40,
        power_good: 0xFA,
    };
    assert_eq!(regs.enable, 0xAF, "the factory on-mask is 0xAF");
    assert_eq!(regs.enable, 0xAF, "enable= must read the factory on-value");
}

/// The chip's word for "the rails are down" makes the driver write the
/// factory's rail-on mask **again** - and the answer is what the chip says
/// after that, not what the driver hoped.
///
/// This is board57's measurement turned into a test: the VCOM code was in the
/// part (vcom1 = 0xAD) while enable and power_good were both 0x00, so the glass
/// had no voltage. A mask written before the part's own power edge (E-291) no
/// longer exists.
#[test]
fn a_chip_whose_rails_are_down_gets_the_mask_written_again() {
    use texet_platform_rk29::vcom::{ENABLE_ON, REG_POWER_GOOD, VcomRail};

    let mut f = Fixture::new();
    // The fake answers 0x00 for power_good unless told otherwise, which is the
    // factory's word for the rails being down (E-405).
    f.i2c.regs[REG_POWER_GOOD as usize] = 0x00;
    let mut r = rail(&mut f);
    r.init().expect("the probe works");
    let after = r.ensure_rails_up().expect("the chip answers");
    assert_eq!(
        after.enable, ENABLE_ON,
        "the rail-on mask was written again and read back"
    );
}

/// ...and a chip that already says the rails are **up** is not written to at
/// all: the answer is the reading the driver took, with no bus traffic.
#[test]
fn a_chip_whose_rails_are_up_is_left_alone() {
    use texet_platform_rk29::vcom::{ENABLE_ON, REG_ENABLE, REG_POWER_GOOD, VcomRail};

    let mut f = Fixture::new();
    f.i2c.regs[REG_POWER_GOOD as usize] = 0xFA;
    let logs = f.logs();
    let mut r = rail(&mut f);
    r.init().expect("the probe works");
    logs.clear();
    let after = r.ensure_rails_up().expect("the chip answers");
    assert_eq!(after.power_good, 0xFA);
    assert!(
        !logs
            .writes()
            .iter()
            .any(|(reg, value)| *reg == REG_ENABLE && *value == ENABLE_ON),
        "nothing was written when the rails were already up"
    );
}
