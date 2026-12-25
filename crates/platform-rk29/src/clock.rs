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

// ---------------------------------------------------------------------------
// The PLLs, and `dclk_ebook`
// ---------------------------------------------------------------------------

/// Offset of `CPLL_CON` inside the CRU — the **codec** PLL.
///
/// `VERIFIED` — the factory's `codec_pll` rate function (file `0x351F4`)
/// reads its word from `CRU + 0x08`; the public RK2918 tree's `cru.h`
/// names that register `CPLL_CON` (`RK2918-PERIPHERAL-MAP.md:275`).
pub const CRU_CPLL_CON_OFFSET: u16 = 0x08;

/// Offset of `GPLL_CON` inside the CRU — the **general** PLL.
///
/// `VERIFIED` — the factory's `general_pll` rate function (file `0x35198`)
/// reads its word from `CRU + 0x0C`, and the same function is the one the
/// factory's `general_pll` clock object carries at `+0x2C` (file
/// `0x4E089C`). ⚠ The reference map's note calling the codec PLL "general"
/// is wrong: the binary's own object settles it.
pub const CRU_GPLL_CON_OFFSET: u16 = 0x0C;

/// Offset of `MODE_CON` inside the CRU — which source each PLL runs from.
///
/// `VERIFIED` — `cru.h:227-245`: four 2-bit fields at bits 0/2/4/6 for
/// CPU/GENERAL/CODEC/DDR, with `SLOW = 0`, `NORMAL = 1`, `SLOW27 = 2`. The
/// factory's rate functions fall back to the oscillator unless the field is
/// `NORMAL` — `general_pll` tests `(MODE_CON >> 2) & 3 == 1` (file
/// `0x351AC`).
pub const CRU_MODE_CON_OFFSET: u16 = 0x10;

/// The oscillator every PLL is fed from — **24 MHz**.
///
/// `VERIFIED` — the factory's `general_pll` object (file `0x4E089C`) names
/// `xin24m` as its parent at `+0x0C` (the pointer is file `0x4E087FC`).
pub const XIN_HZ: u64 = 24_000_000;

/// The PLL word's **feedback** divider — bits **9:3**, storing value − 1.
///
/// `VERIFIED` — `cru.h:248-266` `PLL_CLKF(i) = (i >> 3) & 0x7F`, and the
/// factory's rate function adds one (`ubfx r0, r5, #3, #7`; `add r0, r0,
/// #1`, file `0x351BC`).
pub const PLL_FBDIV_SHIFT: u32 = 3;
/// The feedback divider's width — 7 bits.
pub const PLL_FBDIV_MASK: u32 = 0x7F;

/// The PLL word's **post** divider — bits **14:10**, storing value − 1.
///
/// `VERIFIED` — `cru.h`'s `PLL_CLKR(i) = (i >> 10) & 0x1F`; the factory
/// adds one (`ubfx r4, r5, #0xa, #5`; `add r4, r4, #1`, file `0x351C0`).
pub const PLL_POSTDIV_SHIFT: u32 = 10;
/// The post divider's width — 5 bits.
pub const PLL_POSTDIV_MASK: u32 = 0x1F;

/// The PLL word's **output** divider — bits **2:1**, a power of two.
///
/// `VERIFIED` — `cru.h`'s `PLL_CLKOD(i) = (i >> 1) & 3`, with `NO = /1
/// /2 /4 /8`; the factory reads it with `ubfx r2, r5, #1, #2` (file
/// `0x351DC`).
pub const PLL_OD_SHIFT: u32 = 1;
/// The output divider's width — 2 bits.
pub const PLL_OD_MASK: u32 = 0x03;

/// The **general** PLL's mode field in `MODE_CON` — bits **3:2**.
pub const MODE_GENERAL_SHIFT: u32 = 2;
/// The general mode field's width — 2 bits.
pub const MODE_GENERAL_MASK: u32 = 0x03;
/// The field's `NORMAL` value — the PLL itself is the source.
pub const MODE_GENERAL_NORMAL: u32 = 1;

