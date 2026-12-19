//! The EBC bring-up: clocks, bus mux, panel power.
//!
//! Before a single EBC register can be written, the factory kernel
//! establishes four things, in this order:
//!
//! 1. **the pixel clock's source and rate** — `dclk_ebook` re-parented to
//!    `general_pll` and divided to **80 MHz** (`CLKSEL16_CON`, bits 12:11
//!    and 17:13) — `program_ebook_clock`, the first step of `bring_up`;
//! 2. **the EBC's clock gates** — `hclk_ebook` and `dclk_ebook`, the CRU's
//!    `CLKGATE3_CON` bits **6** and **7** (and the six gates the factory
//!    opens beside them);
//! 3. **the bus mux** — the GRF register `+0xC0`, bits `0x00C0_0000`;
//!    and, beside it, **the pads' own function fields** — the twenty-eight
//!    pads the panel's bus runs on, each put on its EBC function
//!    ([`EBC_PIN_MUX`], [`apply_ebc_pin_mux`]);
//! 4. **the panel's power pins** — GPIO 186 (panel power, active low),
//!    GPIO 152 (CABC enable) and GPIO 209 (VCOM control).
//!
//! The factory then writes the controller's init registers **once**, at
//! probe time, and only then starts frames
//! (`research/eink/wave3/EBC-BRINGUP.md` §4). Steps 4 and later belong to
//! the driver core ([`crate::ebc`]), not here.
//!
//! # Two sequences, not one
//!
//! [`bring_up_ops`] is the factory's **panel-powered** state: what the board
//! looks like while the EBC is driving the glass.
//!
//! [`boot_state_ops`] is the factory's **boot** state: what the board looked
//! like while the TPS65185 was answering on I²C — the panel's power line low,
//! the CABC enable low, the bus mux set, and **no** EBC clock. A VCOM probe
//! needs that one, not this one: the chip does not answer unless it is in the
//! state the factory's chip was in (`E-309`,
//! `research/eink/VCOM-I2C-THE-FACTORY-PATH.md`).
//!
//! # Address space: physical, not virtual
//!
//! The factory kernel runs with its MMU on and ioremaps the CRU and the GRF
//! into `0xFED0_0000` / `0xFED0_8000`. **Our kernel runs without an MMU**,
//! so every address in this module is the **physical** one:
//!
//! | block | factory (virtual) | ours (physical) |
//! |---|---|---|
//! | CRU | `0xFED0_0000` | `0x2000_0000` |
//! | GRF | `0xFED0_8000` | `0x2000_8000` |
//!
//! The mapping is the factory kernel's own iomap table (`rk29_io_desc`, 16-byte
//! rows `{virtual, physical >> 12, size, flags}` from file `0x1E908`): the
//! GRF row (file `0x1E998`) reads `0xFED08000` / `0x20008000` and the CRU row
//! (file `0x1E9A8`) reads `0xFED00000` / `0x20000000`. The same table's UART1
//! row (file `0x1E978`, `0x20060000`) is the loader's console (`E-223`), so
//! the encoding is confirmed by a known row. `VERIFIED` (factory) /
//! `CORROBORATED` (the public RK2918 tree's `RK29_CRU_PHYS` /
//! `RK29_GRF_PHYS`, `research/rk29-reference/RK2918-PERIPHERAL-MAP.md`).
//!
//! ⚠ [`crate::board::GRF_BASE`] is the **factory kernel's virtual** address
//! of the very same GRF block. It must not be written by this module; the
//! physical twin lives here as [`Block::Grf`].
//!
//! # Polarity of the clock gate
//!
//! The factory's generic gate writer `gate_mode` (file `0x34930`) decodes a
//! gate id into `register = (id >> 5) * 4 + 0x5C` and `bit = id & 0x1F`,
//! then **clears** the bit to enable (`bic`, file `0x34974`) and **sets** it
//! to disable (`orr`, file `0x34978`). The gate is therefore **active low**:
//! `0` = clock running. `VERIFIED` (the factory's own code).
//!
//! # What is *not* here
//!
//! * **`dclk_ebook` (gate bit 7) and its rate.** The factory re-parents it to
//!   `general_pll` and sets 80 MHz (`clk_set_parent` file `0x19BF08`,
//!   `clk_set_rate` file `0x19BF14`); the PLL divider itself was never
//!   measured, so the rate is **not** reproduced here. Only the **bus**
//!   clock is opened. `UNKNOWN` (the divider).
//! * **The other gates the factory opens** in the same register — bits 0, 1,
//!   2 (`aclk_lcdc`, `aclk_ddr_lcdc`, `hclk_lcdc`), 8, 9
//!   (`aclk_disp_matrix`, `hclk_disp_matrix`) and 21 (`hclk_cpu_display`).
//!   The factory opens them (`ebc_clocks_enable`, file `0x19A53C`); that
//!   they are *not* needed for the EBC's own register access is `INFERRED`
//!   (the device has never been measured — it was off for the whole
//!   analysis).
//! * **The TPS65185 rail.** The panel's source/gate rails and VCOM come from
//!   the TPS65185 over I²C (`0x68`, register `0xAF`, 10 ms settle) behind
//!   GPIO 217 (`papyrus_hw_power_req`, file `0x1A4570`…`0x1A4598`). This
//!   crate has no I²C driver, so that step is **not** implemented. `UNKNOWN`
//!   (the I²C transfer's effect on the rails).
//!
//! # How the writes are performed
//!
//! This module never touches a pointer. It describes the sequence as data
//! ([`Op`]) and performs it through the [`Bus`] seam, whose MMIO
//! implementation ([`crate::backend::MmioBus`]) is the crate's only path to
//! device memory.

use crate::iomux;

/// The peripheral blocks the EBC bring-up touches.
///
/// The bases are the **physical** addresses of the factory kernel's own
/// iomap entries (`rk29_io_desc`, file `0x1E908` and following); the factory
/// sees the same blocks at `0xFED0_xxxx`. `VERIFIED` (factory iomap table).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Block {
    /// The **clock and reset unit** — `CLKGATE3_CON` lives here.
    ///
    /// iomap row: file `0x1E9A8` (`0xFED00000` / `0x20000000`, 4 KiB).
    Cru,
    /// The **global register file** — the pin mux and the bus mux.
    ///
    /// iomap row: file `0x1E998` (`0xFED08000` / `0x20008000`, 16 KiB).
    Grf,
    /// **GPIO port 4** — holds GPIO 152 (CABC enable).
    ///
    /// iomap row: file `0x1EA08` (`0xFED3C000` / `0x2003C000`, 8 KiB).
    Gpio4,
    /// **GPIO port 1** — holds the I²C pads (`GPIO1_A6` = SDA,
    /// `GPIO1_A7` = SCL) and their `EXT_PORT`, the pads' **live** levels.
    ///
    /// iomap row: file `0x1E9D8` (`0xFED80000` / `0x20080000`, 16 KiB).
    Gpio1,
    /// **GPIO port 5** — holds GPIO 186 (the panel's power line).
    ///
    /// iomap row: file `0x1EA18` (`0xFED8C000` / `0x2008C000`, 16 KiB).
    Gpio5,
    /// **GPIO port 6** — holds GPIO 209 (VCOM control) and GPIO 217.
    ///
    /// iomap row: file `0x1EA28` (`0xFED3E000` / `0x2003E000`, 8 KiB).
    Gpio6,
    /// **GPIO port 0** — the EBC's own control lines: `GDOE` (`GPIO0_B7`),
    /// `SDOE` (`GPIO0_D0`), `GDCLK`, `GDSP`, `GDR1`, `BORDER0`/`BORDER1`,
    /// `VCOM`, `SDSHR` and `SDCE0`–`SDCE2`.
    ///
    /// It also carries the NAND's chip selects and data strobe, so its
    /// `DR`/`DDR` show flash traffic as well as the panel's lines.
    ///
    /// `VERIFIED` twice: the loader's own port→base table at file
    /// `0x940`–`0x9bc` (`0 → 0x20034000`, `1 → 0x20080000`,
    /// `4 → 0x2003C000`, `5 → 0x2008C000`, `6 → 0x2003E000`; `E-250`), and
    /// `research/rk29-reference/RK2918-PERIPHERAL-MAP.md` line 125
    /// (`RK29_GPIO0_PHYS` `0x20034000`, virtual `0xFED34000`, 16 KiB).
    Gpio0,
    /// The **PWM** block — the front light's dimmer, channel 0.
    ///
    /// iomap row: the factory's `pwm` device at virtual `0xFED50000`
    /// (physical `0x20050000`), the same base the reference tree's
    /// `RK29_PWM_PHYS` names. The factory's own live registers were read
    /// on this board: `ctl=0x9`, `duty=0x23D8`, `period=0x4650`
    /// (`docs/MISSION-STATE.md` §139.8). `VERIFIED`.
    Pwm,
}

