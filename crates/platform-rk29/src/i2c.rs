//! The **RK29 I²C controller** — the Rockchip I²C the panel's VCOM rail
//! hangs off.
//!
//! The VCOM driver ([`crate::vcom`]) drives the TPS65185 over an I²C seam
//! ([`crate::touch::I2cHal`]). That seam is a *bus*; this module is the
//! **bus itself**: the register-level half that turns "write two bytes to
//! `0x68`" into the controller's own register traffic.
//!
//! Everything here was read out of the **factory kernel**
//! (`research/device/rkflashtool/kernel-from-device.bin`, sha256
//! `8d4c01a8…`), not out of a datasheet: the Rockchip driver
//! (`rk29_i2c_probe`, `rk29_i2c_xfer`, `rk29_i2c_send_msg`,
//! `rk29_i2c_recv_msg`, `rk29_i2c_clockrate`) is in the image, and the
//! offsets below are the ones *it* uses. A function's virtual address is
//! `file offset + 0xC0408000` (`research/kernel/BOARD-CONFIG.md` §1).
//!
//! # The four controllers
//!
//! | adapter | device | physical base | IRQ | evidence |
//!---|---|---|---|---|
//! | `i2c-0` | `rk29_i2c.0` | `0x2002_C000` | 72 | VERIFIED |
//! | **`i2c-1`** | **`rk29_i2c.1`** | **`0x2005_4000`** | **73** | VERIFIED |
//! | `i2c-2` | `rk29_i2c.2` | `0x2005_8000` | 74 | VERIFIED |
//! | `i2c-3` | `rk29_i2c.3` | `0x2005_C000` | 75 | VERIFIED |
//!
//! **Only `i2c-1` is needed here** — it is the bus the TPS65185 hangs off
//! (the factory's VCOM probe asks for adapter 1, file `0x1A4198`). The
//! other three are context.
//!
//! The bases are **VERIFIED twice over**:
//!
//! * the factory's own platform-resource table — the `IORESOURCE_MEM` entry
//!   of each device, at file `0x4DF06C` (the ADC), `0x4DF0A4` (`i2c-0`),
//!   `0x4DF0DC` (`i2c-1`), `0x4DF114` (`i2c-2`), `0x4DF14C` (`i2c-3`);
//!   the resource is what the driver maps (`__arm_ioremap`, file
//!   `0x287C9C`, stored as the window base at file `0x287CA4`);
//! * the **live device**: `/proc/iomem` reads `rk29_i2c.0 0x2002C000`,
//!   `rk29_i2c.1 0x20054000`, `rk29_i2c.2 0x20058000`,
//!   `rk29_i2c.3 0x2005C000` and `/proc/interrupts` gives them IRQ
//!   72/73/74/75 (`E-181`).
//!
//! The public RK2918 tree agrees on all four bases
//! (`research/rk29-reference/RK2918-PERIPHERAL-MAP.md` §1f) — that is
//! `CORROBORATED`, not the source of the numbers used here.
//!
//! ⚠ **The IRQ pairing.** The factory's resource block for one device is
//! **28 bytes per resource**: the `IORESOURCE_IRQ` entry first, the
//! `IORESOURCE_MEM` entry 0x1C bytes later. Reading the memory entry of
//! one device together with the IRQ entry of the *next* one shifts every
//! IRQ by one — which is how `0x2005_4000` ends up quoted with IRQ 74
//! (that is `i2c-2`'s IRQ; `i2c-1`'s is **73**, at file `0x4DF0C0`).
//! `research/unknown-aspects-wave2/VCOM-RAIL.md` §2 carries that
//! off-by-one; the live `/proc/interrupts` settles it.
//!
//! ⚠ **The iomap table holds only `i2c-3`.** `rk29_io_desc` (file
//! `0x1E908`, 24 rows of 16 bytes) maps virtual `0xFED5C000` ↔ physical
//! `0x2005C000` — that is `i2c-3` — and none of the other three. The
//! other bases live in the platform-resource table above.
//!
//! # The register map
//!
//! Offsets are relative to the window base (`dev->base`, the driver's
//! `ioremap` of the resource). The **names** are the factory's usage; the
//! register *names* themselves are datasheet-side and stay `UNKNOWN`.
//!
//! | offset | the factory's use | evidence |
//! |---|---|---|
//! | `0x00` | the byte that goes **out**: the address byte in the address phase, the data byte in the data phase | VERIFIED (file `0x2878B8`, `0x28761C`) |
//! | `0x04` | the byte that comes **in** | VERIFIED (file `0x287594`) |
//! | `0x14` | the interrupt enable: cleared at init, `\| 0x83` while a phase runs, cleared again at the end | VERIFIED (file `0x2873F0`, `0x2874E4`, `0x287AC0`) |
//! | `0x18` | the event flags: cleared before a transfer, read and cleared by the interrupt handler (bit 0 = the master **sent** a byte, bit 1 = the master **received** a byte, bit 7 = an error) | VERIFIED (file `0x28789C`, `0x287F24`, `0x287F34`, `0x287EFC`) |
//! | `0x1C` | the phase command: `5` = the address phase, `4` = the data phase, `6` = the STOP; bit 1 read back says the last command finished | VERIFIED (file `0x2878E0`, `0x287640`, `0x287A80`, `0x287A9C`) |
//! | `0x20` | the status: bit 0 = the bus is busy, bit 1 = the client did not acknowledge | VERIFIED (file `0x2878F4`, `0x287654`, `0x287874`) |
//! | `0x24` | the control: bit 2 = the controller is on, bit 3 = the direction (1 = write, 0 = read), bit 4 = the STOP bit | VERIFIED (file `0x2878A8`, `0x287604`, `0x287560`, `0x2875B8`) |
//! | `0x28` | the enable: bit 6 = the controller runs, bit 7 = the reset, bits 5:0 = the **clock divider** | VERIFIED (file `0x28740C`, `0x2873C0`, `0x287338`) |
//!
//! # The sequence
//!
//! The factory's own order for one **write** (`S 0x68 <reg> <val> P`), from
//! `rk29_i2c_xfer` (file `0x2876AC`), `rk29_i2c_send_msg` (file
//! `0x2875E8`) and `rk29_i2c_init_hw` (file `0x2873AC`):
//!
//! 1. wait until the status says the bus is **not busy** (only before the
//!    first phase of a transfer);
//! 2. clear the event flags (`0x18` = 0);
//! 3. the control: `0x24 |= 0x0C`;
//! 4. the address byte into `0x00` — the 7-bit address shifted left, with
//!    bit 0 set for a read;
//! 5. the control: `0x24 &= ~0x10` (the STOP bit off — this is what makes
//!    the next phase a **repeated START**);
//! 6. `0x1C = 5` — the address phase; wait for it to end;
//! 7. the status must not say "no acknowledge";
//! 8. the data phase: for every byte, the byte into `0x00`, `0x24 &=
//!    ~0x10`, `0x1C = 4`, wait for the phase to end;
//! 9. `0x1C = 6` — the STOP; wait until bit 1 of `0x1C` is set;
//! 10. clear the event flags and the interrupt enable again.
//!
//! A **read** (`S 0x68 <reg> Sr 0x68 <byte> P`) is the same, with the
//! address byte's bit 0 set and the data byte read out of `0x04` instead
//! of written into `0x00`. The **repeated START** is the factory's
//! repeated-START: the register pointer goes out as one message, the read
//! follows as the next, and the STOP comes only after the last one — the
//! STOP bit is cleared again in step 5 of the second message.
//!
//! # Which event ends which phase
//!
//! The event register carries **two** completion bits, and which one the
//! controller raises depends on the **direction** of the phase — not on
//! whether the phase was the address phase or a data phase.
//!
//! The factory's own wait codes say so:
//!
//! * the **address** phase — `rk29_i2c_xfer` arms the wait with the code
//!   **1** (file `0x2878B4`), whatever the direction of the message;
//! * a **written** byte — `rk29_i2c_send_msg` arms it with the code **1**
//!   as well (file `0x287694`);
//! * a **read** byte — `rk29_i2c_recv_msg` arms it with the code **2**
//!   (file `0x2875D0`).
//!
//! And the code *is* the event bit: `rk29_wait_event` stores it in
//! `dev->[0x15C]`, and the handler `rk29_i2c_irq` tests **bit 0** of the
//! event register for the code 1 and **bit 1** for the code 2 (files
//! `0x287F24`, `0x287F34`).
//!
//! So: **bit 0 = the master sent a byte** (the address phase, and every
//! written byte), **bit 1 = the master received a byte** (the read phase).
//!
//! ⚠ **Waiting for bit 1 after a write hangs forever.** A write's
//! completion is bit **0**; bit 1 is only ever raised by a *read*. A driver
//! that waits for the "data done" bit after writing waits for an event that
//! will never come — and the phase that hangs is the **first written byte**,
//! which is why the rail never comes up (`E-279`).
//!
//! # How the factory waits
//!
//! The factory waits for the phases on the **interrupt** (IRQ 73 for
//! `i2c-1`): `rk29_wait_event` (file `0x2874BC`) arms `0x14 |= 0x83` and
//! sleeps in `wait_for_completion_interruptible_timeout`; the handler
//! `rk29_i2c_irq` (file `0x287EC4`) reads `0x18`, clears the bit it
//! consumed and completes. The only *polling* the factory does is the
//! **bus-idle wait** before the first phase (file `0x287874`) and the
//! **STOP wait** (file `0x287A9C`).
//!
//! This module **polls the same bits instead of taking the interrupt** —
//! a bare-metal kernel has no interrupt controller wired up yet, and the
//! bits the factory's handler reads are the bits this polls. Every wait
//! is **bounded**: a phase that never ends becomes [`I2cError::Timeout`]
//! instead of a hang.
//!
//! The factory's **arming** is reproduced all the same: `rk29_wait_event`
//! writes `0x14 |= 0x83` before it waits (file `0x2874E4`), and the
//! handler masks the interrupts off again (file `0x287FE0`). This module
//! arms the same bits before each phase and masks them off after it, so
//! the controller sees the same register traffic the factory gave it.
//!
//! The factory's **bound** is the other one: its wait is
//! `wait_for_completion_interruptible_timeout` with 100 000 µs (the value
//! at `dev->[0x128]`, file `0x28778C`) — **100 ms**. The bound here is
//! [`DEFAULT_POLL_BUDGET`] polls, which at the SDK's own calibration
//! (13 polls per µs) is a little over 100 ms.
//!
//! The factory's **bus-idle wait** (file `0x287844`: 1000 times, then it
//! gives up and carries on) is done before **every** message, not only
//! before the first one — the second message of a repeated START waits
//! for the bus as well.
//!
//! # The clock divider
//!
//! The factory computes the divider in `rk29_i2c_clockrate` (file
//! `0x287284`) from the rate of the `"i2c"` clock
//! (`clk_get_rate(clk_get("i2c"))`, file `0x287298`) and the wanted SCL
//! rate:
//!
//! * the divider is **six bits** in the enable register: `0x28` bits 5:0;
//! * the field's layout is **`exp | (rem << 3)`** — the *shift exponent* in
//!   bits 2:0 and the *count* in bits 5:3. The factory's own code says so:
//!   `bic r2, r2, #0x3f` (file `0x28732C`) clears the field, `orr r5, r5, r2`
//!   (file `0x287330`) puts the **exponent into the low bits**, and
//!   `orr r7, r5, r7, lsl #3` (file `0x287334`) shifts the count up by
//!   three before the write (file `0x287338`). The tree's own driver of the
//!   same lineage agrees (`drivers/i2c/busses/i2c-rk29.c`: `tmp |= exp;`
//!   `tmp |= rem << I2CCDVR_EXP_BITS;`, `I2CCDVR_EXP_BITS = 3`).
//!   ⚠ **This layout used to be the other way round here** (`(exp << 3) |
//!   rem`). The pair it computed was right — exp 1, rem 4 for the board —
//!   but the *encoding* was inverted, and the two halves of this module
//!   agreed with each other, so nothing noticed: on the real chip `0x0C`
//!   reads as exp 4 / rem 1, i.e. **112.5 kHz**, not the 370 kHz it
//!   claimed. The correct field is **`0x21`**.
//! * the search picks the smallest `exp` with
//!   `rate / ((5 * target) << (exp + 1)) <= 7`, and `rem` is that quotient
//!   (files `0x2872C8`–`0x2872F4`);
//! * the rate that comes out is
//!   `rate / (5 * (rem + 1) << (exp + 1))` (file `0x287314`).
//!
//! The board's own target is **400 kHz** — the platform data of every
//! controller carries `0x61A80` = 400 000 at offset `0x0C` (file
//! `0x4E5034`) — and the driver falls back to 100 kHz when that field is
//! zero (file `0x287BF8`). The *source* clock is a **runtime** value
//! (`clk_get_rate`): for **`i2c-1`** the `"i2c1"` clock's parent is
//! **`pclk_periph`**, **36 MHz** on the live board
//! ([`I2C1_SOURCE_HZ`]), but the node's own rate is not a constant in the
//! image — so [`I2cController::init`] takes it as an argument.
//!
//! ⚠ **`i2c-1` is not `i2c-0`.** The binding table's row for `rk29_i2c.0`
//! (file `0x4E10B0`) names `pclk_cpu` — 37 MHz — while the row for
//! `rk29_i2c.1` (file `0x4E10C4`) names `pclk_periph` — 36 MHz. A note
//! read the `i2c0` clock template and generalised it to the whole bus.
//!
//! # The clock gate
//!
//! The divider above is the controller's own; the **gate** that lets the
//! clock run at all is the **CRU's**. `i2c-1`'s gate is
//! [`I2C1_CLOCK_GATE_BIT`] — bit 12 of [`CRU_CLKGATE2_OFFSET`] — and it is
//! **active low**: the factory's `gate_mode` (file `0x34930`) *clears* the
//! bit to enable a clock (`bic`, file `0x34974`) and sets it to disable one
//! (`orr`, file `0x34978`). The register holds many gates, so opening one
//! is a **read-modify-write** that touches that bit only.
//!
//! # Deliberate differences from the factory
//!
//! * **the completion is polled, not interrupted** (see above);
//! * **the waits are bounded** — the factory's STOP poll is bounded but its
//!   phase wait is not;
//! * **the last byte's acknowledge is tolerated** — the factory ignores a
//!   "no acknowledge" on the *last* byte of a write (file `0x28766C`);
//!   [`TOLERATE_LAST_BYTE_NACK`] keeps that behaviour and says so;
//! * the factory's Rockchip-specific "write one byte, then read one"
//!   combined message (flags bit `0x40`, file `0x2879B4`) is **not**
//!   implemented — nothing on this board uses it.

