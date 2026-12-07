//! The board's **time base**: the RK29's timers and the CRU gates that
//! clock them.
//!
//! # Why this module exists
//!
//! The kernel had **no tick source** at all. Every delay was a spin loop
//! calibrated with the *factory's* `LOOPS_PER_USEC 13` — a number that
//! belongs to the factory's own loop body, on a CPU clock nobody ever
//! measured. On the real board a nominal 40 ms pause took **8.3 s**
//! (`research/boot/CLOCK.md`).
//!
//! This module is the **register half** of the fix: the timers this board
//! has, the registers inside them, and the CRU's clock gates. The
//! *measurement* half — how fast the timer actually ticks — lives in the
//! kernel (`firmware/kernel/src/clock.rs`), because measuring it needs the
//! console.
//!
//! # The timers
//!
//! | block | physical | what the factory uses it for |
//! |---|---|---|
//! | timer 0 | `0x2003_8000` | the **boot-reason hand-over** — the loader reads its counter |
//! | timer 1 | `0x2003_A000` | the loader's tick timer |
//! | timer 2 | `0x2004_4000` | the kernel's **clock event** |
//! | timer 3 | `0x2004_8000` | the kernel's **clocksource** |
//!
//! `VERIFIED` — the factory kernel's own iomap table (file `0x1E908`) and
//! its timer driver, which programs timer 2 and timer 3 and reads timer 3
//! as its clocksource (`rk29_timer_init`, file `0x4D90`).
//!
//! ⚠ **Timer 0 is not ours.** Its counter is where the boot reason crosses
//! the reset into the loader (`research/boot/LOADER-HANDOVER-FAILURE.md`),
//! and the loader reads it on every start. Nothing here may disturb it.
//!
//! # The registers inside one timer
//!
//! The factory's driver is the only description of these registers that
//! exists, so the map below is read out of it:
//!
//! | offset | what | evidence |
//! |---|---|---|
//! | `0x00` | the **count register** — the value the counter starts from | the factory writes `0xFFFF_FFFF` into it for free-running (`rk29_timer_init`, file `0x4D90`) |
//! | `0x04` | the **running count** — it counts **down** | the factory's read inverts it (`mvn`, `rk29_timer_read`, file `0x3448C`) and its scheduler clock adds the difference, so the raw value must fall |
//! | `0x08` | the **control** register | the factory writes `6`, then the count, then `5` for free-running and `6`, the count, `3` for one-shot (`rk29_timer_set_next_event`, file `0x34414`) |
//! | `0x0C` | the **status** register — read in the interrupt handler | `rk29_timer_clockevent_interrupt`, file `0x34450` |
//!
//! ⚠ **What the control bits mean is `UNKNOWN`.** The factory writes the
//! *values* `6`, `5` and `3`; nothing in the recovered binaries names the
//! bits. What is `VERIFIED` is the **sequence** and the **values**, and
//! this module reproduces exactly those — it never writes a bit pattern the
//! factory did not write.
//!
//! # The clock gate
//!
//! The timers are gated by the CRU, and the gate is **active low**: the
//! factory's own generic gate writer `gate_mode` (file `0x34930`) decodes a
//! gate id into `register = (id >> 5) * 4 + 0x5C` and `bit = id & 0x1F`,
//! then **clears** the bit to enable the clock (`bic`) and sets it to
//! disable it (`orr`). `VERIFIED` (the factory's own code).
//!
//! The **timer 3** gate id is **69**. `VERIFIED` — the factory's clock
//! object for `timer3` (file `0x4E2870`) carries the id at `+0x44`, and the
//! same field gives **64** for `uart1` (file `0x4E1B50`) and **76** for
//! `i2c1` (file `0x4E31D0`) — the three ids the public RK2918 tree's
//! `cru_clk_gate` enum names `CLK_GATE_UART1`, `CLK_GATE_I2C1` and (by
//! position) `CLK_GATE_TIMER3`. Two independent sources agree.
//!
//! So timer 3's clock is **bit 5 of `CLKGATE2_CON`** (`CRU + 0x64`).

