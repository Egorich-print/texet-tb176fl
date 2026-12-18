//! The panel's **VCOM rail** — the TPS65185 PMIC, driven over I²C.
//!
//! An E-Ink panel does not move without the high-voltage VCOM bias: it is
//! what pushes the charge into the ink. On this board the rail comes from
//! the **TPS65185** (TI's "papyrus" E-Ink PMIC), which the factory kernel
//! drives from its own driver
//! (`drivers/regulator/pmic-tps65185-i2c.c`, file `0x47867`).
//!
//! This module reproduces that driver's **sequence** — register for
//! register, value for value — so that it can be checked on the host
//! without a panel. Every constant below cites the offset in the factory's
//! own binary that it was read from.
//!
//! # Evidence
//!
//! The source is the recovered factory kernel
//! (`research/device/rkflashtool/kernel-from-device.bin`, sha256
//! `8d4c01a8…`) — the same image the EBC model was read from. The offsets
//! below are **kernel-file offsets**; the virtual address of a function is
//! `offset + 0xC0408000` (`research/kernel/BOARD-CONFIG.md` §1).
//!
//! | fact | value | where | label |
//! |---|---|---|---|
//! | the part | TPS65185, I²C address `0x68` | the driver's own address byte, file `0x4FBF38`; the board's client table, file `0x1EB28` | VERIFIED |
//! | the bus | I²C **adapter 1** (`i2c-1` on the running kernel) | `i2c_get_adapter(1)`, file `0x1A4198` | VERIFIED |
//! | the controller | physical **`0x2005_4000`** | the factory's own platform-resource table, file `0x4DF0DC` | VERIFIED |
//! | the part is used | `is_use_tps85185()` returns 1 | file `0x19D538` | VERIFIED |
//! | the PMIC's enable line | GPIO **217** (`papyrus-pwr`) | `gpio_request(0xD9, …)`, file `0x1A4130` | VERIFIED |
//! | the VCOM control line | GPIO **209** (`papyrus-vcom-ctl`) | `gpio_request(0xD1, …)`, file `0x1A4140` | VERIFIED |
//!
//! The **bus** deserves a word. The board's static client table puts the
//! part on "bus 2", but that column is the *registration order*, not the
//! kernel's `i2c-N` (`E-184`); the driver itself asks for adapter **1**
//! (file `0x1A4198`), and the live device lists the part as `1-0068`. The
//! controller behind adapter 1 is the second entry of the factory's
//! resource table: physical `0x2005_4000`, IRQ **73** (file `0x4DF0C0` — the
//! IRQ entry sits *before* the MEM entry of the same device, and pairing a
//! device's MEM with the next device's IRQ shifts every IRQ by one).
//!
//! ⚠ The factory kernel's iomap table (`rk29_io_desc`, file `0x1E908`)
//! contains **only I²C3** of the four controllers (row 23, file
//! `0x1EA78`); the other three bases live in the platform-resource table
//! quoted above. The public RK2918 tree agrees (`RK29_I2C1_PHYS =
//! 0x20054000`), but the value used here is the factory's own.
//!
//! # The register map
//!
//! | reg | name | use | label |
//! |---|---|---|---|
//! | `0x00` | TMST_VALUE | signed temperature byte | VERIFIED (file `0x1A43D8`) |
//! | `0x01` | ENABLE | the rail's on/off mask | VERIFIED (file `0x1A45B4`) |
//! | `0x03` | VCOM1 | the low eight bits of the VCOM code | VERIFIED (file `0x1A4494`) |
//! | `0x04` | VCOM2 | bit 8 of the code, plus bit 6 on every program | VERIFIED (file `0x1A44A8`) |
//! | `0x07` | INT_STATUS1 | polled for bit 0 while the VCOM settles | VERIFIED (file `0x1A44EC`) |
//! | `0x0D` | TMST1 | written `0x80` to start a conversion | VERIFIED (file `0x1A4370`) |
//! | `0x0F` | power-good status | read by the factory's `power_ack` | VERIFIED (file `0x1A42BC`) |
//! | `0x10` | REVID | the chip id, read at probe | VERIFIED (file `0x1A4094`) |
//!
//! The bit *names* inside `0x07` and the meaning of bit 6 of VCOM2 are
//! datasheet-side and are **not** verified here (`UNKNOWN`); the module
//! only uses what the factory's own code uses.
//!
//! # The sequences
//!
//! **Probe** (`papyrus_probe`, file `0x1A40C4`) — GPIO 217 **low**, 110 ms,
//! GPIO 217 high, GPIO 209 high, 50 ms, read REVID, then write
//! **ENABLE = `0x00`** (the cached mask starts at zero, file `0x1A41E8`).
//!
//! ⚠ **The first move is the enable line going LOW, and it matters.**
//! The factory's first `gpio_direction_output` (file `0x1A4168`) is called
//! with `r1 = r7`, and `r7` is the **return of `gpio_request`** — zero on
//! success (`mov r7, r0` at file `0x1A4138`, `orr r7, r0, r7` at file
//! `0x1A4144`). So the pin goes **low**, and only 110 ms later does it go
//! high (file `0x1A417C`, with `priv[0x48] = 1`). That low-to-high edge is
//! the chip's power-on: the TPS65185 latches its enable on the edge, and a
//! pin that was never low leaves the part uninitialised — its I²C interface
//! stays dead and the bus reads as stuck.
//!
//! An earlier reading of this factory code took the argument for a *level*
//! and called the first move "217 high"; the disassembly settles it (`E-291`).
//!
//! **Power on** (`papyrus_hw_power_req`, file `0x1A4570`) — GPIO 217 high,
//! 10 ms, **ENABLE = mask | `0x20`** (that is `0x20` on a fresh part), then
//! **ENABLE = `0xAF`**, then read ENABLE back.
//!
//! **Power off** (same function) — **ENABLE = `0x6F`**, wait, then
//! **ENABLE = `0x4F`** (the `0x20` bit cleared).
//!
//! **Program the VCOM** (`tps65185_vcom_set`, file `0x1A4424`) — GPIO 217
//! high, 10 ms, **VCOM1**, **VCOM2**, then **VCOM2 | `0x40`**, then poll
//! INT_STATUS1 until bit 0 is **set**, then GPIO 217 low / 10 ms / GPIO
//! 217 high / 10 ms, then read VCOM1 and VCOM2 back.
//!
//! # The panel power-off order
//!
//! The factory takes the rail down **before** the panel's power lines
//! move: `ebc_power_set(0)` calls `tps65185_power_set(0)` (file
//! `0x19D354`) and only then the board's own power-off hook (file
//! `0x19D370` → `0x40158`), which drives GPIO 186 high, clears the bus mux
//! and closes the LCDC clock. In the normal path GPIO 209 stays high and
//! the rail is stopped by the **ENABLE** writes alone; GPIO 217 goes low
//! only in the suspend path (file `0x40244`).
//!
//! ⇒ the order for our own tear-down is [`VcomRail::power_off`] **first**,
//! then [`crate::bringup::tear_down`]. `VERIFIED`.
//!
//! The kernel's own driver follows exactly this order, on **both** edges:
//! `firmware/kernel/src/vcom_hw.rs`'s `drive_with_rail` takes the rail up
//! before the panel's power lines and takes it **down before them too**
//! (`E-257`). The panel is therefore never left with the high voltage
//! applied while its own supply is already off — the failure the factory's
//! rule exists to prevent (`E-252`).
//!
//! # Two deliberate differences from the factory
//!
//! * **The poll is bounded.** The factory loops on INT_STATUS1 forever
//!   (file `0x1A44F8`); a driver that can hang the panel thread is not
//!   worth copying, so this one gives up at the last moment of
//!   [`VCOM_READY_POLL_MS`] and reports [`VcomError::Timeout`].
//! * **The voltage is entered in millivolts.** The factory's ioctl hands
//!   the driver a *signed* value in millivolts (file `0x2798F8`); the
//!   arithmetic is reproduced exactly in [`vcom_code`], but
//!   [`vcom_code_from_mv`] is the safer entry point.
//!
//! # What stays unknown
//!
//! * the meaning of INT_STATUS1 bit 0 and of VCOM2 bit 6;
//! * the settle delay of the power-off path: the factory reads it from the
//!   board's global at `+0x90` (file `0x1A4110`), which lies in the BSS
//!   and is never written — so it reads **0 ms**. The factory's own
//!   fallback for an unset field is 100 ms (`-1 + 0x65`, file `0x1A411C`).
//!   [`Tps65185::new`] takes the delay as a parameter so the caller can
//!   state which one it means;
//! * the millivolt value behind each of the factory's five VCOM presets —
//!   they are selected through the OEM's `encrypt` device and are not
//!   constants in the binary (`research/unknown-aspects/
//!   TPS65185-POWER-CHAIN.md` §5). ⇒ the kernel's own default of
//!   **1500 mV** (`firmware/kernel/src/vcom_hw.rs`'s `VCOM_MV_DEFAULT`) is
//!   an **unconfirmed candidate**, not a factory value, and it is labelled
//!   as one in the code and in
//!   `research/unknown-aspects-wave2/VCOM-ORDER.md` §5.
//!
//! * ⚠ **The chip's range is not the panel's.** The TPS65185's amplifier
//!   spans **10 – 5110 mV**, and the panel's common voltage is much
//!   narrower: E Ink's ED060 datasheet states VCOM as **−2.5 … −0.3 V**, i.e.
//!   a magnitude of **300 – 2500 mV**. A voltage the chip can hold is
//!   therefore not thereby a voltage the glass may be driven with — the
//!   panel-driving image refuses anything outside the panel's own range
//!   (`firmware/kernel/src/vcom_hw.rs`).