use crate::mmio::MmioWindow;
use crate::touch::I2cHal;

/// The physical base of `i2c-0` — `rk29_i2c.0`.
///
/// VERIFIED — the factory's platform-resource table (file `0x4DF0A4`) and
/// the live `/proc/iomem` (`E-181`).
pub const I2C0_PHYS_BASE: u32 = 0x2002_C000;

/// The physical base of `i2c-1` — `rk29_i2c.1`, **the bus the panel's VCOM
/// rail hangs off**.
///
/// VERIFIED — the factory's platform-resource table (file `0x4DF0DC`) and
/// the live `/proc/iomem` (`E-181`).
pub const I2C1_PHYS_BASE: u32 = 0x2005_4000;

/// The physical base of `i2c-2` — `rk29_i2c.2`.
///
/// VERIFIED — the factory's platform-resource table (file `0x4DF114`) and
/// the live `/proc/iomem` (`E-181`).
pub const I2C2_PHYS_BASE: u32 = 0x2005_8000;

/// The physical base of `i2c-3` — `rk29_i2c.3`.
///
/// VERIFIED — the factory's platform-resource table (file `0x4DF14C`) and
/// the live `/proc/iomem` (`E-181`). This is the **only** I²C controller
/// in the factory's iomap table (`rk29_io_desc`, file `0x1EA78`).
pub const I2C3_PHYS_BASE: u32 = 0x2005_C000;

/// The interrupt of `i2c-0`.
///
/// VERIFIED — the live `/proc/interrupts` (`E-181`); the factory's resource
/// block carries the same number at file `0x4DF088`.
pub const I2C0_IRQ: u32 = 72;

/// The interrupt of `i2c-1` — the VCOM rail's bus.
///
/// VERIFIED — the live `/proc/interrupts` (`E-181`); the factory's resource
/// block carries the same number at file `0x4DF0C0`.
///
/// ⚠ **73, not 74.** `research/unknown-aspects-wave2/VCOM-RAIL.md` §2
/// quotes 74 for this controller; 74 is `i2c-2`'s interrupt (file
/// `0x4DF0F8`). The number above is the one the running kernel reports.
pub const I2C1_IRQ: u32 = 73;

/// The interrupt of `i2c-2`.
///
/// VERIFIED — the live `/proc/interrupts` (`E-181`); the factory's resource
/// block at file `0x4DF0F8`.
pub const I2C2_IRQ: u32 = 74;

/// The interrupt of `i2c-3`.
///
/// VERIFIED — the live `/proc/interrupts` (`E-181`); the factory's resource
/// block at file `0x4DF130`.
pub const I2C3_IRQ: u32 = 75;

/// The size of one controller's register window.
///
/// VERIFIED — the factory's resource extent (`0x2002C000..0x2002CFFF` and
/// its siblings: 4 KiB).
pub const I2C_BLOCK_SIZE: u32 = 0x1000;

/// Register `0x00` — the byte that goes **out**.
///
/// VERIFIED — the address byte (file `0x2878B8`) and the data byte (file
/// `0x28761C`) both land here.
pub const REG_DATA_OUT: u16 = 0x00;

/// Register `0x04` — the byte that comes **in**.
///
/// VERIFIED (file `0x287594`).
pub const REG_DATA_IN: u16 = 0x04;

/// Register `0x14` — the interrupt enable.
///
/// VERIFIED — cleared at init (file `0x2873F0`), armed with `0x83` while a
/// phase runs (file `0x2874E4`), cleared again at the end (file
/// `0x287AC0`).
pub const REG_INT_EN: u16 = 0x14;