/// `dclk_ebook`'s selector word — **`CLKSEL16_CON`**.
///
/// `VERIFIED` — the factory's `dclk_ebook` clock object (file `0x4E3040`)
/// carries the offset **0x54** in its `+0x46` byte. Both of its rate
/// functions turn that byte into `CRU + 0x54` (`sub r1, r1, #0x1300000`
/// wraps to `0xFED00000 + 0x54`), which is `CLKSEL16_CON`.
pub const EBOOK_CLKSEL_OFFSET: u16 = 0x54;

/// The **source** field inside `CLKSEL16_CON` — bits **12:11**.
///
/// `VERIFIED` — the same object stores mask **3** at `+0x4A` and shift
/// **11** at `+0x4B`; the factory's `clk_set_parent` body (file
/// `0x356E4`) writes the index of the chosen parent into that field.
pub const EBOOK_SOURCE_SHIFT: u32 = 11;
/// The source field's width — 2 bits, four parents.
pub const EBOOK_SOURCE_MASK: u32 = 0x03;

/// The source index of **`general_pll`** — **2**.
///
/// `VERIFIED` — the parent table the object points at (`+0x4C`, file
/// `0x4E41B0`) reads `codec_pll, ddr_pll, general_pll, arm_pll`, and the
/// factory's `ebc_clocks_init` looks up `general_pll` and passes it to
/// `clk_set_parent` (file `0x19BEAC`…`0x19BF08`).
pub const EBOOK_SOURCE_GENERAL_PLL: u32 = 2;

/// The **divider** field inside `CLKSEL16_CON` — bits **17:13**, storing
/// value − 1.
///
/// `VERIFIED` — the same object stores mask **0x1F** at `+0x47` and shift
/// **13** at `+0x48`; its rate function (file `0x347FC`) computes
/// `parent / (field + 1)`, and its set-rate (file `0x34854`) searches for
/// the first field whose rate fits under the target.
pub const EBOOK_DIV_SHIFT: u32 = 13;
/// The divider field's width — 5 bits, divisors 1…32.
pub const EBOOK_DIV_MASK: u32 = 0x1F;

/// What the factory asks `dclk_ebook` for — **80 MHz**.
///
/// `VERIFIED` — `ebc_clocks_init` loads the rate from the EBC object
/// (`ldr r1, [r4, #0x90]`, file `0x19BF10`) and calls `clk_set_rate`
/// (file `0x19BF14`); the value it stores is the same `0x04C4_B400` that
/// `set_epd_info` writes (`research/eink/wave3/EBC-BRINGUP.md` §1).
pub const EBOOK_TARGET_HZ: u64 = 80_000_000;

/// Reads one field out of a register word.
pub const fn field(word: u32, mask: u32, shift: u32) -> u32 {
    (word >> shift) & mask
}

/// Replaces one field inside a register word, leaving the rest alone.
pub const fn with_field(word: u32, mask: u32, shift: u32, value: u32) -> u32 {
    (word & !(mask << shift)) | ((value & mask) << shift)
}

/// The rate a PLL word encodes:
/// `24 MHz × (FBDIV + 1) / (POSTDIV + 1) / 2^OD`.
///
/// `VERIFIED` — the factory's own sequence (file `0x35198`): the parent's
/// rate is multiplied by `FBDIV + 1`, divided by `POSTDIV + 1`, and then
/// shifted by the output divider. `cru.h`'s macros say the same.
pub fn pll_rate_hz(con: u32) -> u64 {
    let fbdiv = field(con, PLL_FBDIV_MASK, PLL_FBDIV_SHIFT) as u64 + 1;
    let postdiv = field(con, PLL_POSTDIV_MASK, PLL_POSTDIV_SHIFT) as u64 + 1;
    let od = field(con, PLL_OD_MASK, PLL_OD_SHIFT);
    (XIN_HZ * fbdiv / postdiv) >> od
}