use crate::bringup::{Block, Bus, GpioPin};
use crate::touch::I2cHal;

/// The TPS65185's 7-bit I²C address.
///
/// `VERIFIED` — the driver's own address byte (file `0x4FBF38`) and the
/// board's client-table record (file `0x1EB28`).
pub const TPS65185_I2C_ADDR: u8 = 0x68;

/// The I²C **adapter** the part hangs off — the kernel's `i2c-1`.
///
/// `VERIFIED` — `i2c_get_adapter(1)` in the factory's probe (file
/// `0x1A4198`), matching the live device's `1-0068` (`E-184`).
pub const TPS65185_I2C_BUS: u8 = 1;

/// The physical base of the controller behind that adapter.
///
/// `VERIFIED` — the factory's own platform-resource table, second entry
/// (file `0x4DF0DC`); IRQ 74 in the same table (file `0x4DF0F8`). The
/// public RK2918 tree agrees (`RK29_I2C1_PHYS`).
pub const I2C1_PHYS_BASE: u32 = 0x2005_4000;

/// The interrupt of that controller, as the factory's table gives it.
///
/// `VERIFIED` (factory table, file `0x4DF0F8`). The number is the
/// *platform* IRQ; the GIC's CPU interface number is a separate question
/// (`E-240`).
pub const I2C1_IRQ: u32 = 73;

/// Register `0x00` — the temperature value, a **signed** byte.
///
/// `VERIFIED` (factory read, file `0x1A43D8`).
pub const REG_TMST_VALUE: u8 = 0x00;

/// Decode TMST_VALUE without conflating the signed sample with the LUT input.
/// Neither freshness nor permission to drive the panel follows from this byte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PanelTemperature {
    raw: u8,
}

impl PanelTemperature {
    pub const fn from_raw(raw: u8) -> Self {
        Self { raw }
    }

    pub const fn raw(self) -> u8 {
        self.raw
    }

    pub const fn signed_c(self) -> i8 {
        self.raw as i8
    }

    /// Factory LUT lookup range, not a qualified panel operating range.
    pub fn lut_c(self) -> i32 {
        i32::from(self.signed_c()).clamp(0, 49)
    }
}

/// Register `0x01` — **ENABLE**, the rail's on/off mask.
///
/// `VERIFIED` (factory writes, files `0x1A45B4` and `0x1A4618`).
pub const REG_ENABLE: u8 = 0x01;

/// Register `0x03` — **VCOM1**, the low eight bits of the VCOM code.
///
/// `VERIFIED` (factory write, file `0x1A4494`).
pub const REG_VCOM1: u8 = 0x03;

/// Register `0x04` — **VCOM2**, bit 8 of the VCOM code.
///
/// `VERIFIED` (factory write, file `0x1A44A8`).
pub const REG_VCOM2: u8 = 0x04;

/// Register `0x07` — **INT_STATUS1**, polled while the VCOM settles.
///
/// `VERIFIED` (factory poll, file `0x1A44EC`).
pub const REG_INT_STATUS1: u8 = 0x07;

/// `0x08` - the second interrupt status register: the part's own account of a
/// sequence that did not finish (a rail fault, a thermal event, a timeout).
pub const REG_INT_STATUS2: u8 = 0x08;

/// Register `0x0D` — **TMST1**; written `0x80` to start a conversion.
///
/// `VERIFIED` (factory write, file `0x1A4370`).
pub const REG_TMST1: u8 = 0x0D;

/// Register `0x0F` — the **power-good** status the factory's `power_ack`
/// reads.
///
/// `VERIFIED` (factory read, file `0x1A42BC`; the rule, file `0x1A42AC`–
/// `0x1A4354`).
///
/// **The polarity is the factory's own:** `power_ack` masks the byte with
/// `0xFA` and returns success only when `(value & 0xFA) == 0xFA` — so `0xFA`
/// is the rails good and `0x00` is the rails down (`E-405`). It is not a
/// latch: a probe run saw it decay from `0xFA` to `0x00` as the rails came
/// down (`E-402`).
///
/// The readiness poll watches `0x07`; this is the second opinion, and the two
/// do disagree — Board42 set bit 0 of `0x07` while this register read `0x00`
/// (`E-405`).
pub const REG_POWER_GOOD: u8 = 0x0F;

/// Register `0x10` — **REVID**, the chip id.
///
/// `VERIFIED` (factory read, file `0x1A4094`).
pub const REG_REVID: u8 = 0x10;

/// The **ENABLE** mask that turns the rail on: `0xAF`.
///
/// `VERIFIED` (factory write, file `0x1A45C0`). The factory first writes
/// the cached mask with bit 5 set (`0x20` on a fresh part, file
/// `0x1A45A8`) and then this value.
pub const ENABLE_ON: u8 = 0xAF;