/// Register `0x18` — the event flags.
///
/// VERIFIED — cleared before a transfer (file `0x28789C`), read and
/// cleared by the factory's interrupt handler (files `0x287F24`,
/// `0x287F34`, `0x287F40`).
pub const REG_EVENTS: u16 = 0x18;

/// Register `0x1C` — the phase command.
///
/// VERIFIED — `5` = the address phase (file `0x2878E0`), `4` = the data
/// phase (file `0x287640`), `6` = the STOP (file `0x287A80`); bit 1 read
/// back says the last command finished (file `0x287A9C`).
pub const REG_CMD: u16 = 0x1C;

/// Register `0x20` — the status.
///
/// VERIFIED — bit 0 = the bus is busy (file `0x287874`), bit 1 = the client
/// did not acknowledge (files `0x2878F4`, `0x287654`).
pub const REG_STATUS: u16 = 0x20;

/// Register `0x24` — the control.
///
/// VERIFIED — bits 2 and 3 are set before the address phase (file
/// `0x2878A8`), bit 3 is the direction (set for a write at file
/// `0x287604`, cleared for a read at file `0x287560`), bit 4 is the STOP
/// bit (file `0x2875B8`).
pub const REG_CTRL: u16 = 0x24;

/// Register `0x28` — the enable and the clock divider.
///
/// VERIFIED — bit 6 = the controller runs (file `0x28740C`), bit 7 = the
/// reset (file `0x2873C0`), bits 5:0 = the divider (file `0x287338`).
pub const REG_ENABLE: u16 = 0x28;

/// The command that starts the **address** phase.
///
/// VERIFIED (file `0x2878E0`).
pub const CMD_ADDRESS: u32 = 5;

/// The command that starts the **data** phase.
///
/// VERIFIED (file `0x287640`).
pub const CMD_DATA: u32 = 4;

/// The command that issues the **STOP**.
///
/// VERIFIED (file `0x287A80`).
pub const CMD_STOP: u32 = 6;

/// Bit 1 of the command register — the last command has finished.
///
/// VERIFIED (file `0x287A9C`).
pub const CMD_DONE: u32 = 0x2;

/// Bit 0 of the event register — the master **sent** a byte: the phase
/// ended with the byte going **out**.
///
/// This is the completion of the **address phase** (file `0x2878B4`, the
/// wait code 1) **and** of every **written** byte (file `0x287694`, the
/// wait code 1) — the bit depends on the **direction**, not on which
/// phase it was.
///
/// ⚠ **This is the bit a write waits for.** Waiting for
/// [`EVENT_RX_DONE`] after a write waits for an event the controller only
/// raises when it *receives* — and the wait never ends (`E-279`).
pub const EVENT_TX_DONE: u32 = 0x1;

/// Bit 1 of the event register — the master **received** a byte: the phase
/// ended with the byte coming **in**, and the byte is in register `0x04`.
///
/// This is the completion of the **read** phase only (file `0x2875D0`, the
/// wait code 2).
pub const EVENT_RX_DONE: u32 = 0x2;

/// Bit 7 of the event register — the controller reported an error.
///
/// VERIFIED (file `0x287EFC`). The factory's handler turns it into the
/// device's own error status (file `0x287FF04`); this driver reports it
/// as [`I2cError::BusError`] instead of waiting for an event that will
/// not come.
pub const EVENT_ERROR: u32 = 0x80;

/// The bits the factory arms in the interrupt enable while it waits for a
/// phase: the two completion bits and the error bit.
///
/// VERIFIED — `rk29_wait_event` writes `0x14 |= 0x83` (file `0x2874E4`)
/// before every phase.
pub const INT_ENABLE_PHASE: u32 = 0x83;

/// Bit 0 of the status register — the bus is busy.
///
/// VERIFIED (file `0x287874`).
pub const STATUS_BUSY: u32 = 0x1;

/// Bit 1 of the status register — the client did not acknowledge.
///
/// VERIFIED (file `0x2878F4`).
pub const STATUS_NACK: u32 = 0x2;

/// Bit 2 of the control register — the controller is on.
///
/// VERIFIED (file `0x2878A8`, the factory's `| 0x0C`).
pub const CTRL_ENABLE: u32 = 0x4;

/// Bit 3 of the control register — the direction: 1 = write, 0 = read.
///
/// VERIFIED (file `0x287604` sets it for a write, file `0x287560` clears it
/// for a read).
pub const CTRL_MODE: u32 = 0x8;

/// Bit 4 of the control register — the STOP bit.
///
/// VERIFIED (file `0x2875B8`).
pub const CTRL_STOP: u32 = 0x10;

/// Bit 6 of the enable register — the controller runs.
///
/// VERIFIED (file `0x28740C`).
pub const ENABLE_RUN: u32 = 0x40;

/// Bit 7 of the enable register — the reset.
///
/// VERIFIED (file `0x2873C0`).
pub const ENABLE_RESET: u32 = 0x80;

/// The divider field in the enable register — bits 5:0.
///
/// VERIFIED (file `0x28732C`, the factory's `& ~0x3F`).
pub const ENABLE_DIVIDER_MASK: u32 = 0x3F;

/// The CRU register that holds the I²C controllers' clock gates —
/// `CLKGATE2_CON`, at offset **`0x64`** inside the CRU.
///
/// VERIFIED — the factory's `gate_mode` (file `0x34930`) computes a gate's
/// register as `(gate_id >> 5) * 4 + 0x5C` and its bit as
/// `gate_id & 0x1F`; the `i2c1` clock's gate id is **76** (the id byte at
/// `+0x44` of its clock template, file `0x4E31D0`), so the register is
/// `(76 >> 5) * 4 + 0x5C = 0x64`. CORROBORATED — the tree's `cru.h` names
/// that register `CRU_CLKGATE2_CON` and that id `CLK_GATE_I2C1`.
pub const CRU_CLKGATE2_OFFSET: u16 = 0x64;

/// The `i2c-1` clock gate — **bit 12** of [`CRU_CLKGATE2_OFFSET`].
///
/// VERIFIED — `76 & 0x1F = 12` (the same `gate_mode`, file `0x34930`).
/// CORROBORATED — the tree's clock-gate enum names id 76 `CLK_GATE_I2C1`.
///
/// ⚠ **The gate is active low**: a **set** bit means the clock is gated
/// **off**. The factory's `gate_mode` *clears* the bit to enable the clock
/// (`bic`, file `0x34974`) and sets it to disable it (`orr`, file
/// `0x34978`) — the same polarity `E-241` records for `hclk_ebook`.
pub const I2C1_CLOCK_GATE_BIT: u32 = 1 << 12;

/// The source clock of **`i2c-1`** — its parent `pclk_periph`, **36 MHz**.
///
/// CORROBORATED — the factory's clock-binding table's row for `rk29_i2c.1`
/// (file `0x4E10C4`) points at the clock object `i2c1` (file `0x4E31D0`),
/// whose parent (the word at `+0x0C`) is `pclk_periph` (file `0x4E1698`);
/// a clock with no recalc function inherits its parent's rate verbatim (the
/// factory's `__clk_recalc`, file `0x352D8`), and the live boot log prints
/// `…/aclk_periph/hclk_periph/pclk_periph): …/144/72/36 MHz`
/// (`research/boot/live/factory-boot-20261109.txt` line 31).
///
/// ⚠ **Not `pclk_cpu`.** That is `i2c-0`'s parent (binding row file
/// `0x4E10B0`) and it is 37 MHz.
pub const I2C1_SOURCE_HZ: u32 = 36_000_000;

/// The SCL rate the board asks these controllers for: **400 kHz**.
///
/// VERIFIED — the platform data of every controller carries `0x61A80` =
/// 400 000 at offset `0x0C` (file `0x4E5034`); the driver's probe copies
/// it into the device (file `0x287BEC`).
pub const BOARD_SCL_HZ: u32 = 400_000;

/// The SCL rate the factory falls back to when the platform data leaves
/// the rate field empty.
///
/// VERIFIED (file `0x287BF8`, the `0x186A0` = 100 000 literal).
pub const DEFAULT_SCL_HZ: u32 = 100_000;

/// The SCL rate a bus whose **source rate is not known** should ask for:
/// **100 kHz**.
///
/// # Why this number exists
///
/// The board asks for [`BOARD_SCL_HZ`] (400 kHz) — and the factory computes
/// the divider from the rate it **reads at runtime**, so its bus is always
/// 400 kHz. Our kernel does not read the rate: it inherits the **loader's**
/// clock tree, and the divider it writes is computed from a *nominal*.
///
/// ⇒ **and the tree is not the nominal.** The board's own timer 3 measures
/// **74 856 240 Hz** in our tree — **2.08×** the factory's nominal 36 MHz
/// (`research/boot/live/probe-fail-clock-20261111.txt`, `E-322`). The
/// divider `0x21` that the nominal produces is therefore **360 kHz at
/// 36 MHz and 748 kHz at 74.86 MHz** — and 748 kHz is past what the rail's
/// own chip is specified for (Fast mode, 400 kHz).
///
/// # Why 100 kHz fixes it
///
/// The divider's search (the factory's, [`clock_divider`]) picks the first
/// exponent whose count fits in three bits, so the rate that comes out is
/// close to the target whatever the source is — **provided the source is
/// the right one**. With this target the search lands the bus in
/// **[50 kHz, 118 kHz] for every source from 1 MHz to 1.2 GHz** (the host
/// test below walks the whole range) — that is **standard mode**, the mode
/// every I²C device must support, and far below the chip's 400 kHz.
///
/// ⇒ the bus works whatever the loader's tree is, and the register traffic
/// the rail needs (a handful of writes) is not throughput-bound.
pub const SAFE_SCL_HZ: u32 = 100_000;