impl Block {
    /// The block's **physical** base address.
    ///
    /// `VERIFIED` — every value is a row of the factory kernel's iomap
    /// table (file `0x1E908` onwards), cross-checked against the public
    /// RK2918 tree's `*_PHYS` defines.
    pub const fn base(self) -> u32 {
        match self {
            Block::Cru => 0x2000_0000,
            Block::Grf => 0x2000_8000,
            Block::Gpio4 => 0x2003_C000,
            Block::Gpio5 => 0x2008_C000,
            Block::Gpio6 => 0x2003_E000,
            Block::Gpio1 => 0x2008_0000,
            Block::Gpio0 => 0x2003_4000,
            Block::Pwm => 0x2005_0000,
        }
    }

    /// The GPIO **port** number this block is, or `None` for the CRU and the
    /// GRF. `VERIFIED` — the factory's gpio chip table (file `0x4E46BC`,
    /// 0x58-byte records) names `gpio4` at `0xFED3C000`, `gpio5` at
    /// `0xFED8C000` and `gpio6` at `0xFED3E000`.
    pub const fn gpio_port(self) -> Option<u8> {
        match self {
            Block::Gpio4 => Some(4),
            Block::Gpio5 => Some(5),
            Block::Gpio6 => Some(6),
            Block::Gpio1 => Some(1),
            Block::Gpio0 => Some(0),
            Block::Cru | Block::Grf | Block::Pwm => None,
        }
    }

    /// **Every** block, in the enum's own discriminant order.
    ///
    /// [`crate::backend::MmioBus`] lays its windows out in this order and
    /// indexes them by `block as usize`, so this list must match the
    /// discriminants exactly. It did not once: `Gpio1` was inserted in the
    /// middle of the enum, the bus's five-entry array was left as it was, and
    /// `Gpio6` then indexed past the end — the board panicked on the first
    /// read of the VCOM control line's port after the VCOM program succeeded
    /// (`E-406`). The host test `the_block_list_is_the_discriminant_order`
    /// now pins the order, so the two cannot drift again.
    pub const ALL: [Block; 8] = [
        Block::Cru,
        Block::Grf,
        Block::Gpio4,
        Block::Gpio1,
        Block::Gpio5,
        Block::Gpio6,
        Block::Gpio0,
        Block::Pwm,
    ];

    /// The block's size in bytes, as its iomap row states it.
    ///
    /// `VERIFIED` — the sizes come from the same rows of the factory
    /// kernel's iomap table (`rk29_io_desc`) that [`Block::base`] comes from.
    pub const fn size(self) -> u32 {
        match self {
            Block::Cru => 0x0000_1000,
            Block::Grf => 0x0000_4000,
            Block::Gpio4 => 0x0000_2000,
            Block::Gpio5 => 0x0000_4000,
            Block::Gpio6 => 0x0000_2000,
            Block::Gpio1 => 0x0000_4000,
            Block::Gpio0 => 0x0000_4000,
            Block::Pwm => 0x0000_1000,
        }
    }
}

/// Offset of `CLKGATE3_CON` inside the CRU.
///
/// The factory's `gate_mode` (file `0x34930`) computes the gate register as
/// `(gate_id >> 5) * 4 + 0x5C`; gate id `0x66` (`hclk_ebook`) gives
/// `(0x66 >> 5) * 4 + 0x5C = 0x68`. `VERIFIED`.
pub const CRU_CLKGATE3_OFFSET: u16 = 0x68;

/// The `hclk_ebook` gate bit in [`CRU_CLKGATE3_OFFSET`] — **bit 6**.
///
/// Gate id `0x66`: `0x66 & 0x1F = 6`. The factory's clock struct for
/// `hclk_ebook` (file `0x4E3D60`) carries that gate id at `+0x44`, which is
/// where `gate_mode` reads it from. `VERIFIED`.
pub const HCLK_EBOOK_GATE_BIT: u32 = 1 << 6;

/// The **pixel** clock's gate in [`CRU_CLKGATE3_OFFSET`] — `dclk_ebook`,
/// **bit 7**.
///
/// The factory's `ebc_clocks_enable` (file `0x19A53C`) opens **nine** clocks,
/// and this is the one the picture cannot exist without: `hclk_ebook` lets the
/// registers answer, `dclk_ebook` is what actually clocks the drive codes out
/// of the controller and into the panel's source drivers. The gate's clock id
/// is `0x67` (`0x67 & 0x1F = 7`), and the polarity is the same active-low one
/// as its neighbour (`VERIFIED` for the id and the polarity,
/// `research/eink/wave3/EBC-BRINGUP.md` §1).
///
/// **Why this constant exists.** Board65's frame took 155 s and the glass
/// never drew — and the bring-up opened bit 6 **only**. A controller whose
/// bus clock answers but whose pixel clock is gated can be programmed, read
/// back, and will never finish a frame; `poll_frame_done` then waits out its
/// bound and the panel sees a static level instead of a drive.
pub const DCLK_EBOOK_GATE_BIT: u32 = 1 << 7;

/// The EBC's clocks that live in [`CRU_CLKGATE3_OFFSET`] — the **eight** of
/// the factory's nine that have a gate there.
///
/// `ebc_clocks_enable` (file `0x19A53C`) opens nine clocks, and the ninth —
/// `pd_display` — has a NULL enable callback because the PMU owns its domain
/// (`research/eink/wave3/EBC-BRINGUP.md` §1). The eight with a gate here are,
/// by clock id: `aclk_lcdc` `0x60`→**bit 0**, `aclk_ddr_lcdc` `0x61`→**1**,
/// `hclk_lcdc` `0x62`→**2**, `hclk_ebook` `0x66`→**6**, `dclk_ebook`
/// `0x67`→**7**, `aclk_disp_matrix` `0x68`→**8**, `hclk_disp_matrix`
/// `0x69`→**9**, `hclk_cpu_display` `0x75`→**21**.
///
/// **Why all eight and not just the EBC's pair.** Board65 opened bit 6 alone
/// and its frame never completed; the pixel clock (bit 7) is the clock the
/// drive codes leave on, but the display-matrix gates (8, 9, 21) and the LCDC
/// pair (0, 1, 2) are the factory's own list for the same block, and a frame
/// that is clocked but cannot reach the display matrix stalls just the same.
/// Opening what the factory opens is the honest mirror; guessing which subset
/// is enough costs a write cycle each time.
pub const EBOOK_CLOCK_GATE_BITS: u32 = (1 << 0)
    | (1 << 1)
    | (1 << 2)
    | HCLK_EBOOK_GATE_BIT
    | DCLK_EBOOK_GATE_BIT
    | (1 << 8)
    | (1 << 9)
    | (1 << 21);

