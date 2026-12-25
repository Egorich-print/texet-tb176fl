//! Bare-metal kernel for the teXet TB-176FL (Rockchip **RK2906**).
//!
//! # What this is
//!
//! A minimal, real ARMv7-A kernel skeleton: vector table, stack setup,
//! `.bss`/`.data` initialisation, exception vectors, a panic handler that
//! produces a diagnosable message, and the boot milestone protocol.
//!
//! The board's own peripheral base addresses are **not** in this file: the
//! EBC's are verified against the factory firmware, but the rest come from
//! the public RK29xx tree, which is *RK2918-flavoured* — the teardown
//! proved this board carries an **RK2906**, a different die (E-002b). Writing
//! drivers against unverified addresses is exactly the kind of thing that
//! produces a brick with no explanation, so those paths stay behind a
//! compile-only feature (ADR 0009). What *can* be verified without the
//! device — the CPU startup path, the exception model, the memory layout, the
//! milestone protocol — is verified here under QEMU.
//!
//! # Verification status
//!
//! * `qemu-verified` — the whole boot path up to `UI_READY` runs under
//!   `qemu-system-arm -M versatileab` and is checked by
//!   `scripts/run-qemu-smoke.sh`.
//! * `compile-only` — the `rk2918` feature (a legacy name: the board is an
//!   RK2906) compiles the provisional board code but is **not** executed and
//!   **not** verified.
//! * `hardware-required` — everything that touches the real E-Ink panel, the
//!   touch controller, Wi-Fi or the NAND flash.

#![no_std]
#![no_main]
#![allow(unsafe_code)]

extern crate alloc;

use alloc::format;
use alloc::vec::Vec;
use core::fmt::Write;
use core::panic::PanicInfo;
use core::ptr::addr_of;
use core::ptr::addr_of_mut;
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use texet_diagnostics::{BootLog, CollectingSink, Milestone};
use texet_eink_core::RefreshMode;
use texet_kernel::bootinfo;
use texet_kernel::display;
use texet_kernel::heap;
use texet_kernel::loader_reboot;
use texet_kernel::reader;
use texet_kernel::trace;
#[cfg(not(feature = "rk2918"))]
use texet_kernel::uart::Pl011Uart;
#[cfg(feature = "rk2918")]
use texet_kernel::uart::Rk2918Uart;
use texet_kernel::uart::Uart;
use texet_kernel::uart::UartWriter;
use texet_kernel::vcom_hw;

// --- The EBC window: where the loader leaves the waveform ------------------

/// The EBC window's base — where the loader stages this board's waveform
/// container before it hands over to the kernel (`E-210`).
///
/// **On the board** it is the physical address the loader fills: the board's
/// own resource table names the range `ebc buf`
/// (`0x6BE00000`–`0x6BEFFFFF`), and the loader has already put the **whole**
/// container there by the time any kernel runs — twice (`0x6BE00000` and
/// `0x6BE40000`). A kernel therefore needs **no NAND reader** to get the
/// waveform: it reads it out of the window.
///
/// **In the QEMU model** there is no loader, and the model's RAM starts at
/// zero, so `0x6BE00000` is not addressable at all. The window is therefore
/// a **stand-in** at `0x0400_0000` — above the kernel's 16 MiB heap, inside
/// the model's 128 MiB — and the smoke test puts *this board's real
/// container* there. The code path is the same; only the address differs.
#[cfg(all(feature = "ebc-window", feature = "qemu"))]
const EBC_WINDOW_BASE: usize = 0x0400_0000;
#[cfg(all(feature = "ebc-window", not(feature = "qemu")))]
const EBC_WINDOW_BASE: usize = 0x6BE0_0000;

/// Reads the container the loader staged in the EBC window.
///
/// The MMU is off, so the physical address is the address to read. The size
/// field at the base bounds the copy; the parser then decides whether the
/// container is usable (`E-209`, `E-210`).
///
/// # Safety
///
/// The caller must be running where the window **is**: on the board, where
/// the loader has initialised DDR and staged the container, or in the QEMU
/// model, where the smoke test has preloaded it. On the host this would read
/// unmapped memory — which is why the call lives in the binary, not in the
/// library.
#[cfg(feature = "ebc-window")]
unsafe fn read_window_container() -> Option<Vec<u8>> {
    let base = EBC_WINDOW_BASE as *const u8;
    let header = unsafe { core::slice::from_raw_parts(base, 4) };
    let size = u32::from_le_bytes([header[0], header[1], header[2], header[3]]) as usize;
    // The kernel's own limit (`epd_lut_analying`), and the window's size.
    if size > 0x4_0000 || size + 4 > 0x10_0000 {
        return None;
    }
    let mut bytes = Vec::with_capacity(size + 4);
    bytes.extend_from_slice(unsafe { core::slice::from_raw_parts(base, size + 4) });
    Some(bytes)
}

// --- The ATAG block: what the bootloader hands over -------------------------

/// The ATAG block's address — the tag list the bootloader builds before it
/// jumps to this kernel.
///
/// **On the board** it is `0x60000800`: the device's own parameter block
/// names it (`ATAG=0x60000800`, `research/factory-firmware/extracted/parameter.txt:10`,
/// `E-022`). The `ATAG_MEM` tag in that list is the **only** way the kernel
/// learns how much RAM it has — the command line carries no `mem=`
/// (`E-213b`).
///
/// **In the QEMU model** there is no loader, and the model's RAM starts at
/// zero, so the board's address is not addressable at all. The block is
/// therefore a **stand-in** at `0x0408_0000` — inside the model's 128 MiB,
/// clear of the EBC window's stand-in (`0x0400_0000`) and of the container
/// the smoke test preloads there. The code path is the same; only the
/// address differs.
///
/// **This address is the fallback, not the authority.** The loader hands the
/// ATAG address over in `r2` — the parameter block's own `ATAG:` value, used
/// verbatim (`E-227`) — and the kernel prefers that whenever it is a
/// plausible RAM address (see [`bootinfo::handover_atag_address`]).
#[cfg(all(feature = "atag-block", feature = "qemu"))]
const ATAG_BLOCK_BASE: usize = 0x0408_0000;
#[cfg(all(feature = "atag-block", not(feature = "qemu")))]
const ATAG_BLOCK_BASE: usize = 0x6000_0800;

/// The RAM window the kernel may read an ATAG block in.
///
/// **On the board**: the board's System RAM, `0x6000_0000 .. 0x6BE0_0000`
/// — the top is where the EBC waveform window begins (`E-181`, `E-182`).
/// **In the QEMU model**: the model's own 128 MiB.
#[cfg(all(feature = "atag-block", feature = "qemu"))]
const ATAG_RAM_BASE: u32 = 0x0000_0000;
#[cfg(all(feature = "atag-block", feature = "qemu"))]
const ATAG_RAM_END: u32 = 0x0800_0000;
#[cfg(all(feature = "atag-block", not(feature = "qemu")))]
const ATAG_RAM_BASE: u32 = 0x6000_0000;
#[cfg(all(feature = "atag-block", not(feature = "qemu")))]
const ATAG_RAM_END: u32 = 0x6BE0_0000;

/// Reads the ATAG block the bootloader left at `base`.
///
/// The block states no length of its own — it is a list, terminated by
/// `ATAG_NONE` — so the kernel reads a **fixed window** and lets the parser
/// decide how much of it is a list.
///
/// # Safety
///
/// The caller must be running where the window **is**: on the board, where
/// the loader has initialised the DDR and built the block, or in the QEMU
/// model, where the window is inside the model's RAM. The read is bounded by
/// [`bootinfo::ATAG_BLOCK_MAX`] and the address is one this kernel may read
/// (the handover's, or the compiled-in one), so it stays inside the DDR the
/// loader has set up. On the host this would read unmapped memory — which is
/// why the call lives in the binary, not in the library.
#[cfg(feature = "atag-block")]
unsafe fn read_atag_block(base: usize) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(bootinfo::ATAG_BLOCK_MAX);
    bytes.extend_from_slice(unsafe {
        core::slice::from_raw_parts(base as *const u8, bootinfo::ATAG_BLOCK_MAX)
    });
    bytes
}