/// The divisor a divider field stands for: the SCL rate is
/// `source / divider_denominator(divider)`.
///
/// VERIFIED — the factory's own arithmetic (file `0x287314`):
/// `source / (5 * (rem + 1) << (exp + 1))`, with the exponent in the low
/// bits of the field and the count in bits 5:3.
pub const fn divider_denominator(divider: u8) -> u32 {
    let exp = (divider & 0x7) as u32;
    let rem = (divider >> 3) as u32;
    (5 * (rem + 1)) << (exp + 1)
}

/// Whether a "no acknowledge" on the **last** byte of a write is
/// tolerated.
///
/// The factory tolerates it (file `0x28766C`: the loop leaves the error
/// path when the byte just sent was the last one). This is the factory's
/// behaviour, kept so that this driver talks to the silicon the factory
/// talked to — but it does mean a write whose *last* byte was refused is
/// reported as a success. Set it to `false` to have every refusal
/// reported.
pub const TOLERATE_LAST_BYTE_NACK: bool = true;

/// How many times a wait for a **phase** may look at its register before
/// it gives up.
///
/// The factory's phase wait is not a poll at all — it waits for the
/// interrupt, with a **100 ms** bound (the 100 000 µs at `dev->[0x128]`,
/// file `0x28778C`). This driver polls, so it needs a bound of its own,
/// and the bound is the factory's: at the SDK's own calibration (13 polls
/// per µs) two million polls are a little over 100 ms.
///
/// ⚠ The **old** bound was 1000 polls — about 77 µs. A phase at 360 kHz
/// takes ~25 µs, so the old bound was three times the phase and *just*
/// enough — for a bus that answers at once. A bus that is slow, or a
/// controller that takes its time, would be declared dead while it was
/// still working.
pub const DEFAULT_POLL_BUDGET: u32 = 2_000_000;

/// The register seam the controller needs.
///
/// The crate touches raw pointers only in [`crate::mmio`]; this trait is
/// the seam above [`MmioWindow`], so the transfer logic can be exercised
/// on the host against a fake register file.
pub trait RegisterBus {
    /// Reads the 32-bit register at `offset`.
    fn read32(&mut self, offset: u16) -> u32;

    /// Writes the 32-bit register at `offset`.
    fn write32(&mut self, offset: u16, value: u32);
}

impl RegisterBus for MmioWindow {
    fn read32(&mut self, offset: u16) -> u32 {
        MmioWindow::read32(self, offset)
    }

    fn write32(&mut self, offset: u16, value: u32) {
        MmioWindow::write32(self, offset, value);
    }
}

/// The pads a bus is on, as the pad work names them: the GPIO **port** and
/// the two pins inside it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BusPads {
    /// The GPIO port both pads live on.
    pub port: u8,
    /// The **SDA** pin inside the port (0…31).
    pub sda: u8,
    /// The **SCL** pin inside the port (0…31).
    pub scl: u8,
}

/// What the two lines read after a bus clear — `true` is **high**.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BusLevels {
    /// The **SDA** line, as the pad reads it.
    pub sda_high: bool,
    /// The **SCL** line, as the pad reads it.
    pub scl_high: bool,
}

impl BusLevels {
    /// Whether the bus is free: **both** lines high.
    pub const fn free(self) -> bool {
        self.sda_high && self.scl_high
    }
}

/// How many clocks a bus clear sends: the nine an I²C slave needs to finish
/// the byte it believes it is in the middle of.
pub const BUS_CLEAR_CLOCKS: u32 = 9;

/// How many ticks of the caller's delay the controller is held in reset for
/// while the pads are off it.
///
/// The factory waits **16 781 µs** after asserting the reset before it
/// releases it (the `__const_udelay(0x10624C)` at file `0x2873C8`), and the
/// kernel's own delay tick is one millisecond — so seventeen. This is not a
/// convention: Board28 wrote the reset and released it **inside the same
/// millisecond** (`o1 reset` and `o1 rel` carry the same timestamp), which is
/// why its reset did not release the line (`E-388(c)`), and a reset that is
/// not held long enough is not the factory's reset.
pub const BUS_CLEAR_RESET_TICKS: u32 = 17;

/// The two rates a bus clear programmes: the controller's own clock, and the
/// SCL rate it is asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BusRate {
    /// The `"i2c"` clock's rate — read at runtime on this board.
    pub source_hz: u32,
    /// The SCL rate to programme into the divider.
    pub target_hz: u32,
}

/// Clears a bus an aborted phase left latched low — on the **pads**, with the
/// controller's own state cleared while its output is disconnected.
///
/// # Why this exists (E-388)
///
/// Board28 asked the question while the line was low, and the answer was not
/// a device: with both pads returned to GPIO inputs the board's own pull-ups
/// raised SCL — and re-muxing them with **no new phase** took it low again,
/// because the controller's output stage was still asserting. The same
/// signature appeared on I²C2, a bus whose driver answers: the latch is the
/// raw phase plus the pad mux, not one bus.
///
/// ⇒ **one release is not enough.** Clocks on the pads alone leave the
/// controller latched, and a re-mux puts the line straight back down. And the
/// converse alone is not enough either: Board28 wrote the controller's reset
/// and released it without the factory's 16.8 ms hold, and the line stayed
/// low. So this function does both, in an order that keeps them from undoing
/// each other:
///
/// 1. the controller's `RUN` off and its `RESET` **on** — before anything
///    else, so its output stage can no longer fight the pads;
/// 2. both pads to **function 0** (GPIO) — the step Board28 showed releases
///    the line;
/// 3. both as **inputs** with the latch **high**, then SCL as an output and
///    [`BUS_CLEAR_CLOCKS`] low/high pairs, with a `delay()` between edges —
///    the caller owns the rate;
/// 4. the STOP: SDA low, SCL high, SDA high;
/// 5. the reset **held** for [`BUS_CLEAR_RESET_TICKS`] ticks while the pads
///    are still off the controller;
/// 6. the controller brought **fully up while the pads are still off it**:
///    the reset released, the divider programmed, the interrupts masked and
///    `RUN` set (`E-390` — the pad drives SCL low in the controller
///    function **while the controller is stopped**, so remuxing with `RUN`
///    off is what undid the clocks on Board29);
/// 7. the mux back on `function`, with the controller **running**;
/// 8. the pads released and the levels read (`EXT_PORT`) — **with the mux
///    restored**, because a level read while the pads are still GPIO says
///    nothing about what the driver will meet a microsecond later.
///
/// # What it does **not** do
///
/// It does not decide the rate: the divider is programmed from the rates the
/// caller passes, and a rate the clock cannot reach clamps to the largest
/// divider the way the factory clamps. It writes no device and sends no
/// address — the only things on the wires are SCL's clock and the STOP. It
/// does not
/// decide whether the bus came free: [`BusLevels::free`] is the caller's
/// question, because "a line stayed low" is a finding about the board, not an
/// error of this code.
pub fn clear_stuck_bus(
    grf: &mut impl crate::iomux::GrfBus,
    gpio: &mut impl RegisterBus,
    controller: &mut impl RegisterBus,
    pads: BusPads,
    function: u32,
    rate: BusRate,
    delay: &mut impl FnMut(),
) -> BusLevels {
    use crate::bringup::GPIO_EXT_PORT_OFFSET;
    use crate::iomux;

    let sda = 1u32 << pads.sda;
    let scl = 1u32 << pads.scl;

    // 1. The controller out of the way: its run off, its reset on. A reset
    //    that is merely *written* is what Board28 tried.
    let enable = controller.read32(REG_ENABLE);
    controller.write32(REG_ENABLE, (enable & !ENABLE_RUN) | ENABLE_RESET);

    // 2. The pads off the controller. This is the step Board28 showed
    //    releases the line, so it comes before any edge.
    iomux::set_function(grf, pads.port, pads.sda, iomux::FUNCTION_GPIO);
    iomux::set_function(grf, pads.port, pads.scl, iomux::FUNCTION_GPIO);

    // 3. Both released, the latch high, then SCL driven. The latch is set
    //    while the pin is still an input, so the edge into the slave is a
    //    rising one.
    set_direction(gpio, sda, false);
    set_direction(gpio, scl, false);
    set_level(gpio, sda, true);
    set_level(gpio, scl, true);
    delay();
    set_direction(gpio, scl, true);

    for _ in 0..BUS_CLEAR_CLOCKS {
        set_level(gpio, scl, false);
        delay();
        set_level(gpio, scl, true);
        delay();
    }

    // 4. The STOP.
    set_direction(gpio, sda, true);
    set_level(gpio, sda, false);
    delay();
    set_level(gpio, scl, true);
    delay();
    set_level(gpio, sda, true);
    delay();
    set_direction(gpio, sda, false);

    // 5. The reset held, for as long as the factory holds it.
    for _ in 0..BUS_CLEAR_RESET_TICKS {
        delay();
    }

    // 6. The controller fully up **while the pads are still off it**. Board30
    //    showed the pad drives SCL low in the controller function while the
    //    controller is stopped — so the remux has to meet a running
    //    controller, not a reset one (`E-390`).
    let divider = clock_divider(rate.source_hz, rate.target_hz).unwrap_or(0x3F);
    let enable = controller.read32(REG_ENABLE) & !ENABLE_RESET & !ENABLE_DIVIDER_MASK;
    controller.write32(REG_ENABLE, enable | u32::from(divider));
    controller.write32(REG_INT_EN, 0);
    controller.write32(REG_CMD, 0);
    controller.write32(REG_CMD, 0);
    let enable = controller.read32(REG_ENABLE);
    controller.write32(REG_ENABLE, enable | ENABLE_RUN);

    // 7. The mux back, with the controller **running**.
    iomux::set_function(grf, pads.port, pads.sda, function);
    iomux::set_function(grf, pads.port, pads.scl, function);

    // 8. The pads released (harmless with the mux on the controller — the
    //    peripheral owns them — and it is what makes the reading a reading
    //    of the line), and then the levels, with the mux restored.
    set_direction(gpio, sda, false);
    set_direction(gpio, scl, false);
    delay();
    let ext = gpio.read32(GPIO_EXT_PORT_OFFSET);

    BusLevels {
        sda_high: ext & sda != 0,
        scl_high: ext & scl != 0,
    }
}