/// Offset of the EBC's bus-mux register inside the GRF.
///
/// The factory's `ebc_io_init` (file `0x40064`) reads `GRF + 0xC0` through
/// the literal `0xFED08FFF - 0xF3F = 0xFED080C0`. `VERIFIED`.
pub const GRF_EBC_MUX_OFFSET: u16 = 0xC0;

/// The bits of [`GRF_EBC_MUX_OFFSET`] that select the EBC's bus function.
///
/// `ebc_io_init` (file `0x40064`) and `ebc_power_on` (file `0x40094`) do
/// `|= 0x00C00000`; `ebc_power_off` (file `0x40158`) does `&= ~0x00C00000`.
/// `VERIFIED` (the `orr r2, r2, #0xc00000` / `bic r2, r2, #0xc00000`
/// instructions).
pub const EBC_MUX_MASK: u32 = 0x00C0_0000;

/// Offset of a GPIO port's **data** register (`SWPORT_DR`).
///
/// The factory's `rk29_gpiolib_set` (file `0x394A0`) writes the pin's level
/// to `[pReg + 0x00]` and the factory's `GPIOSetPinDirection` (file
/// `0x392BC`) writes the direction to `[pReg + 0x04]`. `VERIFIED`.
pub const GPIO_DR_OFFSET: u16 = 0x00;

/// Offset of a GPIO port's **direction** register (`SWPORT_DDR`).
///
/// `VERIFIED` — see [`GPIO_DR_OFFSET`].
pub const GPIO_DDR_OFFSET: u16 = 0x04;

/// Offset of a GPIO port's **external status** register (`EXT_PORT`).
///
/// This is the pad's **live** level — the pin's own electrical state, not
/// the value the GPIO block last wrote.
///
/// `VERIFIED` — the factory's `rk29_gpiolib_get` (file `0x39470`) reads the
/// level out of `[pReg + 0x50]` and returns that pin's bit of it; the
/// project's own power-key trigger reads GPIO 6's block at `0x2003E050`
/// (`E-247`).
pub const GPIO_EXT_PORT_OFFSET: u16 = 0x50;

/// One pin of a GPIO port.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GpioPin {
    /// The kernel's GPIO number: `port * 32 + pin`.
    ///
    /// The factory numbers a pin `port * 32 + pin` — its own printk calls
    /// GPIO 186 `RK29_PIN5_PD2` (port 5, bank D, pin 2 → `5 * 32 + 26`).
    /// `VERIFIED`.
    pub number: u8,
    /// The block that holds the port.
    pub block: Block,
    /// The pin's index inside the port (0..=31).
    ///
    /// The factory masks the pin number with `0x1F` and selects the port
    /// with `>> 5` (`rk29_gpiolib_set`, file `0x394A0`; `gpio_ack_irq`, file
    /// `0x39220`). `VERIFIED`.
    pub pin: u8,
}

/// The panel's **power / standby** line — GPIO 186, port 5, pin 26.
///
/// The factory's `rk29_backlight_io_init` (file `0x40460`) requests GPIO
/// `0xBA` (186) and drives it **low** (`__gpio_set_value(186, 0)`, file
/// `0x404A8`); `ebc_power_off` (file `0x40158`) drives it **high** (file
/// `0x401C0`) to power the panel down. The line is therefore **active low**:
/// low = powered. `VERIFIED`.
pub const PANEL_POWER_GPIO: GpioPin = GpioPin {
    number: 186,
    block: Block::Gpio5,
    pin: 26,
};

/// The panel's **CABC enable** line — GPIO 152, port 4, pin 24.
///
/// The factory's `ebc_power_on` (file `0x40094`) drives GPIO `0x98` (152)
/// **high** (`__gpio_set_value(152, 1)`, file `0x400DC`); `ebc_power_off`
/// (file `0x40158`) drives it **low** (file `0x4022C`), and
/// `rk29_fb_io_init` (file `0x40298`) drives it low at boot (file `0x402D4`).
/// `VERIFIED`.
pub const CABC_ENABLE_GPIO: GpioPin = GpioPin {
    number: 152,
    block: Block::Gpio4,
    pin: 24,
};

/// The e-paper **VCOM control** line — GPIO 209, port 6, pin 17.
///
/// The factory's `ebc_power_on` (file `0x40094`) drives GPIO `0xD1` (209)
/// **high** (file `0x40104`); `ebc_power_off` drives it **low** (file
/// `0x4027C`). `VERIFIED`.
pub const VCOM_GPIO: GpioPin = GpioPin {
    number: 209,
    block: Block::Gpio6,
    pin: 17,
};

/// The level the panel's power line takes when the panel is **on**.
///
/// Active low: the panel is powered when the line is **low**
/// (`rk29_backlight_io_init`, file `0x404A8`). `VERIFIED`.
pub const PANEL_POWER_ON_LEVEL: bool = false;

/// The level the CABC enable line takes when the EBC is powered **up**.
///
/// The factory's `ebc_power_on` writes **high** (file `0x400DC`). `VERIFIED`.
pub const CABC_ENABLE_POWER_ON_LEVEL: bool = true;

/// The level the VCOM control line takes when the EBC is powered **up**.
///
/// The factory's `ebc_power_on` writes **high** (file `0x40104`). `VERIFIED`.
pub const VCOM_POWER_ON_LEVEL: bool = true;

/// One step of the bring-up.
///
/// A step is data, not a side effect: the sequence can therefore be checked
/// on the host without any hardware.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    /// Clear these bits of a register (read-modify-write).
    ClearBits {
        /// The register's block.
        block: Block,
        /// The register's offset inside the block.
        offset: u16,
        /// The bits to clear.
        bits: u32,
    },
    /// Set these bits of a register (read-modify-write).
    SetBits {
        /// The register's block.
        block: Block,
        /// The register's offset inside the block.
        offset: u16,
        /// The bits to set.
        bits: u32,
    },
    /// Drive one GPIO pin to a level.
    ///
    /// The factory sets the pin's **direction** first and its **data** second
    /// (`gpio_direction_output` then `__gpio_set_value`, file `0x40460`);
    /// `rk29_gpiolib_set` (file `0x394A0`) writes the direction register at
    /// `+0x04` and the data register at `+0x00` in that order.
    DriveGpio {
        /// The pin to drive.
        pin: GpioPin,
        /// The level to drive it to (`true` = high).
        level: bool,
    },
    /// Write a whole 32-bit value to a register.
    ///
    /// A read-modify-write cannot express a register whose whole word is
    /// the value: the PWM's control, period and duty registers are written
    /// as words, and the factory writes them exactly so
    /// (`research/unknown-aspects/FRONTLIGHT-DEEP.md` §4). The op records
    /// the write, so the host can check every word the sequence sends.
    Write32 {
        /// The register's block.
        block: Block,
        /// The register's offset inside the block.
        offset: u16,
        /// The word to write.
        value: u32,
    },
}

impl Op {
    /// Performs this step against the bus.
    pub fn apply(&self, bus: &mut impl Bus) {
        match *self {
            Op::ClearBits {
                block,
                offset,
                bits,
            } => {
                let value = bus.read32(block, offset);
                bus.write32(block, offset, value & !bits);
            }
            Op::SetBits {
                block,
                offset,
                bits,
            } => {
                let value = bus.read32(block, offset);
                bus.write32(block, offset, value | bits);
            }
            Op::DriveGpio { pin, level } => {
                let mask = 1u32 << pin.pin;
                // Direction first: a pin must be an output before its data
                // register bit means anything.
                let ddr = bus.read32(pin.block, GPIO_DDR_OFFSET);
                bus.write32(pin.block, GPIO_DDR_OFFSET, ddr | mask);
                let dr = bus.read32(pin.block, GPIO_DR_OFFSET);
                let dr = if level { dr | mask } else { dr & !mask };
                bus.write32(pin.block, GPIO_DR_OFFSET, dr);
            }
            Op::Write32 {
                block,
                offset,
                value,
            } => {
                bus.write32(block, offset, value);
            }
        }
    }
}