/// The first **ENABLE** write of the power-off path: `0x6F`.
///
/// `VERIFIED` (factory write, file `0x1A4608`).
pub const ENABLE_OFF_STAGE1: u8 = 0x6F;

/// The second **ENABLE** write of the power-off path: `0x4F`.
///
/// `VERIFIED` (factory write, file `0x1A463C`) — the same mask with bit 5
/// cleared.
pub const ENABLE_OFF_STAGE2: u8 = 0x4F;

/// The bit of the cached **ENABLE** mask the factory toggles on power on
/// and off.
///
/// `VERIFIED` (`orr r2, r2, #0x20`, file `0x1A45A8`; `and r2, r2, #0xdf`,
/// file `0x1A4634`).
pub const ENABLE_RAIL_BIT: u8 = 0x20;

/// The bit of **VCOM2** the factory sets on *every* VCOM program.
///
/// `VERIFIED` (`orr r2, r2, #0x40`, file `0x1A44B4`). What it means is
/// datasheet-side and stays `UNKNOWN`.
pub const VCOM2_UPDATE_BIT: u8 = 0x40;

/// The bit of **INT_STATUS1** the factory waits for while programming the
/// VCOM.
///
/// `VERIFIED` (`tst r3, #1` / `beq` back into the poll, file `0x1A44F4`):
/// the factory loops **while the bit is clear** and leaves the loop **when
/// it is set**. The bit's name is datasheet-side and stays `UNKNOWN`.
pub const INT_STATUS1_VCOM_READY: u8 = 0x01;

/// GPIO **217** — `papyrus-pwr`, the PMIC's enable line.
///
/// `VERIFIED` (`gpio_request(0xD9, "papyrus-pwr")`, file `0x1A4130`).
/// Port 6, pin 25.
pub const PAPYRUS_PWR_GPIO: u8 = 217;

/// GPIO **209** — `papyrus-vcom-ctl`, the VCOM control line.
///
/// `VERIFIED` (`gpio_request(0xD1, "papyrus-vcom-ctl")`, file `0x1A4140`).
/// Port 6, pin 17 — the same pin the board's bring-up calls the e-paper
/// VCOM line ([`crate::bringup::VCOM_GPIO`]).
pub const PAPYRUS_VCOM_CTL_GPIO: u8 = 209;

/// The settle time after GPIO 217 goes high on the power-on path.
///
/// `VERIFIED` (`msleep(10)`, file `0x1A4598`).
pub const POWER_ON_SETTLE_MS: u32 = 10;

/// The **second** window a power-up sequence is given before its rails are
/// called down.
///
/// `UPSEQ1` spaces the rails by their own delays and `power_good` follows the
/// last of them, so 10 ms is enough to see a good part and not enough to call a
/// slow one dead.
pub const RAILS_SECOND_WINDOW_MS: u32 = 50;

/// The settle time after GPIO 217 goes high while programming the VCOM.
///
/// `VERIFIED` (`msleep(10)`, file `0x1A4474`).
pub const VCOM_SETTLE_MS: u32 = 10;

/// The gap between GPIO 217 going **low** and going **high** at probe time.
///
/// `VERIFIED` (`msleep(0x6E)` = 110 ms, file `0x1A4170`). This is the
/// factory's own pause between the two halves of the enable edge — the
/// chip's power-on.
pub const PROBE_SETTLE_MS: u32 = 110;

/// The settle time after GPIO 209 goes high at probe time.
///
/// `VERIFIED` (`msleep(0x32)` = 50 ms, file `0x1A4190`).
pub const PROBE_SETTLE2_MS: u32 = 50;

/// The wait's **budget**, taken from the schedule itself: the last moment in
/// [`VCOM_READY_POLL_MS`].
///
/// The factory polls forever (file `0x1A44F8`). This driver does not, and it
/// no longer counts in reads or in slept gaps either: the schedule **is** the
/// budget (`E-404`).
pub const VCOM_WAIT_BUDGET_MS: u32 = VCOM_READY_POLL_MS[VCOM_READY_POLL_MS.len() - 1];

/// When the **watched** program samples the chip, in milliseconds after the
/// update bit was written.
///
/// The first five are inside the first quarter-second, where a conversion
/// that works would finish; the last three say whether the flag simply comes
/// late. Five seconds is past the factory's whole rail sequence, so a flag
/// that has not moved by then is not late — it is not that bit (`E-401`).
pub const VCOM_WATCH_MS: [u32; 8] = [0, 50, 100, 150, 200, 1000, 2000, 5000];

/// When the **strict** wait samples the chip, in milliseconds after the update
/// bit was written.
///
/// It is the factory's own rhythm — `msleep(50)` between the reads of its loop
/// (file `0x1A44E0`) — held over the whole window in which the ready bit has
/// been seen, and then at 2 s and 5 s to say whether it simply comes late.
///
/// Why not the sparse schedule: Board44 polled the exact moments Board42's
/// samples were read at — including the `+1000 ms` one that carried `0x01` —
/// and saw `0x00` at every one of them (`E-404`). So the *moments* were never
/// the difference, and a grid that straddles the bit is not a grid that finds
/// it: the wait reads the whole window instead.
pub const VCOM_READY_POLL_MS: [u32; 27] = [
    0, 50, 100, 150, 200, 250, 300, 350, 400, 450, 500, 550, 600, 650, 700, 750, 800, 850, 900,
    950, 1000, 1050, 1100, 1150, 1200, 2000, 5000,
];

/// What the **strict** wait saw, moment by moment.
///
/// A wait that can only say "timeout" teaches nothing (`E-401`), and Board44's
/// taught nothing twice over: it printed no sample at all. The wait now keeps
/// every moment it read — `INT_STATUS1` **and** the power-good register, the
/// two reads the one run that saw the bit made (`E-404`) — so a failed wait is
/// a table, not a silence.
///
/// It also keeps the chip's **own registers** before the program and after the
/// wait gave up (`E-405`): the table says what the two status bytes did, and
/// the registers say whether the write that should have moved them ever
/// landed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReadyWatch {
    /// One sample per entry of [`VCOM_READY_POLL_MS`]: when it was taken, and
    /// the bytes of `INT_STATUS1` and the power-good register at that moment.
    pub samples: [(u32, u8, u8); VCOM_READY_POLL_MS.len()],
    /// How many samples were taken before the flag or an error stopped the
    /// wait.
    pub count: usize,
    /// The **second** table, taken after the program was run once more when
    /// the first wait found nothing. Empty unless the retrigger happened.
    pub retry: [(u32, u8, u8); VCOM_READY_POLL_MS.len()],
    /// How many retry samples were taken.
    pub retry_count: usize,
    /// The chip's registers **before** the program, if they could be read.
    pub before: Option<VcomRegisters>,
    /// The chip's registers **after** the wait gave up, if they could be read.
    pub after: Option<VcomRegisters>,
}