use crate::mmio::MmioWindow;

// ---------------------------------------------------------------------------
// The timer blocks
// ---------------------------------------------------------------------------

/// The board's **timer 0** — physical `0x2003_8000`.
///
/// `VERIFIED` — the factory kernel's iomap table (file `0x1E908`) and the
/// public RK2918 tree's `RK29_TIMER0_PHYS`. The loader reads this block's
/// counter on every start: it is where the boot reason crosses the reset
/// (`research/boot/LOADER-HANDOVER-FAILURE.md`).
pub const TIMER0_BASE: u32 = 0x2003_8000;

/// The board's **timer 1** — physical `0x2003_A000`.
///
/// `VERIFIED` — the factory kernel's iomap table (file `0x1E908`) and the
/// public RK2918 tree's `RK29_TIMER1_PHYS`.
pub const TIMER1_BASE: u32 = 0x2003_A000;

/// The board's **timer 2** — physical `0x2004_4000`.
///
/// `VERIFIED` — the factory kernel's iomap table (file `0x1E908`); the
/// factory uses this timer as its **clock event** device
/// (`rk29_timer_init`, file `0x4D90`).
pub const TIMER2_BASE: u32 = 0x2004_4000;

/// The board's **timer 3** — physical `0x2004_8000`.
///
/// `VERIFIED` — the factory kernel's iomap table (file `0x1E908`); the
/// factory uses this timer as its **clocksource** (`rk29_timer_init`, file
/// `0x4D90`: it is the timer whose counter `rk29_timer_read` reads).
pub const TIMER3_BASE: u32 = 0x2004_8000;

/// The size of one timer block — 16 KiB.
///
/// `VERIFIED` — the public RK2918 tree's `RK29_TIMER3_SIZE` (`SZ_16K`); the
/// factory only ever touches the first sixteen bytes of the block.
pub const TIMER_SIZE: u32 = 0x0000_4000;

// ---------------------------------------------------------------------------
// The register map
// ---------------------------------------------------------------------------

/// Offset of the **count register** — the value the counter starts from.
///
/// `VERIFIED` — the factory writes the free-running preload `0xFFFF_FFFF`
/// here (`rk29_timer_init`, file `0x4D90`) and the one-shot deadline here
/// (`rk29_timer_set_next_event`, file `0x34414`).
pub const TMR_COUNT: u16 = 0x00;

/// Offset of the **running count** — the value the hardware counts down.
///
/// `VERIFIED` — the factory's clocksource read is `ldr r0, [r3, #-0xffb]`
/// with `r3 = 0xfed48fff`, i.e. `0xfed48004` = timer 3's base `+ 0x04`
/// (`rk29_timer_read`, file `0x3448C`).
pub const TMR_RUNNING_COUNT: u16 = 0x04;

/// Offset of the **control** register.
///
/// `VERIFIED` — `rk29_timer_init` writes it at `0xfed48008` = timer 3's
/// base `+ 0x08` (file `0x4D90`).
pub const TMR_CTRL: u16 = 0x08;

/// Offset of the **status** register.
///
/// `VERIFIED` — the factory's clock-event interrupt handler reads it at
/// `0xfed4400c` = timer 2's base `+ 0x0c`
/// (`rk29_timer_clockevent_interrupt`, file `0x34450`).
pub const TMR_STATUS: u16 = 0x0C;

/// The control value the factory writes **before** the count register.
///
/// `VERIFIED` — the factory writes `6` first, then the count, then the
/// mode (`rk29_timer_init`, file `0x4D90`; `rk29_timer_set_next_event`,
/// file `0x34414`). The **meaning** of the value is `UNKNOWN`.
pub const CTRL_ARM: u32 = 6;