/// Reads the ATAG block and turns it into boot information.
///
/// The loader's flash path hands the address over in `r2` (`E-227`); that
/// address wins when it is readable **and** the block there really is a tag
/// list. Otherwise the compiled-in address is used — the compiled-in address
/// is what the device's own parameter block names, so on this board the two
/// are the same value and the fallback is never a downgrade.
///
/// The block is kept next to the information because [`bootinfo::BootInfo`]
/// borrows it: it keeps the command line, and the block has to outlive it.
/// That is why this cannot be a function returning both — the information
/// would borrow a buffer the function had to give away.
#[cfg(feature = "atag-block")]
fn read_boot_info(r2: u32, block: &mut Vec<u8>) -> bootinfo::BootInfo<'_> {
    let handover = bootinfo::handover_atag_address(r2, ATAG_RAM_BASE, ATAG_RAM_END);
    if let Some(address) = handover
        && address as usize != ATAG_BLOCK_BASE
    {
        let candidate = unsafe { read_atag_block(address as usize) };
        // A block that parses and is not empty is a list; anything else
        // at that address is not, and the compiled-in address is tried.
        if let Ok(list) = bootinfo::parse_atags(&candidate)
            && !list.is_empty()
        {
            *block = candidate;
            return bootinfo::BootInfo::from_block(address, block.as_slice());
        }
    }
    *block = unsafe { read_atag_block(ATAG_BLOCK_BASE) };
    bootinfo::BootInfo::from_block(ATAG_BLOCK_BASE as u32, block.as_slice())
}

// --- Linker-provided symbols ------------------------------------------------