/// Sets `mask`'s pins to `high` in the port's data register.
fn set_level(gpio: &mut impl RegisterBus, mask: u32, high: bool) {
    let dr = gpio.read32(crate::bringup::GPIO_DR_OFFSET);
    let value = if high { dr | mask } else { dr & !mask };
    gpio.write32(crate::bringup::GPIO_DR_OFFSET, value);
}

/// Sets `mask`'s pins as outputs (`true`) or inputs (`false`).
fn set_direction(gpio: &mut impl RegisterBus, mask: u32, output: bool) {
    let ddr = gpio.read32(crate::bringup::GPIO_DDR_OFFSET);
    let value = if output { ddr | mask } else { ddr & !mask };
    gpio.write32(crate::bringup::GPIO_DDR_OFFSET, value);
}
/// What can go wrong on the bus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum I2cError {
    /// The client did not acknowledge.
    ///
    /// VERIFIED — the factory checks bit 1 of the status register after
    /// the address phase (file `0x2878F4`) and after every written byte
    /// (file `0x287654`).
    Nack,
    /// The controller reported an error — the event register's bit 7.
    ///
    /// VERIFIED — the factory's handler turns that bit into the device's
    /// own error status (file `0x287FF04`) and completes the wait with a
    /// failure. This driver reports it as itself, so a bus error does not
    /// look like a phase that never ended.
    BusError,
    /// The controller never finished the phase it was given.
    ///
    /// The factory waits for the interrupt and never gives up; this
    /// driver's polls are bounded.
    Timeout,
    /// The bus never **went idle**, so no phase was ever started.
    ///
    /// A different fact from [`Timeout`], and it was reported as `Timeout`
    /// until 2026-12-04: the idle wait and the phase wait are the same loop
    /// shape but they answer different questions — *did the controller
    /// start anything* — and the board's own reports kept conflating them
    /// (`E-394`: "busy, no event" reads the same whether the controller
    /// waited for the bus or ran the phase and the clock never rose).
    BusBusy,
    /// No divider reaches the wanted SCL rate.
    ///
    /// The factory clamps to the largest divider instead (file
    /// `0x287300`); this driver reports it.
    NoDivider,
}

/// The RK29 I²C controller.
///
/// One instance drives one controller. [`I2cController::init`] brings the
/// block up the way the factory's probe does; after that the controller
/// speaks the [`crate::touch::I2cHal`] seam, so the panel's VCOM driver
/// can be handed one of these unchanged.
#[derive(Debug)]
pub struct I2cController<B> {
    bus: B,
    poll_budget: u32,
}

/// The controller's own registers, read back.
///
/// A transaction that times out means two very different things, and the
/// difference decides what to look at next:
///
/// * the controller's **clock is not running** — the registers do not even
///   answer, so nothing it says can be believed; or
/// * the controller **is** running and the **slave refused** — the status
///   carries the NACK bit, so the bus reached the chip and the chip said no.
///
/// These five registers tell the two apart, which is why the failure report
/// carries them (`E-278`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct I2cSnapshot {
    /// The enable register — the divider in bits 5:0 and the run bit.
    pub enable: u32,
    /// The status register — bit 0 is *busy*, bit 1 is *nack*.
    pub status: u32,
    /// The event register — bit 0 is *address done*, bit 1 *data done*, bit 7
    /// *error*.
    pub events: u32,
    /// The command register.
    pub cmd: u32,
    /// The control register.
    pub ctrl: u32,
}

impl<B: RegisterBus> I2cController<B> {
    /// Reads the controller's own registers.
    pub fn snapshot(&mut self) -> I2cSnapshot {
        I2cSnapshot {
            enable: self.bus.read32(REG_ENABLE),
            status: self.bus.read32(REG_STATUS),
            events: self.bus.read32(REG_EVENTS),
            cmd: self.bus.read32(REG_CMD),
            ctrl: self.bus.read32(REG_CTRL),
        }
    }
}

impl<B: RegisterBus> I2cController<B> {
    /// Wraps a register seam.
    pub fn new(bus: B) -> Self {
        I2cController {
            bus,
            poll_budget: DEFAULT_POLL_BUDGET,
        }
    }

    /// Sets how many times a wait may look at its register.
    pub fn with_poll_budget(mut self, budget: u32) -> Self {
        self.poll_budget = budget;
        self
    }

    /// The register seam underneath.
    pub fn bus(&self) -> &B {
        &self.bus
    }

    /// Brings the controller up, the way the factory's probe does.
    ///
    /// The factory's `rk29_i2c_init_hw` (file `0x2873AC`): reset, release
    /// the reset, program the divider, mask the interrupts, clear the
    /// state, then let the controller run.
    ///
    /// `source_hz` is the rate of the `"i2c"` clock — the factory reads it
    /// at runtime with `clk_get_rate(clk_get("i2c"))` (file `0x287298`),
    /// so it is an argument here. `target_hz` is the wanted SCL rate; the
    /// board asks for [`BOARD_SCL_HZ`].
    pub fn init(&mut self, source_hz: u32, target_hz: u32) -> Result<(), I2cError> {
        self.assert_reset();
        self.release_reset();
        self.start(source_hz, target_hz)
    }

    /// Stops the controller without changing the pads or the divider.
    ///
    /// This is useful before a reset when the previous transaction timed
    /// out: clearing RUN first prevents a stale enabled state from being
    /// carried through the reset pulse.
    pub fn disable_run(&mut self) {
        let enable = self.bus.read32(REG_ENABLE);
        self.bus.write32(REG_ENABLE, enable & !ENABLE_RUN);
    }

    /// Asserts the controller's reset — bit 7 of the enable register.
    ///
    /// VERIFIED (file `0x2873C0`).
    ///
    /// The factory **waits ~16.8 ms** before it releases the reset (the
    /// `__const_udelay(0x10624C)` at file `0x2873C8`: `0x10624C >> 6` =
    /// 16 781 µs). That wait belongs to the caller — this module has no
    /// clock to spend it on — so the two halves are separate methods:
    /// [`assert_reset`], the caller's delay, then [`release_reset`].
    /// [`init`] does the three back to back, without the wait.
    pub fn assert_reset(&mut self) {
        let enable = self.bus.read32(REG_ENABLE);
        self.bus.write32(REG_ENABLE, enable | ENABLE_RESET);
    }

    /// Releases the controller's reset.
    ///
    /// VERIFIED (file `0x2873D8`).
    pub fn release_reset(&mut self) {
        let enable = self.bus.read32(REG_ENABLE);
        self.bus.write32(REG_ENABLE, enable & !ENABLE_RESET);
    }

    /// Programs the divider, masks the interrupts, clears the state, and
    /// lets the controller run.
    ///
    /// VERIFIED (files `0x287338`, `0x2873F0`, `0x2873F8`, `0x287400` and
    /// `0x28740C`).
    pub fn start(&mut self, source_hz: u32, target_hz: u32) -> Result<(), I2cError> {
        // The clock divider (file 0x287338).
        let divider = clock_divider(source_hz, target_hz).ok_or(I2cError::NoDivider)?;
        let enable = self.bus.read32(REG_ENABLE);
        self.bus
            .write32(REG_ENABLE, (enable & !ENABLE_DIVIDER_MASK) | divider as u32);

        // The interrupts off, the state cleared (files 0x2873F0, 0x2873F8
        // and 0x287400).
        self.bus.write32(REG_INT_EN, 0);
        self.bus.write32(REG_CMD, 0);
        self.bus.write32(REG_CMD, 0);

        // The controller runs (file 0x28740C).
        let enable = self.bus.read32(REG_ENABLE);
        self.bus.write32(REG_ENABLE, enable | ENABLE_RUN);
        Ok(())
    }

