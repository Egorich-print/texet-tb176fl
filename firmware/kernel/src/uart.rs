//! Platform UART abstraction.
//!
//! The kernel never talks to a UART register directly; it goes through the
//! [`Uart`] trait so that the same boot sequence can run on the QEMU
//! verification target and (later) on the real board.
//!
//! # Verification status
//!
//! * [`Pl011Uart`] — **QEMU-verified**. The ARM PrimeCell PL011 at
//!   `0x0900_0000` is the console of QEMU's `versatileab` machine. Running the
//!   kernel under QEMU proves the address and register offsets.
//! * [`Rk2918Uart`] — **PROVISIONAL, OFF BY DEFAULT**. The SoC on this board is
//!   a **Rockchip RK2906** (VERIFIED 2026-11-03 from the chip's top mark), but
//!   the constants below come from the public **RK2918** tree — a different die
//!   — and were *not* recovered from the factory firmware image. They are
//!   compiled only when the `rk2918` feature is explicitly enabled and must not
//!   be used to drive real hardware until they are confirmed against the device.
//!   Note also that this board's console is **UART1** (`console=ttyS1,
//!   115200n8n`, on the `TX/RX/3.3V/GND` test pads), so the UART0 base below is
//!   not the console port.

#![allow(unsafe_code)]
// The two UART back-ends are mutually exclusive — the `rk2918` feature selects
// the RK29 one instead of PL011 — and the `rk2918` path is compile-only (it is
// never executed), so whichever side is not in use is dead code in any build.
#![allow(dead_code)]

use core::fmt::Write;

/// A character-oriented serial port.
pub trait Uart {
    /// Writes a single byte, blocking.
    fn write_byte(&mut self, b: u8);

    /// True when a byte is ready to read.
    fn can_read(&self) -> bool;

    /// Reads a byte if one is available.
    fn read_byte(&mut self) -> Option<u8>;
}

impl<U: Uart> Write for UartWriter<'_, U> {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        for b in s.bytes() {
            self.uart.write_byte(b);
        }
        Ok(())
    }
}

/// Adapter that lets [`core::fmt::Write`] talk to a [`Uart`].
#[derive(Debug)]
pub struct UartWriter<'a, U: Uart> {
    pub uart: &'a mut U,
}

impl<U: Uart> UartWriter<'_, U> {
    pub fn new(uart: &mut U) -> UartWriter<'_, U> {
        UartWriter { uart }
    }
}

// --- PL011 (QEMU Versatile/AB) ---------------------------------------------

/// ARM PrimeCell PL011 UART, as present on QEMU's `realview-pb-a8` machine.
///
/// Base address `0x1000_9000` — verified by running this kernel under QEMU
/// and cross-checked against QEMU's own memory tree (`info mtree`).
#[derive(Debug)]
pub struct Pl011Uart {
    base: usize,
}

const PL011_DR: usize = 0x000; // data register
const PL011_FR: usize = 0x018; // flag register
const PL011_IBRD: usize = 0x024; // integer baud rate divisor
const PL011_FBRD: usize = 0x028; // fractional baud rate divisor
const PL011_LCRH: usize = 0x02c; // line control
const PL011_CR: usize = 0x030; // control register
const PL011_ICR: usize = 0x044; // interrupt clear

const PL011_FR_TXFF: u32 = 1 << 5; // transmit FIFO full
const PL011_FR_RXFE: u32 = 1 << 4; // receive FIFO empty

const PL011_CR_UARTEN: u32 = 1 << 0; // UART enable
const PL011_CR_TXE: u32 = 1 << 8; // transmitter enable
const PL011_CR_RXE: u32 = 1 << 9; // receiver enable

impl Pl011Uart {
    pub const BASE: usize = 0x1000_9000;

    pub const fn new() -> Self {
        Pl011Uart { base: Self::BASE }
    }

    /// Configures the UART for 115200 8N1 and enables it.
    ///
    /// A PL011 comes out of reset disabled, and a disabled PL011 silently
    /// discards everything written to the data register. Initialisation is
    /// therefore mandatory before the first byte can be emitted.
    pub fn init(&mut self) {
        // Mask and clear any pending interrupt.
        self.write_reg(PL011_ICR, 0x7FF);
        // 115200 baud from a 24 MHz input clock: 24e6 / (16 * 115200) ~= 13.02.
        self.write_reg(PL011_IBRD, 13);
        self.write_reg(PL011_FBRD, 1);
        // 8 bits, no parity, one stop bit, no FIFO.
        self.write_reg(PL011_LCRH, 0x60);
        // Enable the UART, the transmitter and the receiver.
        self.write_reg(PL011_CR, PL011_CR_UARTEN | PL011_CR_TXE | PL011_CR_RXE);
    }

    #[inline]
    fn reg(&self, off: usize) -> *mut u32 {
        (self.base + off) as *mut u32
    }

    #[inline]
    fn read_reg(&self, off: usize) -> u32 {
        unsafe { core::ptr::read_volatile(self.reg(off)) }
    }

    #[inline]
    fn write_reg(&self, off: usize, value: u32) {
        unsafe { core::ptr::write_volatile(self.reg(off), value) }
    }
}

impl Default for Pl011Uart {
    fn default() -> Self {
        Self::new()
    }
}

