//! The RK29's **pin mux** — the GRF registers that decide what a pad is.
//!
//! Every pad on this SoC can be more than one thing: a GPIO, a UART, an I²C
//! line, a PWM, an EBC bus line. Which one it is, is a two-bit field in the
//! **global register file** (the GRF). This module is the map of those
//! fields: which register holds a pin's field, where the field sits, and
//! what value means "GPIO".
//!
//! # The layout
//!
//! | thing | value | evidence |
//! |---|---|---|
//! | GRF base (physical) | `0x2000_8000` | the factory's iomap row for the GRF (`0xFED08000` / `0x20008000`); `rk29_iomap.h:123-125` |
//! | first iomux register | `GRF + 0x48` (`GPIO0L_CON`) | the factory's mux table; `iomux.h:480-491` |
//! | field width | **2 bits** | the factory's mux table (`interleave` = 2 for all 178 entries); `iomux.h:703` |
//! | bit position | `2 * (pin % 16)` | the factory's mux table; `iomux.h:703` |
//! | **function 0** | **GPIO** | the factory's own call sites (`rk29_mux_api_set(name, 1)` selects the *first* alternative); `iomux.h` (`GPIO5H_GPIO5D2 0`, `GPIO5H_PWM1 1`, …) |
//!
//! The twelve registers are one pair per GPIO port:
//!
//! | port | low half (`L`) | high half (`H`) |
//! |---|---|---|
//! | 0 | `GRF + 0x48` | `GRF + 0x4c` |
//! | 1 | `GRF + 0x50` | `GRF + 0x54` |
//! | 2 | `GRF + 0x58` | `GRF + 0x5c` |
//! | 3 | `GRF + 0x60` | `GRF + 0x64` |
//! | 4 | `GRF + 0x68` | `GRF + 0x6c` |
//! | 5 | `GRF + 0x70` | `GRF + 0x74` |
//! | 6 | **none** | **none** |
//!
//! # Why the coverage is uneven
//!
//! Not every pad has a function field. The factory's mux table holds exactly
//! **178** entries and the public RK29 tree's table holds the same 178 —
//! pin for pin, shift for shift (the two were compared entry by entry). The
//! gaps are real:
//!
//! * `GPIO0L` has no field for pins 0–4 and `GPIO4L` none for pins 0–4:
//!   those are the NAND flash data pins, dedicated to the flash controller;
//! * `GPIO5L` has no field for pins 0–2, `GPIO5H` none for pin 31;
//! * **GPIO port 6 has no iomux register at all** — it has a *pull* register
//!   (`GRF_GPIO6_PULL 0x0090`, `iomux.h`) but no function register. Every
//!   port-6 pad is a GPIO, full stop.
//!
//! `GPIO4_A0` — the loader's recovery key — is one of the pads with **no**
//! function field (it is in the `GPIO4L` gap). That is why the factory's mux
//! name table has no `gpio4a0` entry: there is nothing to name.
//!
//! # The reset default: GPIO — so **do not** write the mux
//!
//! The GRF's iomux registers come out of reset holding **0**, and **0 is the
//! GPIO function**. Two independent facts make this the working assumption:
//!
//! 1. The factory's own mux table records **mode 0 (= GPIO)** for all 178
//!    pins, and `rk29_iomux_init` **never programs them**: it touches an
//!    entry only when `flags != DEFAULT`, and every entry's flag is
//!    `DEFAULT` (`0`) — the factory's `rk29_iomux_init` (file `0x346FC`)
//!    skips every table entry for exactly this reason. The factory then
//!    drives its panel GPIOs (186, 152, 209) and reads its power key (199)
//!    as plain GPIOs, with no mux write anywhere in the path
//!    (`gpio_request` → `direction_output` → `set` only touch the GPIO
//!    block's `DDR`/`DR` and, for pulls, the GRF's *pull* registers).
//! 2. The public RK29 tree says the same thing in its own words: the
//!    per-pin function constants are `GPIOxY_GPIOxYZ 0`, `…_PWM0 1`,
//!    `…_UART1_SOUT 1`, and so on (`iomux.h`).
//!
//! **Consequence for this firmware: the panel's power lines and the power
//! key need no mux write.** Three of the five pins of interest (199, 209,
//! 217 — all on port 6) have no function field at all, so nothing can be
//! mis-muxed there; the other two (186 on `GPIO5H`, 152 on `GPIO4H`) come up
//! as GPIO and the factory itself relies on that.
//!
//! The residual risk is narrow but real: an *earlier* boot stage (the ROM
//! bootloader / U-Boot) could have left one of those two fields on a
//! peripheral function. The loader we boot from does **not** — it contains
//! no write to any iomux register (`FlashBoot.dec.bin` holds the GRF base
//! `0x20008000` only in a table of peripheral addresses). The single
//! measurement that would settle it is one read of `GRF + 0x74` and
//! `GRF + 0x6c` at boot; [`read_function`] is that read.