    /// One I²C transaction: the write messages, then the read message,
    /// then the STOP.
    ///
    /// The write messages and the read message share **one** transaction:
    /// there is no STOP between them, which is the repeated START the
    /// TPS65185's register read needs.
    fn transaction(
        &mut self,
        addr: u8,
        writes: &[&[u8]],
        reads: &mut [u8],
    ) -> Result<(), I2cError> {
        // The bus must be idle before a message's address phase (file
        // 0x287874). The factory waits before **every** message, not only
        // before the first one (file 0x287844) — the second message of a
        // repeated START waits for the bus as well.
        for chunk in writes {
            self.wait_idle()?;
            self.address_phase(addr, false)?;
            self.write_phase(chunk)?;
        }
        if !reads.is_empty() {
            self.wait_idle()?;
            self.address_phase(addr, true)?;
            self.read_phase(reads)?;
        }
        self.stop()
    }

    /// The address phase: the address byte, then the command.
    fn address_phase(&mut self, addr: u8, read: bool) -> Result<(), I2cError> {
        // The event flags cleared (file 0x28789C).
        self.bus.write32(REG_EVENTS, 0);

        // The control: the controller on (file 0x2878A8).
        let ctrl = self.bus.read32(REG_CTRL);
        self.bus.write32(REG_CTRL, ctrl | CTRL_ENABLE | CTRL_MODE);

        // The address byte: the 7-bit address shifted left, bit 0 = the
        // direction (files 0x287810 - 0x287828).
        let byte = ((addr as u32) << 1) | u32::from(read);
        self.bus.write32(REG_DATA_OUT, byte);

        // The STOP bit off — this is what makes the phase a repeated START
        // when another message follows (file 0x2878C4).
        let ctrl = self.bus.read32(REG_CTRL);
        self.bus.write32(REG_CTRL, ctrl & !CTRL_STOP);

        // The address phase itself (file 0x2878E0).
        self.bus.write32(REG_CMD, CMD_ADDRESS);
        // The factory waits for the code 1 — bit 0 — here (file 0x2878B4),
        // whatever the direction of the message.
        self.wait_event(EVENT_TX_DONE)?;

        // The client must have acknowledged (file 0x2878F4).
        if self.bus.read32(REG_STATUS) & STATUS_NACK != 0 {
            return Err(I2cError::Nack);
        }
        Ok(())
    }

    /// The data phase, writing the bytes out.
    fn write_phase(&mut self, bytes: &[u8]) -> Result<(), I2cError> {
        // The direction: write (file 0x287604).
        let ctrl = self.bus.read32(REG_CTRL);
        self.bus.write32(REG_CTRL, ctrl | CTRL_MODE);

        for (index, byte) in bytes.iter().enumerate() {
            // The byte (file 0x28761C), the STOP bit off (file
            // 0x287628), the data phase (file 0x287640).
            self.bus.write32(REG_DATA_OUT, *byte as u32);
            let ctrl = self.bus.read32(REG_CTRL);
            self.bus.write32(REG_CTRL, ctrl & !CTRL_STOP);
            self.bus.write32(REG_CMD, CMD_DATA);
            // The factory waits for the code 1 — bit 0 — after a **written**
            // byte (file 0x287694): a byte going out ends the phase with
            // the *transmit* event, not with the receive one.
            self.wait_event(EVENT_TX_DONE)?;

            // The acknowledge (file 0x287654); the factory tolerates it on
            // the last byte (file 0x28766C).
            let refused = self.bus.read32(REG_STATUS) & STATUS_NACK != 0;
            let last = index + 1 == bytes.len();
            if refused && !(TOLERATE_LAST_BYTE_NACK && last) {
                return Err(I2cError::Nack);
            }
        }
        Ok(())
    }

    /// The data phase, reading the bytes in.
    fn read_phase(&mut self, buf: &mut [u8]) -> Result<(), I2cError> {
        // The direction: read (file 0x287560).
        let ctrl = self.bus.read32(REG_CTRL);
        self.bus.write32(REG_CTRL, ctrl & !CTRL_MODE);

        let len = buf.len();
        for (index, slot) in buf.iter_mut().enumerate() {
            // The data phase (file 0x28757C), then the byte (file
            // 0x287594).
            self.bus.write32(REG_CMD, CMD_DATA);
            // The factory waits for the code 2 — bit 1 — after a **read**
            // byte (file 0x2875D0): a byte coming in ends the phase with
            // the *receive* event.
            self.wait_event(EVENT_RX_DONE)?;
            *slot = self.bus.read32(REG_DATA_IN) as u8;

            // The STOP bit goes on with the last byte (file 0x2875B8).
            let ctrl = self.bus.read32(REG_CTRL);
            let ctrl = if index + 1 == len {
                ctrl | CTRL_STOP
            } else {
                ctrl & !CTRL_STOP
            };
            self.bus.write32(REG_CTRL, ctrl);
        }
        Ok(())
    }

    /// The STOP, and the clean-up behind it.
    fn stop(&mut self) -> Result<(), I2cError> {
        // The STOP command (file 0x287A80) and the wait for it (file
        // 0x287A9C).
        self.bus.write32(REG_CMD, CMD_STOP);
        for _ in 0..self.poll_budget {
            if self.bus.read32(REG_CMD) & CMD_DONE != 0 {
                // The event flags and the interrupts off again (files
                // 0x287AB4 and 0x287AC0).
                self.bus.write32(REG_EVENTS, 0);
                self.bus.write32(REG_INT_EN, 0);
                return Ok(());
            }
        }
        Err(I2cError::Timeout)
    }

    /// Waits until the bus is not busy any more.
    ///
    /// The factory's wait is bounded (1000 times, file `0x287844`) and, when
    /// the bus is still busy at the end of it, the factory **carries on
    /// anyway** (file `0x28787C`). This driver reports the bus as stuck
    /// instead — a bus that stays busy is a fact worth having.
    fn wait_idle(&mut self) -> Result<(), I2cError> {
        for _ in 0..self.poll_budget {
            if self.bus.read32(REG_STATUS) & STATUS_BUSY == 0 {
                return Ok(());
            }
        }
        // Not a phase timeout: no phase was ever started. The two are told
        // apart by name so that a report can say which one it was.
        Err(I2cError::BusBusy)
    }

    /// Waits until the event register says the phase has ended, and clears
    /// the bit — the factory's interrupt handler does the same read and
    /// clear (files `0x287F24`, `0x287F34`, `0x287F40`).
    ///
    /// The factory's **arming** is reproduced: `rk29_wait_event` writes
    /// `0x14 |= 0x83` before it waits (file `0x2874E4`), and the handler
    /// masks the interrupts off again (file `0x287FE0`).
    fn wait_event(&mut self, bit: u32) -> Result<(), I2cError> {
        let enabled = self.bus.read32(REG_INT_EN);
        self.bus.write32(REG_INT_EN, enabled | INT_ENABLE_PHASE);

        let outcome = self.poll_event(bit);

        // The interrupts off again (file 0x287FE0) — the factory's handler
        // masks them as soon as it is woken.
        self.bus.write32(REG_INT_EN, 0);
        outcome
    }

    /// Polls the event register until the phase has ended.
    ///
    /// The event bit that ends a phase depends on the **direction** of the
    /// phase — see the module's own "Which event ends which phase".
    fn poll_event(&mut self, bit: u32) -> Result<(), I2cError> {
        for _ in 0..self.poll_budget {
            let events = self.bus.read32(REG_EVENTS);

            // The controller's own error comes first (file 0x287EFC): the
            // factory's handler tests it before the phase's bit, clears
            // every event flag (file 0x287FF00) and makes the device's
            // status an error (file 0x287FF04).
            if events & EVENT_ERROR != 0 {
                self.bus.write32(REG_EVENTS, 0);
                return Err(I2cError::BusError);
            }

            if events & bit != 0 {
                self.bus.write32(REG_EVENTS, events & !bit);
                return Ok(());
            }
        }
        Err(I2cError::Timeout)
    }
}

impl I2cController<MmioWindow> {
    /// The controller over the real register block.
    ///
    /// # Safety
    ///
    /// `base` must be the physical base of a **mapped** RK29 I²C
    /// controller's register block — on the TB-176FL, one of
    /// [`I2C0_PHYS_BASE`], [`I2C1_PHYS_BASE`], [`I2C2_PHYS_BASE`] or
    /// [`I2C3_PHYS_BASE`] — and the controller's `"i2c"` clock must be
    /// running. The bases are the ones the running kernel reports
    /// (`E-181`); the mapping itself is the kernel's job.
    #[allow(unsafe_code)]
    pub unsafe fn mmio(base: u32) -> Self {
        // SAFETY: the caller upholds the MmioWindow contract.
        let window = unsafe { MmioWindow::with_size(base, I2C_BLOCK_SIZE) };
        I2cController::new(window)
    }
}

impl<B: RegisterBus> I2cHal for I2cController<B> {
    type Error = I2cError;