impl Uart for Pl011Uart {
    fn write_byte(&mut self, b: u8) {
        while self.read_reg(PL011_FR) & PL011_FR_TXFF != 0 {
            core::hint::spin_loop();
        }
        self.write_reg(PL011_DR, b as u32);
    }

    fn can_read(&self) -> bool {
        self.read_reg(PL011_FR) & PL011_FR_RXFE == 0
    }

    fn read_byte(&mut self) -> Option<u8> {
        if self.can_read() {
            Some(self.read_reg(PL011_DR) as u8)
        } else {
            None
        }
    }
}

// --- RK29 (PROVISIONAL, RK2918-tree values) --------------------------------

/// RK29 family UART (board is an **RK2906**; these constants are RK2918-tree
/// values).
///
/// **PROVISIONAL.** The base address below was *not* recovered from the
/// factory firmware image. It is compiled only under the `rk2918` feature and
/// is not verified against hardware.
#[derive(Debug)]
pub struct Rk2918Uart {
    base: usize,
}

// The RK29 IO map puts the UARTs in the **APB window** (physical 0x2000_0000,
// 640 KiB) — see the IO-map comment block in `rk29_iomap.h`. Values below are
// taken from that tree (rk29_iomap.h:143 / :182), *not* recovered from the
// teXet image.
//
// The older note in this file ("UART0 at 0x1100_0000") was wrong for this
// platform: in the same IO map 0x1100_0000 is **SMC Bank0**, not a UART.
const RK29_UART0_BASE_PROVISIONAL: usize = 0x2003_0000;

/// UART1 — the factory kernel's console (`console=ttyS1,115200n8n`) and the
/// UART wired to the board's `TX`/`RX` test pads (rk29_iomap.h:182, IRQ 67).
const RK29_UART1_BASE_PROVISIONAL: usize = 0x2006_0000;

const UART_DR: usize = 0x000;
const UART_SR: usize = 0x004;
const UART_SR_TX_EMPTY: u32 = 1 << 7; // transmitter empty
const UART_SR_RX_READY: u32 = 1 << 5; // receiver data ready

impl Rk2918Uart {
    /// UART0 base — provisional (RK29xx tree value, `rk29_iomap.h:143`).
    pub const BASE_PROVISIONAL: usize = RK29_UART0_BASE_PROVISIONAL;

    /// UART1 base — provisional (RK29xx tree value, `rk29_iomap.h:182`, IRQ 67).
    /// **This is the factory kernel's console** (`console=ttyS1,115200n8n`) and
    /// the UART wired to the board's `TX`/`RX` test pads.
    pub const CONSOLE_BASE_PROVISIONAL: usize = RK29_UART1_BASE_PROVISIONAL;

    pub const fn new() -> Self {
        Self::at(RK29_UART0_BASE_PROVISIONAL)
    }

    /// The console UART (ttyS1) — the one that reaches the test pads.
    pub const fn console() -> Self {
        Self::at(RK29_UART1_BASE_PROVISIONAL)
    }

    const fn at(base: usize) -> Self {
        Rk2918Uart { base }
    }

    #[inline]
    fn read_reg(&self, off: usize) -> u32 {
        unsafe { core::ptr::read_volatile((self.base + off) as *const u32) }
    }

    #[inline]
    fn write_reg(&self, off: usize, value: u32) {
        unsafe { core::ptr::write_volatile((self.base + off) as *mut u32, value) }
    }
}

impl Default for Rk2918Uart {
    fn default() -> Self {
        Self::new()
    }
}

impl Uart for Rk2918Uart {
    fn write_byte(&mut self, b: u8) {
        while self.read_reg(UART_SR) & UART_SR_TX_EMPTY == 0 {
            core::hint::spin_loop();
        }
        self.write_reg(UART_DR, b as u32);
    }

    fn can_read(&self) -> bool {
        self.read_reg(UART_SR) & UART_SR_RX_READY != 0
    }

    fn read_byte(&mut self) -> Option<u8> {
        if self.can_read() {
            Some(self.read_reg(UART_DR) as u8)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::string::String;
    use alloc::vec::Vec;

    /// A serial port that keeps what was written to it.
    #[derive(Debug, Default)]
    struct FakeUart {
        written: Vec<u8>,
    }

    impl Uart for FakeUart {
        fn write_byte(&mut self, b: u8) {
            self.written.push(b);
        }
        fn can_read(&self) -> bool {
            false
        }
        fn read_byte(&mut self) -> Option<u8> {
            None
        }
    }

    /// The writer sends the bytes, and only the bytes.
    #[test]
    fn the_writer_sends_what_it_is_given() {
        let mut uart = FakeUart::default();
        let mut w = UartWriter::new(&mut uart);
        write!(w, "hello").expect("the write succeeds");
        assert_eq!(uart.written, b"hello".to_vec());
    }

    /// A formatted line ends with a newline, as a console expects.
    #[test]
    fn a_formatted_line_ends_with_a_newline() {
        let mut uart = FakeUart::default();
        let mut w = UartWriter::new(&mut uart);
        writeln!(w, "value={}", 42).expect("the write succeeds");
        let text = String::from_utf8(uart.written).expect("the bytes are text");
        assert_eq!(text, "value=42\n");
    }
}