/// The register bus the bring-up writes through.
///
/// The seam exists so that the bring-up's **sequence and values** can be
/// checked on the host; the hardware implementation lives in
/// [`crate::backend::MmioBus`].
pub trait Bus {
    /// Reads the 32-bit register at `block + offset`.
    fn read32(&mut self, block: Block, offset: u16) -> u32;

    /// Writes the 32-bit register at `block + offset`.
    fn write32(&mut self, block: Block, offset: u16, value: u32);
}

/// The function every one of the panel's pads takes: the **EBC's**.
///
/// The factory's mux table (file `0x4DF3D0`, 178 records of `0x1C` bytes)
/// lists a pad's functions **in order**, and the *second* name of every EBC
/// pad is the EBC signal — record 0 is `gpio0b7_ebcgdoe_smcoen`, record 18
/// is `gpio0d0_ebcsdoe_smcadvn`, record 177 is
/// `gpio5c0_ebcsddo0_smcdata0`. So function **1** is the panel's bus.
/// `VERIFIED` (the table's own strings; the field encoding is
/// [`crate::iomux`]'s).
pub const EBC_PIN_MUX_FUNCTION: u32 = 1;

/// The **twenty-eight** pads the panel's bus runs on, as `(port, pin)`.
///
/// `research/kernel/BOARD-CONFIG.md` §5 counts them out of the factory's own
/// name table — *"twenty-eight pins carry an `ebc` function"* — and the
/// groups below are that table's. The **record numbers** are the mux
/// table's: it walks a register from its **high** pin down to its low one,
/// so port 0's eleven `GPIO0L` records (0–10) are pins 15…5 and its sixteen
/// `GPIO0H` records (11–26) are pins 31…16. Record 0 (`gpio0b7`, shift 30)
/// and record 18 (`gpio0d0`, shift 16) are the two records whose contents
/// are known from the binary, and they sit exactly there.
///
/// ⚠ **Every pad here must own a function field.** The three port-5 pads
/// `GPIO5_A0`…`A2` and the flash pads have none ([crate::iomux]'s gaps),
/// and [`apply_ebc_pin_mux`] counts a fieldless pad out instead of writing
/// it; the host test walks the table and asserts every entry has one.
pub const EBC_PIN_MUX: [(u8, u8); 28] = [
    // Port 0, bank B — `GPIO0L_CON` (`GRF+0x48`), records 0–7, shifts 30…16:
    // `gpio0b7_ebcgdoe_smcoen`, `gpio0b6_ebcsdshr_smcblsn1`,
    // `gpio0b5_ebcvcom_smcblsn0`, `gpio0b4_ebcborder1_smcwen`,
    // `gpio0b3_ebcborder0_smcaddr3`, `gpio0b2..b0_ebcsdce2..0_smcaddr2..0`.
    (0, 8),
    (0, 9),
    (0, 10),
    (0, 11),
    (0, 12),
    (0, 13),
    (0, 14),
    (0, 15),
    // Port 0, bank C — `GPIO0H_CON` (`GRF+0x4C`), records 26–19, shifts 0…14:
    // `gpio0c0_ebcgdsp_smcdata8`, `gpio0c1_ebcgdr1_smcdata9`, then
    // `gpio0c2..c7_ebcsdce0..5_smcdata10..15`.
    (0, 16),
    (0, 17),
    (0, 18),
    (0, 19),
    (0, 20),
    (0, 21),
    (0, 22),
    (0, 23),
    // Port 0, bank D — the same register, records 18 and 17, shifts 16 and 18:
    // `gpio0d0_ebcsdoe_smcadvn` and `gpio0d1_ebcgdclk_smcaddr4`.
    (0, 24),
    (0, 25),
    // Port 5, bank C — `GPIO5H_CON` (`GRF+0x74`), records 177–170, shifts
    // 0…14: `gpio5c0..c7_ebcsddo0..7_smcdata0..7`, the data bus's low half.
    (5, 16),
    (5, 17),
    (5, 18),
    (5, 19),
    (5, 20),
    (5, 21),
    (5, 22),
    (5, 23),
    // Port 5, bank D — the same register, records 169 and 168, shifts 16 and
    // 18: `gpio5d0_ebcsdle_smcaddr5` and `gpio5d1_ebcsdclk_smcaddr6`.
    (5, 24),
    (5, 25),
];

/// The [`Bus`] seam seen as the GRF's own offset-addressed [`iomux::GrfBus`].
///
/// [`iomux::set_function`] is the factory's `rk29_mux_set` and takes the
/// GRF's seam, whose address is an offset only; the bring-up writes through
/// [`Bus`], whose address carries the block. This adapter is the one-line
/// bridge between the two, so the mux write stays the iomux module's code —
/// the code its own tests check — rather than a second copy of the mask
/// arithmetic here.
struct GrfThroughBus<'a, B: Bus>(&'a mut B);

impl<B: Bus> iomux::GrfBus for GrfThroughBus<'_, B> {
    fn read32(&mut self, offset: u16) -> u32 {
        self.0.read32(Block::Grf, offset)
    }

    fn write32(&mut self, offset: u16, value: u32) {
        self.0.write32(Block::Grf, offset, value);
    }
}

/// Puts every pad of [`EBC_PIN_MUX`] on its **EBC** function.
///
/// Returns how many pads the write landed on. A pad with no function field
/// is refused by [`iomux::set_function`] and counted out, so a table that
/// drifted onto a flash pad or into a bank's gap shows up as a number below
/// [`EBC_PIN_MUX::len`] instead of as a silent no-op.
///
/// # Why this is a step at all
///
/// The GRF's fields come out of reset as `0` = GPIO, and the loader that
/// hands us the board never writes one ([crate::iomux]'s module docs), so the
/// pads are GPIOs unless someone says otherwise. The factory's table says
/// the second function of these twenty-eight pads is the panel's bus; our
/// kernel reads `GDOE` and `SDOE` as `0` and has never driven a frame the
/// glass answered. This step is the one variable: nothing else in the
/// bring-up moves (the `0xC0` bus mux, the clocks, the rails and the frame
/// are untouched).
pub fn apply_ebc_pin_mux(bus: &mut impl Bus) -> usize {
    let mut applied = 0usize;
    for &(port, pin) in EBC_PIN_MUX.iter() {
        let mut grf = GrfThroughBus(&mut *bus);
        if iomux::set_function(&mut grf, port, pin, EBC_PIN_MUX_FUNCTION) {
            applied += 1;
        }
    }
    applied
}

/// The factory's bring-up sequence: **clocks → mux → panel power**.
///
/// Step 1 opens the EBC's bus clock (`hclk_ebook`), step 2 muxes the EBC's
/// bus onto its pins, step 3 drives the panel's power lines. The factory
/// writes the controller's own init registers only after this
/// (`research/eink/wave3/EBC-BRINGUP.md` §4, steps 1–6). `VERIFIED` for the
/// order (the factory opens the clocks in the probe at file `0x19BFE0`,
/// before the first register write at file `0x19C06C`; the board's io hook
/// sets the mux before the driver touches the controller).
pub fn bring_up_ops() -> [Op; 5] {
    [
        // 1. The EBC's **two** clocks: the gates are active low, so enabling
        //    them *clears* bits 6 and 7 of CLKGATE3_CON — `hclk_ebook` makes
        //    the registers answer, `dclk_ebook` is what clocks the drive codes
        //    out. Board65 opened bit 6 alone and its frame never completed.
        Op::ClearBits {
            block: Block::Cru,
            offset: CRU_CLKGATE3_OFFSET,
            bits: EBOOK_CLOCK_GATE_BITS,
        },
        // 2. The bus mux: GRF[0xC0] |= 0x00C00000.
        Op::SetBits {
            block: Block::Grf,
            offset: GRF_EBC_MUX_OFFSET,
            bits: EBC_MUX_MASK,
        },
        // 3. The panel's power lines.
        Op::DriveGpio {
            pin: PANEL_POWER_GPIO,
            level: PANEL_POWER_ON_LEVEL,
        },
        Op::DriveGpio {
            pin: CABC_ENABLE_GPIO,
            level: CABC_ENABLE_POWER_ON_LEVEL,
        },
        Op::DriveGpio {
            pin: VCOM_GPIO,
            level: VCOM_POWER_ON_LEVEL,
        },
    ]
}