/// The chip's own registers at one moment.
///
/// Every address here is one the factory's own code reads or writes
/// (`REG_REVID` `0x10`, `REG_ENABLE` `0x01`, `REG_VCOM1` `0x03`,
/// `REG_VCOM2` `0x04`, `REG_POWER_GOOD` `0x0F`), so a dump cannot invent a
/// register the part may not have.
///
/// `INT_STATUS1` (`0x07`) is deliberately **not** in it: the table already
/// carries it at every moment, and on this part a read of a status register is
/// the kind of thing that can clear what it reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct VcomRegisters {
    /// `0x10` — the chip id.
    pub revid: u8,
    /// `0x01` — the rail enable mask. The factory's "on" is `0xAF`.
    pub enable: u8,
    /// `0x03` — the low eight bits of the VCOM code.
    pub vcom1: u8,
    /// `0x04` — bit 8 of the code, and bit 6 the factory's update bit.
    pub vcom2: u8,
    /// `0x0F` — the power-good status. The factory's own `power_ack` reads it
    /// and calls `(value & 0xFA) == 0xFA` **success** (file `0x1A42BC`), so
    /// `0xFA` is the good state and `0x00` is the rails down (`E-405`).
    pub power_good: u8,
}

impl VcomRegisters {
    /// Whether the factory's own `power_ack` rule would call this power good:
    /// `(value & 0xFA) == 0xFA` (file `0x1A42BC`).
    pub fn power_is_good(&self) -> bool {
        self.power_good & 0xFA == 0xFA
    }

    /// Whether the factory's **update bit** (VCOM2, bit 6, `0x40`) is set in
    /// this snapshot (file `0x1A44A8`).
    ///
    /// The program sets `VCOM2 | 0x40` on every run (file `0x1A4424`), so a
    /// snapshot with the bit **set** in `after` means the write landed but, if
    /// the ready bit never set, the chip never cleared it — the update did not
    /// take. A snapshot with it **clear** means the chip processed the update
    /// and dropped the bit: the trigger worked, so the question moves to what
    /// `0x07` bit 0 actually means (`E-405`, §128).
    pub fn update_bit_set(&self) -> bool {
        (self.vcom2 & 0x40) != 0
    }

    /// The VCOM code the part **holds**: VCOM1's low eight bits and VCOM2's
    /// bit 0 as bit 8.
    ///
    /// This is the read-back a sweep point is checked against: a programmed
    /// voltage that the chip does not hold is a write that did not land, and
    /// a photograph of the next point would be evidence of neither.
    pub fn vcom_code(&self) -> u16 {
        u16::from(self.vcom1) | (u16::from(self.vcom2 & 0x01) << 8)
    }
}

impl ReadyWatch {
    /// The samples that were actually taken.
    pub fn taken(&self) -> &[(u32, u8, u8)] {
        &self.samples[..self.count]
    }

    /// The samples of the **second** table, if the program was run again.
    pub fn retried(&self) -> &[(u32, u8, u8)] {
        &self.retry[..self.retry_count]
    }

    /// The moment the ready bit was actually seen, and whether it took the
    /// second program — `None` when the wait never saw it.
    ///
    /// [`VcomRail::program_vcom`] returns `Ok` only when the strict wait saw
    /// `INT_STATUS1` bit 0 set, but a successful run used to leave the console
    /// silent: success and failure differed only in what did not print. The
    /// panel path prints this line on success, so the record carries the
    /// moment and which program found it (`E-406`).
    pub fn ready_moment(&self) -> Option<(bool, u32)> {
        if self.retry_count > 0 {
            let (at, status, _) = self.retry[self.retry_count - 1];
            if status & INT_STATUS1_VCOM_READY != 0 {
                return Some((true, at));
            }
        }
        if self.count > 0 {
            let (at, status, _) = self.samples[self.count - 1];
            if status & INT_STATUS1_VCOM_READY != 0 {
                return Some((false, at));
            }
        }
        None
    }

    /// An empty record.
    pub const fn empty() -> Self {
        ReadyWatch {
            samples: [(0, 0, 0); VCOM_READY_POLL_MS.len()],
            count: 0,
            retry: [(0, 0, 0); VCOM_READY_POLL_MS.len()],
            retry_count: 0,
            before: None,
            after: None,
        }
    }
}

/// What the chip said while the VCOM settled — the measurement `E-401` asks
/// for, instead of a bounded wait that can only say "timeout".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VcomWatch {
    /// One sample per entry of [`VCOM_WATCH_MS`]: when it was taken, and the
    /// bytes of `INT_STATUS1` and the power-good register at that moment.
    pub samples: [(u32, u8, u8); VCOM_WATCH_MS.len()],
    /// How many samples were taken before an error stopped the wait.
    pub count: usize,
}

impl VcomWatch {
    /// The samples that were actually taken.
    pub fn taken(&self) -> &[(u32, u8, u8)] {
        &self.samples[..self.count]
    }
}

/// The GPIO seam the rail needs.
///
/// The factory drives two pins and always sets the **direction** before
/// the **data** (`gpio_direction_output` then `__gpio_set_value`, files
/// `0x1A4168`/`0x1A4590`), so one call covers both steps.
pub trait Gpio {
    /// What can go wrong.
    type Error;

    /// Drives `pin` as an output and sets it to `level`.
    fn set_output(&mut self, pin: u8, level: bool) -> Result<(), Self::Error>;
}

/// The millisecond sleep the factory's `msleep` provides.
pub trait Delay {
    /// What can go wrong.
    type Error;

    /// Sleeps for `ms` milliseconds.
    fn sleep_ms(&mut self, ms: u32) -> Result<(), Self::Error>;
}

/// What can go wrong on the VCOM rail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VcomError<E> {
    /// The bus failed.
    Bus(E),
    /// The rail was not brought up first.
    NotReady,
    /// The requested operation did not complete within its poll/time budget.
    Timeout,
}

/// The factory's own conversion of its VCOM argument into the register
/// code.
///
/// `papyrus_set_vcom_voltage` (file `0x1A3C90`) computes `(-level) / 10` —
/// a **signed** division that truncates towards zero — and splits the
/// result: the low byte becomes VCOM1, bit 8 becomes VCOM2.
///
/// `level` is the factory's signed value in **millivolts** (its ioctl
/// hands over `-(volts * 1000 + tenths * 10)`, file `0x2798F8`), so a
/// normal level is negative and the code comes out positive. The code is
/// nine bits wide; the TPS65185's VCOM amplifier spans 0 – 5.11 V, i.e.
/// codes 0 – 511 (`CORROBORATED`, datasheet).
pub const fn vcom_code(level: i32) -> u16 {
    let q = (-(level as i64)) / 10;
    (q as u32 & 0x1FF) as u16
}

/// The register code for a VCOM voltage given in **millivolts**.
///
/// This is the safe way in: the code is `millivolts / 10`, and the part's
/// amplifier covers 0 – 5110 mV. A voltage above the range is masked to
/// nine bits rather than silently truncated, so the caller can see it.
pub const fn vcom_code_from_mv(mv: u16) -> u16 {
    (mv / 10) & 0x1FF
}

/// The VCOM rail, as the panel driver sees it.
///
/// The seam the EBC bring-up needs: bring the rail up, program the VCOM,
/// take the rail down again.
pub trait VcomRail {
    /// What can go wrong.
    type Error;

    /// Applies the rail's own **power edge** — the factory's probe puts the
    /// enable line **low**, waits, then high, and that low-to-high edge is
    /// the part's power-on (file `0x1A4168`, `E-291`).
    ///
    /// It is a **step** rather than part of [`Self::power_on`] for two
    /// reasons. The probe samples the pads between the edge and the chip's
    /// first question (`E-393`), so the two have to be separable. And the
    /// step is what the **drive path** lost when `init()` was split into
    /// `power_edge()` and `identify()`: it went on calling `power_on` alone,
    /// so the chip was never powered, and its very first transaction came
    /// back `NACK` — a dead I²C interface, exactly the failure `E-291`
    /// describes (`E-400`).
    ///
    /// The default does nothing: a rail with no edge to apply is already as
    /// it is.
    fn power_edge(&mut self) -> Result<(), Self::Error> {
        Ok(())
    }

