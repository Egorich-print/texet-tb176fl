//! The HYM8563 real-time clock: the board's own part, on I2C bus 0.
//!
//! The factory kernel registers rtc_hym8563 at address 0x51 (E-169), and the
//! live bus map shows it as i2c-0 -> 0-0051 (E-184). The register map is the
//! part's public datasheet: control registers at 0x00/0x01, then seven BCD
//! bytes at 0x02..0x08 — seconds, minutes, hours, day, weekday, month,
//! year. Bit 7 of the seconds register is VL: the clock's own "values are
//! not valid" flag.
//!
//! This is a host driver: it speaks through a small register-bus seam and
//! does not touch MMIO. The century bit in the month register is ignored,
//! as the public driver does: the year byte is 0..=99 and means 2000..=2099.

/// The controller's 7-bit I2C address on bus 0.
pub const HYM8563_ADDR: u8 = 0x51;

/// Control register 1.
pub const REG_CONTROL1: u8 = 0x00;
/// Control register 2.
pub const REG_CONTROL2: u8 = 0x01;
/// Seconds, BCD; bit 7 is VL.
pub const REG_SECONDS: u8 = 0x02;
/// Minutes, BCD.
pub const REG_MINUTES: u8 = 0x03;
/// Hours, BCD.
pub const REG_HOURS: u8 = 0x04;
/// Day of the month, BCD.
pub const REG_DAY: u8 = 0x05;
/// Day of the week, BCD (0 = Sunday).
pub const REG_WEEKDAY: u8 = 0x06;
/// Month, BCD; bit 7 is the century bit (ignored here).
pub const REG_MONTH: u8 = 0x07;
/// Year, BCD, 0..=99 meaning 2000..=2099.
pub const REG_YEAR: u8 = 0x08;

/// The VL flag: the clock says its values are not valid.
pub const SECONDS_VL: u8 = 0x80;

/// The block the driver reads and writes: seven BCD bytes.
pub const TIME_BLOCK_LEN: usize = 7;

/// A calendar time, in the part's own range.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DateTime {
    /// 2000..=2099.
    pub year: u16,
    /// 1..=12.
    pub month: u8,
    /// 1..=31, checked against the month.
    pub day: u8,
    /// 0 = Sunday .. 6 = Saturday.
    pub weekday: u8,
    /// 0..=23.
    pub hour: u8,
    /// 0..=59.
    pub minute: u8,
    /// 0..=59.
    pub second: u8,
}

impl DateTime {
    /// Whether every field is in range, including the day of the month.
    pub fn is_valid(&self) -> bool {
        (2000..=2099).contains(&self.year)
            && (1..=12).contains(&self.month)
            && self.day >= 1
            && self.day <= days_in_month(self.year, self.month)
            && self.weekday <= 6
            && self.hour <= 23
            && self.minute <= 59
            && self.second <= 59
    }
}

/// The days in a month, leap years included.
pub fn days_in_month(year: u16, month: u8) -> u8 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400)) => {
            29
        }
        2 => 28,
        _ => 0,
    }
}

/// What can go wrong reading the clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RtcError<E> {
    /// The bus refused the transfer.
    Bus(E),
    /// The clock's VL flag is set; its values are not valid.
    ClockInvalid,
    /// A field was out of range (on read: a malformed BCD byte; on write:
    /// the caller's date).
    InvalidDate,
}

/// The register bus the part needs: a block read and a block write, both
/// starting at a register number.
pub trait RtcBus {
    /// What can go wrong on the bus.
    type Error;

    /// Reads len bytes starting at reg into buf.
    fn read_registers(&mut self, addr: u8, reg: u8, buf: &mut [u8]) -> Result<(), Self::Error>;

    /// Writes bytes starting at reg.
    fn write_registers(&mut self, addr: u8, reg: u8, bytes: &[u8]) -> Result<(), Self::Error>;
}

/// The HYM8563 driver.
#[derive(Debug)]
pub struct Rtc<B> {
    bus: B,
}

impl<B: RtcBus> Rtc<B> {
    /// Wraps a register bus.
    pub fn new(bus: B) -> Self {
        Rtc { bus }
    }

    /// The seam underneath.
    pub fn bus(&self) -> &B {
        &self.bus
    }

    /// Reads the clock.
    pub fn read(&mut self) -> Result<DateTime, RtcError<B::Error>> {
        let mut buf = [0u8; TIME_BLOCK_LEN];
        self.bus
            .read_registers(HYM8563_ADDR, REG_SECONDS, &mut buf)
            .map_err(RtcError::Bus)?;
        if buf[0] & SECONDS_VL != 0 {
            return Err(RtcError::ClockInvalid);
        }
        let second = from_bcd(buf[0] & 0x7F).ok_or(RtcError::InvalidDate)?;
        let minute = from_bcd(buf[1] & 0x7F).ok_or(RtcError::InvalidDate)?;
        let hour = from_bcd(buf[2] & 0x3F).ok_or(RtcError::InvalidDate)?;
        let day = from_bcd(buf[3] & 0x3F).ok_or(RtcError::InvalidDate)?;
        let weekday = from_bcd(buf[4] & 0x07).ok_or(RtcError::InvalidDate)?;
        let month = from_bcd(buf[5] & 0x1F).ok_or(RtcError::InvalidDate)?;
        let year = 2000 + u16::from(from_bcd(buf[6]).ok_or(RtcError::InvalidDate)?);
        let time = DateTime {
            year,
            month,
            day,
            weekday,
            hour,
            minute,
            second,
        };
        if time.is_valid() {
            Ok(time)
        } else {
            Err(RtcError::InvalidDate)
        }
    }