/// The factory's **boot-time** panel state — what the board looks like while
/// the TPS65185 is answering on I²C.
///
/// **Why this exists.** The factory's own boot log puts the three writes of
/// this state *before* the chip is detected:
///
/// | when | what | where |
/// |---|---|---|
/// | 0.563 s | GPIO 186 → **low** (the panel's power line, active low) | `rk29_backlight_io_init`, file `0x404A8` |
/// | 0.895 s | `GRF[0xC0] \|= 0x00C00000` (the EBC's bus mux) | `ebc_io_init`, file `0x40078` |
/// | ~0.9 s | GPIO 152 → **low** (the CABC enable) | `rk29_fb_io_init`, file `0x402D4` |
/// | **1.105 s** | **`papyrus: detected device with ID=65`** | the chip answers |
///
/// A probe that asks the chip for its id **without** this state is asking a
/// chip that is not in the state the factory's chip was in — and a
/// TPS65185 whose supply is not up does not answer at all: the controller
/// starts the address phase, the clock never rises, the phase never ends
/// (`status` = busy, **no** events, **no** NACK), and the driver times out.
///
/// ⇒ **the VCOM probe establishes this state before it talks to the chip.**
/// It is the *power* state, not a frame: the panel's glass is still never
/// driven (no EBC register is written, no waveform is staged).
///
/// The EBC's own clock gate is deliberately **not** part of this: the
/// factory's EBC probe opens it, but nothing the TPS65185 does depends on
/// the EBC's bus clock, and the probe does not touch the EBC at all.
pub fn boot_state_ops() -> [Op; 3] {
    [
        // The panel's power line first: active low, so low = powered.
        Op::DriveGpio {
            pin: PANEL_POWER_GPIO,
            level: PANEL_POWER_ON_LEVEL,
        },
        // The CABC enable: the factory's boot state is **low**
        // (`rk29_fb_io_init`); it goes high only when the EBC is powered
        // (`ebc_power_on`), which is not what a probe does.
        Op::DriveGpio {
            pin: CABC_ENABLE_GPIO,
            level: false,
        },
        // And the EBC's bus mux, exactly as the factory's `ebc_io_init`
        // leaves it (`GRF[0xC0] |= 0x00C00000`).
        Op::SetBits {
            block: Block::Grf,
            offset: GRF_EBC_MUX_OFFSET,
            bits: EBC_MUX_MASK,
        },
    ]
}

/// The factory's tear-down sequence, mirrored from [`bring_up_ops`].
///
/// The factory's `ebc_power_off` (file `0x40158`) powers the panel down
/// (GPIO 186 high), drops the bus mux and lowers the two control lines; the
/// driver then closes the clocks (`ebc_power_set`, file `0x19D18C` →
/// `ebc_clocks_disable`, file `0x19D378`). `VERIFIED`.
pub fn tear_down_ops() -> [Op; 5] {
    [
        // The panel's power line first: active low, so high = off.
        Op::DriveGpio {
            pin: PANEL_POWER_GPIO,
            level: !PANEL_POWER_ON_LEVEL,
        },
        // The bus mux goes away with the panel.
        Op::ClearBits {
            block: Block::Grf,
            offset: GRF_EBC_MUX_OFFSET,
            bits: EBC_MUX_MASK,
        },
        // The two control lines follow.
        Op::DriveGpio {
            pin: CABC_ENABLE_GPIO,
            level: !CABC_ENABLE_POWER_ON_LEVEL,
        },
        Op::DriveGpio {
            pin: VCOM_GPIO,
            level: !VCOM_POWER_ON_LEVEL,
        },
        // The clock gates are active low: setting the bits closes them — both
        // of them, mirroring the bring-up.
        Op::SetBits {
            block: Block::Cru,
            offset: CRU_CLKGATE3_OFFSET,
            bits: EBOOK_CLOCK_GATE_BITS,
        },
    ]
}

/// Opens the EBC's **bus clock** — `hclk_ebook`.
///
/// The gate is **active low** (`gate_mode` clears the bit on enable, file
/// `0x34974`), so opening it *clears* bit 6 of `CLKGATE3_CON`. The factory
/// opens the clocks in the probe (file `0x19BFE0`) and again at the head of
/// every frame (file `0x19AD74` → `0x19A72C`). `VERIFIED`.
pub fn clocks_enable(bus: &mut impl Bus) {
    Op::ClearBits {
        block: Block::Cru,
        offset: CRU_CLKGATE3_OFFSET,
        bits: HCLK_EBOOK_GATE_BIT,
    }
    .apply(bus);
}

/// Closes the EBC's **bus clock** — `hclk_ebook`.
///
/// Setting the (active-low) gate bit stops the clock; the factory does it
/// in `ebc_clocks_disable` at the end of a frame (file `0x19D378`).
/// `VERIFIED`.
pub fn clocks_disable(bus: &mut impl Bus) {
    Op::SetBits {
        block: Block::Cru,
        offset: CRU_CLKGATE3_OFFSET,
        bits: HCLK_EBOOK_GATE_BIT,
    }
    .apply(bus);
}

/// What the EBC clock programming did — the numbers the console prints.
///
/// The fields are the *evidence*, not a summary: the two PLL words and the
/// mode are what the board answered, and `rate_hz` is what those words work
/// out to after the divider is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EbookClock {
    /// `MODE_CON` as read.
    pub mode: u32,
    /// `MODE_CON` after the general field was set to `NORMAL`, if it was
    /// written at all.
    pub mode_after: u32,
    /// `GPLL_CON` as read.
    pub gpll_con: u32,
    /// `CPLL_CON` as read — the source board68 was actually running from.
    pub cpll_con: u32,
    /// Whether the general clock now runs from the PLL.
    pub general_normal: bool,
    /// The rate the chosen source delivers, in Hz.
    pub parent_hz: u64,
    /// The divider field written (value − 1).
    pub div_field: u32,
    /// The resulting `dclk_ebook`, in Hz.
    pub rate_hz: u64,
    /// `CLKSEL16_CON` before the write.
    pub clksel_before: u32,
    /// `CLKSEL16_CON` after it.
    pub clksel_after: u32,
}