    /// Brings the rail up.
    fn power_on(&mut self) -> Result<(), Self::Error>;

    /// Takes the rail down.
    fn power_off(&mut self) -> Result<(), Self::Error>;

    /// Programs the VCOM voltage, in the factory's signed millivolts.
    fn program_vcom(&mut self, level: i32) -> Result<(), Self::Error>;

    /// Holds the rail as it is for `ms` milliseconds.
    ///
    /// The factory leaves about **540 ms** between the rail's power edge and
    /// its first transaction — its panel power line comes up at 0.563 s and it
    /// reads the chip at 1.105 s (`E-394`) — and the probe has always held that
    /// gap while the drive path did not. The drive path is given it now
    /// (`E-404`). A rail with no delay of its own may ignore the call.
    ///
    /// The name is not `settle_ms`: the probe has its own, different
    /// `settle_ms` on [`ProbeRail`], and one type implements both.
    fn edge_settle_ms(&mut self, _ms: u32) -> Result<(), Self::Error> {
        Ok(())
    }

    /// What the **strict** wait saw on its last run.
    ///
    /// A wait that can only say "timeout" teaches nothing (`E-401`), so the
    /// rail keeps the samples and the caller can print them. The default is
    /// `None`: a rail that does not wait has nothing to report.
    fn last_ready_watch(&self) -> Option<&ReadyWatch> {
        None
    }

    /// The chip's registers, read **while the rail is up**.
    ///
    /// This is the one measurement a frame cannot make for itself: the EBC can
    /// complete a frame and the glass still not move if the part's own rails
    /// are down, and the only witness to that is the chip. A rail that cannot
    /// read answers `None`, and the caller prints nothing rather than a guess —
    /// `power_good` is `0xFA` when the rails are up and `0x00` when they are
    /// down (`E-405`).
    fn registers(&mut self) -> Option<VcomRegisters> {
        None
    }

    /// Makes sure the part's **rails** are up, and answers what it reads after
    /// the attempt.
    ///
    /// The mask that switches them on is written by `power_on` — but the part
    /// clears its own registers on a **power edge** (`E-291`), and a mask
    /// written before such an edge no longer exists. Board57 measured exactly
    /// that: `enable=0x00`, `power_good=0x00`, with the VCOM code itself intact
    /// (`vcom1=0xAD`). So the drive asks again, once, and reads the answer: a
    /// rail that cannot do this answers `None` and the caller prints nothing.
    fn ensure_rails_up(&mut self) -> Option<VcomRegisters> {
        None
    }

    /// The part's two **interrupt status** registers: what it says about the
    /// sequence it was asked to run. A part that clears its rail mask because a
    /// rail failed says so here, and that is a different fault from a mask that
    /// was never written.
    fn status(&mut self) -> Option<(u8, u8)> {
        None
    }
}

/// The TPS65185, driven the way the factory drives it.
///
/// The driver keeps the part's **cached** register images the way the
/// factory's private object keeps them: the cached ENABLE mask, the cached
/// VCOM1 and VCOM2 images. The cache is what makes the factory's
/// "write the mask, then write the mask with bit 5 set" dance
/// reproducible.
#[derive(Debug)]
pub struct Tps65185<H, G, D> {
    i2c: H,
    gpio: G,
    delay: D,
    enable: u8,
    vcom1: u8,
    vcom2: u8,
    power_off_settle_ms: u32,
    chip_id: Option<u8>,
    ready: bool,
    ready_watch: ReadyWatch,
}