/// The general PLL's rate **as the hardware sees it**.
///
/// Returns `None` when `MODE_CON` says the general clock runs from the
/// oscillator rather than the PLL — the factory's rate function does exactly
/// that and hands back the parent's rate (file `0x351A4`…`0x351EC`).
pub fn general_pll_rate_hz(mode: u32, con: u32) -> Option<u64> {
    if field(mode, MODE_GENERAL_MASK, MODE_GENERAL_SHIFT) != MODE_GENERAL_NORMAL {
        return None;
    }
    Some(pll_rate_hz(con))
}

/// The divider field for a target rate, as the factory's divider set-rate
/// computes it (file `0x34854`): the smallest `div` with
/// `parent / div <= target`, written as `div - 1`.
///
/// `None` when the target is zero or the parent is more than 32× it — the
/// field is five bits wide.
pub fn ebook_divider_field(parent_hz: u64, target_hz: u64) -> Option<u32> {
    if target_hz == 0 {
        return None;
    }
    let div = parent_hz.div_ceil(target_hz);
    if div == 0 || div > 32 {
        return None;
    }
    Some(div as u32 - 1)
}

/// The rate a divider field produces: `parent / (field + 1)`.
pub fn ebook_rate_hz(parent_hz: u64, div_field: u32) -> u64 {
    parent_hz / (div_field as u64 + 1)
}

// ---------------------------------------------------------------------------
// The EBC pixel-fetch bus clock (`aclk_lcdc` → `hclk_lcdc` → `hclk_ebook`)
// ---------------------------------------------------------------------------
//
// Verified against the factory kernel's `struct clk` objects and functions:
// * `aclk_lcdc` object (VA `0xC08EA048`, file `0x4E2048`): parent table at
//   `+0x4C` (`0xC08EC1C0`) holds `[0]=ddr_pll, [1]=codec_pll, [2]=general_pll,
//   [3]=arm_pll`; CRU offset byte at `+0x46` is `0x54` (`CLKSEL16`), divider
//   mask `0x1F` at `+0x47` (`bits [24:20]`, value − 1, `clksel_recalc_div`
//   `0xC043C7FC` / `clksel_set_rate_div` `0xC043C854`), source mask `3` at
//   `+0x4A` and source shift `18` at `+0x4B`.
// * `hclk_lcdc` object (VA `0xC08EB090`): parent `aclk_lcdc` (`+0x0C`), CRU
//   offset `0x54`, mask `3` at `+0x47` (`bits [26:25]`), shift `25` at `+0x48`,
//   recalc `clksel_recalc_shift` (`0xC043C82C`: `rate = parent >> field`).
// * `hclk_ebook` object (VA `0xC08EBD60`): parent `hclk_lcdc` (`+0x0C`), own
//   recalc pointer `0`, own setrate `0` → its rate is `hclk_lcdc`'s rate.
// * Factory `load_screen` (`0xC059F7D8`/`0xC059F7F0`) sets `aclk_lcdc` parent
//   to `ddr_pll` and rate to 500 MHz (`screen[+0x24]` = `0x1DCD6500` set by
//   `0xC059AF88`); `clksel_set_rate_div` writes field 0 (`÷1`) for `ddr_pll`
//   135 or 330 MHz. Neither factory LCDC nor EBC code ever calls
//   `clk_set_rate` on `hclk_lcdc`, so field `[26:25]` keeps the loader's `1`.
// * Field `hclk_ebook` gate id is 102 (`CLKGATE3` bit 6), separate from
//   `hclk_lcdc` gate 98 (bit 2) — opening the gates does not change dividers.

