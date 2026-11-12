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
//! * [`Rk2918Uart`] — **the board's console, verified from the loader's own
//!   code** (`E-223`). The base address `0x2006_0000` (UART1) and the
//!   register layout are not guesses taken from a public RK2918 tree any
//!   more: they are what the factory loader itself writes and reads, read
//!   off `rk29usbplug` and `FlashBoot`.
//!
//!   The SoC on this board is a **Rockchip RK2906** (VERIFIED 2026-11-03
//!   from the chip's top mark), and the loader's base address was originally
//!   taken from the public **RK2918** tree — a different die — so the
//!   *identity* of the register file is corroborated by the loader rather
//!   than by a datasheet.
//!
//!   What is still **UNKNOWN** is the receive-ready bit: the loader has no
//!   receive path, so nothing proves it. The kernel writes to the console
//!   and never reads from it, so nothing depends on it either.
//!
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

/// The console this build writes to.
///
/// The board's console is **UART1**; the QEMU model's is its PL011. The
/// choice is made at compile time, and it has to be made **in one place**:
/// a write to the wrong UART is a fault on the model and silence on the
/// board.
#[cfg(feature = "rk2918")]
pub type Console = Rk2918Uart;
#[cfg(not(feature = "rk2918"))]
pub type Console = Pl011Uart;

/// The console, **without** re-initialising it.
///
/// The boot brings the port up once, early; every later path — the boot log,
/// the panel milestone, the exception handler — writes to the same port.
/// Re-initialising it from a later path is at best pointless and at worst
/// hides the fault that is being reported.
pub fn console_raw() -> Console {
    #[cfg(feature = "rk2918")]
    {
        // **UART1** — the board's console.
        //
        // Not UART0: the board's factory kernel brings its console up as
        // `ttyS1` (`console=ttyS1,115200n8n`), and the loader's own banner
        // arrives on the same port, which is the one wired to the TX/RX test
        // pads (`E-027`, `E-049`, `E-101`).
        //
        // The port is **not re-initialised**: the loader configured it before
        // it jumped, and that configuration is hardware state that survives
        // the jump.
        Rk2918Uart::console()
    }
    #[cfg(not(feature = "rk2918"))]
    {
        // The model's PL011 keeps its registers: they are the model's hardware
        // state, and the boot brought the port up once, early — exactly like
        // the board's port, which the loader configured before it jumped.
        //
        // ⚠ **The handler's report does not reach the model's console** — not
        // with the port as the boot left it, and not with the port brought up
        // again here. The model's PL011 takes the writes and shows nothing;
        // the machine ends in the model's watchdog reset loop. The board's own
        // port has no such problem (the capture of 2026-11-11 carries the
        // handler's lines). ⇒ the reason is `UNKNOWN` (`E-333`), and the
        // handler's report can only be read **on the board**.
        Pl011Uart::new()
    }
}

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

/// RK29 family UART (board is an **RK2906**; the base addresses were
/// originally taken from the public RK2918 tree).
///
/// **The console port is verified from the loader's own code** (`E-223`):
/// `rk29usbplug` computes `0x2006_0000` as `GRF + 0x58000`, stores it, and
/// writes characters through it — the port the factory kernel uses as
/// `ttyS1` and the one the test pads carry.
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

// The **status** register is at `base + 0x7c`, and "the transmitter is ready"
// is **bit 1** — not the 16550's `LSR` at `+0x05`.
//
// This is not the public RK2918 tree's guess: it is the loader's own code.
// The console writer of `rk29usbplug` (file `0x1c4`, byte-identical in
// `FlashBoot` at `0x890`) polls exactly this register and exactly this bit
// before it puts a character out:
//
// ```text
// 0x1d8  ldr   r3, [r2, #0x7c]   ; the status register
// 0x1dc  tst   r3, #2            ; bit 1 == the transmitter is ready
// 0x1e0  strne r0, [r2]          ; then the character goes out
// ```
//
// (`E-223`.) The port's other registers — `LCR` at `+0x0c`, the divisor
// latch at `+0x00`/`+0x04`, `MCR` at `+0x10`, the FIFO control at `+0x88`,
// the port enable at `+0x98` — are the loader's too, and the loader writes
// divisor 13 for 115200 8N1 off a 24 MHz clock.
const UART_SR: usize = 0x07c;
const UART_SR_TX_READY: u32 = 1 << 1; // the transmitter is ready

/// The **receive**-ready bit.
///
/// **UNKNOWN.** The loader has no receive path at all — no `getchar`, no read
/// of the data register — so nothing in the binaries proves which bit of
/// `+0x7c` says "a byte is waiting". Bit 0 is the plausible candidate (it is
/// the bit next to the transmit-ready one), but plausible is not verified, so
/// it is labelled as such and the kernel never relies on it: the boot path
/// writes to the console and never reads from it (`E-223`).
const UART_SR_RX_READY: u32 = 1 << 0;

/// How long a single byte waits for the transmitter to be ready.
///
/// **Bounded on purpose.** The status register is read from the board's
/// memory, and a wrong register would make an unbounded wait hang the kernel
/// **before its first character** — the one failure mode that leaves no
/// evidence at all. With a bound, a wrong bit costs a little time and the
/// byte is written anyway: the port may still be right and only the *test*
/// wrong, in which case the output is correct and merely slow.
///
/// The bound is generous — a byte takes ~87 µs at 115200 baud, and this is
/// millions of spins — so a legitimately busy transmitter is never cut off.
const UART_TX_WAIT_SPINS: u32 = 2_000_000;

impl Rk2918Uart {
    /// UART0 base — the RK29xx tree value (`rk29_iomap.h:143`).
    ///
    /// **Not the console**: the board's console is UART1.
    pub const BASE_PROVISIONAL: usize = RK29_UART0_BASE_PROVISIONAL;

    /// UART1 base — the RK29xx tree value (`rk29_iomap.h:182`, IRQ 67),
    /// **corroborated by the loader's own console writer** (`E-223`).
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
        // Wait for the transmitter to be ready, but never longer than
        // `UART_TX_WAIT_SPINS` — see the constant's comment for why the wait
        // is bounded.
        let mut spins = 0u32;
        while self.read_reg(UART_SR) & UART_SR_TX_READY == 0 {
            core::hint::spin_loop();
            spins += 1;
            if spins >= UART_TX_WAIT_SPINS {
                break;
            }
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