use crate::mmio::MmioWindow;

/// The GRF's **physical** base address on this board.
///
/// The factory kernel sees the GRF at `0xFED08000` through its MMU; this
/// firmware runs without one and must use the physical address.
/// `VERIFIED` (the factory's iomap row for the GRF, `0xFED08000` /
/// `0x20008000`; corroborated by the public tree's `RK29_GRF_PHYS
/// 0x20008000`, `rk29_iomap.h:123-125`).
pub const GRF_BASE: u32 = 0x2000_8000;

/// The GRF's size in bytes, as its iomap row states it (16 KiB).
///
/// `VERIFIED` — the factory's iomap row.
pub const GRF_SIZE: u32 = 0x0000_4000;

/// The offset of the **first** iomux register (`GPIO0L_CON`) inside the GRF.
///
/// `VERIFIED` (the factory's mux table, whose first entry points at
/// `0xFED08048`; corroborated by the public tree's `RK29_IOMUX_GPIO0L_CON
/// RK29_GRF_BASE+0x48`, `iomux.h:480`).
pub const MUX_FIRST_OFFSET: u16 = 0x48;

/// The width of one pin's function field, in bits.
///
/// `VERIFIED` — the factory's mux table carries `2` for all 178 entries
/// (`interleave`), and the factory's `rk29_mux_set` (file `0x34644`) masks
/// with `mvn r1, ip, lsl r1`, i.e. `~(-1 << width)`.
pub const FIELD_WIDTH: u32 = 2;

/// The mask of one pin's function field, before it is shifted into place.
pub const FIELD_MASK: u32 = (1 << FIELD_WIDTH) - 1;

/// The function value that means **GPIO**.
///
/// `VERIFIED` — the public tree's per-pin constants (`GPIO5H_GPIO5D2 0`,
/// `GPIO5H_PWM1 1`, `GPIO5H_UART1_SIR_IN 2`, `GPIO4H_GPIO4D10 0`,
/// `GPIO4H_CPU_TRACE_DATA10 1`, …, `iomux.h`), and the factory's own call
/// sites: `rk29_mux_api_set(GPIO1B5_PWM0_NAME, 1)` selects the PWM and
/// `rk29_mux_api_set(GPIO1B5_PWM0_NAME, 0)` gives the pin back to the GPIO
/// (kernel file `0x403B4` / `0x40678`).
pub const FUNCTION_GPIO: u32 = 0;

/// The value every iomux field holds after a hardware reset.
///
/// `INFERRED` (strongly; see the module docs): the factory's mux table
/// records mode `0` for all 178 pins, and the factory programs **none** of
/// them — `rk29_iomux_init` skips every entry whose flag is `DEFAULT`
/// (`0`) — yet the factory's panel GPIOs and power key work. The register
/// therefore still holds its power-on value, and that value selects the
/// function the table records: `0` = GPIO.
pub const RESET_VALUE: u32 = FUNCTION_GPIO;

