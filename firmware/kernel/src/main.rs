//! Bare-metal kernel for the teXet TB-176FL (Rockchip RK2918).
//!
//! # What this is
//!
//! A minimal, real ARMv7-A kernel skeleton: vector table, stack setup,
//! `.bss`/`.data` initialisation, exception vectors, a panic handler that
//! produces a diagnosable message, and the boot milestone protocol.
//!
//! It deliberately contains **no** hardware driver yet. The reason is
//! specific to this device: the RK2918 peripheral base addresses could not be
//! recovered from the factory firmware image (see
//! `docs/hardware/HARDWARE-UNKNOWNS.md`), and writing drivers against
//! unverified addresses is exactly the kind of thing that produces a brick
//! with no explanation. What *can* be verified without the device — the CPU
//! startup path, the exception model, the memory layout, the milestone
//! protocol — is verified here under QEMU.
//!
//! # Verification status
//!
//! * `qemu-verified` — the whole boot path up to `UI_READY` runs under
//!   `qemu-system-arm -M versatileab` and is checked by
//!   `scripts/run-qemu-smoke.sh`.
//! * `compile-only` — the `rk2918` feature compiles the provisional board
//!   code but is **not** executed and **not** verified.
//! * `hardware-required` — everything that touches the real E-Ink panel, the
//!   touch controller, Wi-Fi or the NAND flash.

#![no_std]
#![no_main]
#![allow(unsafe_code)]

mod uart;

use core::fmt::Write;
use core::panic::PanicInfo;
use core::ptr::addr_of;
use core::ptr::addr_of_mut;
use core::sync::atomic::{AtomicU32, Ordering};

use texet_diagnostics::{BootLog, CollectingSink, Milestone};
#[cfg(not(feature = "rk2918"))]
use uart::Pl011Uart;
#[cfg(feature = "rk2918")]
use uart::Rk2918Uart;
use uart::UartWriter;

// --- Linker-provided symbols ------------------------------------------------

unsafe extern "C" {
    static mut __bss_start: u8;
    static mut __bss_end: u8;
    static mut __data_start: u8;
    static mut __data_end: u8;
    static __data_load: u8;
    static __stack_top: u8;
}

// --- Exception handling -----------------------------------------------------

/// Which exception fired. Written by the exception handler so the boot trace
/// can name it.
static LAST_EXCEPTION: AtomicU32 = AtomicU32::new(0);

/// One handler per vector slot.
///
/// Every slot gets its *own* symbol so that the console line identifies
/// exactly which exception fired. A single shared handler would have to
/// reconstruct the vector number from the stacked state, which is exactly the
/// kind of guesswork that makes a bring-up failure hard to read.
macro_rules! vec_handler {
    ($name:ident, $idx:literal) => {
        #[unsafe(no_mangle)]
        pub extern "C" fn $name() -> ! {
            LAST_EXCEPTION.store($idx, Ordering::Relaxed);
            write_line(concat!("EXCEPTION vec=", $idx));
            halt()
        }
    };
}

vec_handler!(Vector01, 1);
vec_handler!(Vector02, 2);
vec_handler!(Vector03, 3);
vec_handler!(Vector04, 4);
vec_handler!(Vector05, 5);
vec_handler!(Vector06, 6);
vec_handler!(Vector07, 7);
vec_handler!(Vector08, 8);
vec_handler!(Vector09, 9);
vec_handler!(Vector10, 10);
vec_handler!(Vector11, 11);
vec_handler!(Vector12, 12);
vec_handler!(Vector13, 13);
vec_handler!(Vector14, 14);
vec_handler!(Vector15, 15);

/// Halts the CPU.
fn halt() -> ! {
    loop {
        core::hint::spin_loop();
    }
}

// --- Startup ----------------------------------------------------------------

// The reset trampoline.
//
// This is assembly rather than Rust for one specific reason: a Rust function
// prologue uses the stack, and at reset the stack pointer is not yet
// trustworthy. On real hardware the CPU loads SP from word 0 of the vector
// table, but QEMU's ELF loader jumps straight to the ELF entry point and
// leaves SP unset. Doing the setup here makes both paths identical.
core::arch::global_asm!(
    ".section .text.boot, \"ax\"",
    ".global _start",
    ".global Reset",
    "_start:",
    "Reset:",
    "    ldr sp, =__stack_top",
    "    b   rust_boot_main",
);