unsafe extern "C" {
    static mut __bss_start: u8;
    static mut __bss_end: u8;
    static mut __data_start: u8;
    static mut __data_end: u8;
    static __data_load: u8;
    static __stack_top: u8;
    static __vector_table_start: u8;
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
///
/// The handler is a *naked* trampoline: it hands the exception frame — the
/// block the CPU pushed onto the stack — to [`exception_entry`] and nothing
/// else. A trampoline that is not naked cannot do this, because the Rust
/// prologue would push its own registers *below* the frame and the frame
/// pointer would no longer be the one the CPU wrote.
macro_rules! vec_handler {
    ($name:ident, $idx:literal) => {
        #[unsafe(naked)]
        #[unsafe(no_mangle)]
        pub extern "C" fn $name() -> ! {
            core::arch::naked_asm!(
                "mov r0, sp",
                concat!("mov r1, #", stringify!($idx)),
                "b exception_entry",
            );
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

/// Whether the handler is **already** running.
///
/// A fault **inside** the handler must not start another one. The CPU pushes a
/// new frame, the handler runs again, faults at the same place, and the board
/// spins in a **storm** instead of reporting the fault that started it: the
/// board's own capture of 2026-11-11 holds **27 888** exception lines and not
/// one `dfar=` and not one `EXCEPTION_HALT` (`E-333`). With this flag the
/// second entry prints one line and stops — the first fault is already on the
/// screen.
static IN_HANDLER: AtomicBool = AtomicBool::new(false);

/// The word offsets of `PC` and `CPSR` in the two frames ARMv7-A can push.
///
/// **Basic** (16 words): `r0-r12`, `lr`, `pc`, `cpsr` — `pc` is word 14 and
/// `cpsr` is word 15.
///
/// **Extended** (42 words): the same registers, then the banked ones
/// (`lr_irq`, `sp_irq`, `lr_svc`, `sp_svc`, `sp_usr`, `lr_usr`), then `cpsr`
/// at word **19** and `pc` at word **23**.
///
/// ⚠ The offsets are **not** the same in the two frames, and this kernel
/// **enables the FPU** (`enable_fpu`: `CPACR = 0x00f0_0000`, `FPEXC.EN = 1`),
/// so the CPU pushes the **extended** frame — while word 14 there is `sp_irq`
/// and word 15 is `lr_svc`. The board's own capture shows exactly that
/// confusion: the field printed as `cpsr` holds a **code address** and the
/// field printed as `pc` holds a **stack address** (`E-333`), and the old
/// claim that the offsets are the same in both frames (`E-137`) is wrong.
///
/// The reading itself lives in the **library** (`texet_kernel::frame`), where
/// it is unit-tested against the board's own captured numbers.
const BASIC_PC: usize = texet_kernel::frame::BASIC_PC;
const BASIC_CPSR: usize = texet_kernel::frame::BASIC_CPSR;
const EXTENDED_PC: usize = texet_kernel::frame::EXTENDED_PC;
const EXTENDED_CPSR: usize = texet_kernel::frame::EXTENDED_CPSR;

/// The common exception entry point.
///
/// `frame` points at the block the CPU pushed on exception entry. ARMv7-A
/// pushes the **basic** frame unless the FPU is enabled in the interrupted
/// context, in which case it pushes the **extended** one — and this kernel
/// enables the FPU, so the extended frame is the normal case here.
///
/// ⇒ the handler reads **both** layouts and keeps the one that is
/// self-consistent: an ARM `CPSR` has a valid mode in its low five bits. If
/// neither or both candidates qualify, the handler **says so** rather than
/// print a number it cannot stand behind — a wrong `pc` is worse than no
/// `pc`.
///
/// The report is deliberately allocation-free: an exception can arrive when the
/// heap is exhausted, and a panic inside a panic handler is not a diagnosis.
///
/// # Safety
///
/// The caller is the **CPU**: `frame` must point at the exception frame the
/// processor pushed on the stack — at least 16 words, and valid to read. No
/// Rust code calls this; the vector table branches to it
/// (`firmware/kernel/src/vectors.rs`).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn exception_entry(frame: *const u32, slot: u32) -> ! {
    // **First**: the re-entrancy guard. A fault in the code below must not
    // start another round of it — and the nested branch reads **nothing**,
    // because reading the nested frame could fault again.
    if IN_HANDLER.swap(true, Ordering::Relaxed) {
        let mut console = make_console_raw();
        let mut w = UartWriter::new(&mut console);
        let _ = w.write_str("EXCEPTION nested — the handler faulted; the board stops\n");
        halt()
    }
    LAST_EXCEPTION.store(slot, Ordering::Relaxed);

    // The two candidates: the same frame read the two ways.
    let basic_pc = unsafe { core::ptr::read_volatile(frame.add(BASIC_PC)) };
    let basic_cpsr = unsafe { core::ptr::read_volatile(frame.add(BASIC_CPSR)) };
    let extended_pc = unsafe { core::ptr::read_volatile(frame.add(EXTENDED_PC)) };
    let extended_cpsr = unsafe { core::ptr::read_volatile(frame.add(EXTENDED_CPSR)) };

    let (pc, cpsr, layout) = {
        let reading = texet_kernel::frame::read(basic_pc, basic_cpsr, extended_pc, extended_cpsr);
        (reading.pc, reading.cpsr, reading.layout.name())
    };

    let mut console = make_console_raw();
    let mut w = UartWriter::new(&mut console);
    let _ = w.write_str("EXCEPTION slot=");
    let _ = write_dec(&mut w, slot);
    let _ = w.write_str(" frame=");
    let _ = w.write_str(layout);
    if layout == "ambiguous" {
        // **No number is printed that the handler cannot stand behind.** The
        // frame did not read as a frame: both candidates look wrong, so both
        // are shown raw and the reader decides.
        let _ = w.write_str(" basic=");
        let _ = write_hex(&mut w, basic_pc);
        let _ = w.write_str("/");
        let _ = write_hex(&mut w, basic_cpsr);
        let _ = w.write_str(" extended=");
        let _ = write_hex(&mut w, extended_pc);
        let _ = w.write_str("/");
        let _ = write_hex(&mut w, extended_cpsr);
        let _ = w.write_str("\n");
        let _ = w.write_str("EXCEPTION_HALT\n");
        halt()
    }
    let _ = w.write_str(" pc=0x");
    let _ = write_hex(&mut w, pc);
    let _ = w.write_str(" cpsr=0x");
    let _ = write_hex(&mut w, cpsr);
    // The **stack pointer** — the frame's own address. It says where the CPU
    // was when it aborted, and it is the one word that tells a real frame
    // from a stale one.
    let _ = w.write_str(" sp=0x");
    let _ = write_hex(&mut w, frame as u32);
    // The opcode at the faulting address is the single most useful fact in a
    // bring-up failure: it names the instruction the CPU refused. The read is
    // guarded by a **readable-range** check — not by "is it below 1 GiB" —
    // because a faulting PC is not necessarily a readable address, and
    // reading an unmapped one would fault again, inside the handler.
    if is_readable(pc) {
        let insn = unsafe { core::ptr::read_volatile(pc as *const u32) };
        let _ = w.write_str(" insn=0x");
        let _ = write_hex(&mut w, insn);
    }
    let _ = w.write_str("\n");
    // The **faulting address** — CP15's `DFAR` (c7, c14). For a data abort
    // it is the address that was not mapped, which is the one fact that
    // says *which* address the kernel touched; the loader hand-over's
    // 2026-11-11 failure was exactly that: a stub that reads through the
    // factory's **virtual** addresses, which this MMU-less kernel does not
    // have (`E-291`).
    //
    // ⚠ It is read **unconditionally**. The ARM ARM makes `DFAR` defined
    // only while `SCTLR.V` is set — and the factory's reset routine **clears
    // that bit itself** (block offset `0x1774`), so a fault *inside* the
    // stub would print nothing at all if the read were gated on `V`
    // (`E-293`). The value is therefore printed with the bit that says
    // whether it may be trusted.
    let (dfar, vectored) = data_fault_address();
    let _ = w.write_str(" dfar=0x");
    let _ = write_hex(&mut w, dfar);
    let _ = w.write_str(if vectored {
        " (v=1)\n"
    } else {
        " (v=0 — undefined)\n"
    });
    let _ = w.write_str("EXCEPTION_HALT\n");
    halt()
}

/// Whether an address can be **read** without faulting.
///
/// The windows this firmware actually has mapped: the DRAM (the board's own
/// `System RAM 0x60000000-0x6BDFFFFF`, `E-181`), the always-on CPU SRAM
/// through both of its aliases, and the peripheral block. Everything else is
/// unmapped, and reading it inside the exception handler would fault again —
/// inside the handler, with no way out.
fn is_readable(address: u32) -> bool {
    const DRAM: (u32, u32) = (0x6000_0000, 0x6BE0_0000);
    const SRAM_LOW: (u32, u32) = (0x0000_0000, 0x0000_4000);
    const SRAM_HIGH: (u32, u32) = (0x1013_0000, 0x1013_4000);
    const PERIPHERALS: (u32, u32) = (0x2000_0000, 0x200A_0000);
    [DRAM, SRAM_LOW, SRAM_HIGH, PERIPHERALS]
        .iter()
        .any(|&(base, end)| address >= base && address < end)
}

/// The address that faulted, read out of CP15's `DFAR`.
///
/// The second value says whether the first may be **trusted**: it is
/// `SCTLR.V`, the "vectored aborts" bit, and the ARM ARM defines `DFAR`
/// only while it is set.
///
/// The read happens **either way**. The factory's reset routine clears that
/// bit itself (block offset `0x1774`), so a fault inside the stub would
/// otherwise leave the one register that says *which* address was touched
/// unread — and that is exactly the question the loader hand-over's failure
/// turns on (`E-293`).
fn data_fault_address() -> (u32, bool) {
    #[cfg(target_arch = "arm")]
    // SAFETY: `mrc` only reads CP15; it touches no memory and cannot fault.
    unsafe {
        let sctlr: u32;
        core::arch::asm!("mrc p15, 0, {0}, c1, c0, 0", out(reg) sctlr);
        let dfar: u32;
        core::arch::asm!("mrc p15, 0, {0}, c7, c14, 0", out(reg) dfar);
        (dfar, sctlr & (1 << 13) != 0)
    }
    #[cfg(not(target_arch = "arm"))]
    {
        (0, false)
    }
}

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
//
// The handover registers are passed on as **arguments**. r0, r1 and r2 are
// exactly the AAPCS argument registers, so `bl` with the C signature
// `(u32, u32, u32)` delivers the loader's values to Rust without a memory
// round-trip — and without the risk that the compiler clobbers them before
// the first statement (they are scratch registers in every other
// position).
//
// What is in them is the loader's contract with the kernel: on this
// platform the third register carries the address of the ATAG block
// (`E-222`), and the ATAG list is the only way the kernel learns how much
// RAM it has (`E-213b`).
core::arch::global_asm!(
    ".section .text.boot, \"ax\"",
    ".global _start",
    ".global Reset",
    "_start:",
    "Reset:",
    "    ldr sp, =__stack_top",
    "    bl  rust_boot_main",
);

/// The Rust entry point, reached from the trampoline with a valid stack.
#[unsafe(no_mangle)]
pub extern "C" fn rust_boot_main(r0: u32, r1: u32, r2: u32) -> ! {
    // 0. Zero .bss and copy .data from flash. This happens before anything
    //    else: a static that the boot path reads must have its final value.
    unsafe {
        zero_bss();
        copy_data();
    }

    // 1. Install the exception vector table. VBAR is not set by the reset
    //    state of the CPU, and until it is, every exception lands on an
    //    address that has nothing to do with the handlers — which is exactly
    //    what a silent hang looks like.
    let vbar = install_vectors();

    // 3. Enable the FPU (CPACR). Bare metal starts with it disabled, and the
    //    compositor's ghosting model uses f32 — the first float instruction
    //    would fault as "undefined instruction".
    enable_fpu();

    // 4. Bring up the console and start the milestone protocol.
    let mut console = make_console();
    let mut boot = BootLog::new(CollectingSink::default());

    // The handover, before anything else.
    //
    // This is the **first** thing the kernel says, on purpose: if the loader
    // jumped to us and the console works, this line is the proof. Everything
    // after it can fail; nothing before it can.
    {
        let mut w = UartWriter::new(&mut console);
        let _ = w.write_str("TB176FL-HANDOVER r0=0x");
        let _ = write_hex(&mut w, r0);
        let _ = w.write_str(" r1=0x");
        let _ = write_hex(&mut w, r1);
        let _ = w.write_str(" r2=0x");
        let _ = write_hex(&mut w, r2);
        let _ = w.write_str("\n");
    }

    boot.mark(Milestone::BootEnter, Some(BOOT_PLATFORM_LABEL));

    // The stack is live from here on: the reset trampoline established it.
    boot.mark(Milestone::StackReady, Some("sp=__stack_top"));

    // .bss is zeroed and .data is copied before anything else runs.
    boot.mark(Milestone::BssReady, Some("bss+data=ok"));

    // 5. The vector table is installed and readable back, and the CPU state
    //    registers are reported — a bring-up that cannot be inspected is a
    //    bring-up that cannot be fixed.
    {
        let mut console = make_console_raw();
        let mut w = UartWriter::new(&mut console);
        let _ = w.write_str("vbar=0x");
        let _ = write_hex(&mut w, vbar);
        let _ = w.write_str(" cpacr=0x");
        let _ = write_hex(&mut w, read_cpacr());
        let _ = w.write_str(" sctlr=0x");
        let _ = write_hex(&mut w, read_sctlr());
        let _ = w.write_str(" fpexc=0x");
        let _ = write_hex(&mut w, unsafe { read_fpexc() });
        let _ = w.write_str("\n");
    }
    boot.mark(Milestone::ExceptionsReady, Some("vectors=16,vbar=set"));

    // 6. The FPU probe. The compositor's ghosting model is written in `f32`,
    //    so the very first float opcode in the image decides whether the
    //    whole display path can run at all. Probing it here — before
    //    anything depends on it — turns "the board hangs somewhere inside
    //    the compositor" into "this core cannot execute float instructions",
    //    which is a diagnosis rather than a symptom. If the probe faults, the
    //    exception handler reports the faulting address and the opcode.
    probe_fpu();

    // 7. MMIO helpers: the UART is the first MMIO device we touch, so
    //    reaching this point proves the mapping works.
    boot.mark(Milestone::MmioReady, Some("uart=ok"));

    // 8. The clock: the kernel's **own** time base.
    //
    // Until now the kernel had **no** tick source, and every delay was a
    // spin loop calibrated with the *factory's* `LOOPS_PER_USEC 13` — a
    // number that belongs to the factory's own loop body, on a CPU clock
    // nobody ever measured. On this board a nominal **40 ms** pause took
    // **8.3 s**: the delay was ~208× too long (`E-292`), and it ate the boot
    // (~72 s of a 100 s boot was spin loops).
    //
    // The clock is **measured on the board**: a counter (the board's timer 3,
    // the CPU's cycle counter where there is no timer) is timed against the
    // **console's** bit rate — the only reference on this board that needs no
    // assumption about the CPU (`research/boot/CLOCK.md`). The bring-up
    // prints its own line: the measured rate, the measurement's jitter, and
    // the deviation from the factory's nominal rate for the same clock.
    //
    // With the clock up, two things change for the rest of the boot: the
    // delays mean what they say (`vcom_hw`'s `BoardDelay`), and the refresh's
    // **own duration** becomes measurable on the device — which is the one
    // number the simulator's timings are still a placeholder for.
    let clock_report = texet_kernel::clock::bring_up(&mut console);
    boot.mark(
        Milestone::TimerReady,
        Some(if clock_report.is_up() {
            "clock=up"
        } else {
            "clock=down:the nominal spin remains"
        }),
    );

    // The handover: what the bootloader told us.
    //
    // The loader jumps to this kernel **directly** — there is no factory
    // boot image under it (ADR-0014) — and the device's own parameter block
    // names the address of an ATAG block in RAM (`ATAG=0x60000800`, `E-022`).
    // The tag that matters is `ATAG_MEM`: the command line carries no
    // `mem=`, so the RAM size reaches the kernel through that tag and
    // nowhere else (`E-213b`).
    //
    // **Absence is not a fault.** A block that is not there, is not an ATAG
    // list, or is malformed leaves the kernel with the window it was
    // compiled for — and says so on the console. A missing ATAG must never
    // hang the boot.
    {
        #[cfg(feature = "atag-block")]
        let mut block = Vec::new();
        #[cfg(feature = "atag-block")]
        let info = read_boot_info(r2, &mut block);
        // Without the feature the block is not read at all: the address is
        // the board's, and nothing on the model is there.
        #[cfg(not(feature = "atag-block"))]
        let info = bootinfo::BootInfo::not_read();

        let mut w = UartWriter::new(&mut console);
        let _ = bootinfo::write_boot_info(&mut w, &info);
    }

    // The scan image reports each early stage **as it is entered**. The
    // ordinary milestone trace is printed only after the whole product path
    // has completed, so a fault before that point otherwise looks like a
    // silent hang immediately after bootinfo. These markers are deliberately
    // board-only: the QEMU boot protocol keeps its established output.
    #[cfg(all(feature = "i2c-scan", feature = "rk2918", not(feature = "qemu")))]
    macro_rules! early {
        ($stage:literal) => {{
            let mut early_console = make_console_raw();
            let mut early_writer = UartWriter::new(&mut early_console);
            let _ = early_writer.write_str(concat!("early: ", $stage, "\n"));
        }};
    }

    // 7. Memory: the heap is live. Allocate, fill and check it, so the
    //    milestone says the allocator works rather than that one exists.
    #[cfg(all(feature = "i2c-scan", feature = "rk2918", not(feature = "qemu")))]
    early!("heap:begin");
    {
        let mut probe: Vec<u8> = Vec::with_capacity(4096);
        probe.extend(core::iter::repeat_n(0xA5u8, 4096));
        let sum: u32 = probe.iter().map(|b| u32::from(*b)).sum();
        let ok = sum == 0xA5 * 4096 && probe.len() == 4096;
        boot.mark(
            Milestone::MemoryReady,
            Some(if ok { HEAP_SIZE_LABEL } else { "alloc=FAILED" }),
        );
    }
    #[cfg(all(feature = "i2c-scan", feature = "rk2918", not(feature = "qemu")))]
    early!("heap:ok");

    // The queue's first question, asked **before** the VCOM probe touches
    // I²C1: what did the pads look like at this point? The snapshot is
    // read-only — it does not mux the pads, bring a controller up or probe an
    // address — so it cannot change the state it measures.
    #[cfg(all(feature = "i2c-scan", feature = "rk2918", not(feature = "qemu")))]
    {
        let mut targets = unsafe { texet_kernel::i2c_scan::BoardTarget::all() };
        let mut snapshot_console = make_console_raw();
        let mut snapshot_writer = UartWriter::new(&mut snapshot_console);
        texet_kernel::i2c_scan::snapshot(&mut targets, &mut snapshot_writer);
    }

    // The **observation** probe (Board28) and the hold matrix (Board30) —
    // **off unless asked for**. Board31 showed what it costs: a probe that
    // sends the reserved `0x7F` phase leaves SCL latched low on both buses,
    // and no state the driver can write releases it (`E-391`). On every image
    // from Board22 to Board31 this block ran **before** the panel path, so the
    // VCOM driver never once met a bus this firmware had not abused. It now
    // runs only with the `bus-observe-early` feature, and the scan at the end
    // still asks its questions **after** the panel has had a clean bus.
    #[cfg(all(
        feature = "i2c-scan",
        feature = "rk2918",
        feature = "bus-observe-early",
        not(feature = "qemu")
    ))]
    {
        let mut targets = unsafe { texet_kernel::i2c_scan::BoardTarget::all() };
        let mut observe_console = make_console_raw();
        let mut observe_writer = UartWriter::new(&mut observe_console);
        if let Some(i2c1) = targets.get_mut(1) {
            texet_kernel::i2c_scan::observe_bus(i2c1, &mut observe_writer, "o1");
            // Board30: while the line is still low, ask what holds it - the
            // pad's pull, the controller's registers, or the clock gate -
            // and read every write back (E-389).
            texet_kernel::i2c_scan::hold_matrix(i2c1, &mut observe_writer, "m1");
        }
        if let Some(i2c2) = targets.get_mut(2) {
            texet_kernel::i2c_scan::observe_bus(i2c2, &mut observe_writer, "o2");
        }

        // The observation **is** what latches the line: it ends with SCL
        // driven low, and Board28 showed that a controller reset does not
        // release it — returning the pads to GPIO does (`E-388`). So clear
        // both buses on the pads now, nine clocks and a STOP, and let the
        // panel path below meet a free bus instead of the state this probe
        // just made. The levels after the clear are printed: a line that
        // stays low is a finding, not a failure of this code.
        let mut clear_delay = vcom_hw::BoardDelay;
        for index in [1usize, 2] {
            if let Some(target) = targets.get_mut(index) {
                let levels =
                    texet_kernel::i2c_scan::ScanTarget::clear_bus(target, &mut clear_delay);
                if let Some((sda, scl)) = levels {
                    let _ = write!(
                        observe_writer,
                        "o{index} clear sda={} scl={}\n",
                        u8::from(sda),
                        u8::from(scl)
                    );
                }
            }
        }
    }

    // 8-10. Probes for hardware that is not present on this target.
    //
    // The **storage** probe is no longer a blank: there is a real store
    // (a bounded, RAM-backed file system) and a real book on the shelf in
    // it. What is still absent is the *NAND* — the RK2906 controller's
    // command set is unknown (`Q-002`), so there is nothing on the board
    // to read a book from. The milestone says both halves, because a
    // milestone that only said "ok" would claim a flash driver that does
    // not exist.
    #[cfg(all(feature = "i2c-scan", feature = "rk2918", not(feature = "qemu")))]
    early!("reader:begin");
    let (mut app, reader) = match reader::build(display::panel_geometry()) {
        Ok(built) => built,
        Err(e) => {
            // The reader is the device's reason to exist, so a failure to
            // build it is reported loudly — and the boot sentinel is
            // **not** printed, because the boot did not complete.
            let mut console = make_console_raw();
            let mut w = UartWriter::new(&mut console);
            let _ = w.write_str("READER_FAILED ");
            let _ = w.write_str(e.as_str());
            let _ = w.write_str("\n");
            let _ = w.write_str(texet_diagnostics::console::BOOT_FAIL);
            let _ = w.write_str("\n");
            halt();
        }
    };
    let _ = app.go_to_screen(texet_ui_model::Screen::Home);
    {
        let mut console = make_console_raw();
        let mut w = UartWriter::new(&mut console);
        let _ = w.write_str("ui: screen=");
        let _ = w.write_str(app.screen().title());
        let _ = w.write_str("\n");
    }
    #[cfg(all(feature = "i2c-scan", feature = "rk2918", not(feature = "qemu")))]
    early!("reader:ok");
    boot.mark(Milestone::StorageProbe, Some("ram-fs=ok,nand=absent"));
    // The panel's temperature is not measured — the board has no temperature
    // sensor in this firmware — so the refresh is planned for the project's
    // nominal (`NOMINAL_PANEL_TEMPERATURE_C`). **The plan and the drive must
    // use the same one**: the plan sizes the drive-code buffer for the phases
    // the band names, and the drive reads the band out of the container, so
    // two different temperatures would mean a buffer sized for one band and a
    // table from another.
    let temperature_c = texet_platform_rk29::waveform::NOMINAL_PANEL_TEMPERATURE_C;
    // The display path is real even where the panel is not: the compositor
    // plans the refresh with the panel's *measured* phase counts, and a real
    // page is rendered with the real rasteriser. On the device the same
    // call drives the EBC.
    #[cfg(all(feature = "i2c-scan", feature = "rk2918", not(feature = "qemu")))]
    early!("render:begin");
    #[cfg(all(feature = "i2c-scan", feature = "rk2918", not(feature = "qemu")))]
    let probe =
        display::render_and_plan_traced(&app, display::panel_geometry(), temperature_c, |stage| {
            let mut render_console = make_console_raw();
            let mut render_writer = UartWriter::new(&mut render_console);
            let _ = render_writer.write_str("early: render.");
            let _ = render_writer.write_str(stage);
            let _ = render_writer.write_str("\n");
        });
    #[cfg(not(all(feature = "i2c-scan", feature = "rk2918", not(feature = "qemu"))))]
    let probe = display::render_and_plan(&app, display::panel_geometry(), temperature_c);
    #[cfg(all(feature = "i2c-scan", feature = "rk2918", not(feature = "qemu")))]
    early!("render:ok");
    boot.mark(
        Milestone::DisplayProbe,
        Some(if probe.measured {
            "plan=measured"
        } else {
            "plan=structural"
        }),
    );

    // The panel path: the same plan, but driven through the **real** panel
    // driver, at the panel's real geometry, with the EBC mocked by a HAL that
    // records the register writes. The sequence is printed so it can be
    // compared with the factory's (`research/eink/EBC-REFRESH-SEQUENCE.md`).
    // The waveform: the loader staged this board's container in the EBC
    // window before it handed over (`E-210`), so the panel can be driven with
    // the panel's **own** phase tables — no NAND reader, no blob in the
    // repository.
    #[cfg(all(feature = "i2c-scan", feature = "rk2918", not(feature = "qemu")))]
    early!("window:begin");
    #[cfg(feature = "ebc-window")]
    let window_bytes = unsafe { read_window_container() };
    // Without the feature the window is not read at all: its address is
    // outside the QEMU model's memory, and there is nothing to read there.
    #[cfg(not(feature = "ebc-window"))]
    let window_bytes: Option<Vec<u8>> = None;
    #[cfg(all(feature = "i2c-scan", feature = "rk2918", not(feature = "qemu")))]
    early!("window:ok");
    let waveform = window_bytes
        .as_deref()
        .and_then(display::waveform_from_window);
    #[cfg(all(feature = "i2c-scan", feature = "rk2918", not(feature = "qemu")))]
    early!("waveform:parsed");
    #[cfg(all(feature = "i2c-scan", feature = "rk2918", not(feature = "qemu")))]
    early!("panel:begin");
    let panel = display::drive_panel_with(&app, temperature_c, waveform);
    #[cfg(all(feature = "i2c-scan", feature = "rk2918", not(feature = "qemu")))]
    early!("panel:ok");
    {
        // The **reader's page** — the product path, on the glass. It keeps the
        // plain `panel:` prefix: the QEMU smoke test reads this line.
        let mut console = make_console_raw();
        let mut w = UartWriter::new(&mut console);
        report_refresh(&mut w, "", &panel.reader);
    }
    {
        // The stages of the calibration.
        //
        // The **live** lines — the stage, its mode, the refresh's predicted
        // coverage and the cue to photograph — were printed as each
        // stage ran: the glass holds one state at a time, so the cue has to
        // be said while it is true. What is printed here is the **detail**:
        // the register sequence, the geometry, and what the hardware said.
        let mut console = make_console_raw();
        let mut w = UartWriter::new(&mut console);
        for stage in &panel.stages {
            let label = format!("residue: {} ", stage.name);
            report_refresh(&mut w, &label, &stage.probe);
        }
    }
    {
        // **What is on the glass now**, and what the photograph is for.
        let mut console = make_console_raw();
        let mut w = UartWriter::new(&mut console);
        #[cfg(feature = "panel-pair")]
        let _ = w.write_str(
            "panel: residue: pair run ended; last completed cue in PHOTO log, target pair-b\n",
        );
        #[cfg(not(feature = "panel-pair"))]
        let _ = w.write_str("panel: residue: the experiment is over — the glass keeps the ");
        #[cfg(not(feature = "panel-pair"))]
        match panel.stages.last() {
            Some(stage) => {
                let _ = w.write_str(stage.name);
            }
            None => {
                let _ = w.write_str("nothing");
            }
        }
        #[cfg(not(feature = "panel-pair"))]
        let _ = w.write_str(" stage\n");
        let _ = w.write_str("panel: residue: patches=");
        let _ = write_dec(&mut w, panel.patches);
        let _ = w.write_str("\n");
    }
    // The EBC sequence check belongs to the **display** milestone — it is
    // the panel answering. It used to be reported under `InputProbe`, whose
    // meaning is "the touch controller answered a probe", so the boot log
    // claimed a touch probe that never happened.
    //
    // The touch controller has **not** answered: there is no touch driver
    // (the controller's part number is `Q-006`), so the milestone says so.
    boot.mark(Milestone::InputProbe, Some("skipped:no-touch-driver"));
    boot.mark(Milestone::NetworkProbe, Some("skipped"));

    boot.mark(Milestone::UiReady, Some("boot-complete"));

    // 9. Print the trace.
    //
    // The trace is a **pure function** (`texet_kernel::trace::boot_trace`),
    // so the host can assert its exact shape — the order, the names, the
    // numbers — without a device, without QEMU and without parsing a
    // serial log. The QEMU smoke test then checks the same facts on the
    // booted kernel.
    #[cfg(all(feature = "i2c-scan", feature = "rk2918", not(feature = "qemu")))]
    early!("trace:begin");
    {
        let mut w = UartWriter::new(&mut console);
        let _ = trace::boot_trace(
            &mut w,
            &reader,
            &probe,
            heap::heap_used(),
            &boot.sink().iter().copied().collect::<Vec<_>>(),
        );
        // The clock's line, **again** — here, at the end of the boot.
        //
        // The milestones and the trace are printed at the **end** of the boot,
        // so they survive a capture that began late; the early line does not
        // (the capture of 2026-11-11 began 26 s into the boot and lost it —
        // `E-317`). The early line stays where it is: it is the record of
        // the moment the clock came up, and a boot that dies before the end
        // has only that one.
        //
        // And this number is not only a number: it is what says what the
        // board's peripheral clock tree **really** is — the I²C divider is
        // computed from `pclk_periph`, and the tree our kernel inherits is
        // the **loader's**, not the factory's (`research/boot/CLOCK.md` §3.4).
        let _ = clock_report.write_line(&mut w);
        let _ = writeln!(w);
    }

    // The transition tour (`ui-autoadvance`). The touch controller has not
    // answered — there is no driver (the milestone says so) — so the tour
    // injects the events the glass would have delivered, re-plans and re-drives
    // the panel at every step, and prints the frame line. Each step is a
    // full-screen transition whose residue the photographs check:
    // Home → (tap БИБЛИОТЕКА, the bottom-left shortcut) → Library → (Back) → Home.
    //
    // It runs **after** the trace — the last use of `probe` and `panel` — and drops
    // both first: the experiment probe holds the drive-code buffer and the plan
    // probe the rendered frame, and a second full render+drive does not fit in
    // the ≈2.7 MB left beside them (the QEMU run panicked at alloc.rs). Dropping
    // both gives the tour the whole heap; each iteration's probe drops at its end.
    #[cfg(feature = "ui-autoadvance")]
    if !display::tour_dma_settled(panel.reader.hw.as_ref()) {
        let mut console = make_console_raw();
        let mut w = UartWriter::new(&mut console);
        let _ = writeln!(w, "autoadvance: initial NO-DONE — skipping tour");
    } else {
        drop(panel);
        drop(probe);
        use texet_ui_model::navigation::{Input, Key};
        let mut console = make_console_raw();
        let mut w = UartWriter::new(&mut console);
        let _ = writeln!(
            w,
            "autoadvance: heap used={} after drops",
            heap::heap_used()
        );
        // The tour's own allocations start here; everything below this mark is
        // boot residue that stays live across the steps (`app`, the waveform window).
        let tour_base = heap::heap_used();
        for step in 0..4u32 {
            let to_library = app.screen() == texet_ui_model::Screen::Home;
            let input = if to_library {
                // The centre of the БИБЛИОТЕКА shortcut: layout() puts it at
                // (MARGIN, bottom, half, foot) = (16, 667, 276, 117) on 600×800.
                Input::Pointer { x: 154, y: 725 }
            } else {
                Input::Key(Key::Back)
            };
            let _ = app.handle(input);
            let wave = window_bytes
                .as_deref()
                .and_then(display::waveform_from_window);
            display::render_and_plan(&app, display::panel_geometry(), temperature_c);
            let panel = display::drive_panel_with(&app, temperature_c, wave);
            let _ = w.write_str("ui: screen=");
            let _ = w.write_str(app.screen().title());
            let _ = w.write_str("\n");
            let _ = writeln!(
                w,
                "autoadvance: step={} frame={}",
                step,
                app.screen().title()
            );
            report_refresh(&mut w, "transition ", &panel.reader);
            // Reuse between steps: this step's frame, codes and plan are dead once
            // the transition is reported, so roll the bump back to the tour's base
            // and let the next step allocate from the same floor. Keeps the peak at
            // base + one step instead of base + four.
            //
            // Gated on DMA completion. The drive is synchronous: on the real board
            // (PanelDrive::Mmio) it waits for the EBC's frame-done bit, and
            // `hw.frame_done` is `driven.is_ok()` — set only once the DMA has finished
            // fetching this step's code/payload buffers, so they are safe to roll back.
            // On NO-DONE / a timeout `frame_done` is false, the EBC may still be DMA-ing
            // from them, and the tour aborts here (no reset, no re-drive), keeping the
            // console intact rather than cutting a live DMA or stacking over buffers the
            // EBC is still fetching. On the host/QEMU stand-in the drive
            // is recorded, not written (`hw` is `None`): there is no DMA to wait for, so
            // the reset always fires (`map_or(true, …)`).
            //
            // `app` holds no heap reference above the mark in these transitions:
            // `apply(Goto)` only clears menu/search/note and moves the inline navigator
            // (it does not load `card_tree`/`files_dir` — those are the file-browser paths),
            // and `render_and_plan` takes `&ReaderApp`, so nothing the step allocated is
            // stored back into `app`. The DMA is the only live reference to guard.
            if !display::tour_dma_settled(panel.reader.hw.as_ref()) {
                // NO-DONE: the EBC has not confirmed the frame (a timeout, or the DMA
                // still running). Abort the tour here to keep the console intact: no
                // reset (it could cut the live DMA) and no further drive (it would allocate
                // over buffers the EBC is still fetching). The remaining steps are skipped;
                // the kernel falls through to its normal tail (I²C scan, blink, sleep).
                let _ = writeln!(
                    w,
                    "autoadvance: step={} NO-DONE — aborting tour (DMA unconfirmed; console preserved)",
                    step
                );
                break;
            }
            heap::reset_to(tour_base);
        }
    }

    // 10. The I²C bus scan.
    //
    // The VCOM probe's transaction **hangs** on the board — the controller
    // says *busy*, the **NACK** bit is clear and **no event** ever arrives
    // (`st=0x01`, `ev=0x00`, `E-309`). One probe cannot tell a controller
    // that cannot complete an address phase from a chip that is not in a
    // state to answer one, so the scan asks **each** controller separately
    // (`firmware/kernel/src/i2c_scan.rs`).
    //
    // It runs **after** the trace, so a capture that begins late still has
    // the boot's own milestones, and it runs **before** the console goes
    // quiet — the report is in the boot log, not in a reply to a command
    // somebody has to remember to type.
    //
    // ⚠ The scan's last step gives the TPS65185 the factory's own **power
    // edge**, and that clears the chip's registers — so the voltage the
    // factory programmed must be read **before** this image runs.
    #[cfg(all(feature = "i2c-scan", feature = "rk2918", not(feature = "qemu")))]
    {
        let mut console = make_console_raw();
        let mut w = UartWriter::new(&mut console);
        let _ = w.write_str("scan: begin\n");
        // SAFETY: the board build. The CRU, the GRF, the four I²C
        // controllers and the GPIO ports this scan reads are mapped in this
        // firmware's address space (this kernel runs without an MMU), and
        // the addresses are the board's own physical ones.
        let mut targets = unsafe { texet_kernel::i2c_scan::BoardTarget::all() };
        let mut delay = vcom_hw::BoardDelay;
        texet_kernel::i2c_scan::scan(&mut targets, &mut w, &mut delay);
        // The six-case startup matrix ran as Board26; the observation probe
        // that answers it runs **early** in this image (before the VCOM
        // probe), so the late sweep is left out and the run fits the capture.
        let _ = w.write_str("scan: end\n");
    }

    // 11. Watch for the loader command.
    //
    // The owner can put the book into the Rockchip loader **without touching
    // it**: the magic line on the console makes this kernel write the boot
    // reason and the boot mode and then reset the SoC, and the ROM starts
    // the loader's USB function instead of the NAND
    // (`firmware/kernel/src/loader_reboot.rs`).
    //
    // The **power key** is the second way in: hold it down on a running
    // kernel and the board drops into the loader by itself.
    watch_for_loader_command(&mut console);
}