    /// One write transaction: `S addr bytes… P`.
    fn write(&mut self, addr: u8, bytes: &[u8]) -> Result<(), Self::Error> {
        self.transaction(addr, &[bytes], &mut [])
    }

    /// One read transaction: `S addr Sr bytes… P`.
    fn read(&mut self, addr: u8, buf: &mut [u8]) -> Result<(), Self::Error> {
        self.transaction(addr, &[], buf)
    }

    /// One transaction with the messages in it: the writes go out first,
    /// then the read comes back — **without a STOP in between**, which is
    /// the repeated START.
    fn transfer(
        &mut self,
        addr: u8,
        writes: &[&[u8]],
        reads: &mut [u8],
    ) -> Result<(), Self::Error> {
        self.transaction(addr, writes, reads)
    }
}

/// The clock divider, the way the factory computes it.
///
/// `rk29_i2c_clockrate` (file `0x287284`) looks for the smallest `exp` with
/// `source / ((5 * target) << (exp + 1)) <= 7` and takes `rem` to be that
/// quotient; the divider is **`exp | (rem << 3)`** and goes into bits 5:0 of
/// the enable register (file `0x287338`). When the search runs out the
/// factory clamps to the largest divider (`exp = 7`, `rem = 7` ⇒ `0x3F`,
/// file `0x287300`); this function reports [`I2cError::NoDivider`]
/// instead.
///
/// ⚠ **The exponent is in the LOW bits** (`0x287330` puts it there) and the
/// count is in bits 5:3 (`0x287334` shifts it up by three). The other way
/// round produced a self-consistent but wrong field: `0x0C` reads as
/// exp 4 / rem 1 on the real chip.
///
/// The rate that comes out is
/// `source / (5 * (rem + 1) << (exp + 1))` — see [`scl_hz`].
pub const fn clock_divider(source_hz: u32, target_hz: u32) -> Option<u8> {
    if target_hz == 0 {
        return None;
    }
    let mut exp: u32 = 0;
    while exp <= 7 {
        let divisor = (5u64 * target_hz as u64) << (exp + 1);
        let rem = (source_hz as u64) / divisor;
        if rem <= 7 {
            // The exponent in bits 2:0, the count in bits 5:3.
            return Some((exp | ((rem as u32) << 3)) as u8);
        }
        exp += 1;
    }
    // The factory's search ran out and it clamped to the largest divider
    // (file 0x287300): exp = 7, rem = 7.
    Some(0x3F)
}