/// `aclk_lcdc` source-select shift in `CLKSEL16` (`ddr_pll` = 0).
pub const LCDC_ACLK_SOURCE_SHIFT: u32 = 18;
/// `aclk_lcdc` source-select mask in `CLKSEL16`.
pub const LCDC_ACLK_SOURCE_MASK: u32 = 0x03;
/// `aclk_lcdc` parent index for `ddr_pll` in the factory's parent table.
pub const LCDC_ACLK_SOURCE_DDR_PLL: u32 = 0;
/// `aclk_lcdc` divider field shift in `CLKSEL16` (divider = field + 1).
pub const LCDC_ACLK_DIV_SHIFT: u32 = 20;
/// `aclk_lcdc` divider field mask in `CLKSEL16`.
pub const LCDC_ACLK_DIV_MASK: u32 = 0x1F;
/// `hclk_lcdc` divider shift-field shift in `CLKSEL16` (divider = 2^field).
pub const LCDC_HCLK_SHIFT_SHIFT: u32 = 25;
/// `hclk_lcdc` divider shift-field mask in `CLKSEL16`.
pub const LCDC_HCLK_SHIFT_MASK: u32 = 0x03;

/// Mask of all `aclk_lcdc` source/divider and `hclk_lcdc` shift bits in
/// `CLKSEL16` — `0x07FC_0000`. Disjoint from `dclk_ebook`'s fields
/// (`[17:11]`, mask `0x0003_F800`): their intersection is zero.
pub const EBOOK_BUS_DIVIDER_MASK: u32 = (LCDC_ACLK_DIV_MASK << LCDC_ACLK_DIV_SHIFT)
    | (LCDC_ACLK_SOURCE_MASK << LCDC_ACLK_SOURCE_SHIFT)
    | (LCDC_HCLK_SHIFT_MASK << LCDC_HCLK_SHIFT_SHIFT);

/// A planned change of only the `aclk_lcdc` and `hclk_lcdc` dividers in
/// `CLKSEL16`. Source is fixed to `ddr_pll` (index 0), matching factory
/// `rk29_clock_init2` (`0xC040D5C4`) and `load_screen` (`0xC059F7D8`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EbookBusClockPlan {
    /// `aclk_lcdc` field value: divider is `aclk_div_field + 1`.
    pub aclk_div_field: u32,
    /// `hclk_lcdc` field value: `hclk_lcdc = aclk_lcdc >> hclk_shift_field`.
    pub hclk_shift_field: u32,
}

impl EbookBusClockPlan {
    /// Applies the plan to a `CLKSEL16` word, preserving `dclk_ebook` and all
    /// unrelated bits.
    pub const fn apply(&self, clksel: u32) -> u32 {
        let v = with_field(
            clksel,
            LCDC_ACLK_SOURCE_MASK,
            LCDC_ACLK_SOURCE_SHIFT,
            LCDC_ACLK_SOURCE_DDR_PLL,
        );
        let v = with_field(
            v,
            LCDC_ACLK_DIV_MASK,
            LCDC_ACLK_DIV_SHIFT,
            self.aclk_div_field,
        );
        with_field(
            v,
            LCDC_HCLK_SHIFT_MASK,
            LCDC_HCLK_SHIFT_SHIFT,
            self.hclk_shift_field,
        )
    }

    /// Resulting `aclk_lcdc` frequency for a hardware `ddr_pll` frequency.
    pub const fn aclk_hz(&self, ddr_hz: u64) -> u64 {
        ddr_hz / (self.aclk_div_field as u64 + 1)
    }

    /// Resulting `hclk_ebook` frequency (`= hclk_lcdc = aclk_lcdc >> field`).
    pub const fn hclk_ebook_hz(&self, ddr_hz: u64) -> u64 {
        self.aclk_hz(ddr_hz) >> self.hclk_shift_field
    }
}