/// The control value the factory writes to make the timer **free-run**.
///
/// `VERIFIED` — `rk29_timer_init` writes `5` after the `0xFFFF_FFFF`
/// preload (file `0x4D90`). The **meaning** of the value is `UNKNOWN`.
pub const CTRL_FREE_RUNNING: u32 = 5;

/// The control value the factory writes to make the timer fire **once**.
///
/// `VERIFIED` — `rk29_timer_set_next_event` writes `3` after the deadline
/// (file `0x34414`). The **meaning** of the value is `UNKNOWN`.
pub const CTRL_ONE_SHOT: u32 = 3;

/// The count the factory preloads for **free-running**.
///
/// `VERIFIED` — `mov r2, #0; mvn r2, #0; str r2, [r3, #-0xfff]`
/// (`rk29_timer_init`, file `0x4D90`).
pub const FREE_RUNNING_COUNT: u32 = 0xFFFF_FFFF;

// ---------------------------------------------------------------------------
// The CRU's clock gates
// ---------------------------------------------------------------------------

/// The **clock and reset unit** — physical `0x2000_0000`.
///
/// `VERIFIED` — the factory addresses the CRU through exactly this base
/// (`mov r3, #0x20000000`, file `0x4917C4`).
pub const CRU_BASE: u32 = 0x2000_0000;

/// Offset of `CLKGATE2_CON` inside the CRU.
///
/// `VERIFIED` — the factory's `gate_mode` (file `0x34930`) computes a
/// gate's register as `(gate_id >> 5) * 4 + 0x5C`; gate id 69 (timer 3)
/// gives `(69 >> 5) * 4 + 0x5C = 0x64`. CORROBORATED — the public RK2918
/// tree's `cru.h` names that register `CRU_CLKGATE2_CON`.
pub const CRU_CLKGATE2_OFFSET: u16 = 0x64;

/// Offset of the first **clock-select** register, `CLKSEL0_CON`.
///
/// `VERIFIED` - `research/rk29-reference/RK2918-PERIPHERAL-MAP.md:275` gives the
/// block as `CLKSEL0..17_CON` at `0x14..0x58`, straight out of the tree's
/// `cru.h:269-298`. Each register carries a source select and the divider of
/// the clocks that hang off it; the *field* for one clock is what the project
/// has not mapped yet (`research/boot/CLOCK.md:503`).
pub const CRU_CLKSEL0_OFFSET: u16 = 0x14;

/// How many `CLKSEL` registers the block has.
pub const CRU_CLKSEL_COUNT: u16 = 18;

/// The **timer 3** clock's gate id — **69**.
///
/// `VERIFIED` — the factory's clock object for `timer3` (file `0x4E2870`)
/// carries it at `+0x44`; the same field carries 64 for `uart1` (file
/// `0x4E1B50`) and 76 for `i2c1` (file `0x4E31D0`), and the public RK2918
/// tree's `cru_clk_gate` enum names those two `CLK_GATE_UART1` and
/// `CLK_GATE_I2C1`.
pub const TIMER3_CLOCK_GATE_ID: u8 = 69;

/// The **timer 3** clock's gate bit — **bit 5** of [`CRU_CLKGATE2_OFFSET`].
///
/// `VERIFIED` — `69 & 0x1F = 5`, with the decode read out of the factory's
/// own `gate_mode` (file `0x34930`).
pub const TIMER3_CLOCK_GATE_BIT: u32 = 1 << 5;

/// The CRU register a clock-gate id lives in: `(id >> 5) * 4 + 0x5C`.
///
/// `VERIFIED` — the factory's `gate_mode` (file `0x34930`):
/// `asr r0, r3, #5` → `lsl r0, r0, #2` → `add r0, r0, #0x5c`.
pub const fn gate_register_offset(id: u8) -> u16 {
    ((id as u16) >> 5) * 4 + 0x5C
}