/// One GRF iomux register.
///
/// A register covers one 16-pin half of a GPIO port. `first_pin` and
/// `last_pin` are the pins of that half that actually own a function field
/// in it; the pads outside that range are dedicated to the flash
/// controller (or do not exist) and have no field at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MuxBank {
    /// The GPIO port the register belongs to (`0`..=`5`).
    pub port: u8,
    /// The register's offset inside the GRF.
    pub offset: u16,
    /// The first pin of the half that owns a function field.
    pub first_pin: u8,
    /// The last pin of the half that owns a function field.
    pub last_pin: u8,
    /// The register's name in the public RK29 tree (`GPIO0L_CON` …).
    pub name: &'static str,
}

/// Every GRF iomux register of this SoC — twelve of them, two per port for
/// the six ports that have one.
///
/// `VERIFIED` — the factory's mux table (VA `0xC08E73D0`, file `0x4DF3D0`,
/// 178 records of `0x1C` bytes) lists exactly these twelve registers and
/// exactly these pin ranges; the public RK29 tree's `iomux.c` table lists
/// the same 178 entries with the same registers and shifts.
pub const MUX_BANKS: [MuxBank; 12] = [
    MuxBank {
        port: 0,
        offset: 0x48,
        first_pin: 5,
        last_pin: 15,
        name: "GPIO0L_CON",
    },
    MuxBank {
        port: 0,
        offset: 0x4C,
        first_pin: 16,
        last_pin: 31,
        name: "GPIO0H_CON",
    },
    MuxBank {
        port: 1,
        offset: 0x50,
        first_pin: 0,
        last_pin: 15,
        name: "GPIO1L_CON",
    },
    MuxBank {
        port: 1,
        offset: 0x54,
        first_pin: 16,
        last_pin: 31,
        name: "GPIO1H_CON",
    },
    MuxBank {
        port: 2,
        offset: 0x58,
        first_pin: 0,
        last_pin: 15,
        name: "GPIO2L_CON",
    },
    MuxBank {
        port: 2,
        offset: 0x5C,
        first_pin: 16,
        last_pin: 31,
        name: "GPIO2H_CON",
    },
    MuxBank {
        port: 3,
        offset: 0x60,
        first_pin: 0,
        last_pin: 15,
        name: "GPIO3L_CON",
    },
    MuxBank {
        port: 3,
        offset: 0x64,
        first_pin: 16,
        last_pin: 31,
        name: "GPIO3H_CON",
    },
    MuxBank {
        port: 4,
        offset: 0x68,
        first_pin: 5,
        last_pin: 15,
        name: "GPIO4L_CON",
    },
    MuxBank {
        port: 4,
        offset: 0x6C,
        first_pin: 16,
        last_pin: 31,
        name: "GPIO4H_CON",
    },
    MuxBank {
        port: 5,
        offset: 0x70,
        first_pin: 3,
        last_pin: 15,
        name: "GPIO5L_CON",
    },
    MuxBank {
        port: 5,
        offset: 0x74,
        first_pin: 16,
        last_pin: 30,
        name: "GPIO5H_CON",
    },
];

/// The iomux register that holds a pin's function field, if it has one.
///
/// Returns `None` for a pad with no function field: every pad of port 6,
/// and the flash-dedicated pads `GPIO0_A0`..`GPIO0_A4`,
/// `GPIO4_A0`..`GPIO4_A4`, `GPIO5_A0`..`GPIO5_A2`, `GPIO5_D7`.
///
/// `VERIFIED` — the factory's mux table holds no entry for any of them.
pub const fn mux_bank(port: u8, pin: u8) -> Option<&'static MuxBank> {
    let mut i = 0;
    while i < MUX_BANKS.len() {
        let bank = &MUX_BANKS[i];
        if bank.port == port && pin >= bank.first_pin && pin <= bank.last_pin {
            return Some(bank);
        }
        i += 1;
    }
    None
}

/// The bit position of a pin's function field inside its register.
///
/// `VERIFIED` — the factory's mux table: the field of pin `p` of a half
/// starts at bit `2 * (p mod 16)`.
pub const fn field_shift(pin: u8) -> u32 {
    2 * (pin % 16) as u32
}

/// The mask of a pin's function field, shifted into place.
pub const fn field_mask(pin: u8) -> u32 {
    FIELD_MASK << field_shift(pin)
}