impl<H, G, D> Tps65185<H, G, D>
where
    H: I2cHal,
    G: Gpio<Error = H::Error>,
    D: Delay<Error = H::Error>,
{
    /// Wraps the three seams.
    ///
    /// `power_off_settle_ms` is the wait between the two power-off writes
    /// of ENABLE. The factory takes it from the board's global (file
    /// `0x1A4110`), which this board leaves at zero — so pass `0` to
    /// reproduce the factory, or the 100 ms the factory's own fallback
    /// would use (file `0x1A411C`).
    pub fn new(i2c: H, gpio: G, delay: D, power_off_settle_ms: u32) -> Self {
        Tps65185 {
            i2c,
            gpio,
            delay,
            enable: 0,
            vcom1: 0,
            vcom2: 0,
            power_off_settle_ms,
            chip_id: None,
            ready: false,
            ready_watch: ReadyWatch::empty(),
        }
    }

    /// The bus underneath.
    pub fn hal(&self) -> &H {
        &self.i2c
    }

    /// The bus underneath, mutably.
    ///
    /// The **failure report** needs it: when a transaction times out, the
    /// controller's own registers are what say whether the bus ran at all
    /// (`E-278`).
    pub fn hal_mut(&mut self) -> &mut H {
        &mut self.i2c
    }

    /// The chip id the probe read, if the rail was brought up.
    pub fn chip_id(&self) -> Option<u8> {
        self.chip_id
    }

    /// What the **strict** wait saw on its last run — every moment it read.
    ///
    /// Empty before the first wait. The panel path prints it when the wait
    /// fails, so a `VcomTimeout` carries the bytes that say what the chip was
    /// doing instead of only the word (`E-404`).
    pub fn ready_watch(&self) -> &ReadyWatch {
        &self.ready_watch
    }

    /// Reads one register — as **two** I²C messages: the pointer write,
    /// then the read.
    ///
    /// The factory's read is **one** transaction with a repeated START
    /// (files `0x1A3FE8`–`0x1A4024`), and [`Self::read_reg_factory`] still
    /// performs exactly that. On this board, however, that transfer never
    /// releases I²C1's line: the address phase ends `busy` + `NACK`, SCL
    /// stays **low** and every later transfer is `bus-busy` (`E-398`).
    /// The chip itself is sound — with the pointer write and the read sent
    /// as **two separate transactions** it answered at the first ladder
    /// rate (93 550 Hz) and both lines stayed high. The same seam's
    /// `transfer` works on I²C2 (the touch answers there, `E-392`), so what
    /// fails is this controller's repeated START, not the bus.
    ///
    /// ⇒ the driver sends the two messages itself: one `write` of the
    /// register number (with a STOP), then one `read` of the byte behind a
    /// fresh START. That is the form the board answered to.
    pub fn read_reg(&mut self, reg: u8) -> Result<u8, VcomError<H::Error>> {
        self.i2c
            .write(TPS65185_I2C_ADDR, &[reg])
            .map_err(VcomError::Bus)?;
        let mut byte = [0u8; 1];
        self.i2c
            .read(TPS65185_I2C_ADDR, &mut byte)
            .map_err(VcomError::Bus)?;
        Ok(byte[0])
    }

    /// The factory's own read: **one** transaction with a repeated START.
    ///
    /// Kept whole and named because it is what the factory's code does
    /// (files `0x1A3FE8`–`0x1A4024`), and it has to come back the day this
    /// controller's repeated START is fixed (`E-398`). Nothing on the board
    /// calls it: there it leaves SCL low.
    pub fn read_reg_factory(&mut self, reg: u8) -> Result<u8, VcomError<H::Error>> {
        let mut byte = [0u8; 1];
        self.i2c
            .transfer(TPS65185_I2C_ADDR, &[&[reg]], &mut byte)
            .map_err(VcomError::Bus)?;
        Ok(byte[0])
    }

    /// Writes one register.
    ///
    /// The factory's write is **one** I²C transaction of two bytes: the
    /// register number, then the value (files `0x1A3EEC`–`0x1A3F0C`).
    pub fn write_reg(&mut self, reg: u8, value: u8) -> Result<(), VcomError<H::Error>> {
        self.i2c
            .write(TPS65185_I2C_ADDR, &[reg, value])
            .map_err(VcomError::Bus)
    }

    /// Starts one temperature conversion without touching the rail or GPIO.
    /// A ready status alone can be stale: bit 7 must be observed set after
    /// the request before accepting the factory's ready mask (C05AC3A8).
    ///
    /// The caller supplies a monotonic `now_ms` and an exclusive `deadline_ms`
    /// on the same clock. The deadline includes the 10 ms settle and result
    /// read, but cannot interrupt a synchronous register operation.
    /// `max_polls` caps TMST1 reads even if time does not advance.
    pub fn read_fresh_temperature(
        &mut self,
        mut now_ms: impl FnMut() -> u64,
        deadline_ms: u64,
        max_polls: u32,
    ) -> Result<PanelTemperature, VcomError<H::Error>> {
        const SETTLE_MS: u32 = 10;
        if max_polls == 0 || now_ms() >= deadline_ms {
            return Err(VcomError::Timeout);
        }
        self.write_reg(REG_TMST1, 0x80)?;
        let mut saw_busy = false;
        for _ in 0..max_polls {
            if now_ms() >= deadline_ms {
                break;
            }
            let status = self.read_reg(REG_TMST1)?;
            saw_busy |= status & 0x80 != 0;
            if !saw_busy || status & 0xA0 != 0x20 {
                continue;
            }
            if deadline_ms.saturating_sub(now_ms()) <= u64::from(SETTLE_MS) {
                break;
            }
            self.delay.sleep_ms(SETTLE_MS).map_err(VcomError::Bus)?;
            if now_ms() >= deadline_ms {
                break;
            }
            let raw = self.read_reg(REG_TMST_VALUE)?;
            if now_ms() < deadline_ms {
                return Ok(PanelTemperature::from_raw(raw));
            }
            break;
        }
        Err(VcomError::Timeout)
    }

    /// Brings the rail up, the way the factory's probe does.
    ///
    /// GPIO 217 **low**, 110 ms, GPIO 217 high, GPIO 209 high, 50 ms,
    /// then the chip id is read and **ENABLE = `0x00`** is written — the
    /// factory's cached mask starts at zero (files `0x1A4168`–`0x1A41F8`).
    ///
    /// The **low** first is the factory's own: `gpio_direction_output(217,
    /// 0)` is what the probe does before it waits the 110 ms (file
    /// `0x1A4168`), and that low-to-high edge is the part's power-on.
    /// Skipping it leaves the chip uninitialised and the I²C bus dead
    /// (`E-291`).
    ///
    /// Returns the REVID byte the factory prints as
    /// `TPS6518%dr%dp%d`.
    /// The **power edge alone** — the enable line low, 110 ms, high, the
    /// control line high, 50 ms — and **no bus traffic**.
    ///
    /// Split out of [`init`] so that a probe can look at the I²C pads
    /// **between** the edge and the first transaction: `E-392` left exactly
    /// that interval unmeasured, because `init` did both in one call.
    pub fn power_edge(&mut self) -> Result<(), VcomError<H::Error>> {
        // The enable line goes **low** first — the factory's own order, and
        // the edge the chip needs (file `0x1A4168`).
        self.gpio
            .set_output(PAPYRUS_PWR_GPIO, false)
            .map_err(VcomError::Bus)?;
        self.delay
            .sleep_ms(PROBE_SETTLE_MS)
            .map_err(VcomError::Bus)?;
        self.gpio
            .set_output(PAPYRUS_PWR_GPIO, true)
            .map_err(VcomError::Bus)?;
        self.gpio
            .set_output(PAPYRUS_VCOM_CTL_GPIO, true)
            .map_err(VcomError::Bus)?;
        self.delay
            .sleep_ms(PROBE_SETTLE2_MS)
            .map_err(VcomError::Bus)?;
        Ok(())
    }

    /// Emergency cut when the normal ENABLE shutdown cannot complete.
    /// No I²C and no low-to-high edge.
    pub fn emergency_power_off(&mut self) -> Result<(), VcomError<H::Error>> {
        self.ready = false;
        self.gpio
            .set_output(PAPYRUS_PWR_GPIO, false)
            .map_err(VcomError::Bus)
    }

    /// The **first transaction** — the chip id read, `ENABLE = 0` written —
    /// and the rail marked ready. No GPIO is driven here: the edge belongs to
    /// [`power_edge`], and a caller that splits them owns the order.
    pub fn identify(&mut self) -> Result<u8, VcomError<H::Error>> {
        let revid = self.read_reg(REG_REVID)?;
        self.chip_id = Some(revid);

        self.enable = 0;
        self.write_reg(REG_ENABLE, self.enable)?;
        self.ready = true;
        Ok(revid)
    }

    /// The factory's probe as one call: the edge, then the chip's own first
    /// question. Kept whole for every caller that does not need the gap —
    /// [`power_edge`] and [`identify`] are the two halves.
    pub fn init(&mut self) -> Result<u8, VcomError<H::Error>> {
        self.power_edge()?;
        self.identify()
    }
}

