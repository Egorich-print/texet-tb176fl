//! The **port surface**: every number a different board has to supply, in one
//! place.
//!
//! # Why this module exists
//!
//! A port to another book is not a rewrite. The kernel's seams are already
//! generic - `Uart`, `Counter`, `EbcHal`, `PowerPath`, `PanelBackend` - and the
//! SoC's own code lives in `texet_platform_rk29`. What a porter has to change is
//! the **board's numbers**: which register block the EBC sits at, which timer is
//! the clocksource, which GPIO drives the panel's power, what the glass's
//! geometry is, and where the loader stages the waveform container.
//!
//! Those numbers used to be scattered across half a dozen modules, which made
//! the real size of a port impossible to see. They are gathered here and
//! **referenced**, never copied: every field points at the constant that already
//! owns the number, so there is still exactly one source for each.
//!
//! # What a port must supply
//!
//! Add one `pub const` of [`Board`] and point the kernel at it. The compiler then
//! takes the porter to every place that assumed the teXet's numbers.
//!
//! # What this module is not
//!
//! It is not a device tree and it does not discover anything. A board that
//! cannot state these numbers at compile time is a board this kernel does not
//! support yet - the boot sequence has no probing in it, by design
//! (`docs/BOOT-ARCHITECTURE-DECISION.md`).

use texet_platform_rk29::bringup::{CABC_ENABLE_GPIO, GpioPin, PANEL_POWER_GPIO, VCOM_GPIO};
use texet_platform_rk29::{clock as rk29_clock, regs};

/// One register block the board's driver programs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mmio {
    /// The block's physical base - the address the CPU writes to, since this
    /// kernel runs without an MMU.
    pub base: u32,
    /// The block's size in bytes.
    pub size: u32,
}

/// The glass.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Panel {
    /// Pixels per line.
    pub width: u32,
    /// Lines.
    pub height: u32,
}

/// The pins the panel's power path is wired to.
///
/// Each is the pin as the platform crate names it; the **polarity** is the
/// board's own and is stated here rather than guessed at the call site.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PanelPins {
    /// The panel's power / standby line. **Active low**: low is powered
    /// (`bringup::PANEL_POWER_GPIO`, `VERIFIED` from the factory's own code).
    pub power: GpioPin,
    /// The CABC (content-adaptive backlight) enable line.
    pub cabc_enable: GpioPin,
    /// The VCOM control line - the bias is connected to the glass by this pin.
    pub vcom_control: GpioPin,
}

/// A board this kernel can be built for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Board {
    /// What the boot log calls it.
    pub name: &'static str,
    /// The SoC as the boot log names it.
    pub soc: &'static str,
    /// The glass.
    pub panel: Panel,
    /// The EBC - the panel's own controller.
    pub ebc: Mmio,
    /// The timer the clock measures (`clock::Source::Timer3` on this board).
    pub timer: Mmio,
    /// Where the loader stages the waveform container before it hands over
    /// (`E-210`).
    pub waveform_window: Mmio,
    /// The panel's power pins.
    pub pins: PanelPins,
}

/// The teXet TB-176FL - this project's own book.
///
/// Every field is a **reference** to the constant that owns the number: the
/// port surface is a view of the tree, not a second copy of it.
pub const TB176FL: Board = Board {
    name: "texet-tb176fl",
    soc: "rk2906",
    panel: Panel {
        width: 600,
        height: 800,
    },
    ebc: Mmio {
        base: regs::EBC_BASE,
        size: regs::EBC_SIZE,
    },
    timer: Mmio {
        base: rk29_clock::TIMER3_BASE,
        size: rk29_clock::TIMER_SIZE,
    },
    waveform_window: Mmio {
        base: regs::WAVEFORM_WINDOW_BASE,
        size: regs::WAVEFORM_WINDOW_SIZE,
    },
    pins: PanelPins {
        power: PANEL_POWER_GPIO,
        cabc_enable: CABC_ENABLE_GPIO,
        vcom_control: VCOM_GPIO,
    },
};

// ---------------------------------------------------------------------------
// The host tests
// ---------------------------------------------------------------------------

/// The **host** tests of this module.
///
/// The file lives in `tests/` - next to the crate's other test files - and is
/// pulled in here as a **module**, so the gate that actually runs
/// (`cargo test --lib`) executes it.
#[cfg(test)]
#[path = "../tests/board.rs"]
mod board_tests;