/// Build-time selected bus-divider plan (`option_env!("TEXET_EBC_BUS_PRESET")`).
///
/// `None` (`"loader"`, `"a0"`, `"off"`, or any unrecognised value) means no
/// extra write — exact loader-clock baseline control. Recognised rungs:
/// * `"b1"` — `aclk ÷1`, `hclk ÷2` field `2` (`hclk` ÷4 of aclk → 33.75 MHz at 135 MHz DPLL);
/// * `"b2"` — `aclk ÷1`, `hclk` field `1` (67.5 MHz at 135 MHz DPLL; exact factory `CLKSEL16` `0x0200F01C`);
/// * `"b3"` (and unset default) — `aclk ÷1`, `hclk` field `0` (135 MHz at 135 MHz DPLL; `CLKSEL16` `0x0000F01C`).
pub fn selected_ebook_bus_plan() -> Option<EbookBusClockPlan> {
    match option_env!("TEXET_EBC_BUS_PRESET") {
        None | Some("b3") => Some(EbookBusClockPlan {
            aclk_div_field: 0,
            hclk_shift_field: 0,
        }),
        Some("b1") => Some(EbookBusClockPlan {
            aclk_div_field: 0,
            hclk_shift_field: 2,
        }),
        Some("b2") => Some(EbookBusClockPlan {
            aclk_div_field: 0,
            hclk_shift_field: 1,
        }),
        Some(_) => None,
    }
}