/// The offset of the **pull** register of port 0 inside the GRF.
///
/// `CORROBORATED` — the public tree's `iomux.h` puts the pull registers at
/// `GRF + 0x78 … + 0x90`, four bytes apart, one per port `0`…`6`
/// (`RK29_GRF_GPIO0_PULL` … `RK29_GRF_GPIO6_PULL`).
///
/// ⚠ **A static scan of the recovered kernel finds no reference at all to a
/// pull register** — and that is **not** evidence that the factory never
/// writes one. The address is **computed at run time**: the factory's
/// `rk29_gpiolib_PullUpDown` (kernel file `0x1E4510`) computes the port's
/// register as `GRF + (port + 30) * 4`, so the constant never appears in the
/// image (`E-291`). The factory *has* a pull API; what it does **not** do is
/// use it on the **I²C pads** — those keep whatever the hardware reset left
/// in them, and the factory's own I²C works with that.
pub const PULL_FIRST_OFFSET: u16 = 0x78;

/// The offset of a port's **pull** register inside the GRF.
///
/// `None` for a port that has none (port 7 and up).
pub const fn pull_offset(port: u8) -> Option<u16> {
    if port > 6 {
        return None;
    }
    Some(PULL_FIRST_OFFSET + (port as u16) * 4)
}

/// Sets a pad's **pull-up**, or clears it for a pull-down.
///
/// The factory's own gpiolib settles the encoding. `rk29_gpiolib_PullUpDown`
/// (kernel file `0x1E4510`) computes the port's pull register as
/// `GRF + (port + 30) * 4` — `GRF + 0x78` for port 0, `+0x7C` for port 1 —
/// and it uses **one bit per pad**.
///
/// ⚠ **The bit is cleared for a pull-up.** The factory's function branches on
/// its third argument: `set == 0` **sets** the bit (`orreq r1, r0, r4, lsl
/// r1`), `set != 0` **clears** it (`bicne r1, r0, r4, lsl r1`, file
/// `0x1E454C`). The argument is the caller's request, passed straight
/// through by `gpio_pull_updown` (file `0x1E26C`, `blx r3` at file
/// `0x1E2374`), and the factory's own touch driver asks for a **pull-up**
/// with the value **1** (`gpio_pull_updown(2, 1)`, file `0x27EBE4`).
///
/// ⇒ **a pull-up clears the bit; a pull-down sets it** (`VERIFIED` — the
/// factory's own code and the factory's own call site).
///
/// ⚠ **What the bit means electrically is still open.** If "set" means
/// pull-down, then the reset value of port 1's pull register — **`0xE0`**,
/// measured on the board, bits 5, 6 and 7 — holds the I²C pads *down*, and
/// the factory's working I²C proves the **board** carries external pull-ups
/// on them. Either way the consequence for this project is the same: **the
/// pads' pull register is left exactly as the factory leaves it** (it never
/// writes it for these pads — `E-291`), and the board's own resistors are
/// what hold the bus high.
///
/// The value that is read back is the pad's, whatever it was: the factory
/// never writes this register for the I²C pads, so a kernel that does has
/// to say so (`E-291`).
pub fn set_pull_up(bus: &mut impl GrfBus, port: u8, pin: u8, up: bool) -> bool {
    let Some(offset) = pull_offset(port) else {
        return false;
    };
    let mask = 1u32 << (pin % 32);
    let value = bus.read32(offset);
    // The factory's mechanism: a pull-up **clears** the bit.
    let value = if up { value & !mask } else { value | mask };
    bus.write32(offset, value);
    true
}

/// The offset of the iomux register that holds a pin's function field.
///
/// The same lookup as [`mux_bank`], but it answers with the **offset inside
/// the GRF** rather than with the bank itself — which is what a caller that
/// reads the raw register wants.
pub const fn mux_offset(port: u8, pin: u8) -> Option<u16> {
    match mux_bank(port, pin) {
        Some(bank) => Some(bank.offset),
        None => None,
    }
}