/// The CRU bit a clock-gate id lives in: `id & 0x1F`.
///
/// `VERIFIED` — the factory's `gate_mode` (file `0x34930`):
/// `and r3, r3, #0x1f`.
pub const fn gate_bit(id: u8) -> u32 {
    1u32 << (id & 0x1F)
}

// ---------------------------------------------------------------------------
// The nominal rates
// ---------------------------------------------------------------------------

/// The **nominal** rate of `pclk_periph` — **36 MHz**.
///
/// `VERIFIED` — the factory kernel's own boot log prints the whole tree:
/// `Clocking rate (apll/dpll/cpll/gpll/core/aclk_cpu/hclk_cpu/pclk_cpu/
/// aclk_periph/hclk_periph/pclk_periph): 300/135/300/288/300/150/75/37/
/// 144/72/36 MHz` (`research/boot/live/factory-boot-20261109.txt`, line
/// 31).
///
/// ⚠ This is a **nominal** number: it is what the factory's clock tree
/// says at boot, not something this kernel measured. It is used as the
/// **cross-check** for the measurement, never as the measurement.
pub const PCLOCK_PERIPH_HZ: u64 = 36_000_000;

/// The **nominal** rate of the **timer 3** clock — **36 MHz**.
///
/// `INFERRED` — timer 3's parent is `pclk_periph`: the factory's
/// `rk29_timer_init` (file `0x4D90`) takes the `pclk_periph` clock and
/// calls `clk_set_parent` on the `timer3` clock with it (the two names are
/// the factory's own strings, file `0x457A44` and `0x457A4B`). A clock
/// with no recalculate function inherits its parent's rate verbatim (the
/// factory's `__clk_recalc`, file `0x352D8`), and timer 3's clock object
/// carries only the generic gate operation — no recalculate — so its rate
/// is `pclk_periph`'s, which is [`PCLOCK_PERIPH_HZ`].
///
/// ⚠ **Nominal**, not measured. The kernel measures the real rate against
/// the console and prints *that*.
pub const TIMER3_NOMINAL_HZ: u64 = PCLOCK_PERIPH_HZ;

/// The **nominal** rate of the CPU clock ("core") — **300 MHz**.
///
/// `VERIFIED` — the factory's own boot log, same line as
/// [`PCLOCK_PERIPH_HZ`].
///
/// ⚠ The CPU clock is the rate of the **cycle counter**, and the public
/// RK2918 tree has a `cpufreq` driver: the CPU clock can change under a
/// running kernel, which would make a cycle-counter-based clock wrong.
/// That is why the timer is tried first.
pub const CORE_CLOCK_HZ: u64 = 300_000_000;

// ---------------------------------------------------------------------------
// The timer
// ---------------------------------------------------------------------------

/// One of the board's RK29 timers.
///
/// The timer is a **free-running down-counter**: it is loaded with a value
/// and counts **down** from it. The factory's own clocksource read inverts
/// the running count (`mvn`, file `0x3448C`), which turns it into an
/// up-counter; [`Timer::ticks`] does the same, and
/// [`Timer::raw_count`] gives the raw value for anyone who needs it.
#[derive(Debug)]
pub struct Timer {
    window: MmioWindow,
}

impl Timer {
    /// The timer behind `window`.
    pub fn new(window: MmioWindow) -> Self {
        Timer { window }
    }

    /// Arms the timer as a **free-running down-counter**.
    ///
    /// The sequence is the factory's own, in the factory's order
    /// (`rk29_timer_init`, file `0x4D90`): the control register is written
    /// with [`CTRL_ARM`], the count register with [`FREE_RUNNING_COUNT`],
    /// and the control register again with [`CTRL_FREE_RUNNING`], with a
    /// data-synchronisation barrier between the writes — the factory uses
    /// `dsb sy` at each of those points.
    ///
    /// `VERIFIED` (the sequence and the values); the *meaning* of the
    /// control bits is `UNKNOWN`.
    pub fn start_free_running(&self) {
        self.window.write32(TMR_CTRL, CTRL_ARM);
        dsb();
        self.window.write32(TMR_COUNT, FREE_RUNNING_COUNT);
        dsb();
        self.window.write32(TMR_CTRL, CTRL_FREE_RUNNING);
        dsb();
    }