/// Public `dsb sy` barrier wrapper (no-op on host) for callers under
/// `#![deny(unsafe_code)]`.
pub fn dsb_barrier() {
    dsb();
}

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
    fn ebook_bus_plan_touches_only_aclk_and_hclk_fields() {
        assert_eq!(EBOOK_BUS_DIVIDER_MASK, 0x07FC_0000);
        let dclk_mask =
            (EBOOK_SOURCE_MASK << EBOOK_SOURCE_SHIFT) | (EBOOK_DIV_MASK << EBOOK_DIV_SHIFT);
        assert_eq!(dclk_mask, 0x0003_F800);
        assert_eq!(EBOOK_BUS_DIVIDER_MASK & dclk_mask, 0);

        let loader = 0x0230_F01C;
        let b3 = EbookBusClockPlan {
            aclk_div_field: 0,
            hclk_shift_field: 0,
        };
        let b2 = EbookBusClockPlan {
            aclk_div_field: 0,
            hclk_shift_field: 1,
        };
        let b1 = EbookBusClockPlan {
            aclk_div_field: 0,
            hclk_shift_field: 2,
        };
        assert_eq!(b3.apply(loader), 0x0000_F01C);
        assert_eq!(b2.apply(loader), 0x0200_F01C);
        assert_eq!(b1.apply(loader), 0x0400_F01C);

        let ddr = 135_000_000u64;
        assert_eq!(b3.aclk_hz(ddr), 135_000_000);
        assert_eq!(b3.hclk_ebook_hz(ddr), 135_000_000);
        assert_eq!(b2.hclk_ebook_hz(ddr), 67_500_000);
        assert_eq!(b1.hclk_ebook_hz(ddr), 33_750_000);
        assert_eq!(b2.aclk_hz(330_000_000), 330_000_000);
        assert_eq!(b2.hclk_ebook_hz(330_000_000), 165_000_000);
        assert_eq!(pll_rate_hz(0x0001_05B2), 330_000_000);
        assert_eq!(pll_rate_hz(0x0001_0564), 135_000_000);
    }

    #[test]
    fn the_pll_rate_is_the_factory_s_formula() {
        // FBDIV 99, POSTDIV 1, OD 0: 24 MHz × 100 / 2 = 1.2 GHz — the rate
        // the tree's own timer measurement implies (74.856 MHz × 16, within
        // the measurement's 0.3 %).
        let con = (99 << PLL_FBDIV_SHIFT) | (1 << PLL_POSTDIV_SHIFT);
        assert_eq!(pll_rate_hz(con), 1_200_000_000);
        // The output divider is a power of two...
        assert_eq!(pll_rate_hz(con | (1 << PLL_OD_SHIFT)), 600_000_000);
        assert_eq!(pll_rate_hz(con | (2 << PLL_OD_SHIFT)), 300_000_000);
        // ...and the post divider is a plain one: field 2 means ÷3.
        let post_three = (99 << PLL_FBDIV_SHIFT) | (2 << PLL_POSTDIV_SHIFT);
        assert_eq!(pll_rate_hz(post_three), 800_000_000);
    }

    #[test]
    fn the_general_pll_counts_only_in_normal_mode() {
        let con = (99 << PLL_FBDIV_SHIFT) | (1 << PLL_POSTDIV_SHIFT);
        let normal = MODE_GENERAL_NORMAL << MODE_GENERAL_SHIFT;
        assert_eq!(general_pll_rate_hz(normal, con), Some(1_200_000_000));
        // SLOW (0) and SLOW27 (2) mean the oscillator is the source.
        for mode in [0u32, 2 << MODE_GENERAL_SHIFT] {
            assert_eq!(general_pll_rate_hz(mode, con), None);
        }
        // The other PLL fields in MODE_CON do not disturb the general one.
        assert_eq!(
            general_pll_rate_hz(normal | 0b11_0000, con),
            Some(1_200_000_000)
        );
    }

    #[test]
    fn the_ebook_divider_is_the_factory_s_ceiling() {
        // 1.2 GHz / 15 = 80 MHz exactly.
        assert_eq!(
            ebook_divider_field(1_200_000_000, EBOOK_TARGET_HZ),
            Some(14)
        );
        // 1.188 GHz / 15 = 79.2 MHz — still the first divider that fits.
        assert_eq!(
            ebook_divider_field(1_188_000_000, EBOOK_TARGET_HZ),
            Some(14)
        );
        // The oscillator needs no division to stay under 80 MHz.
        assert_eq!(ebook_divider_field(XIN_HZ, EBOOK_TARGET_HZ), Some(0));
        // The field's own limits: 32× fits, 33× does not.
        assert_eq!(
            ebook_divider_field(2_560_000_000, EBOOK_TARGET_HZ),
            Some(31)
        );
        assert_eq!(ebook_divider_field(2_620_000_000, EBOOK_TARGET_HZ), None);
        assert_eq!(ebook_divider_field(1_200_000_000, 0), None);
    }

    #[test]
    fn the_ebook_fields_are_the_board68_read_back_s() {
        // `panel: cru clksel … 16=0x0231C01C` on board68: source 0
        // (codec_pll), divider 14 (÷15).
        let read_back = 0x0231_C01C;
        assert_eq!(field(read_back, EBOOK_DIV_MASK, EBOOK_DIV_SHIFT), 14);
        assert_eq!(field(read_back, EBOOK_SOURCE_MASK, EBOOK_SOURCE_SHIFT), 0);
        // Re-parenting to the general PLL touches bits 12:11 only.
        let word = with_field(
            read_back,
            EBOOK_SOURCE_MASK,
            EBOOK_SOURCE_SHIFT,
            EBOOK_SOURCE_GENERAL_PLL,
        );
        assert_eq!(word, 0x0231_D01C);
        assert_eq!(
            field(word, EBOOK_SOURCE_MASK, EBOOK_SOURCE_SHIFT),
            EBOOK_SOURCE_GENERAL_PLL
        );
        // The divider is rewritten in place, source untouched.
        let word = with_field(word, EBOOK_DIV_MASK, EBOOK_DIV_SHIFT, 7);
        assert_eq!(field(word, EBOOK_DIV_MASK, EBOOK_DIV_SHIFT), 7);
        assert_eq!(
            field(word, EBOOK_SOURCE_MASK, EBOOK_SOURCE_SHIFT),
            EBOOK_SOURCE_GENERAL_PLL
        );
        assert_eq!(ebook_rate_hz(1_200_000_000, 7), 150_000_000);
        assert_eq!(ebook_rate_hz(1_200_000_000, 14), 80_000_000);
    }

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