impl<H, G, D> VcomRail for Tps65185<H, G, D>
where
    H: I2cHal,
    G: Gpio<Error = H::Error>,
    D: Delay<Error = H::Error>,
{
    type Error = VcomError<H::Error>;

    /// The chip's registers, read through the same bus the writes went out on.
    /// A read that fails answers `None`: a rail that cannot say is not a rail
    /// that says zero.
    fn registers(&mut self) -> Option<VcomRegisters> {
        self.read_registers().ok()
    }

    /// Writes the factory's rail-on mask again when the chip says the rails are
    /// down, then answers what it reads.
    ///
    /// The read is what makes this honest: the mask is written, the settle is
    /// waited, and the **chip** says whether `power_good` came up. `0xFA` is the
    /// factory's own good value (`E-405`).
    fn ensure_rails_up(&mut self) -> Option<VcomRegisters> {
        let before = self.read_registers().ok()?;
        if before.power_good & 0xFA == 0xFA {
            return Some(before);
        }
        // Best effort on both steps: a write that fails must not hide the
        // **read** that follows it, because that read is the measurement.
        let _ = self.write_reg(REG_ENABLE, ENABLE_ON);
        // The rails come up **in sequence** (`UPSEQ0`/`UPSEQ1` order the rails
        // and their delays), so `power_good` does not rise in the 10 ms the
        // factory's own power-on takes: read early, then give the sequence a
        // second, longer window before saying the rails are down. A reading
        // taken too soon is a false "down", and a false down is worse than no
        // reading at all (`E-405` is the value, not the timing).
        let _ = self.delay.sleep_ms(POWER_ON_SETTLE_MS);
        if let Ok(early) = self.read_registers()
            && early.power_good & 0xFA == 0xFA
        {
            return Some(early);
        }
        let _ = self.delay.sleep_ms(RAILS_SECOND_WINDOW_MS);
        self.read_registers().ok()
    }

    /// The two interrupt status registers, read through the same bus.
    fn status(&mut self) -> Option<(u8, u8)> {
        let one = self.read_reg(REG_INT_STATUS1).ok()?;
        let two = self.read_reg(REG_INT_STATUS2).ok()?;
        Some((one, two))
    }

    /// The factory's power-on: GPIO 217 high, 10 ms, **ENABLE = mask |
    /// `0x20`**, then **ENABLE = `0xAF`**, then the mask is read back.
    fn power_on(&mut self) -> Result<(), Self::Error> {
        if !self.ready {
            return Err(VcomError::NotReady);
        }
        self.gpio
            .set_output(PAPYRUS_PWR_GPIO, true)
            .map_err(VcomError::Bus)?;
        self.delay
            .sleep_ms(POWER_ON_SETTLE_MS)
            .map_err(VcomError::Bus)?;

        self.enable |= ENABLE_RAIL_BIT;
        self.write_reg(REG_ENABLE, self.enable)?;
        self.enable = ENABLE_ON;
        self.write_reg(REG_ENABLE, self.enable)?;
        self.read_reg(REG_ENABLE)?;
        Ok(())
    }

    /// The factory's power-off: **ENABLE = `0x6F`**, wait, **ENABLE =
    /// `0x4F`**.
    fn power_off(&mut self) -> Result<(), Self::Error> {
        if !self.ready {
            return Err(VcomError::NotReady);
        }
        self.enable = ENABLE_OFF_STAGE1;
        self.write_reg(REG_ENABLE, self.enable)?;
        self.delay
            .sleep_ms(self.power_off_settle_ms)
            .map_err(VcomError::Bus)?;
        self.enable = ENABLE_OFF_STAGE2;
        self.write_reg(REG_ENABLE, self.enable)?;
        Ok(())
    }

    /// The factory's VCOM program.
    ///
    /// GPIO 217 high, 10 ms, **VCOM1**, **VCOM2**, **VCOM2 | `0x40`**,
    /// then INT_STATUS1 is polled until bit 0 is set, then GPIO 217 goes
    /// low / 10 ms / high / 10 ms, and both registers are read back.
    fn program_vcom(&mut self, level: i32) -> Result<(), Self::Error> {
        if !self.ready {
            return Err(VcomError::NotReady);
        }
        self.ready_watch = ReadyWatch::empty();
        // What the program is about to change, recorded before it changes it.
        // Best effort: a bus that cannot answer here will fail the writes
        // anyway, and the error belongs to the write, not to the dump.
        self.ready_watch.before = self.read_registers().ok();
        self.write_vcom_sequence(level)?;
        self.wait_for_vcom_ready(level)?;
        self.finish_vcom_program()
    }

    /// Holds the rail for `ms` — the factory's gap between its power edge and
    /// its first transaction (`E-394`, `E-404`).
    fn edge_settle_ms(&mut self, ms: u32) -> Result<(), Self::Error> {
        self.delay.sleep_ms(ms).map_err(VcomError::Bus)
    }

    /// The samples the strict wait took on its last run.
    fn last_ready_watch(&self) -> Option<&ReadyWatch> {
        Some(&self.ready_watch)
    }
}

impl<H, G, D> Tps65185<H, G, D>
where
    H: I2cHal,
    G: Gpio<Error = H::Error>,
    D: Delay<Error = H::Error>,
{
    /// The factory's three writes and the opening GPIO move — everything
    /// [`VcomRail::program_vcom`] does **before** it waits.
    fn write_vcom_sequence(&mut self, level: i32) -> Result<(), VcomError<H::Error>> {
        if !self.ready {
            return Err(VcomError::NotReady);
        }
        self.gpio
            .set_output(PAPYRUS_PWR_GPIO, true)
            .map_err(VcomError::Bus)?;
        self.delay
            .sleep_ms(VCOM_SETTLE_MS)
            .map_err(VcomError::Bus)?;

        let code = vcom_code(level);
        self.vcom1 = (code & 0xFF) as u8;
        self.vcom2 = ((code >> 8) & 0x01) as u8;
        self.write_reg(REG_VCOM1, self.vcom1)?;
        self.write_reg(REG_VCOM2, self.vcom2)?;
        self.vcom2 |= VCOM2_UPDATE_BIT;
        self.write_reg(REG_VCOM2, self.vcom2)?;
        Ok(())
    }

    /// The factory's closing moves: GPIO low / wait / high / wait, then both
    /// VCOM registers read back.
    fn finish_vcom_program(&mut self) -> Result<(), VcomError<H::Error>> {
        self.gpio
            .set_output(PAPYRUS_PWR_GPIO, false)
            .map_err(VcomError::Bus)?;
        self.delay
            .sleep_ms(VCOM_SETTLE_MS)
            .map_err(VcomError::Bus)?;
        self.gpio
            .set_output(PAPYRUS_PWR_GPIO, true)
            .map_err(VcomError::Bus)?;
        self.delay
            .sleep_ms(VCOM_SETTLE_MS)
            .map_err(VcomError::Bus)?;

        self.read_reg(REG_VCOM1)?;
        self.read_reg(REG_VCOM2)?;
        Ok(())
    }

    /// Programs the VCOM **the same way**, but *samples* the wait instead of
    /// bounding it.
    ///
    /// This exists for exactly one question (`E-401`): [`VcomRail::program_vcom`]
    /// waits for `INT_STATUS1` bit 0 and, when it never comes, can only say
    /// "timeout". That word hides three different facts — the flag is late,
    /// the flag is a different bit, or the chip's own power-good register
    /// disagrees. So the write is identical and the wait is **watched**: one
    /// sample of `0x07` and `0x0F` per moment in [`VCOM_WATCH_MS`], returned
    /// to the caller to print.
    ///
    /// It does **not** fail when the flag is missing: the caller is measuring,
    /// and a measurement that refuses to report is not one.
    pub fn program_vcom_watched(&mut self, level: i32) -> Result<VcomWatch, VcomError<H::Error>> {
        self.write_vcom_sequence(level)?;
        let mut watch = VcomWatch {
            samples: [(0, 0, 0); VCOM_WATCH_MS.len()],
            count: 0,
        };
        let mut elapsed = 0;
        for &at in VCOM_WATCH_MS.iter() {
            if at > elapsed {
                self.delay.sleep_ms(at - elapsed).map_err(VcomError::Bus)?;
                elapsed = at;
            }
            let status = self.read_reg(REG_INT_STATUS1)?;
            let power = self.read_reg(REG_POWER_GOOD)?;
            watch.samples[watch.count] = (at, status, power);
            watch.count += 1;
        }
        self.finish_vcom_program()?;
        Ok(watch)
    }

    /// Polls `INT_STATUS1` until bit 0 is **set**.
    ///
    /// The factory's loop is unbounded (file `0x1A44F8`) and paces itself with
    /// `msleep(50)` (file `0x1A44E0`); this one stops at the last moment of
    /// [`VCOM_READY_POLL_MS`] and reports [`VcomError::Timeout`].
    ///
    /// **Two reads per moment, and the samples are kept.** The only run that
    /// ever saw the bit read `INT_STATUS1` **and** the power-good register at
    /// every moment (`E-402`); every run that read `INT_STATUS1` alone —
    /// Board41, Board43, Board44 — saw nothing (`E-404`). Whether the second
    /// read is the mechanism or a coincidence is not established, so the wait
    /// does what the run that worked did and keeps the evidence either way.
    ///
    /// **When the first pass finds nothing, the program runs once more.** The
    /// second pass is the factory's own sequence again — GPIO high, the two
    /// writes, the update bit — which puts a fresh `0 → 1` edge on the update
    /// bit even if the first one is still set, and it is watched by the same
    /// table. If the bit comes only on the second pass, the first trigger was
    /// lost while the rails were still ramping; if it never comes, the dump
    /// says whether the write landed at all (`E-405`).
    fn wait_for_vcom_ready(&mut self, level: i32) -> Result<(), VcomError<H::Error>> {
        let mut elapsed = 0;
        for &at in VCOM_READY_POLL_MS.iter() {
            if at > elapsed {
                self.delay.sleep_ms(at - elapsed).map_err(VcomError::Bus)?;
                elapsed = at;
            }
            let status = self.read_reg(REG_INT_STATUS1)?;
            let power = self.read_reg(REG_POWER_GOOD)?;
            self.ready_watch.samples[self.ready_watch.count] = (at, status, power);
            self.ready_watch.count += 1;
            if status & INT_STATUS1_VCOM_READY != 0 {
                return Ok(());
            }
        }

        // The first program did not become ready. Run it once more — the same
        // sequence the factory uses, so the update bit gets a real edge — and
        // watch that attempt the same way.
        self.write_vcom_sequence(level)?;
        let mut elapsed = 0;
        for &at in VCOM_READY_POLL_MS.iter() {
            if at > elapsed {
                self.delay.sleep_ms(at - elapsed).map_err(VcomError::Bus)?;
                elapsed = at;
            }
            let status = self.read_reg(REG_INT_STATUS1)?;
            let power = self.read_reg(REG_POWER_GOOD)?;
            self.ready_watch.retry[self.ready_watch.retry_count] = (at, status, power);
            self.ready_watch.retry_count += 1;
            if status & INT_STATUS1_VCOM_READY != 0 {
                return Ok(());
            }
        }

        // What the chip holds after two programs and two waits.
        self.ready_watch.after = self.read_registers().ok();
        Err(VcomError::Timeout)
    }

    /// The chip's own registers, read through the driver's own two-message
    /// read. Every address is one the factory uses, so this cannot ask the
    /// part for a register it may not have.
    fn read_registers(&mut self) -> Result<VcomRegisters, VcomError<H::Error>> {
        Ok(VcomRegisters {
            revid: self.read_reg(REG_REVID)?,
            enable: self.read_reg(REG_ENABLE)?,
            vcom1: self.read_reg(REG_VCOM1)?,
            vcom2: self.read_reg(REG_VCOM2)?,
            power_good: self.read_reg(REG_POWER_GOOD)?,
        })
    }
}

