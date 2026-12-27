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
//! * the reader imports the card's book, paginates it and finds the probe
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

/// The **board-only** features drive real silicon: the panel's registers, the
/// VCOM rail's I²C controller, the waveform window and the board's own
/// console all live at physical addresses that exist **only** on the teXet
/// TB-176FL. A host build of them cannot work — the first access faults, and
/// a fault inside a test run is a segfault that says nothing whatever about
/// the code under test.
///
/// So the combination is refused **at compile time**: a host build of a
/// board-only feature is a mistake, and the mistake must be a compiler
/// message, not a crash. The bare-metal target (`armv7a-none-eabihf`) is the
/// only one these features are meant for — the board build and the QEMU smoke
/// test both use it.
///
/// The host's **own** coverage does not depend on them: the logic these
/// features switch over (the rail's sequence, the probe, the panel's
/// register order) is tested against a recording bus in the default build,
/// which is why the features are *off* by default.
#[cfg(all(
    not(target_os = "none"),
    any(
        feature = "rk2918",
        feature = "panel-hw",
        feature = "vcom-probe",
        feature = "i2c-scan",
        feature = "ebc-window",
        feature = "atag-block",
    )
))]
compile_error!(
    "a board-only feature cannot be built for the host: `rk2918`, `panel-hw`, \
     `vcom-probe`, `i2c-scan`, `ebc-window` and `atag-block` name addresses that \
     exist only on the teXet TB-176FL, and a host build would fault on the first \
     access instead of reaching a chip. Build them for `armv7a-none-eabihf` — the \
     bare-metal target the board and the QEMU smoke test use."
);

#[cfg(all(
    feature = "vcom-held",
    any(
        feature = "qemu",
        feature = "vcom-probe",
        feature = "vcom-sweep",
        feature = "i2c-scan",
        feature = "bus-observe-early",
        all(target_os = "none", not(all(feature = "rk2918", feature = "panel-hw"))),
    )
))]
compile_error!(
    "vcom-held requires the RK2918 panel on bare metal and excludes diagnostics and QEMU"
);

#[cfg(feature = "vcom-held")]
const _: () = {
    assert!(option_env!("TEXET_VCOM_SWEEP").is_none());
    assert!(option_env!("TEXET_DIAG_PATTERN").is_none());
    if let Some(count) = option_env!("TEXET_EXPERIMENTS") {
        assert!(matches!(count.as_bytes(), b"1"));
    }
    if let Some(repeat) = option_env!("TEXET_REPEAT") {
        assert!(matches!(repeat.as_bytes(), b"1"));
    }
};

#[cfg(all(feature = "vcom-held", target_os = "none"))]
const _: () = {
    assert!(matches!(env!("TEXET_VCOM_MV").as_bytes(), b"1730"));
    assert!(!env!("TEXET_VCOM_SOURCE").is_empty());
};

extern crate alloc;

#[cfg(test)]
extern crate std;

pub mod board;
pub mod bootinfo;
pub mod clock;
pub mod display;
pub mod frame;
pub mod heap;
pub mod i2c_scan;
pub mod loader_reboot;
#[cfg(any(feature = "panel-hw", all(test, feature = "vcom-held")))]
mod panel_control;
#[cfg(feature = "panel-hw")]
pub mod panel_hw;
pub mod reader;
pub mod trace;
pub mod uart;
pub mod vcom_hw;
#[cfg(all(target_arch = "arm", target_os = "none"))]
pub mod vectors;
