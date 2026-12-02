//! Typed RK29xx hardware abstraction for the teXet TB-176FL.
//!
//! This crate is the `platform-rk29` work package of MISSION-002: a `no_std`,
//! dependency-free HAL whose **register map contains only addresses and
//! offsets that the reconstruction actually verified**. Every constant cites
//! its evidence — the factory kernel's own board data and disassembled EBC
//! driver, or the public RK2918 tree. Where the evidence stops, the map
//! stops.
//!
//! # What is verified vs what is not
//!
//! * The EBC subsystem (registers, IRQ, waveform window, clocks) is anchored
//!   in the **factory kernel's board data** — see
//!   `research/eink/EPD-ABI-AND-MODES.md` §5–§6. This is the strongest
//!   evidence class available short of the physical device.
//! * Other RK29xx peripherals (UART, I2C, …) are mapped in
//!   `research/rk29-reference/RK2918-PERIPHERAL-MAP.md` from the public tree.
//!   They are deliberately **absent** from this crate's write surface: the
//!   tree is the SDK, not this board, and ADR 0009 (no unverified MMIO
//!   writes) outranks completeness.
//! * Nothing in this crate writes to hardware on its own. MMIO access exists
//!   only behind [`backend::MmioBackend`], which must be instantiated
//!   deliberately on real hardware; the host path uses
//!   [`backend::SimulatorBackend`].
//!
//! # Layout
//!
//! * [`regs`] — the verified constant map.
//! * [`handover`] — the board's **handover contract** in Vivanta's shape:
//!   the memory map, the MMIO regions and the interrupt controller of this
//!   board, each entry citing the evidence ID it was measured from
//!   (ADR 0013, phase 1).
//! * [`mode`] — the 13 refresh-mode ids and their dispatch evidence.
//! * [`ebc`] — typed register values and the driver core, exercised through
//!   the [`ebc::EbcHal`] seam.
//! * [`waveform`] — the waveform-container parser (structure only; the
//!   vendor record compression is an explicit open item).
//! * [`nand`] — the verified NAND facts of this board: the controller's
//!   window, the pins, and the flash table the factory driver matches a chip
//!   against. Facts only; the controller's command set itself is in
//!   [`nand_read`].
//! * [`nand_read`] — the controller's **command set**, read out of the loader
//!   blob: the controller's own opcodes (not the NAND opcodes behind them),
//!   the register offsets, the flags word and the row/column address latches,
//!   and a read-only page reader that issues them in the factory's order.
//! * [`board`] — the board's own configuration, read out of the factory
//!   kernel: the I2C clients and their addresses, the GPIOs the board
//!   requests by name, the touch controller's family and the E-Ink
//!   controller's control pins. The RK29 SDK has no device tree, so all of
//!   it is compiled into the kernel.
//! * [`touch`] — the touch controller's **wire protocol**, as the factory
//!   driver speaks it: the two I²C transfers, the 13-byte report page, the
//!   scaling, and the quarter turn between the controller's landscape space
//!   and the portrait panel.
//! * [`vcom`] — the panel's **high-voltage rail**: the TPS65185 on `i2c-1`
//!   at `0x68`, its enable register, the computed VCOM voltage code and the
//!   order the factory powers it down in (the rail goes first, the GPIOs
//!   after).
//! * [`i2c`] — the RK29 **I²C controller**: the four controllers' physical
//!   bases and IRQs, the register map, the divider arithmetic and the
//!   transfer sequence the factory driver performs — including the repeated
//!   START that makes a register read a single transaction.
//! * [`iomux`] — the GRF's **pin mux**: the twelve iomux registers, their
//!   pin ranges, the two-bit function field, and the fact that function 0 is
//!   GPIO — which is what the registers hold after a reset, so the kernel
//!   drives its GPIOs without ever writing the mux.
//! * [`clock`] — the board's **time base**: the RK29's timers, their
//!   register map, the CRU's clock gates and the *nominal* rates the
//!   factory's own boot log prints. The rate the kernel actually runs on is
//!   **measured**, in the kernel, against the console.
//! * [`mmio`] — the single module allowed to touch raw pointers.
//! * [`backend`] — simulator and MMIO implementations of [`ebc::EbcHal`].
//! * [`bringup`] — the panel's own power-up: the EBC's bus clock, the bus
//!   mux and the panel's power lines, in the factory's order.
//! * [`dspram`] — the **phase table** the EBC scans out of its DSP RAM: the
//!   aperture's real size (4 KiB), the 64-byte phase chunk, the per-page
//!   copy the factory's `ebc_frame_start` performs, and the register tail
//!   that belongs to a page.

#![cfg_attr(not(feature = "std"), no_std)]
#![deny(unsafe_code)]

// Host tests link std even when the crate itself builds no_std (the
// portability gate builds without `cfg(test)`, so the firmware path never
// sees this).
#[cfg(test)]
extern crate std;

#[allow(unsafe_code)]
pub mod backend;
pub mod battery;
pub mod board;
pub mod bringup;
// The timer's control and count registers are device registers: the
// factory's own driver puts a `dsb sy` between its writes to them, and
// this module does the same.
#[allow(unsafe_code)]
pub mod clock;
pub mod dspram;
pub mod ebc;
pub mod frontlight;
pub mod handover;
pub mod i2c;
pub mod iomux;
pub mod lutcodec;
pub mod mmio;
pub mod mode;
pub mod nand;
pub mod nand_read;
pub mod regs;
pub mod rtc;
pub mod touch;
pub mod vcom;
pub mod waveform;