/// The GPIO seam, bound to the crate's register bus.
///
/// The two pins the rail needs both live on **port 6**, which the
/// factory's iomap table maps to physical `0x2003_E000`
/// ([`Block::Gpio6`]). The bus itself is the crate's own seam
/// ([`Bus`]); its MMIO implementation lives in [`crate::backend`].
#[derive(Debug)]
pub struct BusGpio<'a, B> {
    bus: &'a mut B,
}

impl<'a, B> BusGpio<'a, B> {
    /// Binds the GPIO seam to a register bus.
    pub fn new(bus: &'a mut B) -> Self {
        BusGpio { bus }
    }
}

/// The pins the rail drives, as the factory's own numbering has them.
///
/// `VERIFIED` — the kernel numbers a pin `port * 32 + pin`, which its own
/// printk confirms (`RK29_PIN5_PD2` = 186 = `5 * 32 + 26`).
pub fn rail_pin(number: u8) -> Option<GpioPin> {
    match number {
        PAPYRUS_PWR_GPIO => Some(GpioPin {
            number: PAPYRUS_PWR_GPIO,
            block: Block::Gpio6,
            pin: PAPYRUS_PWR_GPIO % 32,
        }),
        PAPYRUS_VCOM_CTL_GPIO => Some(GpioPin {
            number: PAPYRUS_VCOM_CTL_GPIO,
            block: Block::Gpio6,
            pin: PAPYRUS_VCOM_CTL_GPIO % 32,
        }),
        _ => None,
    }
}

/// What can go wrong on the register-bus GPIO seam.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BusGpioError {
    /// The pin is not one of the rail's own.
    UnknownPin(u8),
}

impl<B: Bus> Gpio for BusGpio<'_, B> {
    type Error = BusGpioError;

    fn set_output(&mut self, pin: u8, level: bool) -> Result<(), Self::Error> {
        let pin = rail_pin(pin).ok_or(BusGpioError::UnknownPin(pin))?;
        let mask = 1u32 << pin.pin;
        // Direction first: a pin must be an output before its data
        // register bit means anything (the factory's own order, file
        // `0x394A0`).
        let ddr = self.bus.read32(pin.block, crate::bringup::GPIO_DDR_OFFSET);
        self.bus
            .write32(pin.block, crate::bringup::GPIO_DDR_OFFSET, ddr | mask);
        let dr = self.bus.read32(pin.block, crate::bringup::GPIO_DR_OFFSET);
        let dr = if level { dr | mask } else { dr & !mask };
        self.bus
            .write32(pin.block, crate::bringup::GPIO_DR_OFFSET, dr);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_address_and_the_bus_are_the_board_s_own() {
        assert_eq!(TPS65185_I2C_ADDR, 0x68);
        assert_eq!(TPS65185_I2C_BUS, 1);
        assert_eq!(I2C1_PHYS_BASE, 0x2005_4000);
    }

    #[test]
    fn the_vcom_code_is_the_factory_s_arithmetic() {
        // The factory's ioctl passes -(volts * 1000 + tenths * 10).
        assert_eq!(vcom_code(-4700), 470);
        assert_eq!(vcom_code(-2190), 219);
        assert_eq!(vcom_code(-5000), 500);
        // 4.7 V is the code 470, and the part's range ends at 511.
        assert_eq!(vcom_code_from_mv(4700), 470);
        assert_eq!(vcom_code_from_mv(0), 0);
        assert_eq!(vcom_code_from_mv(5110), 511);
    }

    #[test]
    fn the_rail_pins_are_on_port_six() {
        let pwr = rail_pin(PAPYRUS_PWR_GPIO).expect("the enable line is known");
        assert_eq!(pwr.number, 217);
        assert_eq!(pwr.pin, 25);
        assert_eq!(pwr.block, Block::Gpio6);
        let vcom = rail_pin(PAPYRUS_VCOM_CTL_GPIO).expect("the vcom line is known");
        assert_eq!(vcom.number, 209);
        assert_eq!(vcom.pin, 17);
        assert_eq!(vcom.block, Block::Gpio6);
        assert_eq!(rail_pin(1), None);
    }
}