    /// The **raw** running count — the value the hardware counts **down**.
    ///
    /// `VERIFIED` — `rk29_timer_read` (file `0x3448C`) reads this register
    /// and inverts it.
    pub fn raw_count(&self) -> u32 {
        self.window.read32(TMR_RUNNING_COUNT)
    }

    /// The running count as a **monotonically increasing** 32-bit value.
    ///
    /// The hardware counts down, so the count is inverted — exactly what
    /// the factory's own clocksource does (`mvn r0, r0`, file `0x3448C`).
    /// The result rises from 0 to `0xFFFF_FFFF` and then wraps.
    pub fn ticks(&self) -> u32 {
        !self.raw_count()
    }
}

/// A data-synchronisation barrier — `dsb sy` on the target.
///
/// The factory's driver puts one between every write of the timer's
/// control and count registers (file `0x4D90`): those are device registers,
/// and the barrier is what makes the write order stick.
#[cfg(target_arch = "arm")]
fn dsb() {
    // SAFETY: `dsb` only orders the memory accesses of the program; it
    // touches no memory itself and cannot fault.
    unsafe {
        core::arch::asm!("dsb sy", options(nostack, preserves_flags));
    }
}

/// A data-synchronisation barrier — a no-op off the target.
#[cfg(not(target_arch = "arm"))]
fn dsb() {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_gate_decode_is_the_factory_s_own() {
        // `gate_mode` (file 0x34930): register = (id >> 5) * 4 + 0x5C,
        // bit = id & 0x1F.
        //
        // The ids 64..95 all live in one register — the tree's enum puts
        // UART1..3, TIMER1..3, GPIO1..6, I2C1..3, SPI0/1, WDT, SARADC, PWM
        // and VIP there — which is why a gate is opened with a
        // read-modify-write and never with a literal write.
        assert_eq!(gate_register_offset(69), 0x64);
        assert_eq!(gate_bit(69), 1 << 5);
        assert_eq!(gate_register_offset(76), 0x64);
        assert_eq!(gate_bit(76), 1 << 12);
        assert_eq!(gate_register_offset(64), 0x64);
        assert_eq!(gate_bit(64), 1 << 0);
        assert_eq!(gate_register_offset(102), 0x68);
        assert_eq!(gate_bit(102), 1 << 6);
        // The ids below 64 are in the two registers before it.
        assert_eq!(gate_register_offset(32), 0x60);
        assert_eq!(gate_register_offset(0), 0x5C);
    }

    #[test]
    fn timer3_s_gate_is_clkgate2_bit_five() {
        assert_eq!(TIMER3_CLOCK_GATE_ID, 69);
        assert_eq!(TIMER3_CLOCK_GATE_BIT, 0x20);
        assert_eq!(CRU_CLKGATE2_OFFSET, 0x64);
        assert_eq!(
            CRU_BASE + CRU_CLKGATE2_OFFSET as u32,
            0x2000_0064,
            "the gate register is inside the CRU"
        );
    }

    #[test]
    fn the_timer_bases_are_the_factory_s_own() {
        assert_eq!(TIMER0_BASE, 0x2003_8000);
        assert_eq!(TIMER1_BASE, 0x2003_A000);
        assert_eq!(TIMER2_BASE, 0x2004_4000);
        assert_eq!(TIMER3_BASE, 0x2004_8000);
    }

    #[test]
    fn the_register_map_is_the_factory_s_own() {
        assert_eq!(TMR_COUNT, 0x00);
        assert_eq!(TMR_RUNNING_COUNT, 0x04);
        assert_eq!(TMR_CTRL, 0x08);
        assert_eq!(TMR_STATUS, 0x0C);
    }
}