/// Watches the console and the power key for the loader command, and hands
/// the board over.
///
/// The command is the line `reboot loader` on the console. When it arrives,
/// the banner is printed **first** — the board disappears right after, and a
/// silent console must not be mistaken for a hang — and then the SoC is reset
/// with the boot mode set to "boot from USB".
///
/// The **power key** is watched alongside it: [`loader_reboot::poll_power_key`]
/// samples the key's level (GPIO 199, `GPIO6_A7`) and asks the trigger
/// state machine whether the hand-over should start. The sample is
/// **read-only** — no GRF write, no direction change — and the trigger arms
/// only after the key has been seen **released**, so a pin that never reads
/// high can never reboot the board.
///
/// The key is watched **only on the board**: the GPIO block is not mapped in
/// the QEMU model, and a read of an unmapped address is a data abort. The
/// console trigger is unchanged either way.
fn watch_for_loader_command(console: &mut Console) -> ! {
    let mut loader_matcher = loader_reboot::TriggerMatcher::new();
    // The console carries **three** commands, and the bytes are read once
    // and fed to all three matchers — a line can never be split between two
    // of them.
    let mut vcom_hold_matcher =
        loader_reboot::TriggerMatcher::for_command(vcom_hw::VCOM_HOLD_COMMAND);
    let mut vcom_release_matcher =
        loader_reboot::TriggerMatcher::for_command(vcom_hw::VCOM_RELEASE_COMMAND);
    // The power key's trigger. Its state machine is pure, so it exists in
    // every build; only the *sampling* of the GPIO is board-only.
    #[cfg(all(feature = "rk2918", not(feature = "qemu")))]
    let mut key = loader_reboot::PowerKeyTrigger::new();
    // SAFETY: the board build. The CRU, the GRF, timer 0, the always-on
    // SRAM and GPIO 6 are mapped in this firmware's address space (no
    // MMU), and nothing else touches them. Constructing the bus touches no
    // memory — only using it does — and it is used only when a trigger
    // fires.
    let mut bus = unsafe { loader_reboot::MmioBus::new() };
    loop {
        match loader_reboot::poll_console_command(
            console,
            &mut loader_matcher,
            &mut vcom_hold_matcher,
            &mut vcom_release_matcher,
        ) {
            Some(loader_reboot::ConsoleCommand::Loader) => hand_over_to_loader(console, &mut bus),
            Some(loader_reboot::ConsoleCommand::VcomHold) => hold_the_rail(console),
            Some(loader_reboot::ConsoleCommand::VcomRelease) => {
                // Nothing is held: the hold takes the rail down itself.
                let mut w = UartWriter::new(&mut *console);
                let _ = w.write_str("vcom: nothing is held — the rail is down\n");
            }
            None => {}
        }
        // The power key: the second way into the loader.
        #[cfg(all(feature = "rk2918", not(feature = "qemu")))]
        {
            let was_armed = key.is_armed();
            if loader_reboot::poll_power_key(&mut bus, &mut key) {
                hand_over_to_loader(console, &mut bus);
            }
            if !was_armed && key.is_armed() {
                // The pin has been seen **released**: the key is live. If it
                // never arms, the console says so by *not* saying this.
                let mut w = UartWriter::new(&mut *console);
                let _ = w.write_str("power-key: armed (gpio199=gpio6_a7, level 0x2003e050)\n");
            }
        }
    }
}

