//! The kernel's code, split so that the **host** can test it.
//!
//! # Why this crate exists
//!
//! The kernel was one binary: `main.rs` held the boot path, the display
//! path, the heap, the UART and the vector table together. The gate could
//! therefore only *build* it — the pure logic in it (the heap's accounting,
//! the panel driver's register sequence, the reader's numbers, the shape of
//! the boot trace) had **no** way to be checked without a device, without
//! QEMU and without parsing a serial log. That was a hole in the gate
//! (audit **G-05**), and it was a hole in the *most* important part of the
//! tree: the code that runs before anything else.
//!
//! So the kernel is a **library** plus a **binary**:
//!
//! * this library holds the code that can be checked — the display path,
//!   the heap, the reader, the UART, the vector table and the boot trace;
//! * `main.rs` is the binary: the entry point, the exception handling, the
//!   FPU probe, the `.bss`/`.data` initialisation and the boot sequence
//!   that ties them together.
//!
//! The library is `no_std` for the target and carries `std` **only** under
//! `cfg(test)`, which is the standard way to let a `no_std` crate be tested
//! on the host.
//!
//! # What the host can now check
//!
//! * the panel driver writes the factory's register sequence (the same
//!   fact the QEMU smoke test checks on the booted kernel);
//! * the reader opens the built-in book, paginates it and finds the probe
//!   word (the same numbers the boot trace prints);
//! * the boot trace has the exact shape it is supposed to have — the
//!   milestones, in order, with the sentinel at the end;
//! * the heap allocates what it says it allocates.
//!
//! What it still cannot check is the part that needs the silicon: the
//! exception vectors, the FPU probe, the MMIO reads and the panel's own
//! behaviour. That is what QEMU is for.

#![cfg_attr(not(test), no_std)]
#![allow(unsafe_code)]

extern crate alloc;

#[cfg(test)]
extern crate std;

pub mod bootinfo;
pub mod display;
pub mod heap;
pub mod loader_reboot;
#[cfg(feature = "panel-hw")]
pub mod panel_hw;
pub mod reader;
pub mod trace;
pub mod uart;
pub mod vcom_hw;
pub mod vectors;