    /// Sets the clock.
    ///
    /// The control registers are not touched: the part keeps running, and a
    /// caller that wants to stop it owns that decision.
    pub fn write(&mut self, time: &DateTime) -> Result<(), RtcError<B::Error>> {
        if !time.is_valid() {
            return Err(RtcError::InvalidDate);
        }
        let buf = [
            to_bcd(time.second),
            to_bcd(time.minute),
            to_bcd(time.hour),
            to_bcd(time.day),
            to_bcd(time.weekday),
            to_bcd(time.month),
            to_bcd((time.year - 2000) as u8),
        ];
        self.bus
            .write_registers(HYM8563_ADDR, REG_SECONDS, &buf)
            .map_err(RtcError::Bus)
    }
}

/// Binary to BCD, for a value below 100.
fn to_bcd(value: u8) -> u8 {
    ((value / 10) << 4) | (value % 10)
}

/// BCD to binary; None when either nibble is above 9.
fn from_bcd(value: u8) -> Option<u8> {
    let high = value >> 4;
    let low = value & 0x0F;
    if high > 9 || low > 9 {
        return None;
    }
    Some(high * 10 + low)
}

#[cfg(test)]
mod tests {
    extern crate alloc;
    use super::*;
    use alloc::vec;
    use alloc::vec::Vec;

    #[derive(Debug, Default)]
    struct FakeBus {
        regs: [u8; 9],
        writes: Vec<(u8, Vec<u8>)>,
    }

    impl RtcBus for FakeBus {
        type Error = ();
        fn read_registers(&mut self, addr: u8, reg: u8, buf: &mut [u8]) -> Result<(), ()> {
            assert_eq!(addr, HYM8563_ADDR);
            let start = usize::from(reg);
            buf.copy_from_slice(&self.regs[start..start + buf.len()]);
            Ok(())
        }
        fn write_registers(&mut self, addr: u8, reg: u8, bytes: &[u8]) -> Result<(), ()> {
            assert_eq!(addr, HYM8563_ADDR);
            self.writes.push((reg, bytes.to_vec()));
            Ok(())
        }
    }

    fn time() -> DateTime {
        DateTime {
            year: 2025,
            month: 12,
            day: 31,
            weekday: 3,
            hour: 23,
            minute: 59,
            second: 45,
        }
    }

    #[test]
    fn a_known_block_decodes_to_its_time() {
        let mut bus = FakeBus::default();
        bus.regs[2..9].copy_from_slice(&[0x45, 0x59, 0x23, 0x31, 0x03, 0x12, 0x25]);
        let mut rtc = Rtc::new(bus);
        assert_eq!(rtc.read(), Ok(time()));
    }

    #[test]
    fn the_vl_flag_is_not_a_time() {
        let mut bus = FakeBus::default();
        bus.regs[2] = 0x80 | 0x45;
        let mut rtc = Rtc::new(bus);
        assert_eq!(rtc.read(), Err(RtcError::ClockInvalid));
    }

    #[test]
    fn a_malformed_bcd_byte_is_refused() {
        let mut bus = FakeBus::default();
        bus.regs[2] = 0x6A;
        let mut rtc = Rtc::new(bus);
        assert_eq!(rtc.read(), Err(RtcError::InvalidDate));
    }

    #[test]
    fn writing_encodes_the_seven_bcd_bytes() {
        let mut rtc = Rtc::new(FakeBus::default());
        rtc.write(&time()).expect("the time is valid");
        let (reg, bytes) = &rtc.bus().writes[0];
        assert_eq!(*reg, REG_SECONDS);
        assert_eq!(bytes, &vec![0x45, 0x59, 0x23, 0x31, 0x03, 0x12, 0x25]);
    }

    #[test]
    fn an_impossible_date_is_refused_before_the_bus() {
        let mut rtc = Rtc::new(FakeBus::default());
        let mut bad = time();
        bad.day = 32;
        assert_eq!(rtc.write(&bad), Err(RtcError::InvalidDate));
        assert!(rtc.bus().writes.is_empty());
        bad = time();
        bad.year = 2100;
        assert_eq!(rtc.write(&bad), Err(RtcError::InvalidDate));
        bad = time();
        bad.hour = 24;
        assert_eq!(rtc.write(&bad), Err(RtcError::InvalidDate));
    }

    #[test]
    fn february_follows_the_leap_rule() {
        assert_eq!(days_in_month(2024, 2), 29);
        assert_eq!(days_in_month(2025, 2), 28);
        assert_eq!(days_in_month(1900, 2), 28);
        assert_eq!(days_in_month(2000, 2), 29);
        assert_eq!(days_in_month(2025, 4), 30);
        assert_eq!(days_in_month(2025, 12), 31);
    }

    #[test]
    fn the_month_s_century_bit_is_ignored() {
        let mut bus = FakeBus::default();
        bus.regs[2..9].copy_from_slice(&[0x00, 0x00, 0x00, 0x01, 0x00, 0x80 | 0x01, 0x25]);
        let mut rtc = Rtc::new(bus);
        let read = rtc.read().expect("the clock is valid");
        assert_eq!(read.year, 2025);
        assert_eq!(read.month, 1);
    }
}