/// Brings the **VCOM rail** up and holds it, until the owner says stop.
///
/// The command is `vcom hold`; `vcom release` takes the rail back down.
/// The point is the **measurement**: the rail has to be up while the
/// owner's multimeter is on the pad, and the probe's own 30-second window is
/// not long enough for a person to get the probes on it.
///
/// The **panel is never touched** — the rail is a measurement surface, and
/// the glass is not excited (`E-252`).
#[cfg(all(feature = "rk2918", not(feature = "qemu"), not(feature = "vcom-held")))]
fn hold_the_rail(console: &mut Console) {
    // SAFETY: the board build. The I²C1 controller (`0x2005_4000`), GPIO
    // port 6 (`0x2003_E000`), GPIO port 1 (`0x2008_0000`) and the GRF
    // (`0x2000_8000`) are mapped in this firmware's address space (this
    // kernel runs without an MMU), and the rail's own sequence touches
    // nothing else.
    // The rate of the controller's `"i2c"` clock: the tree's **measured**
    // rate when the kernel has a clock, the nominal otherwise (`E-322`).
    let mut rail = match unsafe { vcom_hw::VcomHw::board(vcom_hw::i2c_source_hz()) } {
        Ok(rail) => rail,
        Err(error) => {
            let mut w = UartWriter::new(&mut *console);
            let _ = writeln!(w, "vcom: FAILED: the rail could not be built: {error:?}");
            return;
        }
    };
    let mut delay = vcom_hw::BoardDelay;
    // The board's power state is a **step** of the sequence, not a side
    // effect of building the rail: the chip is only asked once the board is
    // in the state the factory's chip was in (`E-309`).
    let mut state = vcom_hw::BoardPower;
    let _ = vcom_hw::vcom_hold(&mut rail, &mut state, &mut delay, console, vcom_hw::VCOM_MV);
}