/// The **physical** address of the iomux register that holds a pin's
/// function field, or `None` for a pad that has no field.
///
/// `VERIFIED` for the offsets; the physical base is this firmware's, the
/// factory's twin is `0xFED08000`.
pub const fn register_address(port: u8, pin: u8) -> Option<u32> {
    match mux_bank(port, pin) {
        Some(bank) => Some(GRF_BASE + bank.offset as u32),
        None => None,
    }
}

/// The function a pin has after a hardware reset.
///
/// `Some(FUNCTION_GPIO)` for a pad with a function field, `None` for a pad
/// without one (a pad without a field cannot be anything but a GPIO).
///
/// `INFERRED` — see [`RESET_VALUE`].
pub const fn reset_function(port: u8, pin: u8) -> Option<u32> {
    if mux_bank(port, pin).is_some() {
        Some(RESET_VALUE)
    } else {
        None
    }
}

/// The register bus the iomux writes through.
///
/// The seam exists so that the **address** and the **bit pattern** of a mux
/// write can be checked on the host without any hardware; the hardware
/// implementation is [`MmioWindow`], which is this crate's only path to
/// device memory.
pub trait GrfBus {
    /// Reads the 32-bit register at `GRF + offset`.
    fn read32(&mut self, offset: u16) -> u32;

    /// Writes the 32-bit register at `GRF + offset`.
    fn write32(&mut self, offset: u16, value: u32);
}

impl GrfBus for MmioWindow {
    fn read32(&mut self, offset: u16) -> u32 {
        MmioWindow::read32(self, offset)
    }

    fn write32(&mut self, offset: u16, value: u32) {
        MmioWindow::write32(self, offset, value);
    }
}

/// Reads a pin's current function out of the GRF.
///
/// Returns `None` for a pad with no function field.
///
/// This is the read that settles the one open question about the panel's
/// power lines: if `read_function(&mut window, 5, 26)` says `0`, the pad
/// really is a GPIO after the loader handed over.
pub fn read_function(bus: &mut impl GrfBus, port: u8, pin: u8) -> Option<u32> {
    let bank = mux_bank(port, pin)?;
    Some((bus.read32(bank.offset) >> field_shift(pin)) & FIELD_MASK)
}

/// Selects a pin's function in the GRF.
///
/// This is the factory's own `rk29_mux_set` (kernel file `0x34644`): read
/// the register, clear the pin's `FIELD_WIDTH` bits at `field_shift(pin)`,
/// write the new function in their place, write the register back. The
/// factory's `interleave` is 2, so the cleared mask is exactly the two bits
/// of the field.
///
/// Returns `false` — and writes **nothing** — when the pad has no function
/// field, or when the requested function does not fit into the field.
///
/// ⚠ **The boot path must not call this.** The reset default of every field
/// is already [`FUNCTION_GPIO`], and the factory never writes the mux for
/// the pins this firmware drives. Use it only to *read* the state back
/// (see [`read_function`]) or to re-assert a known-good value after
/// something else has moved the pad.
pub fn set_function(bus: &mut impl GrfBus, port: u8, pin: u8, function: u32) -> bool {
    let Some(bank) = mux_bank(port, pin) else {
        return false;
    };

    // **One deliberate exception to the paragraph above.**
    //
    // `bringup::apply_ebc_pin_mux` calls this function for the panel's own pads
    // (the twenty-eight whose second factory-table name is an `ebc` signal) and
    // sets them to function **1**. The rule above is about the *reset* default —
    // the factory's table records mode 0 for all 178 pins and its own init skips
    // them — and it is right for every other pad. It is not right for these: the
    // board measured them as function 0 with `DDR = 0`, i.e. plain inputs, while
    // the EBC completed frames whose signals never left the SoC along them
    // (report §19). The value is the table's own name order, and this is the
    // only place the boot path may select a function.
    if function > FIELD_MASK {
        return false;
    }
    let mask = field_mask(pin);
    let shift = field_shift(pin);
    let value = bus.read32(bank.offset);
    bus.write32(bank.offset, (value & !mask) | (function << shift));
    true
}