/// The SCL rate a divider produces.
///
/// The factory's own arithmetic (file `0x287314`):
/// `source / (5 * (rem + 1) << (exp + 1))`, with the **exponent in the low
/// bits** of the field and the count in bits 5:3 — the layout
/// [`clock_divider`] writes.
pub const fn scl_hz(source_hz: u32, divider: u8) -> u32 {
    let exp = (divider & 0x7) as u32;
    let rem = (divider >> 3) as u32;
    (source_hz as u64 / ((5u64 * (rem as u64 + 1)) << (exp + 1))) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    // --- the bus clear (E-388) -------------------------------------------

    /// The order the clear touched each block, shared by the mocks so that
    /// "before" and "after" mean something across two register windows.
    type Events = std::rc::Rc<std::cell::RefCell<std::vec::Vec<&'static str>>>;

    fn events() -> Events {
        std::rc::Rc::new(std::cell::RefCell::new(std::vec::Vec::new()))
    }

    /// A register window as a host test sees it: last write wins, every write
    /// is kept so the order can be read back, and a GPIO window answers
    /// EXT_PORT from the board's external pull-ups as the real pads do.
    struct MockWindow {
        writes: std::vec::Vec<(u16, u32)>,
        pulled_high: u32,
        gpio: bool,
        events: Events,
    }

    impl MockWindow {
        fn grf(events: Events) -> Self {
            MockWindow {
                writes: std::vec::Vec::new(),
                pulled_high: 0,
                gpio: false,
                events,
            }
        }

        fn gpio(pulled_high: u32, events: Events) -> Self {
            MockWindow {
                writes: std::vec::Vec::new(),
                pulled_high,
                gpio: true,
                events,
            }
        }

        fn word(&self, offset: u16) -> u32 {
            self.writes
                .iter()
                .rev()
                .find(|(o, _)| *o == offset)
                .map(|(_, v)| *v)
                .unwrap_or(0)
        }

        fn rises(&self, offset: u16, mask: u32) -> usize {
            let mut high = false;
            let mut rises = 0;
            for (o, v) in &self.writes {
                if *o != offset {
                    continue;
                }
                let now = v & mask != 0;
                if now && !high {
                    rises += 1;
                }
                high = now;
            }
            rises
        }

        /// The value a register field took at each write, in order.
        fn fields(&self, offset: u16, shift: u32, mask: u32) -> std::vec::Vec<u32> {
            self.writes
                .iter()
                .filter(|(o, _)| *o == offset)
                .map(|(_, v)| (*v & mask) >> shift)
                .collect()
        }
    }

    impl RegisterBus for MockWindow {
        fn read32(&mut self, offset: u16) -> u32 {
            if self.gpio && offset == crate::bringup::GPIO_EXT_PORT_OFFSET {
                self.events.borrow_mut().push("ext");
                let dr = self.word(crate::bringup::GPIO_DR_OFFSET);
                let ddr = self.word(crate::bringup::GPIO_DDR_OFFSET);
                return (dr & ddr) | (self.pulled_high & !ddr);
            }
            self.word(offset)
        }

        fn write32(&mut self, offset: u16, value: u32) {
            self.writes.push((offset, value));
        }
    }

    impl crate::iomux::GrfBus for MockWindow {
        fn read32(&mut self, offset: u16) -> u32 {
            self.word(offset)
        }

        fn write32(&mut self, offset: u16, value: u32) {
            self.writes.push((offset, value));
            let mux_sda = crate::iomux::mux_offset(1, 6);
            let mux_scl = crate::iomux::mux_offset(1, 7);
            if Some(offset) == mux_sda || Some(offset) == mux_scl {
                self.events.borrow_mut().push("mux");
            }
        }
    }

    /// The controller window: the clear owns its RUN and RESET bits and
    /// nothing else, so the mock logs those two transitions by name.
    struct MockController {
        writes: std::vec::Vec<(u16, u32)>,
        events: Events,
        reset: bool,
    }

    impl MockController {
        fn new(events: Events) -> Self {
            MockController {
                writes: std::vec::Vec::new(),
                events,
                reset: false,
            }
        }

        fn word(&self, offset: u16) -> u32 {
            self.writes
                .iter()
                .rev()
                .find(|(o, _)| *o == offset)
                .map(|(_, v)| *v)
                .unwrap_or(0)
        }
    }

    impl RegisterBus for MockController {
        fn read32(&mut self, offset: u16) -> u32 {
            self.word(offset)
        }

        fn write32(&mut self, offset: u16, value: u32) {
            if offset == REG_ENABLE {
                let set = value & ENABLE_RESET != 0;
                if set && !self.reset {
                    self.events.borrow_mut().push("reset");
                } else if !set && self.reset {
                    self.events.borrow_mut().push("release");
                }
                self.reset = set;
            }
            self.writes.push((offset, value));
        }
    }

    /// GPIO1's two pads, as the board has them.
    const PADS: BusPads = BusPads {
        port: 1,
        sda: 6,
        scl: 7,
    };

    #[test]
    fn the_bus_clear_clocks_the_line_nine_times_and_leaves_it_muxed() {
        let events = events();
        let mut grf = MockWindow::grf(events.clone());
        let mut port = MockWindow::gpio(0xC0, events.clone());
        let mut controller = MockController::new(events);
        let mut edges = 0usize;

        let levels = clear_stuck_bus(
            &mut grf,
            &mut port,
            &mut controller,
            PADS,
            1,
            BusRate {
                source_hz: 36_000_000,
                target_hz: 100_000,
            },
            &mut || edges += 1,
        );

        assert!(levels.free(), "both lines must read high: {levels:?}");
        // A delay after the settle, one per clock edge, three for the STOP,
        // the factory's reset hold, and one before the levels are read.
        assert_eq!(
            edges,
            BUS_CLEAR_CLOCKS as usize * 2 + 1 + 3 + BUS_CLEAR_RESET_TICKS as usize + 1
        );
        assert_eq!(
            port.rises(crate::bringup::GPIO_DR_OFFSET, 1 << PADS.scl),
            BUS_CLEAR_CLOCKS as usize + 1,
            "nine clocks, plus the latch the clocks start from"
        );
        // Both pads are inputs when it is done, and the controller has them.
        assert_eq!(port.word(crate::bringup::GPIO_DDR_OFFSET) & 0xC0, 0);
        assert_eq!(
            crate::iomux::read_function(&mut grf, PADS.port, PADS.sda),
            Some(1)
        );
        assert_eq!(
            crate::iomux::read_function(&mut grf, PADS.port, PADS.scl),
            Some(1)
        );
    }

    #[test]
    fn the_bus_clear_says_so_when_a_line_stays_low() {
        // Only SDA has a pull-up: SCL is held low by something else, which is
        // exactly the case the clear must report rather than hide.
        let events = events();
        let mut grf = MockWindow::grf(events.clone());
        let mut port = MockWindow::gpio(1 << PADS.sda, events.clone());
        let mut controller = MockController::new(events);

        let levels = clear_stuck_bus(
            &mut grf,
            &mut port,
            &mut controller,
            PADS,
            1,
            BusRate {
                source_hz: 36_000_000,
                target_hz: 100_000,
            },
            &mut || {},
        );

        assert!(levels.sda_high);
        assert!(!levels.scl_high);
        assert!(!levels.free(), "a held line is not a free bus");
    }

    #[test]
    fn the_bus_clear_un_muxes_the_pads_and_puts_the_mux_back() {
        let events = events();
        let mut grf = MockWindow::grf(events.clone());
        let mut port = MockWindow::gpio(0xC0, events.clone());
        let mut controller = MockController::new(events);

        let _ = clear_stuck_bus(
            &mut grf,
            &mut port,
            &mut controller,
            PADS,
            2,
            BusRate {
                source_hz: 36_000_000,
                target_hz: 100_000,
            },
            &mut || {},
        );

        // Function 0 first - Board28 showed that this, and not a controller
        // reset, is what releases a latched line (E-388) - and the caller's
        // function last.
        for pin in [PADS.sda, PADS.scl] {
            let offset = crate::iomux::mux_offset(PADS.port, pin).expect("a mux field");
            let values = grf.fields(
                offset,
                crate::iomux::field_shift(pin),
                crate::iomux::field_mask(pin),
            );
            assert_eq!(values.first().copied(), Some(crate::iomux::FUNCTION_GPIO));
            assert_eq!(values.last().copied(), Some(2));
        }
    }

    #[test]
    fn the_bus_clear_holds_the_reset_across_the_remux_and_reads_after_it() {
        let events = events();
        let mut grf = MockWindow::grf(events.clone());
        let mut port = MockWindow::gpio(0xC0, events.clone());
        let mut controller = MockController::new(events);

        let _ = clear_stuck_bus(
            &mut grf,
            &mut port,
            &mut controller,
            PADS,
            1,
            BusRate {
                source_hz: 36_000_000,
                target_hz: 100_000,
            },
            &mut || {},
        );

        let log = controller.events.borrow().clone();
        let reset = log
            .iter()
            .position(|e| *e == "reset")
            .expect("the reset is asserted");
        let last_mux = log
            .iter()
            .rposition(|e| *e == "mux")
            .expect("the mux is restored");
        let release = log
            .iter()
            .position(|e| *e == "release")
            .expect("the reset is released");
        let ext = log
            .iter()
            .position(|e| *e == "ext")
            .expect("the levels are read");

        // The order Board30's own evidence demands (E-390): the controller is
        // put into reset, brought fully up **while the pads are still off it**,
        // and only then are the pads muxed back — because the pad holds SCL
        // low in the controller function while the controller is stopped.
        assert!(reset < release, "the reset is released before the remux");
        assert!(release < last_mux, "the mux comes back after the bring-up");
        assert!(last_mux < ext, "the level is read with the mux restored");
        // And the controller is running when the clear returns: a caller that
        // finds RUN off would be meeting a pad that drives the line low.
        assert_ne!(controller.word(REG_ENABLE) & ENABLE_RUN, 0);
    }

    #[test]
    fn the_bases_are_the_ones_the_running_kernel_reports() {
        assert_eq!(I2C0_PHYS_BASE, 0x2002_C000);
        assert_eq!(I2C1_PHYS_BASE, 0x2005_4000);
        assert_eq!(I2C2_PHYS_BASE, 0x2005_8000);
        assert_eq!(I2C3_PHYS_BASE, 0x2005_C000);
    }

    #[test]
    fn the_interrupts_are_the_ones_the_running_kernel_reports() {
        assert_eq!(I2C0_IRQ, 72);
        assert_eq!(I2C1_IRQ, 73);
        assert_eq!(I2C2_IRQ, 74);
        assert_eq!(I2C3_IRQ, 75);
    }

    #[test]
    fn the_divider_search_is_the_factory_s() {
        // The board's own bus: `i2c-1` runs off `pclk_periph` = 36 MHz and
        // the board asks for 400 kHz — so exp = 1, rem = 4.
        let divider = clock_divider(I2C1_SOURCE_HZ, BOARD_SCL_HZ).expect("a divider");
        // The exponent is in the LOW bits and the count in bits 5:3, so
        // `exp | (rem << 3)` = 1 | 32 = 0x21.
        assert_eq!(divider, 0x21);
        assert_eq!(scl_hz(I2C1_SOURCE_HZ, divider), 360_000);
    }

    #[test]
    fn the_divider_field_is_the_layout_the_factory_writes() {
        // The factory's own three instructions (file 0x28732C - 0x287338):
        // the field is cleared, the exponent goes into the low bits and the
        // count is shifted up by three.
        assert_eq!(clock_divider(36_000_000, BOARD_SCL_HZ).unwrap() & 0x07, 1);
        assert_eq!(clock_divider(36_000_000, BOARD_SCL_HZ).unwrap() >> 3, 4);
        // The layout the old code used would decode 0x21 as exp 4 / rem 0 —
        // and 0x0C, which the old code produced, is exp 4 / rem 1 on the
        // real chip: 36 MHz / 320 = 112.5 kHz, not the 370 kHz it claimed.
        assert_eq!(scl_hz(I2C1_SOURCE_HZ, 0x0C), 112_500);
    }

    #[test]
    fn a_hundred_kilohertz_is_reachable_from_the_same_clock() {
        let divider = clock_divider(I2C1_SOURCE_HZ, DEFAULT_SCL_HZ).expect("a divider");
        assert_eq!(divider, 0x23);
        assert_eq!(scl_hz(I2C1_SOURCE_HZ, divider), 90_000);
    }

    #[test]
    fn a_rate_the_clock_cannot_reach_is_clamped_the_factory_s_way() {
        assert_eq!(clock_divider(36_000_000, 0), None);
        // The clock is far too slow for 100 kHz: the factory clamps the
        // divider to its largest value (file 0x287300) — exp 7, rem 7.
        assert_eq!(clock_divider(2_000_000_000, 100_000), Some(0x3F));
    }

    #[test]
    fn the_clock_gate_is_the_cru_s_clkgate2_bit_twelve() {
        // The gate id 76 of the `i2c1` clock: (76 >> 5) * 4 + 0x5C = 0x64,
        // and 76 & 0x1F = 12.
        assert_eq!(CRU_CLKGATE2_OFFSET, 0x64);
        assert_eq!(I2C1_CLOCK_GATE_BIT, 1 << 12);
    }

    #[test]
    fn the_source_clock_is_the_peripheral_bus_not_the_cpu_bus() {
        // `i2c-1`'s parent is `pclk_periph` (36 MHz); `pclk_cpu` (37 MHz)
        // is `i2c-0`'s parent.
        assert_eq!(I2C1_SOURCE_HZ, 36_000_000);
    }

    #[test]
    fn the_denominator_is_the_divider_s_own_arithmetic() {
        // The rate is `source / (5 * (rem + 1) << (exp + 1))` — the
        // denominator is the same number the factory divides by.
        for divider in 0u8..64 {
            let expected = I2C1_SOURCE_HZ / divider_denominator(divider);
            assert_eq!(scl_hz(I2C1_SOURCE_HZ, divider), expected);
        }
        // The board's own divider: exp 1, rem 4 → (5 * 5) << 2 = 100.
        assert_eq!(divider_denominator(0x21), 100);
        assert_eq!(scl_hz(36_000_000, 0x21), 360_000);
        // And at the tree's **measured** rate the very same divider means
        // 748 kHz — over the chip's 400 kHz (`E-322`).
        assert_eq!(scl_hz(74_856_240, 0x21), 748_562);
    }

    #[test]
    fn the_safe_target_keeps_the_bus_in_standard_mode_for_any_source() {
        // The point of [`SAFE_SCL_HZ`]: whatever the loader's tree is, the
        // bus must land below the chip's 400 kHz (Fast mode) and above a
        // rate a transfer can finish in.
        //
        // The walk is in `u64` on purpose: the source grows by 2 % each step
        // and would overflow a `u32` long before it leaves the range.
        let mut source: u64 = 1_000_000;
        while source <= 1_200_000_000 {
            let source_hz = source as u32;
            let divider = clock_divider(source_hz, SAFE_SCL_HZ).expect("a divider");
            let scl = scl_hz(source_hz, divider);
            assert!(
                (50_000..=118_000).contains(&scl),
                "source {source} gave {scl} Hz (divider 0x{divider:02x})"
            );
            source = source * 102 / 100 + 1;
        }
    }

    #[test]
    fn the_sources_this_board_has_land_the_bus_at_standard_mode() {
        // The tree's measured rate (74 856 240 Hz) and the nominal beside it:
        // both give ~94 kHz — the chip's standard mode, and a long way below
        // its 400 kHz.
        for source in [36_000_000u32, 37_428_120, 74_856_240, 149_712_480] {
            let divider = clock_divider(source, SAFE_SCL_HZ).expect("a divider");
            let scl = scl_hz(source, divider);
            assert!(
                (80_000..=100_000).contains(&scl),
                "source {source} gave {scl} Hz"
            );
        }
    }
}