#[cfg(feature = "vcom-held")]
fn hold_the_rail(console: &mut Console) {
    let mut w = UartWriter::new(&mut *console);
    let _ = w.write_str("vcom: hold disabled in vcom-held mode\n");
}

/// The rail's command, in a build that has no rail.
#[cfg(all(
    not(feature = "vcom-held"),
    not(all(feature = "rk2918", not(feature = "qemu")))
))]
fn hold_the_rail(console: &mut Console) {
    let mut w = UartWriter::new(&mut *console);
    let _ = w.write_str("vcom: this build has no rail — the board build only\n");
}

/// Prints the banner and hands the board over to the Rockchip loader.
///
/// The banner comes **first**: the board disappears right after it, and a
/// silent console must not be mistaken for a hang. The hand-over itself is
/// the module's own sequence — the console trigger and the power key both
/// come through here, so there is exactly **one** way into the loader.
fn hand_over_to_loader(console: &mut Console, bus: &mut loader_reboot::MmioBus) -> ! {
    {
        let mut w = UartWriter::new(&mut *console);
        let _ = loader_reboot::write_banner(&mut w);
    }
    loader_reboot::enter_loader_mode(bus)
}

/// Enables the FPU.
///
/// Two registers are involved, and setting only one of them is the classic
/// bare-metal trap:
///
/// * **CPACR** (c1, c0, 2) gives PL1 access to the VFP coprocessors CP10
///   and CP11. Without it the coprocessor accesses are undefined.
/// * **FPEXC.EN** (c15, c10, c0, bit 30) is the A-profile *global enable* for
///   the FP system. CPACR only grants access to the coprocessor; the FP
///   system itself stays switched off until FPEXC.EN is set, and while it is
///   off **every** floating-point instruction is an undefined instruction —
///   the core does not decode them at all.
///
/// The second register is the one that is easy to miss: with CPACR correct
/// and FPEXC.EN clear, the first `vmov` in the image raises an undefined
/// instruction, and a kernel whose display path is written in `f32` then
/// dies in the compositor with no explanation.
/// The heap's size as the boot log reports it.
///
/// The number is the kernel's, not a literal in a message: the heap grew to
/// 16 MiB when the panel's drive codes (one byte per source word, per phase)
/// needed room for them.
const HEAP_SIZE_LABEL: &str = "heap=16M,alloc=ok";