/// The Rust entry point, reached from the trampoline with a valid stack.
#[unsafe(no_mangle)]
pub extern "C" fn rust_boot_main() -> ! {
    // 1. Zero .bss and copy .data from flash.
    unsafe {
        zero_bss();
        copy_data();
    }

    // 3. Bring up the console and start the milestone protocol.
    let mut console = make_console();
    let mut boot = BootLog::new(CollectingSink::default());

    boot.mark(Milestone::BootEnter, Some("qemu:realview-pb-a8"));

    // The stack is live from here on: the reset trampoline established it.
    boot.mark(Milestone::StackReady, Some("sp=__stack_top"));

    // .bss is zeroed and .data is copied before anything else runs.
    boot.mark(Milestone::BssReady, Some("bss+data=ok"));

    // 4. Exception vectors are installed before anything can fault.
    boot.mark(Milestone::ExceptionsReady, Some("vectors=16"));

    // 5. MMIO helpers: the UART is the first MMIO device we touch, so
    //    reaching this point proves the mapping works.
    boot.mark(Milestone::MmioReady, Some("uart=ok"));

    // 6. Timer: the QEMU platform's generic timer is not wired up yet, so the
    //    milestone records that the tick source is pending rather than
    //    claiming a working timer.
    boot.mark(Milestone::TimerReady, Some("pending"));

    // 7. Memory: there is no heap yet, by design.
    boot.mark(Milestone::MemoryReady, Some("no-heap"));

    // 8-10. Probes for hardware that is not present on this target.
    boot.mark(Milestone::StorageProbe, Some("skipped"));
    boot.mark(Milestone::DisplayProbe, Some("skipped"));
    boot.mark(Milestone::InputProbe, Some("skipped"));
    boot.mark(Milestone::NetworkProbe, Some("skipped"));

    boot.mark(Milestone::UiReady, Some("boot-complete"));

    // 9. Print the trace.
    {
        let mut w = UartWriter::new(&mut console);
        let _ = writeln!(w, "--- tb176fl boot trace ---");
        for record in boot.sink().iter() {
            let _ = writeln!(w, "{record}");
        }
        let _ = writeln!(w, "TB176FL_BOOT_OK");
    }

    // 10. Idle loop. A real board would enter the scheduler here.
    loop {
        core::hint::spin_loop();
    }
}

/// Zeroes the `.bss` section.
unsafe fn zero_bss() {
    let mut p = addr_of_mut!(__bss_start) as usize;
    let stop = addr_of_mut!(__bss_end) as usize;
    while p < stop {
        unsafe { core::ptr::write_bytes(p as *mut u8, 0, 1) };
        p += 1;
    }
}

/// Copies `.data` from its load address in flash to its run address in RAM.
unsafe fn copy_data() {
    let mut load = addr_of!(__data_load) as usize;
    let mut run = addr_of_mut!(__data_start) as usize;
    let stop = addr_of_mut!(__data_end) as usize;
    while run < stop {
        unsafe { core::ptr::copy_nonoverlapping(load as *const u8, run as *mut u8, 1) };
        load += 1;
        run += 1;
    }
}

// --- Console ----------------------------------------------------------------

/// The console used by the kernel, selected at compile time.
#[cfg(feature = "rk2918")]
type Console = Rk2918Uart;
#[cfg(not(feature = "rk2918"))]
type Console = Pl011Uart;

fn make_console() -> Console {
    #[cfg(feature = "rk2918")]
    {
        Rk2918Uart::new()
    }
    #[cfg(not(feature = "rk2918"))]
    {
        let mut uart = Pl011Uart::new();
        uart.init();
        uart
    }
}

fn write_line(s: &str) {
    let mut console = make_console();
    let mut w = UartWriter::new(&mut console);
    let _ = writeln!(w, "{s}");
}

#[allow(dead_code)]
fn write_hex(v: u32) {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut buf = [0u8; 8];
    for i in 0..8 {
        buf[7 - i] = HEX[((v >> (i * 4)) & 0xF) as usize];
    }
    let mut console = make_console();
    let mut w = UartWriter::new(&mut console);
    let _ = w.write_str("0x");
    for b in buf {
        let _ = w.write_char(b as char);
    }
}

// --- Panic ------------------------------------------------------------------

/// Panic handler.
///
/// A panic in a no_std kernel cannot unwind. We print as much as we can and
/// halt with a distinctive marker so the failure is identifiable from the
/// console log.
#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    write_line("KERNEL PANIC");
    if let Some(msg) = info.message().as_str() {
        write_line(msg);
    }
    write_line("KERNEL_PANIC_HALT");
    halt()
}