/// Points `dclk_ebook` at the **general PLL** and divides it to the
/// factory's 80 MHz.
///
/// # Why this is here
///
/// The factory's `ebc_clocks_init` re-parents `dclk_ebook` to
/// `general_pll` and sets 80 MHz (file `0x19BEAC`…`0x19BF14`). This kernel
/// used to open the clock's **gate** and never touch its **source**: on
/// board68 the selector read `CLKSEL16 = 0x0231_C01C` — source **0**, which
/// is `codec_pll` (a ~24 MHz audio PLL), divided by 15. That is the ~1.6 MHz
/// pixel clock the 28.7-second frame measured, and the reason a whole
/// waveform's phases over-charged the ink.
///
/// # What it writes
///
/// Only two fields of `CLKSEL16_CON`, read-modify-write:
///
/// * the source, bits 12:11 → **2** (`general_pll`);
/// * the divider, bits 17:13 → the smallest `div` with
///   `general_pll / div <= 80 MHz`, stored as `div - 1` — the factory's own
///   rule (file `0x34854`).
///
/// The general PLL's rate is **computed from its own word** (`GPLL_CON`),
/// never assumed. But the board's word alone is not enough: **board69's own
/// read-back proved the loader leaves the general PLL bypassed** —
/// `MODE_CON = 0x41`, its general field (bits 3:2) is `0` = SLOW, so the
/// clock the divider saw was the 24 MHz oscillator, and every waveform phase
/// ran 3.3× too long (`reports/board50-2026-12-07/REPORT.md` §12). This
/// function therefore **sets the field to `NORMAL` itself** before it
/// divides.
///
/// # Why switching the field is safe
///
/// Nothing the loader left running takes the general PLL's output: the
/// board's own timer measures **74.856 MHz** on its clocksource, and a
/// bypassed general clock (the 24 MHz oscillator) cannot produce that
/// number (`research/boot/CLOCK.md` §3.6). The CPU runs from the CPU PLL
/// and the DDR from the DDR PLL — the kernel is executing and fetching from
/// both right now. The PLL's own word (`GPLL_CON`) is **already programmed
/// by the loader** (board69 read `0x578`), so this writes no new rate — it
/// only reconnects an output nothing downstream consumes yet. The panel's
/// frame, the first consumer, runs seconds later: whatever lock time the
/// PLL needs, it has it.
///
/// # Evidence
///
/// The descriptor is the factory's own object for `dclk_ebook` (file
/// `0x4E3040`): register offset 0x54 at `+0x46`, divider mask and shift at
/// `+0x47`/`+0x48`, source mask and shift at `+0x4A`/`+0x4B`, parent table
/// at `+0x4C`. Its rate function (file `0x347FC`) is `parent / (field + 1)`;
/// the parent table (file `0x4E41B0`) is `codec_pll, ddr_pll, general_pll,
/// arm_pll`. `VERIFIED` throughout.
pub fn program_ebook_clock(bus: &mut impl Bus) -> EbookClock {
    use crate::clock::{
        self, CRU_CPLL_CON_OFFSET, CRU_GPLL_CON_OFFSET, CRU_MODE_CON_OFFSET, EBOOK_CLKSEL_OFFSET,
        EBOOK_DIV_MASK, EBOOK_DIV_SHIFT, EBOOK_SOURCE_GENERAL_PLL, EBOOK_SOURCE_MASK,
        EBOOK_SOURCE_SHIFT, EBOOK_TARGET_HZ, XIN_HZ,
    };

    use crate::clock::{MODE_GENERAL_MASK, MODE_GENERAL_NORMAL, MODE_GENERAL_SHIFT};

    let mode = bus.read32(Block::Cru, CRU_MODE_CON_OFFSET);
    let gpll_con = bus.read32(Block::Cru, CRU_GPLL_CON_OFFSET);
    let cpll_con = bus.read32(Block::Cru, CRU_CPLL_CON_OFFSET);

    // The loader leaves the general PLL **bypassed** (board69: `MODE_CON =
    // 0x41`, general field 0). Set the field to `NORMAL` — the factory's
    // own value for the same field — and only then divide. The word itself
    // is the loader's, never ours; if the mode was already `NORMAL` this
    // writes nothing at all.
    let mode_after = clock::with_field(
        mode,
        MODE_GENERAL_MASK,
        MODE_GENERAL_SHIFT,
        MODE_GENERAL_NORMAL,
    );
    if mode_after != mode {
        bus.write32(Block::Cru, CRU_MODE_CON_OFFSET, mode_after);
    }

    // What the selected source actually delivers. If the field is still not
    // `NORMAL` after the write, the oscillator *is* the general clock and
    // that is what the divider sees.
    let general = clock::general_pll_rate_hz(mode_after, gpll_con);
    let parent_hz = general.unwrap_or(XIN_HZ);

    // The factory's rule: the smallest divisor that keeps the result at or
    // under the target. If even ÷32 is too fast, use ÷32 — better a clock
    // that is still too fast than the codec PLL's 45× slow one.
    let div_field = clock::ebook_divider_field(parent_hz, EBOOK_TARGET_HZ).unwrap_or(0x1F);

    let clksel_before = bus.read32(Block::Cru, EBOOK_CLKSEL_OFFSET);
    let clksel_after = clock::with_field(
        clock::with_field(
            clksel_before,
            EBOOK_SOURCE_MASK,
            EBOOK_SOURCE_SHIFT,
            EBOOK_SOURCE_GENERAL_PLL,
        ),
        EBOOK_DIV_MASK,
        EBOOK_DIV_SHIFT,
        div_field,
    );
    bus.write32(Block::Cru, EBOOK_CLKSEL_OFFSET, clksel_after);

    EbookClock {
        mode,
        mode_after,
        gpll_con,
        cpll_con,
        general_normal: general.is_some(),
        parent_hz,
        div_field,
        rate_hz: clock::ebook_rate_hz(parent_hz, div_field),
        clksel_before,
        clksel_after,
    }
}

/// Performs the bring-up sequence: the pixel clock's source and divider
/// first, then the gates, the bus mux and the panel's power.
///
/// The clock comes first for the same reason the factory sets it before it
/// drives a frame: a pixel clock that is derived from the wrong PLL makes
/// every frame 45× too slow, and no gate or waveform can fix that
/// (board68, `reports/board50-2026-12-07/REPORT.md` §10–§11).
pub fn bring_up(bus: &mut impl Bus) -> EbookClock {
    let clock = prepare_ebc(bus);
    power_up_panel(bus);
    clock
}

/// Starts the EBC clocks and selects the bus mux without changing panel GPIOs.
pub fn prepare_ebc(bus: &mut impl Bus) -> EbookClock {
    let clock = program_ebook_clock(bus);
    let [gate, mux, ..] = bring_up_ops();
    gate.apply(bus);
    mux.apply(bus);
    // The pads themselves: the EBC's bus mux at `GRF+0xC0` says the
    // *controller's* bus, and this says which pads the bus leaves on. Both
    // belong to the same step — before a rail, before a register.
    apply_ebc_pin_mux(bus);
    clock
}

/// Applies the three panel power GPIO operations after the rail comes up.
pub fn power_up_panel(bus: &mut impl Bus) {
    let [_, _, power, cabc, vcom] = bring_up_ops();
    for op in [power, cabc, vcom] {
        op.apply(bus);
    }
}