fn enable_fpu() {
    // CPACR: full access to CP10 (bits 21:20) and CP11 (bits 23:22).
    let mut cpacr: u32;
    unsafe {
        core::arch::asm!("mrc p15, 0, {0}, c1, c0, 2", out(reg) cpacr);
        cpacr |= 0xF << 20;
        core::arch::asm!("mcr p15, 0, {0}, c1, c0, 2", in(reg) cpacr);
        core::arch::asm!("isb");
    }

    // FPEXC.EN: switch the FP system on.
    let fpexc = unsafe { read_fpexc() } | (1 << 30);
    unsafe { write_fpexc(fpexc) };
    unsafe { core::arch::asm!("isb") };
}

// FPEXC (CP15 c15 c10 c0) — the floating-point exception register. Its bit 30
// (`EN`) is the A-profile global enable for the FP system.
//
// The access lives in assembly because Rust's inline assembly only knows a
// whitelist of `MRC`/`MCR` operands, and the coprocessor registers of CP15
// (`c15`) are not on it.
unsafe extern "C" {
    fn read_fpexc() -> u32;
    fn write_fpexc(value: u32);
}

core::arch::global_asm!(
    ".text",
    ".balign 4",
    ".global read_fpexc",
    ".type read_fpexc, %function",
    "read_fpexc:",
    "    vmrs r0, FPEXC",
    "    bx lr",
    ".global write_fpexc",
    ".type write_fpexc, %function",
    "write_fpexc:",
    "    vmsr FPEXC, r0",
    "    bx lr",
);

/// Reads CPACR (CP15 c1 c0 2) — the coprocessor access control register.
fn read_cpacr() -> u32 {
    let mut value: u32 = 0;
    unsafe { core::arch::asm!("mrc p15, 0, {0}, c1, c0, 2", out(reg) value) };
    value
}

/// Probes the FPU with a single float instruction.
///
/// If the core cannot execute it, the undefined-instruction exception lands
/// in the handler, which prints the faulting address and the opcode — so the
/// probe fails loudly and usefully instead of silently corrupting results
/// later.
fn probe_fpu() {
    // One float instruction. If the FP system is not switched on, the core
    // does not decode it at all and raises an undefined instruction — which
    // the handler reports with the faulting address and the opcode.
    unsafe {
        core::arch::asm!("vmov.f32 s0, #1.0", out("s0") _);
    }
}

/// Reads SCTLR (CP15 c1 c0 0) — the system control register.
///
/// It is printed at boot because it decides how the CPU behaves in ways that
/// are invisible from the outside: bit 7 (`CP`) traps coprocessor accesses,
/// and bit 13 (`V`) selects the *high* exception vectors at 0xFFFF0000
/// instead of the ones at VBAR.
fn read_sctlr() -> u32 {
    let mut value: u32 = 0;
    unsafe { core::arch::asm!("mrc p15, 0, {0}, c1, c0, 0", out(reg) value) };
    value
}

