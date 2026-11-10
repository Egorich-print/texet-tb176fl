//! The ARMv7-A exception vector table.
//!
//! # Why this is assembly
//!
//! On ARMv7-A the CPU does **not** read a handler *address* out of the
//! vector table. It computes `VBAR + offset` for the exception it took and
//! **executes the instruction it finds there**. Every slot therefore holds a
//! branch, not a pointer — the same shape Linux's `vectors.S` uses.
//!
//! A table of `LONG(handler)` values looks plausible and is silently wrong:
//! the CPU lands on the slot, executes the handler's address as an opcode,
//! and the resulting undefined instruction sends it back to the table. The
//! symptom is a board that restarts itself in a loop and never says why.
//!
//! # The layout
//!
//! ARMv7-A fixes the offsets; they are not the ARMv7-M ones:
//!
//! | offset | vector                          |
//! |--------|---------------------------------|
//! | 0x00   | reset                           |
//! | 0x04   | undefined instruction           |
//! | 0x08   | supervisor call                 |
//! | 0x0C   | prefetch abort                  |
//! | 0x10   | data abort                      |
//! | 0x14   | reserved                        |
//! | 0x18   | IRQ                             |
//! | 0x1C   | FIQ                             |
//! | 0x20+  | reserved                        |
//!
//! There is **no initial stack pointer word** here: that is the ARMv7-M
//! convention, not ARMv7-A's. The reset trampoline loads SP itself.

use core::arch::global_asm;

// The table lives in a section of its own, and the **linker script** is what
// puts it at the handover address (`firmware/kernel/linker/board.ld`).
//
// One thing about the block is worth knowing, because it is invisible until
// it is fatal: the `.section` directive below is honoured by the **release**
// profile (LTO) and **not** by the dev profile, where the block does not
// reach the object file's section list at all and the dev ELF carries no
// table. The dev build is not broken for its own purpose — QEMU jumps to
// the ELF's entry point and never reads a reset vector — but a dev build is
// **not** a board image, and the difference is silent.
//
// So the board image is always the **release** one, and
// `scripts/build-board-image.sh` is the only way to make it.
global_asm!(
    ".section .vector_table, \"ax\"",
    ".align 2",
    "    b   Reset",    /* 0x00 reset */
    "    b   Vector01", /* 0x04 undefined instruction */
    "    b   Vector02", /* 0x08 supervisor call */
    "    b   Vector03", /* 0x0C prefetch abort */
    "    b   Vector04", /* 0x10 data abort */
    "    b   Vector05", /* 0x14 reserved */
    "    b   Vector06", /* 0x18 IRQ */
    "    b   Vector07", /* 0x1C FIQ */
    "    b   Vector08", /* 0x20 reserved */
    "    b   Vector09", /* 0x24 reserved */
    "    b   Vector10", /* 0x28 reserved */
    "    b   Vector11", /* 0x2C reserved */
    "    b   Vector12", /* 0x30 reserved */
    "    b   Vector13", /* 0x34 reserved */
    "    b   Vector14", /* 0x38 reserved */
    "    b   Vector15", /* 0x3C reserved */
);