/// Performs the tear-down sequence.
pub fn tear_down(bus: &mut impl Bus) {
    for op in tear_down_ops() {
        op.apply(bus);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_blocks_are_the_factory_iomap_rows() {
        assert_eq!(Block::Cru.base(), 0x2000_0000);
        assert_eq!(Block::Grf.base(), 0x2000_8000);
        assert_eq!(Block::Gpio4.base(), 0x2003_C000);
        assert_eq!(Block::Gpio5.base(), 0x2008_C000);
        assert_eq!(Block::Gpio6.base(), 0x2003_E000);
        assert_eq!(Block::Gpio1.base(), 0x2008_0000);
        // The loader's own port→base table (`E-250`) and the public tree's
        // `RK29_GPIO0_PHYS` both give port 0 at `0x2003_4000`.
        assert_eq!(Block::Gpio0.base(), 0x2003_4000);
        assert_eq!(Block::Gpio0.size(), 0x0000_4000);
        assert_eq!(Block::Gpio0.gpio_port(), Some(0));
    }

    #[test]
    fn the_block_list_is_the_discriminant_order() {
        // `MmioBus` indexes its windows by `block as usize`. A block inserted
        // in the middle of the enum once left that array one short, and the
        // board panicked on `Gpio6` (`E-406`). This test is the guard: the
        // list must be every variant, in the order the casts produce.
        for (index, block) in Block::ALL.iter().enumerate() {
            assert_eq!(
                *block as usize, index,
                "{block:?} does not sit at its own discriminant"
            );
        }
        assert_eq!(
            Block::ALL.len(),
            Block::Pwm as usize + 1,
            "a variant is missing from Block::ALL"
        );
    }

    #[test]
    fn the_addresses_are_physical_not_the_factory_virtual_ones() {
        // CRU + CLKGATE3_CON and GRF + the mux register.
        assert_eq!(Block::Cru.base() + CRU_CLKGATE3_OFFSET as u32, 0x2000_0068);
        assert_eq!(Block::Grf.base() + GRF_EBC_MUX_OFFSET as u32, 0x2000_80C0);
        // The factory kernel's *virtual* twins — never to be written here.
        assert_ne!(Block::Cru.base(), 0xFED0_0000);
        assert_ne!(Block::Grf.base(), 0xFED0_8000);
    }

    #[test]
    fn the_gpio_numbers_are_port_times_32_plus_pin() {
        assert_eq!(PANEL_POWER_GPIO.number, 186);
        assert_eq!(PANEL_POWER_GPIO.number, 5 * 32 + 26);
        assert_eq!(CABC_ENABLE_GPIO.number, 152);
        assert_eq!(CABC_ENABLE_GPIO.number, 4 * 32 + 24);
        assert_eq!(VCOM_GPIO.number, 209);
        assert_eq!(VCOM_GPIO.number, 6 * 32 + 17);
        assert_eq!(PANEL_POWER_GPIO.block.gpio_port(), Some(5));
        assert_eq!(CABC_ENABLE_GPIO.block.gpio_port(), Some(4));
        assert_eq!(VCOM_GPIO.block.gpio_port(), Some(6));
    }

    /// The bring-up opens **both** of the EBC's clocks, not just the bus one.
    ///
    /// Board65's frame never completed with bit 6 alone open: a controller
    /// whose *bus* clock answers can be programmed and read back while its
    /// *pixel* clock is gated — and then no drive code ever leaves it.
    #[test]
    fn the_bring_up_opens_the_pixel_clock_too() {
        assert_eq!(DCLK_EBOOK_GATE_BIT, 0x80);
        // The factory's eight gates in this register: 0, 1, 2, 6, 7, 8, 9, 21.
        assert_eq!(EBOOK_CLOCK_GATE_BITS, 0x0020_03C7);
        match bring_up_ops()[0] {
            Op::ClearBits {
                block: Block::Cru,
                offset,
                bits,
            } => {
                assert_eq!(offset, CRU_CLKGATE3_OFFSET);
                assert_eq!(
                    bits & HCLK_EBOOK_GATE_BIT,
                    HCLK_EBOOK_GATE_BIT,
                    "hclk_ebook's gate must be opened"
                );
                assert_eq!(
                    bits & DCLK_EBOOK_GATE_BIT,
                    DCLK_EBOOK_GATE_BIT,
                    "dclk_ebook's gate must be opened: hclk alone leaves the frame unfinished"
                );
            }
            _ => panic!("the first bring-up op must clear the EBC's clock gates"),
        }
        // And the tear-down closes the same pair, or the next bring-up meets
        // a clock that was left running.
        match tear_down_ops()[4] {
            Op::SetBits { bits, .. } => assert_eq!(bits, EBOOK_CLOCK_GATE_BITS),
            _ => panic!("the last tear-down op must close the EBC's clock gates"),
        }
    }

    /// The pads the panel's bus runs on are put on their **EBC** function,
    /// and only those pads.
    ///
    /// The table is checked against the register map it names — every mux
    /// register is walked whole, so a write that leaked onto a neighbour
    /// pad, or a pad the table missed, cannot pass. The two records whose
    /// contents are known from the factory's binary anchor the layout:
    /// `gpio0b7` (`GPIO0L_CON`, shift 30) and `gpio0d0` (`GPIO0H_CON`,
    /// shift 16) must be on function 1 (`E-253`, `research/kernel/BOARD-CONFIG.md` §5).
    #[test]
    fn prepare_ebc_puts_the_ebc_pads_on_function_one_and_no_other_pin() {
        let mut bus = RecordingBus::new();
        prepare_ebc(&mut bus);

        // The factory's own count: "twenty-eight pins carry an `ebc`
        // function". A pad with no function field is refused by
        // `set_function`, so every entry must have one or the step would
        // apply fewer pads than its table names.
        assert_eq!(EBC_PIN_MUX.len(), 28, "the factory's twenty-eight EBC pads");
        for &(port, pin) in EBC_PIN_MUX.iter() {
            assert!(
                iomux::mux_offset(port, pin).is_some(),
                "gpio{port}/{pin} has no function field and cannot be muxed"
            );
        }

        // 1. Every mux register holds `1` in exactly the fields of the pads
        //    the table names in that half of the port, and `0` everywhere
        //    else. Walking all twelve registers is what makes "no other pin
        //    touched" an assertion rather than a hope.
        let mut written_registers = 0usize;
        for bank in iomux::MUX_BANKS.iter() {
            let mut expected = 0u32;
            for &(port, pin) in EBC_PIN_MUX.iter() {
                if iomux::mux_offset(port, pin) == Some(bank.offset) {
                    expected |= EBC_PIN_MUX_FUNCTION << iomux::field_shift(pin);
                }
            }
            assert_eq!(
                bus.reg(Block::Grf, bank.offset),
                expected,
                "{:?} does not hold the EBC pads' fields and nothing else",
                bank.name
            );
            if expected != 0 {
                written_registers += 1;
            }
        }
        // Three registers carry the pads: `GPIO0L_CON`, `GPIO0H_CON` and
        // `GPIO5H_CON`. No other mux register may be written at all.
        assert_eq!(
            written_registers, 3,
            "the pads live in GPIO0L, GPIO0H and GPIO5H, and nowhere else"
        );
        // The three words themselves, spelled out so the shifts are visible:
        // port 0 pins 8…15 are the **odd** fields of `GPIO0L_CON` (bits
        // 16…30), and pins 16…25 the **even** fields of `GPIO0H_CON` and
        // `GPIO5H_CON` (bits 0…18). Everything else in those registers — and
        // every other register — stays `0`.
        assert_eq!(bus.reg(Block::Grf, 0x48), 0x5555_0000);
        assert_eq!(bus.reg(Block::Grf, 0x4C), 0x0005_5555);
        assert_eq!(bus.reg(Block::Grf, 0x74), 0x0005_5555);

        // 2. The two anchors, spelled out, so a table typo cannot agree with
        //    itself: `GPIO0_B7` at `GRF+0x48` shift 30, `GPIO0_D0` at
        //    `GRF+0x4C` shift 16.
        assert_eq!(
            (bus.reg(Block::Grf, 0x48) >> 30) & iomux::FIELD_MASK,
            EBC_PIN_MUX_FUNCTION,
            "gpio0b7 (record 0, GDOE) must be on function 1"
        );
        assert_eq!(
            (bus.reg(Block::Grf, 0x4C) >> 16) & iomux::FIELD_MASK,
            EBC_PIN_MUX_FUNCTION,
            "gpio0d0 (record 18, SDOE) must be on function 1"
        );

        // 3. One write per pad and no more — the step writes each field
        //    once. The only other GRF write in the bring-up half is the
        //    `0xC0` bus mux, which this step leaves exactly as it was.
        let mux_writes = bus
            .writes()
            .iter()
            .filter(|(block, offset, _)| *block == Block::Grf && *offset != GRF_EBC_MUX_OFFSET)
            .count();
        assert_eq!(
            mux_writes,
            EBC_PIN_MUX.len(),
            "exactly one field write per pad in the table"
        );
        assert_eq!(
            bus.reg(Block::Grf, GRF_EBC_MUX_OFFSET) & EBC_MUX_MASK,
            EBC_MUX_MASK,
            "the 0xC0 bus mux is not this step's business"
        );
    }

    /// The loader zeroed `CLKGATE0..3` (`E-267`), and the board's own console
    /// read `initial=0x00000000` in run №95
    /// (`scratch/panel/2026-12-19/v92/run-95/live/uart.log.bin`). On that start
    /// state the bring-up's `ClearBits` writes the zero word back: every one
    /// of the eight gates — bit 21 included — already reads 0 = running,
    /// and the post-bring-up read-back check (`& EBOOK_CLOCK_GATE_BITS == 0`)
    /// passes without ever having observed a gate move. Only the tear-down's
    /// `SetBits` can move them, and there the silicon has never latched bit 21
    /// (`0x000003C7` since v6). This test pins the no-op, so "opened" is not read
    /// off a check that could never have failed.
    #[test]
    fn the_bring_up_clear_on_a_loader_zeroed_register_is_a_no_op() {
        struct ZeroedBus {
            write: Option<(Block, u16, u32)>,
        }
        impl Bus for ZeroedBus {
            fn read32(&mut self, _: Block, _: u16) -> u32 {
                // The loader's hand-over state, as run №95 read it from the board.
                0
            }
            fn write32(&mut self, block: Block, offset: u16, value: u32) {
                self.write = Some((block, offset, value));
            }
        }
        let mut bus = ZeroedBus { write: None };
        bring_up_ops()[0].apply(&mut bus);
        let (block, offset, value) = bus.write.expect("the bring-up wrote the register");
        assert_eq!((block, offset), (Block::Cru, CRU_CLKGATE3_OFFSET));
        // `0 & !bits` — the word the silicon received changes nothing, and a
        // read-back of zero cannot distinguish the eight gates being open
        // from the register never having been written.
        assert_eq!(value, 0);
        assert_eq!(
            EBOOK_CLOCK_GATE_BITS & (1 << 21),
            1 << 21,
            "bit 21 (hclk_cpu_display) is one of the eight the clear covers"
        );
    }

    #[test]
    fn the_gate_bit_is_bit_six_of_clkgate3() {
        // gate id 0x66 (hclk_ebook) -> bit 0x66 & 0x1F = 6.
        assert_eq!(HCLK_EBOOK_GATE_BIT, 0x40);
        assert_eq!(CRU_CLKGATE3_OFFSET, 0x68);
    }

    /// A host-side bus: one register file per block plus a write log.
    ///
    /// This is the same recorder the external test file
    /// (`crates/platform-rk29/tests/bringup.rs`, `FakeBus`) uses; a unit
    /// test cannot import that crate, so the three helpers are repeated here
    /// rather than the module growing a second abstraction. The register file
    /// is indexed by the block's discriminant, like `MmioBus`'s windows.
    // The crate is `no_std` and `Vec` is not in scope here, so the log is a
    // fixed array. The clock/mux half now writes **thirty** words — the PLL
    // mode, the pixel clock's selector, the clock gates, the bus mux and one
    // field write per EBC pad (28) — so the log has to hold that many.
    const RECORDED_WRITES: usize = 64;

    #[derive(Debug)]
    struct RecordingBus {
        regs: [[u32; 64]; 8],
        writes: [(Block, u16, u32); RECORDED_WRITES],
        count: usize,
    }

    impl RecordingBus {
        fn new() -> Self {
            RecordingBus {
                regs: [[0; 64]; 8],
                writes: [(Block::Cru, 0, 0); RECORDED_WRITES],
                count: 0,
            }
        }

        /// Puts a value into the fake register file before a step runs.
        fn seed(&mut self, block: Block, offset: u16, value: u32) {
            self.regs[block as usize][offset as usize / 4] = value;
        }

        /// Reads the fake register file after a step ran.
        fn reg(&self, block: Block, offset: u16) -> u32 {
            self.regs[block as usize][offset as usize / 4]
        }

        /// The recorded writes, as `(block, offset, value)`.
        fn writes(&self) -> &[(Block, u16, u32)] {
            &self.writes[..self.count]
        }

        /// Keeps only the writes made after this point.
        fn clear_writes(&mut self) {
            self.count = 0;
        }
    }

    impl Bus for RecordingBus {
        fn read32(&mut self, block: Block, offset: u16) -> u32 {
            self.reg(block, offset)
        }

        fn write32(&mut self, block: Block, offset: u16, value: u32) {
            self.regs[block as usize][offset as usize / 4] = value;
            assert!(
                self.count < RECORDED_WRITES,
                "the recording bus is full; raise RECORDED_WRITES"
            );
            self.writes[self.count] = (block, offset, value);
            self.count += 1;
        }
    }

    /// The split of the bring-up is real: `prepare_ebc` touches **no** GPIO,
    /// and `power_up_panel` drives exactly the three panel power pins — the
    /// panel's power line (186, active low → 0), CABC enable (152 → 1) and
    /// VCOM control (209 → 1) — in that order, each as direction then data.
    ///
    /// A split that leaked a GPIO write into the clock/mux half would power
    /// the panel before the rail exists, and one that drove the pins in a
    /// different order or polarity would re-create the factory's own
    /// sequence wrongly (files `0x400DC`, `0x40104`, `0x404A8`).
    #[test]
    fn prepare_ebc_writes_no_gpio_and_power_up_panel_drives_the_three_pins_in_order() {
        let mut bus = RecordingBus::new();
        let (panel_bit, cabc_bit, vcom_bit) = (
            1u32 << PANEL_POWER_GPIO.pin,
            1u32 << CABC_ENABLE_GPIO.pin,
            1u32 << VCOM_GPIO.pin,
        );
        // Every data bit starts set except the two lines that power-up drives
        // **high**: 0xFEFD_FFFF. A low-drive is then a bit *cleared*, a
        // high-drive a bit *set*, and any other bit that moves is a
        // read-modify-write that lost its neighbours. The direction
        // registers start empty.
        const DR_SEED: u32 = 0xFEFD_FFFF;
        bus.seed(Block::Gpio5, GPIO_DR_OFFSET, DR_SEED);
        bus.seed(Block::Gpio4, GPIO_DR_OFFSET, DR_SEED);
        bus.seed(Block::Gpio6, GPIO_DR_OFFSET, DR_SEED);

        // 1. The clock/mux half writes the CRU and the GRF and nothing else.
        prepare_ebc(&mut bus);
        assert!(
            !bus.writes()
                .iter()
                .any(|(block, _, _)| block.gpio_port().is_some()),
            "prepare_ebc must not touch any GPIO: {:?}",
            bus.writes()
        );

        // 2. The power half drives the three pins, direction then data each:
        //    186 low (bit 26 cleared), 152 high (bit 24 set), 209 high
        //    (bit 17 set) — the factory's order and polarity.
        bus.clear_writes();
        power_up_panel(&mut bus);
        assert_eq!(
            bus.writes(),
            [
                (Block::Gpio5, GPIO_DDR_OFFSET, panel_bit),
                (Block::Gpio5, GPIO_DR_OFFSET, 0xFAFD_FFFF),
                (Block::Gpio4, GPIO_DDR_OFFSET, cabc_bit),
                (Block::Gpio4, GPIO_DR_OFFSET, 0xFFFD_FFFF),
                (Block::Gpio6, GPIO_DDR_OFFSET, vcom_bit),
                (Block::Gpio6, GPIO_DR_OFFSET, 0xFEFF_FFFF),
            ],
            "the three power pins, in the factory's order and polarity"
        );

        // 3. And only those three pins moved in the register file.
        assert_eq!(bus.reg(Block::Gpio5, GPIO_DR_OFFSET), 0xFAFD_FFFF);
        assert_eq!(bus.reg(Block::Gpio4, GPIO_DR_OFFSET), 0xFFFD_FFFF);
        assert_eq!(bus.reg(Block::Gpio6, GPIO_DR_OFFSET), 0xFEFF_FFFF);
        assert_eq!(
            bus.reg(Block::Gpio5, GPIO_DDR_OFFSET),
            panel_bit,
            "GPIO 186 is the only output added on port 5"
        );
        assert_eq!(bus.reg(Block::Gpio4, GPIO_DDR_OFFSET), cabc_bit);
        assert_eq!(bus.reg(Block::Gpio6, GPIO_DDR_OFFSET), vcom_bit);
    }
}