/// Points the CPU at the exception vector table and returns the value it
/// reads back.
///
/// VBAR (CP15 c12 c0 0) has no useful reset value: the core comes up with a
/// table base that is not the one the linker placed. Until VBAR is written,
/// every exception — including the undefined-instruction exception a stray
/// float opcode raises — lands on an address that has nothing to do with the
/// handlers, which reads as a hang with no output at all.
fn install_vectors() -> u32 {
    let table = core::ptr::addr_of!(__vector_table_start) as u32;
    unsafe {
        core::arch::asm!("mcr p15, 0, {0}, c12, c0, 0", in(reg) table);
        core::arch::asm!("isb");
    }
    let mut vbar: u32 = 0;
    unsafe { core::arch::asm!("mrc p15, 0, {0}, c12, c0, 0", out(reg) vbar) };
    vbar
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

/// What the boot log calls this platform.
///
/// The board and the model are different machines, and a log that names the
/// wrong one is worse than no name: on the board the milestone
/// `qemu:realview-pb-a8` would claim a QEMU run that never happened.
#[cfg(feature = "rk2918")]
const BOOT_PLATFORM_LABEL: &str = "board:tb176fl-rk2906";
#[cfg(not(feature = "rk2918"))]
const BOOT_PLATFORM_LABEL: &str = "qemu:realview-pb-a8";

/// The console used by the kernel, selected at compile time.
///
/// The choice lives in the UART module, so that every path that writes to
/// the console — the boot log, the panel milestone, the exception handler —
/// writes to the **same** port.
use texet_kernel::uart::Console;

fn make_console() -> Console {
    #[cfg(feature = "rk2918")]
    {
        // **UART1** — the board's console.
        //
        // Not UART0: the board's factory kernel brings its console up as
        // `ttyS1` (`console=ttyS1,115200n8n`), and the loader's own banner
        // arrives on the same port, which is the one wired to the TX/RX test
        // pads (`E-027`, `E-049`, `E-101`).
        //
        // The port is **not re-initialised**. The loader configured it before
        // it jumped, and that configuration is hardware state that survives
        // the jump; writing the baud divisor again would be a guess, and a
        // wrong guess is the one mistake that makes the console disappear
        // exactly when it is needed.
        Rk2918Uart::console()
    }
    #[cfg(not(feature = "rk2918"))]
    {
        let mut uart = Pl011Uart::new();
        uart.init();
        uart
    }
}

/// The console for paths that must not re-initialise the UART.
///
/// The exception handler uses this: re-initialising the UART from inside an
/// exception is at best pointless and at worst hides the very fault that is
/// being reported.
/// Prints what one refresh produced: the waveform it was driven with, the
/// duration the hardware reported, the geometry it was programmed with and
/// how much of the picture the table predicts it moves.
///
/// `label` goes right after `panel: ` — empty for the **reader's page** (the
/// QEMU smoke test reads that line) and a name for the residue
/// experiment's own refreshes, so the log says which refresh a line is
/// about.
fn report_refresh<W: Uart>(w: &mut UartWriter<'_, W>, label: &str, panel: &display::PanelProbe) {
    if panel.drive == display::PanelDrive::Mmio {
        // The panel was driven over the **real** registers: there is no
        // recorded sequence to show, only what the hardware said.
        let _ = w.write_str("panel: ");
        let _ = w.write_str(label);
        let _ = w.write_str("hw=mmio");
        if let Some(report) = &panel.hw {
            let _ = w.write_str(" ");
            let _ = w.write_str(&report.describe());
        }
        let _ = w.write_str(if panel.real_waveform {
            " waveform=container"
        } else {
            " waveform=synthetic"
        });
        // The refresh's own duration, and **what one phase of it costs**.
        //
        // The duration is measured on the board (between the `GO` word and
        // the frame-done bit); the phase count is the board's own
        // (`E-280`), so the ratio is the duration of a single phase —
        // the number the simulator's cost model needs and could not have
        // while the kernel had no clock (`E-295`).
        if let Some(report) = &panel.hw
            && let Some(ns) = report.refresh_ns
        {
            let phases = u64::from(panel.phases.max(1));
            let _ = w.write_str(" per-phase=");
            let _ = write_dec(&mut *w, (ns / phases / 1_000_000) as u32);
            let _ = w.write_str(" ms over ");
            let _ = write_dec(&mut *w, panel.phases);
            let _ = w.write_str(" phases");
        }
        let _ = w.write_str("\n");
    } else {
        let _ = w.write_str("panel: ");
        let _ = w.write_str(label);
        let _ = write_dec(&mut *w, panel.writes.len() as u32);
        let _ = w.write_str(" writes seq=");
        let _ = w.write_str(if panel.sequence_ok {
            "factory"
        } else {
            "MISMATCH"
        });
        let _ = w.write_str(" offs=");
        for (index, (offset, _)) in panel.writes.iter().enumerate() {
            if index > 0 {
                let _ = w.write_str(",");
            }
            let mut buf = [0u8; 2];
            let v = *offset;
            buf[0] = b"0123456789abcdef"[(v >> 4) as usize & 0xF];
            buf[1] = b"0123456789abcdef"[v as usize & 0xF];
            let _ = w.write_str(core::str::from_utf8(&buf).unwrap_or("??"));
        }
        // Which waveform the panel was driven with: the panel's own container
        // (parsed out of the EBC window on the board) or the synthetic fallback.
        let _ = w.write_str(if panel.real_waveform {
            " waveform=container"
        } else {
            " waveform=synthetic"
        });
        // The mode the **plan** chose — the refresh's intent, which is what
        // decides the tone the driver carries (the opposite extreme for a
        // full refresh, the page's previous tone for a differential one).
        if let Some(mode) = panel.mode {
            let _ = w.write_str(" mode=");
            let _ = w.write_str(match mode {
                RefreshMode::Full => "full",
                RefreshMode::Partial => "partial",
                RefreshMode::FastMono => "fastmono",
            });
        }
        let _ = w.write_str("\n");
    }
    {
        // The geometry the EBC was programmed with, and the drive codes.
        let _ = w.write_str("panel: ");
        let _ = w.write_str(label);
        let _ = w.write_str("geometry=");
        let _ = write_dec(&mut *w, panel.width);
        let _ = w.write_str("x");
        let _ = write_dec(&mut *w, panel.height);
        let _ = w.write_str(" words=");
        let _ = write_dec(&mut *w, panel.words);
        let _ = w.write_str(" irq=0x");
        let _ = write_hex(&mut *w, panel.status);
        let _ = w.write_str(" img=");
        let _ = w.write_str(if panel.image_address_ok { "ok" } else { "BAD" });
        let _ = w.write_str(" codes=");
        let _ = write_dec(&mut *w, panel.code_bytes);
        let _ = w.write_str("/");
        let _ = write_dec(&mut *w, panel.phases);
        let _ = w.write_str("ph win=0x");
        let _ = write_hex(&mut *w, panel.window_word);
        let _ = w.write_str("\n");
    }
    {
        // **How much of the picture the table predicts the refresh moves.**
        //
        // A pixel the board's own table leaves alone keeps its tone — ghost
        // included — so a refresh that changes little is predicted to move
        // few pixels (`E-282`). The key `moved=` stays for the old captures
        // to parse; the number is the **mask prediction**, not a measurement
        // of the glass (§135): board70 printed 480000/480000 with the glass
        // moving no ink. The observation is the photograph's.
        let _ = w.write_str("panel: ");
        let _ = w.write_str(label);
        let _ = w.write_str("moved=");
        let _ = write_dec(&mut *w, panel.moved_pixels);
        let _ = w.write_str("/");
        let _ = write_dec(&mut *w, panel.width * panel.height);
        let _ = w.write_str("\n");
    }
}

fn make_console_raw() -> Console {
    texet_kernel::uart::console_raw()
}

pub(crate) fn write_line(s: &str) {
    let mut console = make_console();
    let mut w = UartWriter::new(&mut console);
    let _ = writeln!(w, "{s}");
}

/// Writes `value` as eight lowercase hex digits.
///
/// Allocation-free on purpose: the exception handler uses it, and an
/// exception can arrive when the heap is exhausted.
fn write_hex(w: &mut impl Write, value: u32) -> core::fmt::Result {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    for shift in (0..8).rev() {
        w.write_char(HEX[((value >> (shift * 4)) & 0xF) as usize] as char)?;
    }
    Ok(())
}

/// Writes `value` as decimal digits.
fn write_dec(w: &mut impl Write, value: u32) -> core::fmt::Result {
    let mut buf = [0u8; 10];
    let mut n = 0usize;
    let mut v = value;
    loop {
        buf[n] = b'0' + (v % 10) as u8;
        v /= 10;
        n += 1;
        if v == 0 {
            break;
        }
    }
    for i in (0..n).rev() {
        w.write_char(buf[i] as char)?;
    }
    Ok(())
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
    if let Some(loc) = info.location() {
        write_line(loc.file());
        let mut buf = [0u8; 12];
        let mut n = 0usize;
        let mut v = loc.line();
        while v > 0 && n + 1 < buf.len() {
            buf[n] = b'0' + (v % 10) as u8;
            v /= 10;
            n += 1;
        }
        buf[..n].reverse();
        write_line(core::str::from_utf8(&buf[..n]).unwrap_or("?"));
    }
    write_line("KERNEL_PANIC_HALT");
    halt()
}
