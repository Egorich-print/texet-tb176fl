//! The panel's **VCOM rail**, driven from the kernel.
//!
//! An E-Ink panel does not move without the high-voltage VCOM bias: it is
//! what pushes the charge into the ink. On this board the bias comes from the
//! **TPS65185** (TI's "papyrus" E-Ink PMIC), which the factory kernel drives
//! over **I²C** — adapter **1**, the controller at physical **`0x2005_4000`** —
//! and behind two GPIOs: **217** (`papyrus-pwr`) and **209**
//! (`papyrus-vcom-ctl`).
//!
//! The **sequence** itself lives in the platform crate
//! ([`texet_platform_rk29::vcom`]): that module reproduces the factory's
//! register-for-register behaviour, so that it can be checked on the host
//! without a panel. This module supplies the three seams that sequence needs
//! on the board — the **I²C controller**, the **GPIO port** and the
//! **millisecond delay** — and it owns the **order** the panel's power path
//! runs in.
//!
//! # The order
//!
//! The factory's own order was read out of the recovered kernel, not assumed
//! (`research/unknown-aspects-wave2/VCOM-ORDER.md` §2):
//!
//! * **up**: `is_use_tps85185()` (file `0x19D1FC`, always 1) →
//!   `tps65185_power_set(1)` (file `0x19D244`) → the board's `power_on` hook
//!   (file `0x19D32C` → `0x40094`). The rail comes up **before** the panel's
//!   power lines.
//! * **down**: `tps65185_power_set(0)` (file `0x19D354`) → the board's
//!   `power_off` hook (file `0x19D370` → `0x40158`) → `ebc_clocks_disable`
//!   (file `0x19D378`). The factory takes the rail down **first** as well.
//!
//! ⇒ **the factory is rail-first in both directions, and this kernel follows
//! it exactly**: the rail is up before the panel's power lines, and it is
//! down before them too. The panel is therefore never left with the high
//! voltage applied while its own supply is already off — which is the
//! failure the factory's rule exists to prevent (`E-252`).
//!
//! The order is enforced in **one** place — [`drive_with_rail`] — so that it
//! cannot drift between the code that runs on the board and the code the host
//! tests check.
//!
//! # The voltage
//!
//! The factory's VCOM voltage is **not** a constant in the factory kernel.
//! The OEM's `encrypt` ioctl computes it from two user-space numbers (file
//! `0x2798D8`–`0x2798FC`), and the five named presets
//! (`vcom_voltalge1` … `vcom_voltalge5`) are **GPIO request names**, not
//! millivolt values. The voltage the factory uses for a full refresh is
//! therefore **`UNKNOWN`** — see
//! `research/unknown-aspects-wave2/VCOM-ORDER.md` §5.
//!
//! So the voltage is a **parameter** here ([`VCOM_MV_DEFAULT`] is the
//! default), and the default is *not* a factory value: it is the value the
//! project's own notes use, and it is labelled as an **unconfirmed
//! default** everywhere it appears. The arithmetic is the factory's own: the
//! register code is the voltage in units of 10 mV, nine bits wide
//! (`texet_platform_rk29::vcom`).
//!
//! # The voltage is a **build-time** input
//!
//! The voltage that reaches the glass is a **measurement**, and a
//! measurement is taken on the rail — not in the source tree. So the
//! voltage is read from the environment **while the kernel is compiled**
//! ([`VCOM_MV`], from `TEXET_VCOM_MV`): the image carries the number the
//! owner measured, and there is nothing to configure on the device.
//!
//! * **without** `TEXET_VCOM_MV` the image keeps the project's own
//!   **unconfirmed default** ([`VCOM_MV_DEFAULT`]) — which is what the
//!   **probe** image needs, since its whole job is to *measure* the
//!   voltage;
//! * **with** it, the console says the voltage is **measured** and names
//!   the measurement ([`VCOM_MEASUREMENT`], from `TEXET_VCOM_MEASURED`) —
//!   a voltage without its measurement is refused at compile time, because
//!   a number nobody can trace is not a measurement;
//! * a value the chip **cannot hold** — not a whole number of 10 mV steps,
//!   zero, or outside the part's range — is refused at compile time too
//!   (the parser below), never rounded;
//! * and a **panel-driving** image (the one that puts the bias on the
//!   glass) cannot be built at all without a measured voltage — see the
//!   guard below [`VCOM_MV`].
//!
//! # The clock the bus needs
//!
//! **The controller's `"i2c"` clock must be running.** The factory's probe
//! gets it through the clock framework (`clk_get("i2c")`, file `0x287298`);
//! this kernel has no clock framework, so it opens the gate itself: the
//! CRU's `CLKGATE2_CON` — offset **`0x64`** — **bit 12**, the gate of the
//! `i2c1` clock (its gate id is 76). `ADR-0009` is satisfied: the
//! register, the bit and the polarity are all read out of the recovered
//! factory kernel
//! (`research/unknown-aspects-wave2/VCOM-VOLTAGE-AND-I2C-CLOCK.md` §5,
//! claims 6, 10, 11 and 12), and the gate is **active low** — enabling the
//! clock *clears* the bit (`bic`, factory file `0x34974`). The write is a
//! **read-modify-write** with the interrupts masked, and it touches that
//! one bit only: the register holds every gate the tree's enum puts at
//! ids 64…95.
//!
//! A build with **no CRU to write** — the host and the QEMU model —
//! **fails closed**: it reports [`VcomHwError::I2cClockNotRunning`] instead
//! of touching a controller whose clock is not running.
//!
//! # The VCOM probe (`vcom-probe`)
//!
//! The VCOM voltage is **not** verified: the factory computes it in user
//! space and its five presets are GPIO request names, so the voltage a full
//! refresh needs is **`UNKNOWN`**
//! (`research/unknown-aspects-wave2/VCOM-VOLTAGE-AND-I2C-CLOCK.md` §2), and
//! driving a panel with an unverified bias is what this project's own P1
//! forbids (`docs/flashing/IRREVERSIBLE-FAILURES.md`).
//!
//! The **probe** is the mode that makes the voltage measurable **without
//! driving anything**: the `i2c-1` clock gate is opened, the **rail** comes
//! up (the factory's own order), the VCOM code is programmed, the **chip is
//! read back**, the rail is held up for a measurement window, and the rail
//! goes down again — and the **panel is never touched**: no power lines, no
//! EBC write, no frame.
//!
//! It is behind the `vcom-probe` feature, which is **off by default** (like
//! `panel-hw`), so the QEMU build and the default build are unaffected. The
//! full panel path — rail → VCOM → panel → frame → rail down — stays
//! available and unchanged for when the voltage has been measured.
//!
//! # What the rail still does not have
//!
//! * **a real tick source.** The kernel's boot trace records the timer as
//!   *pending* (`Milestone::TimerReady`), so the delay below is a calibrated
//!   spin and not a clock read — see [`BoardDelay`].

use core::fmt::Write;

use texet_platform_rk29::backend;
use texet_platform_rk29::bringup;
use texet_platform_rk29::i2c::{self, I2cController, I2cError, I2cSnapshot};
use texet_platform_rk29::iomux;
use texet_platform_rk29::mmio::MmioWindow;
use texet_platform_rk29::touch::I2cHal;
use texet_platform_rk29::vcom::{
    self, BusGpioError, Delay, Gpio, Tps65185, VcomError, VcomRail, VcomWatch,
};

use crate::display::HwReport;
use crate::loader_reboot::{TriggerMatcher, UART_POLL_LIMIT};
use crate::uart::{Uart, UartWriter};

/// The controller's **source** rate — the rate of the `"i2c"` clock — when
/// this kernel has **no measurement** of the tree's rate.
///
/// The factory reads it at runtime with `clk_get_rate(clk_get("i2c"))` (file
/// `0x287298`), so it is a **parameter** of [`VcomHw::board`] and not a
/// constant of the driver.
///
/// The default is **36 MHz**: for **`i2c-1`** the `"i2c1"` clock's parent is
/// **`pclk_periph`**, and the live board's `pclk_periph` is 36 MHz
/// (`research/boot/live/factory-boot-20261109.txt` line 31).
/// `CORROBORATED` — the factory's clock-binding table's row for
/// `rk29_i2c.1` (file `0x4E10C4`) names that parent, and a clock with no
/// recalc function inherits its parent's rate verbatim (the factory's
/// `__clk_recalc`, file `0x352D8`).
///
/// ⚠ **It is not `pclk_cpu`.** That clock is 37 MHz, and it is `i2c-0`'s
/// parent (binding row file `0x4E10B0`) — a note read that row and
/// generalised it to the whole bus.
///
/// ⚠ **And it is the *factory's* tree, not ours.** This kernel inherits the
/// **loader's** tree, and the board's own timer 3 measures **74 856 240 Hz**
/// there — **2.08×** this nominal (`E-322`). ⇒ this constant is only the
/// **fallback**: [`i2c_source_hz`] prefers the tree's **measured** rate.
pub const I2C_SOURCE_HZ_DEFAULT: u32 = i2c::I2C1_SOURCE_HZ;

/// The SCL rate this driver asks the bus for: **100 kHz**.
///
/// ⚠ **Not the board's own 400 kHz** — and the difference is the whole
/// point.
///
/// `VERIFIED` — the board asks for 400 kHz: the platform data of every
/// controller carries `0x61A80` = 400 000 at offset `0x0C` (factory file
/// `0x4E5034`); the driver falls back to 100 kHz when that field is empty
/// (file `0x287BF8`).
///
/// ⇒ **and the factory can afford that target, because it computes the
/// divider from the rate it reads at runtime.** Our kernel does not: the
/// divider comes from the tree's rate, and the tree is the **loader's** —
/// where the board's own timer measures **74 856 240 Hz** against the
/// factory's nominal 36 MHz (`E-322`). The divider `0x21` that the nominal
/// produces is **360 kHz at 36 MHz** and **748 kHz at 74.86 MHz**, and
/// 748 kHz is past the rail's own chip (Fast mode, 400 kHz).
///
/// ⇒ **the target is what absorbs the uncertainty.** The divider's search
/// lands the bus in **[50 kHz, 118 kHz] for any source from 1 MHz to
/// 1.2 GHz** — standard mode, the mode every I²C device must support, and
/// far below the chip's maximum. At the sources this board actually has
/// (37–75 MHz) it lands at **94 kHz**.
///
/// The traffic the rail needs is a handful of register writes; it is not
/// throughput-bound, and a bus that works is worth more than a fast one.
pub const I2C_TARGET_HZ: u32 = i2c::SAFE_SCL_HZ;

/// The rate of the controller's `"i2c"` clock, **as this kernel knows it**.
///
/// The kernel's own clock measurement is the **tree's own rate** — the
/// board's timer 3, measured against the console's bit rate
/// ([`crate::clock::measured_rate_hz`]). It is used in place of the nominal
/// [`I2C_SOURCE_HZ_DEFAULT`] whenever a clock is installed.
///
/// ⚠ **The relation between timer 3 and `pclk_periph` in the *loader's* tree
/// is not known** (`research/boot/CLOCK.md` §3.5): the measured rate may be
/// the bus's rate, or twice it, or half of it. ⇒ the error is a **factor**,
/// and the target ([`I2C_TARGET_HZ`]) is chosen so that a factor of four
/// still leaves the bus in standard mode.
///
/// The **nominal** is the fallback — and it is labelled as such wherever it
/// is printed, because a number nobody measured must not be printed as one.
pub fn i2c_source_hz() -> u32 {
    match crate::clock::measured_rate_hz() {
        Some(hz) if hz > 0 && hz <= u32::MAX as u64 => hz as u32,
        _ => I2C_SOURCE_HZ_DEFAULT,
    }
}

/// Whether [`i2c_source_hz`] is a **measurement** or the nominal.
///
/// The report says which: a number nobody measured must not be printed as
/// one.
pub fn i2c_source_is_measured() -> bool {
    matches!(crate::clock::measured_rate_hz(), Some(hz) if hz > 0)
}

/// How long the I²C controller's reset is held before it is released.
///
/// `VERIFIED` — the factory's `rk29_i2c_init_hw` sets the reset bit (file
/// `0x2873C0`), **waits**, and only then clears it (file `0x2873D8`). The
/// wait is the `__const_udelay(0x10624C)` at file `0x2873C8`: on the ARM
/// rule (`x >> 6` for `x >= 0x100000`) that is 16 781 µs — about
/// **17 ms**.
///
/// The wait belongs to the caller: the controller has no clock of its own,
/// so the delay is the kernel's — the same calibrated spin the rail's own
/// delays use ([`BoardDelay`]). Releasing the reset straight away leaves
/// the controller's own state undefined for a moment, and the divider this
/// kernel writes right afterwards is written into that state.
pub const I2C_RESET_SETTLE_MS: u32 = 17;

/// How long the rail is given **between its power edge and the chip's first
/// question**, in milliseconds.
///
/// The factory's own timeline: the panel's power line goes up at **0.563 s**
/// (`rk29_backlight_io_init`) and the chip answers at **1.105 s**
/// (`papyrus: detected device with ID=65`) — about 540 ms. Board34 showed the
/// line is still high right after the edge and low after the first phases,
/// with the chip answering at no rate, so the edge may simply be too fresh
/// (`E-394`).
pub const EDGE_SETTLE_MS: u32 = 540;

/// The **panel's** own VCOM range — what the glass can take.
///
/// E Ink's ED060 family datasheet (§6.2, "Panel DC characteristics") states
/// the common voltage and the border supply as one row:
///
/// ```text
/// Border supply   VCOM   Min −2.5   Typ "Adjusted"   Max −0.3   V
/// Common voltage  VCOM   Min −2.5   Typ "Adjusted"   Max −0.3   V
/// ```
///
/// ⇒ the rail is **negative**, and its **magnitude** is **300 – 2500 mV**.
/// The typ column says "Adjusted": the vendor assigns the value **per lot**
/// and does not publish it (the same datasheet's note: *"Vcom is recommended
/// to be set in the range of assigned value ± 0.1 V"*).
///
/// ⚠ **This range is the panel's, not the chip's.** The TPS65185's amplifier
/// reaches **5110 mV** ([`VCOM_MV_MAX`]) — a value the panel cannot take.
/// A voltage the chip can hold is therefore **not** a voltage the glass may
/// be driven with, and the two must not be confused: the chip's range says
/// what is *programmable*, this one says what is *safe*.
pub const PANEL_VCOM_MV_MIN: u16 = 300;
/// See [`PANEL_VCOM_MV_MIN`].
pub const PANEL_VCOM_MV_MAX: u16 = 2500;

/// The VCOM voltage the kernel programs when nothing else is said: **1500 mV**.
///
/// ⚠ **UNCONFIRMED DEFAULT — this is not a factory-verified value, and no
/// code path may present it as one.** The factory's voltage is not a
/// constant in its kernel — it is computed from user space (the OEM's
/// `encrypt` ioctl, file `0x2798D8`–`0x2798FC`) and its five presets are
/// GPIO request names, not millivolt values — so the factory's full-refresh
/// voltage is **`UNKNOWN`**
/// (`research/unknown-aspects-wave2/VCOM-ORDER.md` §5).
///
/// ⇒ **it used to be 4700 mV, and that was wrong.** 4700 mV is the value
/// the project's own notes used, and nobody had checked it against the
/// panel: the chip can hold it (the amplifier spans 10 – 5110 mV), so it
/// looked plausible — but it is **outside the range the panel can take**
/// ([`PANEL_VCOM_MV_MIN`]…[`PANEL_VCOM_MV_MAX`], −2.5 … −0.3 V), and the
/// rail is *negative*, so the old default would have put **−4.70 V** on the
/// glass's common back-plane. A **panel-driving** image now refuses it
/// outright (the guard below); the **probe** holds the rail at this
/// candidate so that the owner's meter reads a value the panel could take.
///
/// The **arithmetic** around it is the factory's own: the register code is
/// the voltage in units of 10 mV, so 1500 mV is the code 150 — VCOM1 `0x96`,
/// and VCOM2's bit 8 clear (the factory sets VCOM2's bit 6 on every program,
/// `texet_platform_rk29::vcom::VCOM2_UPDATE_BIT`).
pub const VCOM_MV_DEFAULT: u16 = 1500;

/// The build-time **VCOM voltage**, in millivolts — the measured one.
///
/// `option_env!` reads the environment **while this crate is compiled**, so
/// the voltage is a **constant in the image**: the build script hands the
/// kernel the measurement the owner took, and the kernel programs exactly
/// that — there is nothing to configure on the device and nothing to
/// forget.
///
/// `None` when the build was given no voltage. The image then keeps the
/// project's own **unconfirmed default** ([`VCOM_MV_DEFAULT`]) — which is
/// what the **probe** image needs: its whole job is to *measure* the
/// voltage.
pub const VCOM_MV_INPUT: Option<&str> = option_env!("TEXET_VCOM_MV");

/// The build-time **measurement** — what the voltage was, and where it came
/// from.
///
/// It is the provenance of [`VCOM_MV_INPUT`]: a date, a note, anything that
/// says where the number came from. A voltage **without** it is refused
/// while the crate is compiled: a number nobody can trace is not a
/// measurement.
const VCOM_MEASURED_INPUT: Option<&str> = non_empty(option_env!("TEXET_VCOM_MEASURED"));

/// An **empty** environment variable is **not** a value.
///
/// The build script exports a variable only when it has something to say, but
/// a shell that exports an empty string has still *set* it — and
/// `option_env!` sees a set variable, empty or not. Without this, an
/// exported-but-empty `TEXET_VCOM_MEASURED` would read as a measurement of
/// nothing, and the panel guard would accept it.
const fn non_empty(text: Option<&str>) -> Option<&str> {
    match text {
        Some(value) if !value.is_empty() => Some(value),
        _ => None,
    }
}

/// The voltage this image programs, in millivolts.
///
/// The **measured** voltage when the build was given one, the project's own
/// **unconfirmed default** ([`VCOM_MV_DEFAULT`]) when it was not.
///
/// A value the chip cannot hold is **refused while the crate is compiled**
/// (the parser below) — so a malformed voltage never reaches the silicon.
pub const VCOM_MV: u16 = match VCOM_MV_INPUT {
    None => VCOM_MV_DEFAULT,
    Some(raw) => parse_vcom_mv(raw),
};

/// The measurement this image was built with — `None` when the voltage is
/// the project's own **unconfirmed default**.
///
/// The console names it, so the voltage's own line says **which** number it
/// is and **where** that number came from.
pub const VCOM_MEASUREMENT: Option<&str> = match (VCOM_MV_INPUT, VCOM_MEASURED_INPUT) {
    (None, None) => None,
    (None, Some(_)) => panic!(
        "TEXET_VCOM_MEASURED is set but TEXET_VCOM_MV is not: a measurement without a voltage says nothing"
    ),
    // A voltage without a measurement is **not** a measurement — but it may
    // carry a **provenance** instead, which the panel guard below accepts.
    (Some(_), None) => None,
    (Some(_), Some(measurement)) => Some(measurement),
};

/// The build-time **provenance** — where a voltage that is **not** a
/// measurement of the rail came from.
///
/// A multimeter on the rail is the only *measurement* of VCOM this project
/// has ever had, and the owner cannot take one (2026-11-30 … 2026-12-02: the
/// meter does not read the voltage). But the **factory's own stack** can be
/// asked: on 2026-11-30 the chip's held "VCOM1" register read **0xAD**
/// through the factory's working I2C stack — code 173, **1730 mV** — the
/// voltage the factory itself programs on this board
/// ("research/device/uart/vcom-register-read-20261130.txt").
///
/// ⚠ **That is not a measurement of the rail**: it is the chip's own
/// register. It is nevertheless a **traceable** number, it is the number the
/// factory puts on **this** panel, and it sits inside the glass's own band
/// (300 – 2500 mV, E Ink's ED060 datasheet). ⇒ it may drive the glass,
/// **provided it says where it came from** — which is what this constant
/// carries, and why a voltage with neither a measurement nor a provenance is
/// refused.
///
/// "TEXET_VCOM_SOURCE" and "TEXET_VCOM_MEASURED" are **mutually
/// exclusive**: a number has one provenance, and printing a register read as
/// "measured" would be a lie the console would repeat.
const VCOM_SOURCE_INPUT: Option<&str> = non_empty(option_env!("TEXET_VCOM_SOURCE"));

/// The provenance this image was built with — "None" when the voltage is a
/// measurement, or the project's own unconfirmed default.
pub const VCOM_PROVENANCE: Option<&str> = match (VCOM_MEASURED_INPUT, VCOM_SOURCE_INPUT) {
    (Some(_), Some(_)) => panic!(
        "TEXET_VCOM_MEASURED and TEXET_VCOM_SOURCE are both set: a voltage has one provenance"
    ),
    (None, None) => None,
    (None, Some(source)) => Some(source),
    (Some(_), None) => None,
};

/// The TPS65185's VCOM amplifier: **10 – 5110 mV**.
///
/// The code is nine bits wide and the voltage in units of 10 mV, so the
/// part covers codes 1 – 511 (`texet_platform_rk29::vcom`).
///
/// ⚠ **This is the chip's range, not the panel's.** What the *glass* can take
/// is narrower ([`PANEL_VCOM_MV_MIN`]…[`PANEL_VCOM_MV_MAX`]), and a value that
/// is programmable is not thereby safe to put on the panel.
pub const VCOM_MV_MIN: u16 = 10;
/// See [`VCOM_MV_MIN`].
pub const VCOM_MV_MAX: u16 = 5110;

/// Parses the build-time voltage — and **refuses** what the chip cannot
/// hold.
///
/// This runs while the crate is **compiled** (its caller is a `const`), so
/// a malformed voltage is a **build error** and not a runtime surprise: a
/// value that is not a whole number of 10 mV steps, is zero, or is outside
/// the part's range never reaches the silicon, and it is never rounded.
///
/// The arithmetic is the factory's own: the register code is the voltage in
/// units of 10 mV, nine bits wide, so the part's amplifier covers
/// **10 – 5110 mV**.
const fn parse_vcom_mv(raw: &str) -> u16 {
    let mut rest = raw.as_bytes();
    if rest.is_empty() {
        panic!("TEXET_VCOM_MV is empty: it must hold the measured VCOM voltage in millivolts");
    }
    let mut millivolts: u32 = 0;
    while let Some((&byte, tail)) = rest.split_first() {
        if !byte.is_ascii_digit() {
            panic!("TEXET_VCOM_MV must be a whole number of millivolts — digits only");
        }
        millivolts = millivolts * 10 + (byte - b'0') as u32;
        if millivolts > VCOM_MV_MAX as u32 {
            panic!("TEXET_VCOM_MV is outside the TPS65185's VCOM range (10 – 5110 mV)");
        }
        rest = tail;
    }
    let millivolts = millivolts as u16;
    if millivolts == 0 {
        panic!("TEXET_VCOM_MV is zero: the TPS65185's VCOM amplifier spans 10 – 5110 mV");
    }
    if !millivolts.is_multiple_of(10) {
        panic!(
            "TEXET_VCOM_MV must be a whole number of 10 mV steps: the chip's code is the voltage in units of 10 mV"
        );
    }
    if millivolts < VCOM_MV_MIN || millivolts > VCOM_MV_MAX {
        panic!("TEXET_VCOM_MV is outside the TPS65185's VCOM range (10 – 5110 mV)");
    }
    millivolts
}

/// A **panel-driving** image may only be built with a **measured** voltage.
///
/// The probe (`vcom-probe`) **replaces** the panel drive: it brings the
/// rail up and holds it for a measurement, and the glass is never touched —
/// so it may carry the project's own unconfirmed default, which is exactly
/// what it measures. The panel drive does not: it puts the high-voltage
/// bias on the glass, and a wrong bias can damage a panel (the project's
/// own P1, `docs/flashing/IRREVERSIBLE-FAILURES.md`).
///
/// So the configuration that **drives the panel** fails **closed** unless
/// the build was given a measured voltage: an image that drives the glass
/// with an unconfirmed bias cannot be built at all.
/// `scripts/build-board-image.sh` (`BOARD_VARIANT=panel`) refuses the same
/// build before it starts; this is the same rule inside the kernel, so it
/// holds however the image is built.
#[cfg(all(feature = "panel-hw", not(feature = "vcom-probe")))]
const _: () = {
    if VCOM_MEASUREMENT.is_none() && VCOM_PROVENANCE.is_none() {
        panic!(
            "a panel-driving image needs a VCOM voltage that can be traced: build it with \
             TEXET_VCOM_MV and either TEXET_VCOM_MEASURED (a meter reading of the rail) \
             or TEXET_VCOM_SOURCE (where the number came from — e.g. the factory's own \
             held register) set (scripts/build-board-image.sh, BOARD_VARIANT=panel)"
        );
    }
};

/// A **panel-driving** image may only be built with a voltage the **panel**
/// can take — the second fail-closed rail, and the one that catches a
/// *measurement* of the wrong thing.
///
/// ⚠ **Why a measurement can be wrong.** The owner's meter reads the **rail**,
/// and the rail is the chip's output — a voltage the TPS65185 can produce
/// (up to 5110 mV), **not** a voltage the panel can take. E Ink's ED060
/// datasheet gives the panel's own range: **−2.5 … −0.3 V**, i.e. a
/// magnitude of **300 – 2500 mV** ([`PANEL_VCOM_MV_MIN`]…
/// [`PANEL_VCOM_MV_MAX`]). A number read off the rail can be outside that
/// band — and an image built with it would put a bias on the glass that the
/// datasheet does not allow, which is exactly the failure the first rail
/// cannot see (the number *is* measured, and it is measured honestly).
///
/// ⇒ the two rails are different questions: the first asks **"do we know
/// where this number came from?"**, the second asks **"may this glass take
/// it?"**. A number must pass both.
#[cfg(all(feature = "panel-hw", not(feature = "vcom-probe")))]
const _: () = {
    if VCOM_MV < PANEL_VCOM_MV_MIN || VCOM_MV > PANEL_VCOM_MV_MAX {
        panic!(
            "a panel-driving image needs a voltage the panel can take: E Ink's ED060 \
             datasheet states VCOM as −2.5 … −0.3 V (300 – 2500 mV in magnitude)"
        );
    }
};

/// The settle time between the rail's two power-off writes: **100 ms**.
///
/// The factory takes this from the board's global at `+0x90` (file
/// `0x1A4110`), which this board leaves at **zero** — so the factory waits
/// **0 ms** here — and its own fallback for an unset field is 100 ms (file
/// `0x1A411C`). This kernel uses the fallback: the wait is a settle time, and
/// a longer one is the safe side of it.
pub const POWER_OFF_SETTLE_MS: u32 = 100;

/// The factory's delay-loop calibration: **13** iterations per microsecond.
///
/// `VERIFIED` (the constant) — the public RK29 tree's `mach/cru.h:306`, and
/// the factory's own delays use it (`mov r3, #0x82` = 130 = 10 µs,
/// `movw r3, #0x514` = 1300 = 100 µs). `INFERRED` for this kernel: the
/// SoC's clock was never measured, so the real interval is around the
/// nominal one and not exactly it.
const LOOPS_PER_USEC: u32 = 13;

/// The factor the spin is multiplied by, to stay on the **long** side.
///
/// The SDK's calibration belongs to the factory's own loop body; this
/// kernel's loop is a bare [`core::hint::spin_loop`], which is cheaper. On
/// this SoC's estimated 1 GHz (`INFERRED`) a spin iteration is a couple of
/// cycles, so the SDK's 13 000 iterations per millisecond is roughly an order
/// of magnitude optimistic here. Multiplying by 16 puts the wait back on the
/// long side of the intended time.
///
/// The bias is deliberate: waiting **too long** costs a slower refresh,
/// waiting **too short** costs a rail that has not settled — and the rail's
/// own readiness is confirmed by the chip (the `INT_STATUS1` bit), not by
/// this delay.
const DELAY_SAFETY_FACTOR: u32 = 16;

/// The spin's iterations per millisecond.
const LOOPS_PER_MS: u32 = LOOPS_PER_USEC * 1000 * DELAY_SAFETY_FACTOR;

/// How many iterations the calibrated spin runs for a millisecond delay.
///
/// The delay itself is a plain spin ([`BoardDelay`]); this is its length, so
/// that the length can be checked without waiting for it.
pub const fn spin_iterations(ms: u32) -> u32 {
    ms.saturating_mul(LOOPS_PER_MS)
}

/// What can go wrong on the rail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VcomHwError {
    /// The I²C bus failed.
    Bus(I2cError),
    /// The rail asked for a pin that is not one of its own.
    Gpio(BusGpioError),
    /// A rail GPIO did not latch its output direction or data bit.
    GpioReadback(u8),
    /// The rail was not brought up first.
    NotReady,
    /// The VCOM-ready bit did not arrive within the poll budget.
    VcomTimeout,
    /// The controller's `"i2c"` clock is **not running**, and this build
    /// cannot start it.
    ///
    /// The gate that opens `i2c-1`'s clock **is** known — the CRU's
    /// `CLKGATE2_CON`, bit 12 (see [`open_i2c1_clock_gate`]) — so the
    /// **board** build opens it and never reports this. A build with **no
    /// CRU to write** (the host, the QEMU model) reports it instead of
    /// touching a controller whose clock is not running.
    I2cClockNotRunning,
    /// A mandatory held-VCOM dwell could not be verified against the counter.
    #[cfg(feature = "vcom-held")]
    HeldSettleUnverified,
    /// A held build tried to send a non-power transaction to the PMIC.
    #[cfg(feature = "vcom-held")]
    HeldWriteRefused,
}

/// The I²C bus, wrapped so that the rail's errors can say **what** failed.
///
/// The platform crate's [`texet_platform_rk29::vcom::Tps65185`] takes one
/// error type for all three of its seams — the bus, the GPIO and the delay —
/// so the bus is wrapped in a type whose error carries the bus's own error
/// alongside the GPIO's.
#[derive(Debug)]
pub struct RailI2c {
    controller: I2cController<MmioWindow>,
}

impl RailI2c {
    /// Wraps the controller at `base`.
    ///
    /// # Safety
    ///
    /// `base` must be the physical base of a **mapped** RK29 I²C controller's
    /// register block — on the TB-176FL, one of the four bases in
    /// [`texet_platform_rk29::i2c`] — and the controller's `"i2c"` clock must
    /// be running.
    #[allow(unsafe_code)]
    pub unsafe fn new(base: u32) -> Self {
        // SAFETY: the caller upholds the contract above.
        let controller = unsafe { I2cController::mmio(base) };
        RailI2c { controller }
    }

    /// Brings the controller up, the way the factory's probe does.
    ///
    /// `source_hz` is the rate of the `"i2c"` clock (a runtime value in the
    /// factory) and `target_hz` the wanted SCL rate — the board's own
    /// [`I2C_TARGET_HZ`].
    pub fn init(&mut self, source_hz: u32, target_hz: u32) -> Result<(), I2cError> {
        self.controller.init(source_hz, target_hz)
    }

    /// Asserts the controller's reset.
    ///
    /// The factory holds the reset for ~17 ms before it releases it — see
    /// [`I2C_RESET_SETTLE_MS`] — so the two halves are separate methods
    /// and the caller owns the wait.
    pub fn assert_reset(&mut self) {
        self.controller.assert_reset();
    }

    /// Releases the controller's reset.
    pub fn release_reset(&mut self) {
        self.controller.release_reset();
    }

    /// Programs the divider, masks the interrupts, clears the state and
    /// lets the controller run.
    pub fn start(&mut self, source_hz: u32, target_hz: u32) -> Result<(), I2cError> {
        self.controller.start(source_hz, target_hz)
    }

    /// The controller's own registers, for the failure report.
    ///
    /// A transaction that times out means two very different things, and the
    /// registers tell them apart: a controller whose clock is off does not
    /// even answer, while a controller that ran and was refused carries the
    /// NACK bit (`E-278`).
    pub fn snapshot(&mut self) -> I2cSnapshot {
        self.controller.snapshot()
    }
}

/// Held reads select one register with a one-byte pointer. Only ENABLE may
/// carry data, including on the error and shutdown paths.
#[cfg(feature = "vcom-held")]
fn held_write_allowed(addr: u8, bytes: &[u8]) -> bool {
    addr == vcom::TPS65185_I2C_ADDR
        && matches!(
            bytes,
            [_] | [vcom::REG_ENABLE, 0 | 0x20 | 0xAF | 0x6F | 0x4F]
        )
}

impl I2cHal for RailI2c {
    type Error = VcomHwError;

    fn write(&mut self, addr: u8, bytes: &[u8]) -> Result<(), Self::Error> {
        #[cfg(feature = "vcom-held")]
        if !held_write_allowed(addr, bytes) {
            return Err(VcomHwError::HeldWriteRefused);
        }
        self.controller.write(addr, bytes).map_err(VcomHwError::Bus)
    }

    fn read(&mut self, addr: u8, buf: &mut [u8]) -> Result<(), Self::Error> {
        self.controller.read(addr, buf).map_err(VcomHwError::Bus)
    }

    /// The **repeated START** the register read needs: the register number
    /// goes out, the byte comes back, and there is no STOP in between.
    ///
    /// The trait's default implementation would split this into two
    /// transactions — so it is forwarded, not defaulted.
    fn transfer(
        &mut self,
        addr: u8,
        writes: &[&[u8]],
        reads: &mut [u8],
    ) -> Result<(), Self::Error> {
        // A combined transfer may only select one register, never append data.
        #[cfg(feature = "vcom-held")]
        if addr != vcom::TPS65185_I2C_ADDR || !matches!(writes, [[_]]) || reads.len() != 1 {
            return Err(VcomHwError::HeldWriteRefused);
        }
        self.controller
            .transfer(addr, writes, reads)
            .map_err(VcomHwError::Bus)
    }
}

/// The rail's two pins, on **port 6**, through a window of their own.
///
/// The rail cannot borrow the panel's register bus: it has to be up
/// **before** the panel's power lines and down **after** them, so it outlives
/// every step in between — and a borrow of the panel's bus would keep the
/// panel's own bring-up from running at all.
///
/// The window is port 6's own block: physical `0x2003_E000`, 8 KiB
/// ([`texet_platform_rk29::bringup::Block::Gpio6`]). The direction register is
/// written **before** the data register, which is the factory's own order
/// (file `0x394A0`).
#[derive(Debug)]
pub struct RailGpio {
    window: MmioWindow,
}

impl RailGpio {
    /// Opens the window over GPIO port 6.
    ///
    /// # Safety
    ///
    /// GPIO port 6 must be mapped in this firmware's address space (this
    /// kernel runs without an MMU, so the address to use is the **physical**
    /// one) and nothing else may drive the rail's two pins at the same time.
    #[allow(unsafe_code)]
    pub unsafe fn new() -> Self {
        // SAFETY: the caller upholds the mapping precondition above; the
        // base and the size are the factory's own physical iomap entry.
        let window = unsafe {
            MmioWindow::with_size(bringup::Block::Gpio6.base(), bringup::Block::Gpio6.size())
        };
        RailGpio { window }
    }
}

struct Port6<'a>(&'a MmioWindow);

impl bringup::Bus for Port6<'_> {
    fn read32(&mut self, block: bringup::Block, offset: u16) -> u32 {
        debug_assert_eq!(block, bringup::Block::Gpio6);
        self.0.read32(offset)
    }

    fn write32(&mut self, block: bringup::Block, offset: u16, value: u32) {
        debug_assert_eq!(block, bringup::Block::Gpio6);
        self.0.write32(offset, value);
    }
}

pub(crate) fn output_matches(
    bus: &mut impl bringup::Bus,
    pin: bringup::GpioPin,
    level: bool,
) -> bool {
    let mask = 1 << pin.pin;
    bus.read32(pin.block, bringup::GPIO_DDR_OFFSET) & mask != 0
        && (bus.read32(pin.block, bringup::GPIO_DR_OFFSET) & mask != 0) == level
}

fn drive_rail_pin(bus: &mut impl bringup::Bus, number: u8, level: bool) -> Result<(), VcomHwError> {
    let pin = vcom::rail_pin(number).ok_or(VcomHwError::Gpio(BusGpioError::UnknownPin(number)))?;
    bringup::Op::DriveGpio { pin, level }.apply(bus);
    output_matches(bus, pin, level)
        .then_some(())
        .ok_or(VcomHwError::GpioReadback(number))
}

impl Gpio for RailGpio {
    type Error = VcomHwError;

    fn set_output(&mut self, pin: u8, level: bool) -> Result<(), Self::Error> {
        drive_rail_pin(&mut Port6(&self.window), pin, level)
    }
}

/// The millisecond delay the rail's own sequences need.
///
/// The delay goes through the kernel's **own clock** ([`crate::clock`]) — the
/// time base that is measured on the board against the console's bit rate.
///
/// What it replaces, and why it had to be replaced: the delay used to be a
/// **calibrated spin** at the factory's own `LOOPS_PER_USEC 13` — a constant
/// that belongs to the factory's loop body, on a CPU clock nobody ever
/// measured. On this board a nominal **40 ms** pause took **8.3 s**: the
/// delay was ~208× too long (`E-292`). Nothing in the rail's correctness
/// rests on the duration alone — the chip's `INT_STATUS1` bit is what says
/// the VCOM settled — but a delay that is 208× too long is a delay the
/// simulator cannot reason about, and it ate the boot.
///
/// With **no clock installed** (the host build, or a board whose bring-up
/// failed) the call falls back to the same nominal spin, and the milestone
/// says so: `clock=down`.
#[derive(Debug, Default)]
pub struct BoardDelay;

impl Delay for BoardDelay {
    type Error = VcomHwError;

    fn sleep_ms(&mut self, ms: u32) -> Result<(), Self::Error> {
        // In held mode even the PMIC's internal wake and shutdown delays
        // must be verified, not just the two waits around panel power-up.
        #[cfg(feature = "vcom-held")]
        if !crate::clock::self_check(u64::from(ms))
            .is_some_and(|check| check.elapsed_ns >= check.requested_ns)
        {
            return Err(VcomHwError::HeldSettleUnverified);
        }
        #[cfg(not(feature = "vcom-held"))]
        crate::clock::sleep_ms(ms as u64);
        Ok(())
    }
}

/// Opens the CRU gate of `i2c-1` — the controller's `"i2c"` clock.
///
/// The gate is **active low**: the factory's `gate_mode` (file `0x34930`)
/// *clears* the bit to enable a clock (`bic`, file `0x34974`) and sets it
/// to disable one (`orr`, file `0x34978`) — the same polarity `E-241`
/// records for `hclk_ebook`. So opening `i2c-1`'s gate is a
/// **read-modify-write** that *clears* bit 12 of `CLKGATE2_CON` and leaves
/// every other gate in that register alone: the register holds every gate
/// the tree's clock-gate enum puts at ids 64…95 (`I2C1`…`I2C3`, `GPIO1`…
/// `GPIO6`, `UART1`, `SPI1`, `WDT`, `SARADC`, `PWM`, …), and a literal
/// write would close all of them.
///
/// The interrupts are masked around the write, the way the factory masks
/// them (`cpsid i`, file `0x34954`).
///
/// `VERIFIED` — the register (CRU + `0x64`), the bit (12) and the polarity
/// are all read out of the recovered factory kernel
/// (`research/unknown-aspects-wave2/VCOM-VOLTAGE-AND-I2C-CLOCK.md` §5,
/// claims 6, 10, 11 and 12, and §6.3).
pub fn open_i2c1_clock_gate(bus: &mut impl bringup::Bus) {
    mask_interrupts();
    let value = bus.read32(bringup::Block::Cru, i2c::CRU_CLKGATE2_OFFSET);
    bus.write32(
        bringup::Block::Cru,
        i2c::CRU_CLKGATE2_OFFSET,
        value & !i2c::I2C1_CLOCK_GATE_BIT,
    );
}

/// Masks the IRQ around a register write, the way the factory does.
///
/// The factory masks it before its own gate write (`cpsid i`, file
/// `0x34954`) and restores `CPSR` afterwards (files `0x3499C`/`0x349A8`).
/// This kernel never enables the IRQ — no interrupt controller is wired up
/// yet, and nothing in it turns the IRQ on — so there is no state to
/// restore: the mask is left in place, which is where the kernel already
/// is.
fn mask_interrupts() {
    #[cfg(target_arch = "arm")]
    // SAFETY: `cpsid` only changes the interrupt-enable bit of the current
    // mode's control register; it touches no memory and cannot fault.
    unsafe {
        core::arch::asm!("cpsid i", options(nostack, preserves_flags));
    }
    #[cfg(not(target_arch = "arm"))]
    {
        // The host has no IRQ to mask; the tests only look at the register
        // writes.
    }
}

/// Whether `i2c-1`'s clock gate is **open**.
///
/// The gate is **active low**, so an open gate is a **clear** bit 12 of
/// `CLKGATE2_CON`. The driver reads it back after opening it: a gate that
/// did not open is a failure the controller's answers cannot be trusted
/// through.
pub fn i2c1_clock_gate_is_open(bus: &mut impl bringup::Bus) -> bool {
    bus.read32(bringup::Block::Cru, i2c::CRU_CLKGATE2_OFFSET) & i2c::I2C1_CLOCK_GATE_BIT == 0
}

/// The function value that selects **I²C1** on a pad.
///
/// `VERIFIED` — the factory's own `rk29_i2c1_io_init` (kernel file `0x40518`)
/// calls its mux setter with the value **1** for both of the I²C1 pads, and
/// the public tree's `iomux.h` spells the same alternatives out
/// (`GPIO1L_I2C1_SDA 1`, `GPIO1L_I2C1_SCL 1`).
pub const I2C1_FUNCTION: u32 = 1;

/// The two pads the factory muxes for `i2c-1`: **SDA on GPIO1_A6**, **SCL on
/// GPIO1_A7**.
///
/// `VERIFIED` — the factory's `rk29_i2c1_io_init` (kernel file `0x40518`)
/// passes the names `gpio1a7_i2c1scl_name` and `gpio1a6_i2c1sda_name` to the
/// mux setter, in that order, with the function value 1
/// (`research/unknown-aspects-wave2/PIN-MUX.md` §4).
pub const I2C1_SDA_PIN: u8 = 6;
pub const I2C1_SCL_PIN: u8 = 7;

/// What the I²C1 pads were, and what they became.
///
/// The mux is a **write**, so the project's own rule is that it may only be
/// done with a **verified** value — and it is: the factory's own
/// `rk29_i2c1_io_init` selects function 1 on exactly these two pads
/// (`E-278`). The "before" values are kept because they say something the
/// "after" values cannot: whether the **loader** had already muxed them, or
/// whether this kernel is the first thing to touch them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PadState {
    /// SDA's function before the mux.
    pub sda_before: u32,
    /// SCL's function before the mux.
    pub scl_before: u32,
    /// SDA's function after the mux.
    pub sda_after: u32,
    /// SCL's function after the mux.
    pub scl_after: u32,
}

/// Muxes the I²C1 pads, the way the factory's board init does.
///
/// The factory muxes `gpio1a7_i2c1scl` and `gpio1a6_i2c1sda` to function
/// **1** in its own `rk29_i2c1_io_init` (kernel file `0x40518`), and it does
/// it **before** its I²C driver probes the bus. This kernel does no clock
/// init and no pad muxing of its own, so without this the pads stay GPIOs,
/// the controller drives nothing that is connected to the chip, and the
/// first transaction times out (`E-278`).
///
/// Returns what the pads were and what they became — the "before" says
/// whether the loader had already muxed them.
pub fn mux_i2c1_pads(grf: &mut impl iomux::GrfBus) -> PadState {
    let sda_before = iomux::read_function(grf, 1, I2C1_SDA_PIN).unwrap_or(u32::MAX);
    let scl_before = iomux::read_function(grf, 1, I2C1_SCL_PIN).unwrap_or(u32::MAX);
    // The factory's order: SCL first, then SDA (`rk29_i2c1_io_init`).
    iomux::set_function(grf, 1, I2C1_SCL_PIN, I2C1_FUNCTION);
    iomux::set_function(grf, 1, I2C1_SDA_PIN, I2C1_FUNCTION);
    let sda_after = iomux::read_function(grf, 1, I2C1_SDA_PIN).unwrap_or(u32::MAX);
    let scl_after = iomux::read_function(grf, 1, I2C1_SCL_PIN).unwrap_or(u32::MAX);
    PadState {
        sda_before,
        scl_before,
        sda_after,
        scl_after,
    }
}

/// The rail, plus what the **probe** needs from it.
///
/// The platform's [`VcomRail`] is the seam the drive path uses: the rail up,
/// the VCOM programmed, the rail down. The probe additionally needs to
/// **read the chip back** — that is what proves the I²C path end to end —
/// so this is the seam the probe uses.
pub trait ProbeRail: VcomRail {
    /// The chip id the rail's own probe read, if the rail was probed.
    fn chip_id(&self) -> Option<u8>;

    /// Reads the chip's **VCOM1** and **VCOM2** back, in that order.
    fn read_vcom_registers(&mut self) -> Result<(u8, u8), Self::Error>;

    /// What the bus looked like when it failed.
    ///
    /// The probe's failure report carries it: a transaction that times out
    /// means two very different things — the controller's clock is off (its
    /// registers do not answer) or the controller ran and the **slave
    /// refused** (the NACK bit is set). The pads' functions say a third
    /// thing: whether they were ever muxed to I²C1 at all.
    fn bus_report(&mut self) -> Option<BusReport> {
        None
    }

    /// Waits `ms` milliseconds between two steps of the sequence.
    ///
    /// The default does nothing: the host and the QEMU model have no clock to
    /// spend and no chip to wait for. The board waits.
    fn settle_ms(&mut self, ms: u32) {
        let _ = ms;
    }

    /// The two I²C1 pad levels **as the pads read them right now** —
    /// `true` is high — or `None` when the rail cannot see them.
    ///
    /// The failure report only brackets the whole probe, so it cannot say
    /// *when* a line fell. This is asked at named moments instead, which is
    /// what Board32 showed is needed: the bus read high at 18 s and the
    /// first transaction failed at 87 s, and nothing in between touched I²C1
    /// (`E-392`).
    fn pad_levels(&mut self) -> Option<(bool, bool)> {
        None
    }

    /// Waits a little, between two lines of the failure report.
    ///
    /// The console's adapter **drops the tail of a long burst**: the sixth
    /// image's report came out with 100 bytes missing out of it, and the
    /// two numbers that said what had happened — the controller's status
    /// and its event flags — were among the lost ones (`E-279`).
    ///
    /// So the report prints **one short line at a time** and pauses
    /// between them: each line is then a burst of its own, and a burst
    /// that is lost costs one line, not the whole report.
    ///
    /// The default does nothing — a rail that has no clock to spend on a
    /// pause (the host, the QEMU model) does not need one.
    fn pace(&mut self) {}

    /// Programs the VCOM and returns **what the chip said while it waited** —
    /// the measurement `E-401` asks for.
    ///
    /// `None` when the rail cannot watch (the host, the QEMU model): the
    /// caller then uses [`VcomRail::program_vcom`], the strict form. The
    /// distinction matters because the strict form can only say "timeout"
    /// when the readiness bit never comes, and the watched one prints the
    /// registers that would tell us why.
    fn watch_vcom_program(&mut self, _level: i32) -> Option<Result<VcomWatch, Self::Error>> {
        None
    }

    /// The bus's **speed ladder**: the rates the chip may be asked at, in
    /// order.
    ///
    /// The chip answers at **one** speed, and a wrong guess must not cost
    /// the owner a visit: the rail's voltage is the one number the simulator
    /// cannot do without, and the only way to get it is the chip answering
    /// (`E-261`). So the probe walks a short ladder instead of betting the
    /// visit on one rate.
    ///
    /// The empty list means **one speed only** — the default, and what a
    /// rail that cannot change its speed (the host, the QEMU model) says.
    fn speed_ladder(&self) -> &'static [u32] {
        &[]
    }

    /// Asks the chip again, at another speed.
    ///
    /// Returns whether the chip **answered**. The answer is the whole point:
    /// a chip that answers at some speed is a chip that is there, and the
    /// probe carries on at that speed instead of reporting a failure.
    ///
    /// The default says no — a rail with no bus of its own cannot be asked
    /// at another speed.
    fn ask_at_speed(&mut self, _target_hz: u32) -> Result<(), &'static str> {
        Err("not-tried")
    }
}

/// The bus's **speed ladder**: the rates the probe may try, in order.
///
/// The first entry is the board's own target — the **standard-mode** rate
/// ([`I2C_TARGET_HZ`], 100 kHz), the one the chip is specified for. The
/// second is the **factory's own request**: 400 kHz, the rate the board's
/// platform data asks of every controller (`E-255`). The last two bracket
/// them, so a chip that answers somewhere else on the ladder is still found.
///
/// ⇒ **the rates are targets, not promises.** The divider is the factory's
/// own search, and it *undershoots*: at the board's measured source
/// (74 856 240 Hz, `E-322`) these four targets come out as 93 570,
/// 374 281, 187 140 and 46 785 Hz — and the console prints the rate the
/// bus actually ran at, never the one that was asked for.
pub const SCL_LADDER_HZ: [u32; 4] = [I2C_TARGET_HZ, 400_000, 200_000, 50_000];

/// The board's **power state** — what has to be true before the chip is
/// addressed.
///
/// The factory's own boot log is the proof of the order: the panel's power
/// line goes low at **0.563 s**, the EBC's bus mux is set at **0.895 s**, and
/// the chip answers at **1.105 s**. A probe that asks the chip for its id
/// without that state is asking a chip that is not in the state the factory's
/// chip was in — and a chip whose supply is not up does **not** answer: the
/// controller starts the address phase, the clock never rises, the phase
/// never ends (`status` = busy, **no** events, **no** NACK) and the driver
/// times out. That is exactly what the probe reported (`st=0x01`, `ev=0x00`,
/// `Bus(Timeout)`) — the failure this trait's step fixes (`E-309`).
///
/// # Why it is a **step** and not a side effect
///
/// The state used to be applied while the rail was being *built*, which made
/// it invisible to every test: nothing could say "the chip was asked before
/// the board was in the state the factory's chip was in", because the two
/// lived in different places and only one of them was reachable from the
/// host. As a **step of the sequence** the order is a fact the host checks —
/// the same rule the rail's own order follows (`drive_with_rail`).
///
/// The state is the **power** state and nothing more: no EBC register is
/// written, no waveform is staged, the glass is not touched.
pub trait BoardState {
    /// Puts the board into the state the factory's chip was in.
    fn establish(&mut self);
}

/// The board's **power state**, as the kernel applies it.
///
/// The factory's own boot state ([`bringup::boot_state_ops`]): the panel's
/// power line, the CABC enable and the EBC's bus mux — the three writes the
/// factory's board init made before the chip answered.
#[derive(Debug, Default, Clone, Copy)]
pub struct BoardPower;

impl BoardState for BoardPower {
    fn establish(&mut self) {
        // SAFETY: the board build — the GRF and the two GPIO banks are mapped
        // in this firmware's address space (this kernel runs without an MMU),
        // and the three writes touch nothing but those registers.
        let mut bus = unsafe { backend::MmioBus::new() };
        establish_on(&mut bus);
    }
}

fn establish_on(bus: &mut impl bringup::Bus) {
    for op in bringup::boot_state_ops() {
        op.apply(bus);
    }
}

/// How long the failure report pauses between its lines.
///
/// The console's adapter drops the tail of a long burst — the sixth
/// image's report lost 100 bytes of itself (`E-279`). The pause lets the
/// adapter's buffer drain before the next line goes out. At 115 200 baud
/// a line of thirty bytes takes 2.6 ms to go out, so this is an order of
/// magnitude more than a line needs.
pub const REPORT_PACE_MS: u32 = 40;

/// What the bus looked like when the probe failed.
///
/// This is the difference between *"the controller is not running"* and
/// *"the controller ran and the chip refused"*, and the difference between
/// *"the pads were never muxed"* and *"they were"*. Without it a failure is
/// only a word (`E-278`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BusReport {
    /// The pads' functions — before the mux and after it.
    pub pads: PadState,
    /// The controller's own registers.
    pub registers: I2cSnapshot,
    /// The rail's own pins and the pads' pull state — see [`PinState`].
    pub pins: Option<PinState>,
    /// The rate of the controller's `"i2c"` clock — the **source** the
    /// divider was computed from.
    ///
    /// The report names it, because the speed the bus ran at is this number
    /// divided by the divider's own arithmetic — and because a source that
    /// nobody measured must be labelled as the nominal.
    pub source_hz: u32,
    /// Whether that source is a **measurement** or the nominal.
    ///
    /// `true` when the kernel's own clock measurement gave it (`E-322`).
    pub source_measured: bool,
}

/// The rail's own pins, and the pads' pull state, read at the moment the
/// probe failed.
///
/// The **enable line** is the point of this: the rail's two pins are on
/// port 6, and the question a failed probe has to answer first is whether
/// the line was actually driven at all. The factory's probe takes the
/// enable line **low** before it brings it high (`E-291`), and a kernel
/// that skips that step leaves the chip uninitialised — so the data
/// register's bit 25 (GPIO 217) and the direction register's bit 25 say
/// whether this kernel did it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PinState {
    /// Port 6's **data** register — the level each pin drives.
    pub dr: u32,
    /// Port 6's **direction** register — which pins are outputs.
    pub ddr: u32,
    /// The GRF's `GPIO1L_CON` — the pads' function register, read raw.
    pub mux: u32,
    /// The GRF's `GPIO1_PULL` — the pads' pull register, read raw.
    ///
    /// The factory does not write it for these pads (`E-291`), so this is
    /// whatever the hardware reset left in it — the same value the
    /// factory's own I²C ran with.
    pub pull: u32,
    /// The GRF's `GPIO1_PULL` **before** this kernel set the pull-up.
    pub pull_before: u32,
    /// Port 1's `EXT_PORT` — the pads' **live** levels (bit 6 = SDA,
    /// bit 7 = SCL).
    pub ext: u32,
    /// Port 1's `EXT_PORT` **before** this kernel set the pull-up.
    pub ext_before: u32,
}

/// How long the probe holds the rail up: **30 seconds**, nominally.
///
/// `INFERRED` — the kernel has **no tick source** (`Milestone::TimerReady`
/// is still *pending*), so the hold is the same **calibrated spin** the
/// rail's own delays use ([`BoardDelay`]): the *nominal* duration is 30 s,
/// but the real one is only **around** it. This SoC's clock was never
/// measured, and the spin's own calibration is a worked estimate (the SDK's
/// 13 iterations per microsecond, times the safety factor 16). The window
/// is therefore "roughly 30 seconds", **not** exactly 30 — which is why the
/// probe says so on the console.
pub const PROBE_HOLD_MS: u32 = 30_000;

/// How long one step of the probe's countdown is: **5 seconds**.
///
/// The steps exist so that the console keeps saying something while the rail
/// is up: the owner watches a multimeter, and a silent console looks like a
/// hang.
pub const PROBE_HOLD_STEP_MS: u32 = 5_000;

/// The console command that asks the kernel to **hold the rail up**.
///
/// The probe's window is 30 seconds, which is enough for a meter that is
/// already on the pads and not enough for one that is not. The hold has no
/// window: the rail stays up until the owner says `vcom release`.
pub const VCOM_HOLD_COMMAND: &[u8] = b"vcom hold";

/// The console command that takes the rail back down.
pub const VCOM_RELEASE_COMMAND: &[u8] = b"vcom release";

/// How long the hold waits between two looks at the console.
///
/// The hold's job is to **wait for a person**, so the tick is short: the
/// release is seen within one tick. The tick is the same calibrated spin as
/// every other delay in this kernel, so its real length is only *around* the
/// nominal one (see [`BoardDelay`]).
pub const VCOM_HOLD_TICK_MS: u32 = 10;

/// How many ticks pass between two heartbeats.
///
/// The heartbeat is what tells the owner the console is still alive and the
/// rail is still up — a silent console looks like a hang.
pub const VCOM_HOLD_HEARTBEAT_TICKS: u32 = 300;

/// The **VCOM probe**: the rail up, the VCOM programmed and **read back**,
/// the rail held up for a measurement window, the rail down.
///
/// The **panel is never touched** — this function does not know the panel
/// exists. It is the measurement mode for a voltage that is still
/// `UNKNOWN`: the rail is live, the pad can be probed with a meter, and
/// nothing is excited.
///
/// # The sequence
///
/// 1. the **rail up** — the factory's own order (`ENABLE 0x20` → `ENABLE
///    0xAF`), which also probes the chip and reads its id;
/// 2. the **VCOM code** — the voltage this image was built with
///    ([`VCOM_MV`]): the **measured** one when the build was given a
///    measurement, the project's own **unconfirmed** default otherwise;
/// 3. the **read-back** — the chip's own VCOM1 and VCOM2, which is what
///    proves the I²C path end to end;
/// 4. the **measurement window** — the rail held up, with a countdown;
/// 5. the **rail down** — the factory's order (`ENABLE 0x6F` → `0x4F`).
///
/// # Failing closed
///
/// Any failure of the bus — the rail did not come up, the chip did not
/// acknowledge, the read-back failed — **brings the rail back down** and
/// reports the error: the probe never leaves the rail up after a failure.
///
/// A code the chip does **not** hold is not a failure but a loud warning:
/// the measurement is still worth taking, and the printed line says which
/// code the chip really holds. Such a chip is **not** at the voltage this
/// image was built with, so no measurement is claimed for it.
pub fn vcom_probe<R, S, D, W>(
    rail: &mut R,
    state: &mut S,
    delay: &mut D,
    out: &mut W,
    vcom_mv: u16,
) -> Result<(), R::Error>
where
    R: ProbeRail,
    S: BoardState,
    R::Error: core::fmt::Debug,
    D: Delay<Error = R::Error>,
    W: core::fmt::Write,
{
    // 1-4. The rail up, the code, the read-back and the measurement line —
    // the head that the probe and the hold share. The board's power state
    // goes first: it is a step of the sequence, not a side effect of
    // building the rail (`E-309`).
    let _ = rail_up(rail, state, out, vcom_mv, "vcom-probe: ")?;

    // 5. The measurement window. The code is in units of 10 mV (the
    //    factory's own arithmetic), and the line above says whether the
    //    voltage is a **measured** one or the project's own unconfirmed
    //    default. A chip that holds another code is **not** at the voltage
    //    this image was built with — the write did not take — so no
    //    measurement is claimed for it.
    let _ = writeln!(
        out,
        "vcom-probe: holding the rail up ~{} s (a calibrated spin: the window is approximate — INFERRED)",
        PROBE_HOLD_MS / 1000
    );
    let mut left = PROBE_HOLD_MS;
    while left > 0 {
        let _ = writeln!(out, "vcom-probe: ... ~{} s left", left / 1000);
        if let Err(error) = delay.sleep_ms(PROBE_HOLD_STEP_MS) {
            let _ = writeln!(out, "vcom-probe: FAILED: the hold failed: {error:?}");
            bring_rail_down(rail, out);
            return Err(error);
        }
        left = left.saturating_sub(PROBE_HOLD_STEP_MS);
    }

    // 6. The rail down — the factory's order.
    if let Err(error) = rail.power_off() {
        let _ = writeln!(
            out,
            "vcom-probe: FAILED: the rail did not go down: {error:?}"
        );
        return Err(error);
    }
    let _ = writeln!(out, "vcom-probe: rail down");
    Ok(())
}

/// Brings the rail up, programs the VCOM, reads it back, and says so.
///
/// The shared head of [`vcom_probe`] and [`vcom_hold`]: the two commands do
/// exactly this, and only the **window** differs — the probe's is 30
/// seconds, the hold's is until the owner says stop.
///
/// `prefix` is the word the lines start with (`vcom-probe: ` or `vcom: `),
/// so the two commands read alike and never share a line.
///
/// The measurement line is written **here**, in one place, on purpose: it
/// is the line that says which voltage the rail carries and whether that
/// voltage is a **measurement** or the project's own default — and it must
/// not exist twice, because two copies are two chances to disagree.
fn rail_up<R, S, W>(
    rail: &mut R,
    state: &mut S,
    out: &mut W,
    vcom_mv: u16,
    prefix: &str,
) -> Result<u16, R::Error>
where
    R: ProbeRail,
    S: BoardState,
    R::Error: core::fmt::Debug,
    W: core::fmt::Write,
{
    // 0. The board's **power state** — before the rail, before the chip.
    //
    // The chip is addressed in `power_on()` below, and a chip that is not in
    // the state the factory's chip was in does not answer (`E-309`). The
    // state is a **step** of this sequence so that the order is checked on
    // the host and cannot drift from the code that runs on the board.
    state.establish();

    // **When does a line fall?** Board32 read the bus high at 18 s and the
    // first transaction failed at 87 s, so the fall happened somewhere the
    // failure report (which brackets the whole probe) cannot show. The pads
    // are therefore read at two named moments: after the board state is
    // established, and after the ladder has tried its rates.
    if let Some((sda, scl)) = rail.pad_levels() {
        let _ = writeln!(
            out,
            "{prefix}pads after state sda={} scl={}",
            u8::from(sda),
            u8::from(scl)
        );
        rail.pace();
    }

    // The **power edge**, applied once and sampled straight after it, before
    // the chip is ever addressed. That is the interval `E-393` could not see:
    // the line was high after the board state and low after the ladder, and
    // this says whether the edge itself takes it down.
    if let Err(error) = rail.power_edge() {
        let _ = writeln!(out, "{prefix}FAILED: the rail power edge: {error:?}");
        return Err(error);
    }
    if let Some((sda, scl)) = rail.pad_levels() {
        let _ = writeln!(
            out,
            "{prefix}pads after edge sda={} scl={}",
            u8::from(sda),
            u8::from(scl)
        );
        rail.pace();
    }

    // **The factory's own gap, held open.** Its panel power line comes up at
    // 0.563 s and the chip is first read at 1.105 s — about 540 ms — while
    // this probe used to wait 50 ms. If the chip answers once that gap is
    // held, the edge was simply too fresh (`E-394`).
    rail.settle_ms(EDGE_SETTLE_MS);

    // 1. The chip's **first question** — at the board's target speed, and, if
    //    the chip does not answer there, at the other rates of the ladder.
    //
    //    The chip answers at **one** speed, and the rail's voltage is the one
    //    number the simulator cannot do without (`E-261`): so a wrong guess
    //    about the bus's speed must not cost the owner a visit. The ladder
    //    is short (four rates), and the rate the bus **actually** ran at is
    //    what the console prints — the factory's own divider search
    //    undershoots the target (`E-322`).
    let mut answered = false;
    for &target in rail.speed_ladder() {
        let outcome = rail.ask_at_speed(target);
        if outcome.is_ok() {
            answered = true;
            break;
        }
        // **Why**, not just that: `bus-busy` says no phase was ever started,
        // `timeout` says one started and the clock never rose (`E-395`).
        let _ = writeln!(
            out,
            "{prefix}no answer at {} Hz ({})",
            ladder_rate(rail, target),
            outcome.err().unwrap_or("unknown")
        );
        rail.pace();
    }
    if answered {
        let _ = writeln!(out, "{prefix}the chip answered");
        rail.pace();
    } else if !rail.speed_ladder().is_empty() {
        let _ = writeln!(out, "{prefix}no answer at any speed");
        rail.pace();
    }

    // The second named moment: after every rate has been tried, and
    // **before** the rail is powered — the interval the failure report
    // brackets away.
    if let Some((sda, scl)) = rail.pad_levels() {
        let _ = writeln!(
            out,
            "{prefix}pads after tries sda={} scl={}",
            u8::from(sda),
            u8::from(scl)
        );
        rail.pace();
    }

    // 2. The rail up — the factory's own order. This also probes the chip,
    //    so the chip id is known only after it.
    if let Err(error) = rail.power_on() {
        let _ = writeln!(out, "{prefix}FAILED: the rail did not come up: {error:?}");
        // The bus's own state: the pads' functions and the controller's
        // registers. A timeout here means either "the controller's clock is
        // off" or "the controller ran and the chip refused" — and these
        // numbers say which (`E-278`).
        report_bus(rail, out);
        bring_rail_down(rail, out);
        return Err(error);
    }
    let _ = writeln!(out, "{prefix}rail up (ENABLE 0x20 → 0xAF)");
    if let Some(id) = rail.chip_id() {
        let _ = writeln!(out, "{prefix}chip id=0x{id:02X}");
    }
    // The bus's own two lines — **the speed the bus answered at**, and the
    // source it was computed from. On the success path they are the answer
    // to "did the chip really answer, or did something else move the
    // registers": the chip's id came back **over this bus, at this speed**.
    report_bus_clock(rail, out);

    // 3. **What the chip held BEFORE this kernel wrote anything.**
    //
    // The TPS65185 keeps its registers across a power cycle of the SoC — it
    // sits on the battery's rail — so what is in the VCOM registers now is
    // either the **factory's** last programmed voltage or the chip's own
    // reset default. The factory programs it in exactly one place, from the
    // OEM's user-space ioctl (`E-264`), so a non-zero code here means
    // somebody programmed this unit.
    //
    // ⚠ **It is not a measurement of the rail.** The register says what the
    // chip was *told*, not what it puts out — the meter still decides
    // (`E-252`). It is the closest thing to the factory's voltage that can
    // be read without a meter, and it is printed as what it is.
    let before = match rail.read_vcom_registers() {
        Ok((vcom1, vcom2)) => {
            let code = (u16::from(vcom2 & 0x01) << 8) | u16::from(vcom1);
            let _ = writeln!(
                out,
                "{prefix}chip held code={code} ({} mV) before this kernel wrote anything",
                code * 10
            );
            Some(code)
        }
        Err(error) => {
            let _ = writeln!(
                out,
                "{prefix}the chip's own VCOM registers did not answer: {error:?}"
            );
            None
        }
    };

    // 4. The VCOM code — and **what is already there wins**, when the panel
    //    could take it.
    //
    //    The chip's held code is the last voltage this unit was **told** to
    //    use: the factory programmed it once, at the plant. If that code is
    //    inside the panel's own range ([`PANEL_VCOM_MV_MIN`]…
    //    [`PANEL_VCOM_MV_MAX`]), then it is the **lot's** voltage — the one
    //    value this panel was built for — and overwriting it with the
    //    project's candidate would throw away the best answer the hardware
    //    has. So the probe **keeps** it, and the owner's meter then reads the
    //    rail *at the factory's own setting*.
    //
    //    A code outside that range is not a lot's voltage: it is the chip's
    //    reset default (0) or a leftover of an earlier run of this project's
    //    own image (the old 4700 mV candidate) — either way the project's own
    //    candidate is programmed instead, and the console says so.
    let effective_mv = match before {
        Some(code) if (code * 10) >= PANEL_VCOM_MV_MIN && (code * 10) <= PANEL_VCOM_MV_MAX => {
            let _ = writeln!(
                out,
                "{prefix}keeping the chip's own code {code} ({} mV) — it is inside the panel's \
                 range (−2.5 … −0.3 V), so it is the voltage this unit was told to use",
                code * 10
            );
            code * 10
        }
        _ => vcom_mv,
    };
    // 4b. **What the chip says while it waits** (`E-401`).
    //
    //     The strict program waits for `INT_STATUS1` bit 0 and can only say
    //     "timeout" when it never comes. So the probe programs the same code
    //     the same way and prints the two registers that would say **why**:
    //     the status, and the chip's own power-good. A rail that cannot watch
    //     (the host) falls back to the strict program.
    match rail.watch_vcom_program(vcom_level(effective_mv)) {
        Some(Ok(watch)) => {
            let _ = writeln!(
                out,
                "{prefix}watched: INT_STATUS1 and power-good while the code settled"
            );
            for &(at, status, power) in watch.taken() {
                let _ = writeln!(
                    out,
                    "{prefix}watch +{at}ms int=0x{status:02X} pg=0x{power:02X} ready={}",
                    u8::from(status & vcom::INT_STATUS1_VCOM_READY != 0)
                );
                rail.pace();
            }
        }
        Some(Err(error)) => {
            let _ = writeln!(
                out,
                "{prefix}FAILED: the VCOM was not programmed: {error:?}"
            );
            bring_rail_down(rail, out);
            return Err(error);
        }
        None => {
            if let Err(error) = rail.program_vcom(vcom_level(effective_mv)) {
                let _ = writeln!(
                    out,
                    "{prefix}FAILED: the VCOM was not programmed: {error:?}"
                );
                bring_rail_down(rail, out);
                return Err(error);
            }
        }
    }

    // 5. The read-back — what the chip really holds. The code is VCOM1 plus
    //    bit 8 of VCOM2; bit 6 of VCOM2 is the factory's own update bit
    //    (file `0x1A44B4`), whose meaning is datasheet-side and `UNKNOWN`.
    let (vcom1, vcom2) = match rail.read_vcom_registers() {
        Ok(registers) => registers,
        Err(error) => {
            let _ = writeln!(
                out,
                "{prefix}FAILED: the chip did not answer the read-back: {error:?}"
            );
            bring_rail_down(rail, out);
            return Err(error);
        }
    };
    let echoed = (u16::from(vcom2 & 0x01) << 8) | u16::from(vcom1);
    let _ = writeln!(
        out,
        "{prefix}chip echoed vcom1=0x{vcom1:02X} vcom2=0x{vcom2:02X} → code={echoed}"
    );
    let written = vcom_code(effective_mv);
    if echoed != written {
        let _ = writeln!(
            out,
            "{prefix}WARNING: the chip holds code {echoed}, not the {written} that was written — the I2C write did not take"
        );
    }
    // The chip already held the code this kernel wrote: either the factory
    // programmed **this** voltage, or a previous run of this very kernel
    // did. The line says which of the two it cannot tell.
    if let Some(before) = before
        && before == written
    {
        let _ = writeln!(
            out,
            "{prefix}NOTE: the chip already held code {before} before this kernel wrote it — \
             that is the factory's last programmed voltage, or a leftover of an earlier run"
        );
    }

    // 6. The measurement line — the voltage the rail carries, and whether
    //    that voltage is a measurement or the project's own default.
    //
    //    The **sign** is on the line, because the owner's meter will read a
    //    **negative** voltage: the panel's common back-plane is negative
    //    (E Ink's ED060 datasheet: VCOM −2.5 … −0.3 V), and the chip's code
    //    is that voltage's **magnitude** in units of 10 mV. Without the sign
    //    the reading looks like a number of the wrong sign, and the number
    //    that goes into the next image is the magnitude.
    let millivolts = echoed * 10;
    match (VCOM_MEASUREMENT, VCOM_PROVENANCE) {
        (Some(measurement), _) if echoed == written => {
            let _ = writeln!(
                out,
                "{prefix}code={echoed} ({millivolts} mV — the rail reads −{}.{:03} V against GND, \
                 MEASURED {measurement}) — rail up, measure now",
                millivolts / 1000,
                millivolts % 1000
            );
        }
        (_, Some(source)) if echoed == written => {
            let _ = writeln!(
                out,
                "{prefix}code={echoed} ({millivolts} mV — the rail reads −{}.{:03} V against GND, \
                 FROM {source} — NOT a measurement of the rail) — rail up, measure now",
                millivolts / 1000,
                millivolts % 1000
            );
        }
        _ => {
            let _ = writeln!(
                out,
                "{prefix}code={echoed} ({millivolts} mV — the rail reads −{}.{:03} V against GND, \
                 UNCONFIRMED) — rail up, measure now",
                millivolts / 1000,
                millivolts % 1000
            );
        }
    }
    Ok(echoed)
}

/// **Holds the rail up** until the owner says stop.
///
/// The probe's window is 30 seconds — enough for a meter that is already on
/// the pads, not enough for one that is not. The hold has **no window**: the
/// rail stays up, the console says so every few seconds, and the owner's
/// `vcom release` takes it down.
///
/// The **panel is never touched** — the same rule as the probe's: the rail
/// is a measurement surface, and the glass is not excited.
///
/// The console is passed in as the **UART itself**, not as a writer: the
/// hold has to *read* it (to see the release) while it writes to it, and one
/// object can only be borrowed one way at a time.
pub fn vcom_hold<R, S, D, U>(
    rail: &mut R,
    state: &mut S,
    delay: &mut D,
    uart: &mut U,
    vcom_mv: u16,
) -> Result<(), R::Error>
where
    R: ProbeRail,
    S: BoardState,
    R::Error: core::fmt::Debug,
    D: Delay<Error = R::Error>,
    U: Uart,
{
    // The same head as the probe: the rail up, the code, the read-back and
    // the line that names the voltage — and the board's power state before
    // all of it (`E-309`).
    rail_up(
        rail,
        state,
        &mut UartWriter::new(&mut *uart),
        vcom_mv,
        "vcom: ",
    )?;

    {
        let mut out = UartWriter::new(&mut *uart);
        let _ = writeln!(
            out,
            "vcom: holding the rail — measure VCOM against GND; 'vcom release' takes it down"
        );
    }

    // The release watcher. The matcher is the console's own: the same word
    // the outer loop watches for, matched the same way.
    let mut release = TriggerMatcher::for_command(VCOM_RELEASE_COMMAND);
    let mut beats = 0u32;
    let mut elapsed = 0u32;
    loop {
        // The release? The bytes are read **here**, between the writes, so
        // the console is only ever borrowed one way at a time.
        let mut released = false;
        for _ in 0..UART_POLL_LIMIT {
            let Some(byte) = uart.read_byte() else {
                break;
            };
            if release.push(byte) {
                released = true;
                break;
            }
        }
        if released {
            break;
        }
        if let Err(error) = delay.sleep_ms(VCOM_HOLD_TICK_MS) {
            let mut out = UartWriter::new(&mut *uart);
            let _ = writeln!(out, "vcom: FAILED: the hold failed: {error:?}");
            bring_rail_down(rail, &mut out);
            return Err(error);
        }
        elapsed = elapsed.saturating_add(VCOM_HOLD_TICK_MS);
        beats = beats.wrapping_add(1);
        if beats.is_multiple_of(VCOM_HOLD_HEARTBEAT_TICKS) {
            let mut out = UartWriter::new(&mut *uart);
            let _ = writeln!(out, "vcom: ... still up (~{} s)", elapsed / 1000);
        }
    }

    // The rail down — the factory's order.
    if let Err(error) = rail.power_off() {
        let mut out = UartWriter::new(&mut *uart);
        let _ = writeln!(out, "vcom: FAILED: the rail did not go down: {error:?}");
        return Err(error);
    }
    let mut out = UartWriter::new(&mut *uart);
    let _ = writeln!(out, "vcom: rail down");
    Ok(())
}

/// Prints the bus's own state, so that a failure says **what** failed.
///
/// Two lines, and they settle the two questions a timeout leaves open:
///
/// * **the pads** — were they ever muxed to I²C1? (`sda=`, `scl=` after the
///   mux, `before:` the values the kernel found);
/// * **the controller** — did it run at all? `status` bit 1 is the NACK bit
///   (the bus reached the chip and the chip said no); a status of zero with
///   no events means the controller's clock is off and its registers do not
///   answer.
///
/// `VERIFIED` — the register bits are the controller's own
/// (`crates/platform-rk29/src/i2c.rs`).
fn report_bus<R: ProbeRail, W: core::fmt::Write>(rail: &mut R, out: &mut W) {
    let Some(report) = rail.bus_report() else {
        return;
    };
    // **One short line at a time**, with a pause between them — see
    // [`ProbeRail::pace`]. The sixth image's report was one line of 95
    // bytes and 100 bytes of it never arrived (`E-279`).
    let _ = writeln!(
        out,
        "vcom: pads sda={} scl={}",
        report.pads.sda_after, report.pads.scl_after
    );
    rail.pace();
    let _ = writeln!(
        out,
        "vcom: pads0 sda={} scl={}",
        report.pads.sda_before, report.pads.scl_before
    );
    rail.pace();
    // The rail's own pins and the pads' pull state — the question a failed
    // probe has to answer first: was the enable line driven at all?
    if let Some(pins) = report.pins {
        let _ = writeln!(
            out,
            "vcom: gpio6 dr=0x{:08x} dd=0x{:08x}",
            pins.dr, pins.ddr
        );
        rail.pace();
        let _ = writeln!(
            out,
            "vcom: grf g1l=0x{:08x} pull=0x{:08x}",
            pins.mux, pins.pull
        );
        rail.pace();
        // The pads' **live** levels — bit 6 = SDA, bit 7 = SCL — and the
        // pull register as it was before this kernel pulled the pads up.
        let _ = writeln!(
            out,
            "vcom: ext g1=0x{:08x} (was 0x{:08x}) pull was 0x{:08x}",
            pins.ext, pins.ext_before, pins.pull_before
        );
        rail.pace();
    }
    let _ = writeln!(
        out,
        "vcom: en=0x{:02x} b6run d=divider",
        report.registers.enable
    );
    rail.pace();
    report_bus_clock(rail, out);
    let _ = writeln!(
        out,
        "vcom: st=0x{:02x} b0busy b1nack",
        report.registers.status
    );
    rail.pace();
    let _ = writeln!(
        out,
        "vcom: ev=0x{:02x} b0tx b1rx b7err",
        report.registers.events
    );
    rail.pace();
    let _ = writeln!(
        out,
        "vcom: cmd=0x{:02x} 5addr 4data 6stop",
        report.registers.cmd
    );
    rail.pace();
    let _ = writeln!(
        out,
        "vcom: ctrl=0x{:02x} b2on b3dir b4stop",
        report.registers.ctrl
    );
}

/// The bus's own clock, in **two short lines**: the speed it ran at, and
/// the source that was used to compute it.
///
/// The source is **measured** when the kernel has a clock: the board's own
/// timer 3 says the tree's rate (`E-322`), and that rate is **2.08×** the
/// factory's nominal 36 MHz. So the divider this kernel writes is not the
/// factory's `0x21`, and the speed that comes out is **not** 360 kHz — and
/// the report has to say which, or the number is a guess.
///
/// **Short**: the console's adapter drops the tail of a long burst, so a
/// report line must stay under 40 bytes (`E-279`).
fn report_bus_clock<R: ProbeRail, W: core::fmt::Write>(rail: &mut R, out: &mut W) {
    let Some(report) = rail.bus_report() else {
        return;
    };
    let divider = (report.registers.enable & 0x3F) as u8;
    let _ = writeln!(
        out,
        "vcom: i2c1 scl={} Hz div=0x{:02x}",
        i2c::scl_hz(report.source_hz, divider),
        divider
    );
    rail.pace();
    let _ = writeln!(
        out,
        "vcom: i2c1 src={} Hz {}",
        report.source_hz,
        if report.source_measured {
            "measured"
        } else {
            "nominal"
        }
    );
    rail.pace();
}

/// The **panel** path's bus clock, in one line.
///
/// The probe prints two lines from [`report_bus_clock`]; the drive path had
/// none, so a failed wait could not say which rate its writes went out at
/// (`E-405`). This returns the same two numbers without the probe's prose.
#[cfg(feature = "panel-hw")]
pub(crate) fn bus_clock(rail: &mut VcomHw) -> Option<(u32, u8)> {
    let report = ProbeRail::bus_report(rail)?;
    let divider = (report.registers.enable & 0x3F) as u8;
    Some((i2c::scl_hz(report.source_hz, divider), divider))
}

/// Brings the rail down after a failure, and says so.
fn bring_rail_down<R, W>(rail: &mut R, out: &mut W)
where
    R: ProbeRail,
    W: core::fmt::Write,
{
    let _ = rail.power_off();
    let _ = writeln!(out, "vcom-probe: rail down");
}

/// The console the probe writes to.
///
/// The kernel's own console instance lives in the **binary** (`main.rs`),
/// which this module cannot reach; the probe therefore opens a handle of its
/// own on the same port. The port is **not** re-initialised on the board —
/// the loader configured it before it jumped, and that configuration is
/// hardware state that survives the jump (`main.rs`'s own rule).
#[cfg(all(feature = "vcom-probe", feature = "rk2918"))]
fn probe_console() -> crate::uart::Rk2918Uart {
    crate::uart::Rk2918Uart::console()
}

/// The console the probe writes to — the model's PL011.
#[cfg(all(feature = "vcom-probe", not(feature = "rk2918")))]
fn probe_console() -> crate::uart::Pl011Uart {
    let mut uart = crate::uart::Pl011Uart::new();
    uart.init();
    uart
}

/// The kernel's **VCOM rail**, over the real controller.
///
/// This is the seam the panel's power path talks to: it owns the RK29 I²C
/// controller behind `i2c-1`, the rail's two GPIOs and the delay, and it
/// hands the platform crate's [`Tps65185`] the three of them.
#[derive(Debug)]
pub struct VcomHw<H = RailI2c, G = RailGpio, D = BoardDelay> {
    rail: Tps65185<H, G, D>,
    probed: bool,
    /// The rate of the controller's `"i2c"` clock — the **source** the
    /// divider was computed from, so that the report can name the speed the
    /// bus actually ran at.
    source_hz: u32,
    /// What the I²C1 pads were, and what this kernel made them.
    pads: PadState,
    /// The pads' **live** levels and their pull register, as they were
    /// **before** this kernel set the pull-up: `(EXT_PORT, GPIO1_PULL)`.
    before: Option<(u32, u32)>,
}

impl VcomHw {
    /// Brings the rail up over the **real** controller.
    ///
    /// `source_hz` is the rate of the controller's `"i2c"` clock — the
    /// factory reads it at runtime, so it is an argument here; the default
    /// is [`I2C_SOURCE_HZ_DEFAULT`].
    ///
    /// # Errors
    ///
    /// [`VcomHwError::I2cClockNotRunning`] — the controller's `"i2c"` clock
    /// is not running **and this build has no CRU to open its gate** (the
    /// host, the QEMU model). The driver then **fails closed**: it does
    /// not touch the controller at all. The **board** build opens the gate
    /// (see [`open_i2c1_clock_gate`]) and does not report this.
    ///
    /// # Safety
    ///
    /// The controller's register block (physical `0x2005_4000` for `i2c-1`)
    /// and GPIO port 6 must be mapped in this firmware's address space.
    pub unsafe fn board(source_hz: u32) -> Result<Self, VcomHwError> {
        // The clock comes first: without it the controller does not work at
        // all, and every register write to it is meaningless.
        //
        // It is also the **fail-closed** guard: on a build with no CRU to
        // write (the host, the QEMU model) this returns before anything is
        // touched, so the board's registers below are never addressed there.
        Self::require_i2c_clock()?;

        // The board's **power state** is **not** set here. It used to be, and
        // that made it invisible: the state and the chip's first question
        // lived in different places, so nothing could check that the chip
        // was asked *after* the board was in the state the factory's chip was
        // in — and the probe asked a chip that was not in that state, and
        // got silence (`st=0x01`, `ev=0x00`, `Bus(Timeout)`, `E-309`).
        //
        // The state is now a **step of the sequence** ([`BoardState`]): the
        // probe, the hold and the panel drive all establish it immediately
        // before the rail comes up, and the host checks the order. That also
        // puts this kernel's own order where the factory's is: the factory's
        // panel power line goes low at **0.563 s** and the EBC's bus mux is
        // set at **0.895 s**, and the chip answers at **1.105 s** — so the
        // board's state comes *before* the chip, and the chip is the only
        // thing that needs it. (The factory's **I²C pads** are muxed in its
        // board init, `rk29_i2c1_io_init`; the log does not say when, so
        // their place relative to the panel's power line is not observed —
        // and nothing here depends on it.)

        // The **pads**: the factory muxes `gpio1a7_i2c1scl` and
        // `gpio1a6_i2c1sda` to function 1 in its own `rk29_i2c1_io_init`
        // (kernel file `0x40518`), before its I²C driver probes the bus.
        // This kernel does no pad muxing of its own — so without this the
        // pads stay GPIOs, the controller drives nothing that is connected to
        // the chip, and the first transaction times out (`E-278`).
        //
        // SAFETY: the board build — the GRF is mapped in this firmware's
        // address space (this kernel runs without an MMU), and this is the
        // factory's own mux value for these two pads.
        let mut grf = unsafe { MmioWindow::with_size(iomux::GRF_BASE, iomux::GRF_SIZE) };
        let pads = mux_i2c1_pads(&mut grf);

        // The pads' **electrical** state: the live levels and the pull
        // register, as they are — **left alone**.
        //
        // The factory does not write the pull register **for these pads**: the
        // address is computed at run time (`GRF + (port + 30) * 4`), so a
        // static scan cannot see it, but the only caller of the factory's
        // pull API is `gpio_pull_updown`, and the factory's three call sites
        // are the touch driver's line (GPIO 2), the battery ADC's lines
        // (GPIO 130/131, port 4) and the keys' line — **none of them an I²C
        // pad** (`E-309`). The pads therefore keep whatever the hardware
        // reset left in them, and the factory's own I²C works with that.
        //
        // ⇒ **this kernel does not write it either.** It used to, with the
        // pull's polarity the wrong way round: the factory's
        // `rk29_gpiolib_PullUpDown` **clears** the bit for a pull-up (file
        // `0x1E4510`), so "set the bit" is a pull-**down** — and a pull-down
        // on SCL is exactly a bus that can never raise its clock. The write
        // was a no-op on this board (the reset value is `0xE0`, bits 6 and 7
        // already set), but a no-op with the wrong polarity is one reset away
        // from breaking the bus. The register is now only **read**, and
        // printed.
        //
        // The factory's own gpiolib settles the layout: **one bit per pad**,
        // and the port's pull register is at `GRF + (port + 30) * 4` — so
        // port 1's is at `GRF + 0x7C`.
        let gpio1 = unsafe {
            MmioWindow::with_size(bringup::Block::Gpio1.base(), bringup::Block::Gpio1.size())
        };
        let before = (
            gpio1.read32(bringup::GPIO_EXT_PORT_OFFSET),
            grf.read32(iomux::pull_offset(1).unwrap_or(0)),
        );

        // SAFETY: the caller upholds the mapping precondition above.
        let mut i2c = unsafe { RailI2c::new(i2c::I2C1_PHYS_BASE) };
        // The factory holds the controller in reset for ~17 ms before it
        // releases it (file `0x2873C8`) — the wait is the caller's, because
        // the controller has no clock of its own. The divider this kernel
        // writes right afterwards goes into the state the reset defines.
        i2c.assert_reset();
        let mut delay = BoardDelay;
        delay.sleep_ms(I2C_RESET_SETTLE_MS)?;
        i2c.release_reset();
        i2c.start(source_hz, I2C_TARGET_HZ)
            .map_err(VcomHwError::Bus)?;
        // SAFETY: as above — GPIO port 6 is one of the board's own blocks.
        let gpio = unsafe { RailGpio::new() };
        let rail = Tps65185::new(i2c, gpio, BoardDelay, POWER_OFF_SETTLE_MS);
        Ok(VcomHw {
            rail,
            probed: false,
            source_hz,
            pads,
            before: Some(before),
        })
    }

    /// The gate on the controller's `"i2c"` clock.
    ///
    /// **The board build** ([`panel-hw`]) opens the CRU gate for real — see
    /// [`open_i2c1_clock_gate`]. Every other build has **no CRU to write**
    /// (the host, the QEMU model), so it **fails closed**: it reports
    /// [`VcomHwError::I2cClockNotRunning`] instead of touching a controller
    /// that cannot answer.
    #[cfg(feature = "panel-hw")]
    pub fn require_i2c_clock() -> Result<(), VcomHwError> {
        // SAFETY: the board build — the CRU is mapped in this firmware's
        // address space (this kernel runs without an MMU), and the gate
        // write is a write to the CRU's own register.
        let mut bus = unsafe { backend::MmioBus::new() };
        open_i2c1_clock_gate(&mut bus);
        // The gate is read back: it is active low, so a **clear** bit 12
        // means the clock is running. A gate that did not open is a failure
        // the controller's answers cannot be trusted through, so the driver
        // fails closed on it.
        if !i2c1_clock_gate_is_open(&mut bus) {
            return Err(VcomHwError::I2cClockNotRunning);
        }
        Ok(())
    }

    /// The gate on the controller's `"i2c"` clock — **fail closed**.
    ///
    /// This build has **no CRU to write**: the host and the QEMU model do
    /// not map the board's peripherals, and a write to `0x2000_0064` there
    /// would fault instead of reaching a chip. So the driver reports the
    /// missing clock instead of touching a controller that cannot answer.
    ///
    /// The **board** build does not come here: it opens the gate for real
    /// — see [`open_i2c1_clock_gate`].
    #[cfg(not(feature = "panel-hw"))]
    pub fn require_i2c_clock() -> Result<(), VcomHwError> {
        Err(VcomHwError::I2cClockNotRunning)
    }

    /// The chip id the probe read, if the rail has been brought up.
    pub fn chip_id(&self) -> Option<u8> {
        self.rail.chip_id()
    }

    /// Reads the rail's own pins and the pads' pull state.
    ///
    /// The answer a failed probe needs first: **was the enable line actually
    /// driven?** GPIO 217 is port 6's pin 25, GPIO 209 is pin 17 — so the
    /// data register's bits 25 and 17 and the direction register's bits 25
    /// and 17 say whether this kernel moved them (`E-291`).
    ///
    /// The GRF's two registers come with it: the pads' function register
    /// (raw, not the decoded field) and their pull register — which the
    /// factory never writes, so it shows what the hardware reset left.
    ///
    /// And port 1's **`EXT_PORT`**: the pads' **live** levels, bit 6 = SDA
    /// and bit 7 = SCL. A bus whose lines never rise is a bus the master
    /// cannot clock — and that is what the address phase's silence says.
    fn read_pins(&self, before: Option<(u32, u32)>) -> Option<PinState> {
        // SAFETY: the board build — GPIO port 6, GPIO port 1 and the GRF are
        // mapped in this firmware's address space (this kernel runs without
        // an MMU), and the reads touch nothing but those blocks.
        let gpio6 = unsafe {
            MmioWindow::with_size(bringup::Block::Gpio6.base(), bringup::Block::Gpio6.size())
        };
        let gpio1 = unsafe {
            MmioWindow::with_size(bringup::Block::Gpio1.base(), bringup::Block::Gpio1.size())
        };
        let grf = unsafe { MmioWindow::with_size(iomux::GRF_BASE, iomux::GRF_SIZE) };
        let (ext, pull) = (
            gpio1.read32(bringup::GPIO_EXT_PORT_OFFSET),
            grf.read32(iomux::pull_offset(1).unwrap_or(0)),
        );
        let (ext_before, pull_before) = before.unwrap_or((ext, pull));
        Some(PinState {
            dr: gpio6.read32(bringup::GPIO_DR_OFFSET),
            ddr: gpio6.read32(bringup::GPIO_DDR_OFFSET),
            mux: grf.read32(iomux::mux_offset(1, I2C1_SDA_PIN).unwrap_or(0)),
            pull,
            pull_before,
            ext,
            ext_before,
        })
    }
}

/// The rate the bus **runs at** for a wanted rate.
///
/// The factory's own divider search *undershoots* the target — it takes the
/// smallest exponent whose count still fits in three bits (file `0x287300`)
/// — so the rate that comes out is below the one that was asked for. The
/// console prints this one and never the target.
fn ladder_rate<R: ProbeRail>(rail: &mut R, target_hz: u32) -> u32 {
    let source = rail
        .bus_report()
        .map(|report| report.source_hz)
        .unwrap_or(I2C_SOURCE_HZ_DEFAULT);
    let divider = i2c::clock_divider(source, target_hz).unwrap_or(0x3F);
    i2c::scl_hz(source, divider)
}

/// The rail's own **read-back**: the chip's VCOM registers, over the bus the
/// rail already uses.
///
/// The factory's own VCOM program reads VCOM1 and VCOM2 back at its end
/// (files `0x1A44EC`–`0x1A44F8` region); this is that read, on demand.
impl ProbeRail for VcomHw {
    fn chip_id(&self) -> Option<u8> {
        self.rail.chip_id()
    }

    fn read_vcom_registers(&mut self) -> Result<(u8, u8), Self::Error> {
        let vcom1 = self.rail.read_reg(vcom::REG_VCOM1).map_err(flatten)?;
        let vcom2 = self.rail.read_reg(vcom::REG_VCOM2).map_err(flatten)?;
        Ok((vcom1, vcom2))
    }

    /// The watched VCOM program — see [`ProbeRail::watch_vcom_program`].
    fn watch_vcom_program(&mut self, level: i32) -> Option<Result<VcomWatch, Self::Error>> {
        Some(self.rail.program_vcom_watched(level).map_err(flatten))
    }

    /// Waits between two steps of the rail's sequence — see
    /// [`ProbeRail::settle_ms`].
    fn settle_ms(&mut self, ms: u32) {
        let mut delay = BoardDelay;
        let _ = delay.sleep_ms(ms);
    }

    /// The pads, read at the moment the caller asks — see
    /// [`ProbeRail::pad_levels`].
    fn pad_levels(&mut self) -> Option<(bool, bool)> {
        use texet_platform_rk29::bringup::{Block, GPIO_EXT_PORT_OFFSET};
        use texet_platform_rk29::mmio::MmioWindow;

        let block = Block::Gpio1;
        // SAFETY: the board build — GPIO1 is mapped in this firmware's
        // address space (the kernel runs without an MMU).
        let port = unsafe { MmioWindow::with_size(block.base(), block.size()) };
        let ext = port.read32(GPIO_EXT_PORT_OFFSET);
        Some((
            ext & (1 << I2C1_SDA_PIN) != 0,
            ext & (1 << I2C1_SCL_PIN) != 0,
        ))
    }

    fn bus_report(&mut self) -> Option<BusReport> {
        let registers = self.rail.hal_mut().snapshot();
        Some(BusReport {
            pads: self.pads,
            registers,
            pins: self.read_pins(self.before),
            source_hz: self.source_hz,
            source_measured: i2c_source_is_measured(),
        })
    }

    /// The real pause between the report's lines — see [`ProbeRail::pace`].
    fn pace(&mut self) {
        let mut delay = BoardDelay;
        let _ = delay.sleep_ms(REPORT_PACE_MS);
    }

    /// The bus's **speed ladder** — the four rates the probe may try.
    fn speed_ladder(&self) -> &'static [u32] {
        &SCL_LADDER_HZ
    }

    /// Asks the chip again, at another speed.
    ///
    /// The controller is **reset** before every attempt: a transfer that
    /// timed out leaves the controller **busy**, and a busy controller does
    /// not start the next address phase — so the next attempt would fail
    /// for the wrong reason and the ladder would measure nothing. The
    /// factory resets the controller the same way (file `0x2873AC`), and
    /// holds it for ~17 ms (`I2C_RESET_SETTLE_MS`).
    ///
    /// The divider is then written for the wanted rate — the factory's own
    /// search — and the chip is asked again, exactly as it was asked the
    /// first time.
    fn ask_at_speed(&mut self, target_hz: u32) -> Result<(), &'static str> {
        let source = self.source_hz;
        {
            let hal = self.rail.hal_mut();
            hal.assert_reset();
            let mut delay = BoardDelay;
            if delay.sleep_ms(I2C_RESET_SETTLE_MS).is_err() {
                return Err("reset-settle");
            }
            hal.release_reset();
            if hal.start(source, target_hz).is_err() {
                return Err("divider");
            }
        }
        // **The chip's first question, through the driver.**
        //
        // Board38 sent the two messages itself: they went out, the chip
        // answered at the first rate and the line stayed high — but the rail
        // was left un-ready, because the hand-written pair replaced
        // `identify()` and skipped its `ENABLE = 0` and its `ready` flag, so
        // `power_on()` refused with `NotReady` (`E-398`). The two-message read
        // therefore belongs to the driver ([Tps65185::read_reg]), and the
        // ladder asks `identify()` here: the same messages on the wire, with
        // the bookkeeping that makes the rail usable afterwards.
        match self.rail.identify() {
            Ok(_) => {
                self.probed = true;
                Ok(())
            }
            Err(error) => Err(hw_word(&flatten(error))),
        }
    }
}

impl<H, G, D> VcomRail for VcomHw<H, G, D>
where
    H: I2cHal<Error = VcomHwError>,
    G: Gpio<Error = VcomHwError>,
    D: Delay<Error = VcomHwError>,
{
    type Error = VcomHwError;

    /// The chip's registers, from the part this wrapper drives.
    fn registers(&mut self) -> Option<texet_platform_rk29::vcom::VcomRegisters> {
        self.rail.registers()
    }

    /// The rails, asked for again — **delegated**, not left to the trait's
    /// default: a wrapper that forwards the reads and forgets the writes would
    /// answer `None` for ever, which is exactly what board58's first run did
    /// (the chip was read, the mask was never written again, and no `after`
    /// line appeared at all).
    fn ensure_rails_up(&mut self) -> Option<texet_platform_rk29::vcom::VcomRegisters> {
        self.rail.ensure_rails_up()
    }

    /// The part's interrupt status registers, delegated like every other read.
    fn status(&mut self) -> Option<(u8, u8)> {
        self.rail.status()
    }

    /// The rail's own power edge — see [`VcomRail::power_edge`].
    fn power_edge(&mut self) -> Result<(), Self::Error> {
        self.rail.power_edge().map_err(flatten)
    }

    /// The factory's power-on: the probe first (the enable line, the chip
    /// id, `ENABLE = 0x00`), then `ENABLE = 0xAF`.
    fn power_on(&mut self) -> Result<(), Self::Error> {
        if !self.probed {
            // The edge belongs to the sequence's first step; if the ladder
            // has not identified the chip yet, identify it now — the rail is
            // already powered, and re-edging it here would be a second
            // power-on the factory never does.
            self.rail.identify().map_err(flatten)?;
            self.probed = true;
        }
        self.rail.power_on().map_err(flatten)
    }

    /// The factory's power-off: `ENABLE = 0x6F`, the settle, `ENABLE = 0x4F`.
    fn power_off(&mut self) -> Result<(), Self::Error> {
        self.rail.power_off().map_err(flatten)
    }

    /// The factory's VCOM program, in the factory's signed millivolts.
    fn program_vcom(&mut self, level: i32) -> Result<(), Self::Error> {
        self.rail.program_vcom(level).map_err(flatten)
    }

    /// The factory's gap between its power edge and its first transaction
    /// (`E-394`, `E-404`).
    fn edge_settle_ms(&mut self, ms: u32) -> Result<(), Self::Error> {
        self.rail.edge_settle_ms(ms).map_err(flatten)
    }

    /// What the strict wait saw on its last run (`E-404`).
    fn last_ready_watch(&self) -> Option<&texet_platform_rk29::vcom::ReadyWatch> {
        Some(self.rail.ready_watch())
    }
}

/// One word for **why** the chip did not answer at a rate — the distinction
/// `E-395` showed the reports were missing.
/// One word for a hardware error, without the rail wrapper — used where the
/// call returns the controller's error directly.
fn hw_word(error: &VcomHwError) -> &'static str {
    match error {
        VcomHwError::Bus(I2cError::BusBusy) => "bus-busy",
        VcomHwError::Bus(I2cError::Timeout) => "timeout",
        VcomHwError::Bus(I2cError::Nack) => "nack",
        VcomHwError::Bus(_) => "bus",
        VcomHwError::Gpio(_) | VcomHwError::GpioReadback(_) => "gpio",
        VcomHwError::NotReady => "not-ready",
        VcomHwError::VcomTimeout => "vcom-timeout",
        _ => "rail",
    }
}

/// Flattens the platform crate's error into this module's own.
fn flatten(error: VcomError<VcomHwError>) -> VcomHwError {
    match error {
        VcomError::Bus(inner) => inner,
        VcomError::NotReady => VcomHwError::NotReady,
        VcomError::Timeout => VcomHwError::VcomTimeout,
    }
}

/// The factory's own **signed** millivolt argument for a voltage.
///
/// The factory's ioctl hands the driver `-(volts * 1000 + tenths * 10)`
/// (file `0x2798F8`), and the driver divides that by ten
/// (`papyrus_set_vcom_voltage`, file `0x1A3C90`). A positive voltage is
/// therefore a **negative** number on the way in.
pub const fn vcom_level(mv: u16) -> i32 {
    -(mv as i32)
}

/// The register code a voltage programs.
///
/// The factory's own arithmetic: the code is the voltage in units of 10 mV,
/// and the part's amplifier spans codes 0 – 511 (0 – 5.11 V). This is the
/// same number as the platform crate's
/// [`texet_platform_rk29::vcom::vcom_code_from_mv`], named here so that the
/// kernel's own code and its tests speak of one thing.
pub const fn vcom_code(mv: u16) -> u16 {
    vcom::vcom_code_from_mv(mv)
}

/// The panel's own power path — the steps the rail wraps around.
///
/// The seam exists so that the **order** can be checked on the host: the
/// panel's power lines, the frame, and the panel's power lines again are one
/// sequence, and the rail goes around it.
pub trait PowerPath {
    /// What can go wrong.
    type Error;

    /// Set up the EBC and write scan timing before applying rail power.
    /// Do not switch panel power GPIOs here.
    fn prepare_controller(&mut self) -> Result<(), Self::Error>;

    /// The panel's own power GPIOs switch after the rail comes up.
    fn power_up(&mut self) -> Result<(), Self::Error>;

    /// The frame is driven.
    fn frame(&mut self) -> Result<(), Self::Error>;

    /// The panel's own power lines go down — **after** the rail, which is
    /// the factory's order (see [`drive_with_rail`]).
    fn power_down(&mut self) -> Result<(), Self::Error>;

    /// Called **while the rail is up**, right after the VCOM code is
    /// programmed: the panel's own moment to read the chip back.
    ///
    /// The default does nothing. It exists because a frame can complete while
    /// the glass stays still, and the only witness to that is the part's own
    /// registers — so the sequence offers the moment, and a panel with nothing
    /// to read simply ignores it.
    fn rail_ready<R: texet_platform_rk29::vcom::VcomRail>(&mut self, _rail: &mut R, _stage: &str) {}
}

/// What can go wrong while the panel is driven with the rail around it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DriveError<R, P> {
    /// The rail failed.
    Rail(R),
    /// The panel's own path failed.
    Panel(P),
    /// The **sweep's own guard** stopped the series: a level outside the
    /// panel's band, a read-back that does not hold the code, a rail that is
    /// not good or a settle that failed. The rail and the panel's lines are
    /// still taken down by the caller — this is a stop, not a panic.
    Sweep(&'static str),
    /// A read-only admission check refused the held code or the rails.
    #[cfg(feature = "vcom-held")]
    Held(&'static str, HeldError<R>),
}

/// The TPS65185 DAC code expected from the archived register read, not a voltage measurement.
#[cfg(all(feature = "vcom-held", any(test, feature = "panel-hw")))]
const HELD_CODE: u16 = 173;

#[cfg(feature = "vcom-held")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeldError<E> {
    Read { register: u8, error: E },
    Code(u16),
    Vcom2(u8),
    PowerGood(u8),
}

#[cfg(all(feature = "vcom-held", any(test, feature = "panel-hw")))]
pub(crate) trait HeldRail: VcomRail {
    #[cfg(all(feature = "panel-pair", not(feature = "vcom-probe")))]
    fn diagnostic_now_ns(&self) -> Option<u64>;

    fn read_held(&mut self, register: u8) -> Result<u8, Self::Error>;
    fn emergency_power_off(&mut self) -> Result<(), Self::Error>;
}

#[cfg(all(feature = "vcom-held", any(test, feature = "panel-hw")))]
impl<H, G, D> HeldRail for VcomHw<H, G, D>
where
    H: I2cHal<Error = VcomHwError>,
    G: Gpio<Error = VcomHwError>,
    D: Delay<Error = VcomHwError>,
{
    #[cfg(all(feature = "panel-pair", not(feature = "vcom-probe")))]
    fn diagnostic_now_ns(&self) -> Option<u64> {
        #[cfg(target_arch = "arm")]
        return crate::clock::is_up().then(crate::clock::now_ns);
        #[cfg(not(target_arch = "arm"))]
        None
    }

    fn read_held(&mut self, register: u8) -> Result<u8, Self::Error> {
        self.rail.read_reg(register).map_err(flatten)
    }

    fn emergency_power_off(&mut self) -> Result<(), Self::Error> {
        self.probed = false;
        self.rail.emergency_power_off().map_err(flatten)
    }
}

#[cfg(all(feature = "vcom-held", any(test, feature = "panel-hw")))]
fn check_held<R: HeldRail>(rail: &mut R) -> Result<[u8; 3], HeldError<R::Error>> {
    let mut read = |register| {
        rail.read_held(register)
            .map_err(|error| HeldError::Read { register, error })
    };
    let low = read(vcom::REG_VCOM1)?;
    let high = read(vcom::REG_VCOM2)?;
    let power = read(vcom::REG_POWER_GOOD)?;
    // Reject control bits (including PROG), not just an unexpected 9-bit code.
    if high & !1 != 0 {
        return Err(HeldError::Vcom2(high));
    }
    let code = u16::from(low) | (u16::from(high & 1) << 8);
    if code != HELD_CODE {
        return Err(HeldError::Code(code));
    }
    if power & 0xFA != 0xFA {
        return Err(HeldError::PowerGood(power));
    }
    Ok([low, high, power])
}

#[cfg(all(
    feature = "panel-pair",
    any(test, feature = "panel-hw"),
    not(feature = "vcom-probe")
))]
mod held_pg_diagnostics {
    use super::{HeldRail, vcom};

    const WINDOW_MS: u32 = 24;
    const REGISTERS: [u8; 4] = [
        vcom::REG_ENABLE,
        vcom::REG_POWER_GOOD,
        vcom::REG_INT_STATUS1,
        vcom::REG_INT_STATUS2,
    ];

    struct Sample<E> {
        start_elapsed_ns: Option<u64>,
        bytes: [Option<u8>; 4],
        read_error: Option<(u8, E)>,
    }

    pub(super) struct Report<E>([Option<Result<Sample<E>, E>>; 3]);

    pub(super) fn sample<R: HeldRail>(rail: &mut R) -> Report<R::Error> {
        let mut report = Report([const { None }; 3]);
        let origin = rail.diagnostic_now_ns();
        for (window, slot) in report.0.iter_mut().enumerate() {
            // Held's board delay verifies the dwell against the counter; no spin fallback.
            if window != 0
                && let Err(error) = rail.edge_settle_ms(WINDOW_MS)
            {
                *slot = Some(Err(error));
                break;
            }
            let started = if window == 0 {
                origin
            } else {
                rail.diagnostic_now_ns()
            };
            let mut sample = Sample {
                start_elapsed_ns: started
                    .zip(origin)
                    .and_then(|(now, then)| now.checked_sub(then)),
                bytes: [None; 4],
                read_error: None,
            };
            // INT reads can clear their latches. Keep each raw result as a
            // separate batch of events: initial pending flags, then only what
            // each register latched since its previous read. Never merge them.
            for (byte, register) in sample.bytes.iter_mut().zip(REGISTERS) {
                match rail.read_held(register) {
                    Ok(value) => *byte = Some(value),
                    Err(error) => {
                        sample.read_error = Some((register, error));
                        break;
                    }
                }
            }
            let stop = sample.read_error.is_some();
            *slot = Some(Ok(sample));
            if stop {
                break;
            }
        }
        report
    }

    impl<E: core::fmt::Debug> Report<E> {
        pub(super) fn log(self, note: &mut impl FnMut(&str)) {
            for (window, slot) in self.0.into_iter().enumerate() {
                let Some(slot) = slot else { break };
                // The nominal offsets count only the requested dwells. Elapsed
                // timestamps denote the start of each sequential bus sample.
                let nominal_ms = window as u32 * WINDOW_MS;
                match slot {
                    Ok(Sample {
                        start_elapsed_ns,
                        bytes: [enable, pg, int1, int2],
                        read_error,
                    }) => {
                        note(&alloc::format!(
                            "panel: tps after PG=0x00 nominal_ms={nominal_ms} start_elapsed_ns={start_elapsed_ns:?} ENABLE={enable:02X?} PG={pg:02X?} INT1_events={int1:02X?} INT2_events={int2:02X?}"
                        ));
                        if let Some((register, error)) = read_error {
                            note(&alloc::format!(
                                "panel: tps nominal_ms={nominal_ms} read 0x{register:02X} failed: {error:?}"
                            ));
                        }
                    }
                    Err(error) => note(&alloc::format!(
                        "panel: tps target_nominal_ms={nominal_ms} wait {WINDOW_MS} ms failed: {error:?}"
                    )),
                }
            }
        }
    }
}

/// The borrow is valid only for the current powered panel drive.
#[cfg(all(
    feature = "vcom-held",
    any(test, feature = "panel-hw"),
    not(feature = "vcom-probe")
))]
pub(crate) type HeldGo<'a> = dyn FnMut(&'static str) -> Result<(), &'static str> + 'a;

/// The held path deliberately cannot reach program_vcom or the diagnostic ENABLE rewrite.
#[cfg(all(
    feature = "vcom-held",
    any(test, feature = "panel-hw"),
    not(feature = "vcom-probe")
))]
pub(crate) fn drive_with_held_rail<R, S, P>(
    rail: &mut R,
    state: &mut S,
    panel: &mut P,
    frame: impl FnOnce(&mut P, &mut HeldGo<'_>) -> Result<(), P::Error>,
) -> Result<(), DriveError<R::Error, P::Error>>
where
    R: HeldRail<Error: core::fmt::Debug>,
    S: BoardState,
    P: PowerPath<Error: core::fmt::Debug>,
{
    drive_with_held_rail_report(rail, state, panel, frame, note)
}

#[cfg(all(
    feature = "vcom-held",
    any(test, feature = "panel-hw"),
    not(feature = "vcom-probe")
))]
fn drive_with_held_rail_report<R, S, P>(
    rail: &mut R,
    state: &mut S,
    panel: &mut P,
    frame: impl FnOnce(&mut P, &mut HeldGo<'_>) -> Result<(), P::Error>,
    mut note: impl FnMut(&str),
) -> Result<(), DriveError<R::Error, P::Error>>
where
    R: HeldRail<Error: core::fmt::Debug>,
    S: BoardState,
    P: PowerPath<Error: core::fmt::Debug>,
{
    // As on the ordinary path, establish includes the active-low GPIO186,
    // and power_edge raises GPIO209. The check is before panel.power_up,
    // not before all GPIO activity.
    state.establish();
    if let Err(error) = panel.prepare_controller() {
        if let Err(shutdown) = panel.power_down() {
            note(&shutdown_failure_line("panel", &shutdown));
        }
        return Err(DriveError::Panel(error));
    }

    #[cfg(feature = "panel-pair")]
    let mut diagnostics = None;
    // Preserve the actual admitted bytes; no additional I²C transactions.
    let mut admitted = [None; 5];
    let mut slots = admitted.iter_mut();
    let mut check = |rail: &mut R| {
        let bytes = check_held(rail)?;
        if let Some(slot) = slots.next() {
            *slot = Some(bytes);
        }
        Ok(())
    };
    let drive = (|| {
        rail.power_edge().map_err(DriveError::Rail)?;
        rail.edge_settle_ms(EDGE_SETTLE_MS)
            .map_err(DriveError::Rail)?;
        rail.power_on().map_err(DriveError::Rail)?;
        // v6 first saw full PGOOD at ~54 ms after ENABLE.
        // Allow three 24 ms windows, then require the original full admission.
        rail.edge_settle_ms(72).map_err(DriveError::Rail)?;
        if let Err(error) = check(rail) {
            let failure = DriveError::Held("before panel power-up", error);
            #[cfg(feature = "panel-pair")]
            if matches!(failure, DriveError::Held(_, HeldError::PowerGood(0))) {
                diagnostics = Some(held_pg_diagnostics::sample(rail));
            }
            // Observations never change the failed admission, even if PG recovers.
            return Err(failure);
        }
        panel.power_up().map_err(DriveError::Panel)?;
        rail.edge_settle_ms(EDGE_SETTLE_MS)
            .map_err(DriveError::Rail)?;

        let mut refusal = None;
        let result = frame(panel, &mut |stage| {
            if refusal.is_none()
                && let Err(error) = check(rail)
            {
                refusal = Some(DriveError::Held(stage, error));
            }
            if refusal.is_some() {
                return Err("held VCOM check refused GO");
            }
            Ok(())
        });
        match refusal {
            Some(error) => Err(error),
            None => result.map_err(DriveError::Panel),
        }
    })();

    // Attempt both shutdowns before reporting anything, even for a partial edge.
    let rail_down = rail.power_off();
    let emergency = rail_down.is_err().then(|| rail.emergency_power_off());
    let panel_down = panel.power_down();
    #[cfg(feature = "panel-pair")]
    if let Some(diagnostics) = diagnostics {
        diagnostics.log(&mut note);
    }
    if admitted[0].is_some() {
        note(&alloc::format!(
            "panel: probe TPS VCOM1/VCOM2/PG first5={admitted:02X?}"
        ));
    }
    if let Err(error) = &rail_down {
        note(&shutdown_failure_line("rail", error));
    }
    if let Some(Err(error)) = &emergency {
        note(&shutdown_failure_line("gpio217 fallback", error));
    }
    if let Err(error) = &panel_down {
        note(&shutdown_failure_line("panel", error));
    }
    drive?;
    rail_down.map_err(DriveError::Rail)?;
    panel_down.map_err(DriveError::Panel)
}

/// The **frame's own verdict**: did the refresh actually complete?
///
/// A real drive is answered by the EBC's done bit; a recorded run has only its
/// sequence. The mode is *planned*, not driven — reading it as done is what
/// printed the frame-done marker over a NO-DONE run (docs/review.md item 4).
pub fn frame_completed(hw: Option<&HwReport>, sequence_ok: bool) -> bool {
    match hw {
        Some(hw) => hw.frame_done,
        None => sequence_ok,
    }
}

/// A line on the board's console — the bench record's only channel.
///
/// Board only: the host has no port, and a test build must never touch one.
#[cfg(not(feature = "vcom-probe"))]
fn note(line: &str) {
    #[cfg(target_arch = "arm")]
    {
        let mut console = crate::uart::console_raw();
        let mut writer = UartWriter::new(&mut console);
        let _ = writer.write_str(line);
        let _ = writer.write_str("\n");
    }
    #[cfg(not(target_arch = "arm"))]
    let _ = line;
}

/// A way down that failed while the drive had already failed, as the bench
/// record says it. Returned rather than printed, so the host can check it
/// (docs/review.md item 5).
#[cfg(not(feature = "vcom-probe"))]
fn shutdown_failure_line(step: &str, error: &dyn core::fmt::Debug) -> alloc::string::String {
    alloc::format!("panel: shutdown failed step={step} error={error:?}")
}

/// The VCOM sweep a diagnostic build runs: `TEXET_VCOM_SWEEP=<steps>`.
///
/// Nothing at all when the variable is unset — the ui build keeps its single
/// frame — and a value that does not parse is treated as unset rather than as
/// a sweep of no steps.
#[allow(dead_code)] // used on the board; the host build compiles it out
fn vcom_sweep_steps() -> u16 {
    match option_env!("TEXET_VCOM_SWEEP") {
        Some(value) => value.trim().parse::<u16>().unwrap_or(0),
        None => 0,
    }
}

/// The validated ladder a sweep may drive — step 0 plus at most 16 one-unit
/// steps, every level inside the panel's own band.
///
/// The ladder is checked **before the first frame**, so a malformed sweep
/// cannot program a level the glass cannot take halfway through a series.
/// A bare `u16` step count used to be accepted as-is, and `base - 10·step`
/// could cross zero and wrap when cast — the ladder is finite and checked
/// now. Compiled only when the series is admitted (`vcom-sweep`).
#[cfg(feature = "vcom-sweep")]
fn vcom_sweep_ladder() -> Result<([i32; 17], usize), &'static str> {
    const MAX_STEPS: u16 = 16;
    let steps = vcom_sweep_steps();
    if steps > MAX_STEPS {
        return Err("the sweep is longer than the validated maximum of 16 steps");
    }
    let base = VCOM_MV as i32;
    let mut levels = [0i32; 17];
    let mut count = 0;
    for step in 0..=steps {
        let level = base - 10 * i32::from(step);
        if level < i32::from(PANEL_VCOM_MV_MIN) || level > i32::from(PANEL_VCOM_MV_MAX) {
            return Err("a sweep level leaves the panel's VCOM band");
        }
        levels[count] = level;
        count += 1;
    }
    Ok((levels, count))
}

/// Drives the panel **with the rail around it**, in the one order.
///
/// 0. prepare the controller and program scan timing; no panel GPIO changes;
/// 1. the **rail** comes up — the factory's probe, then `ENABLE = 0xAF`;
/// 2. the **VCOM voltage** is programmed and the chip's own ready bit is
///    waited for;
/// 3. the **panel's power lines** come up;
/// 4. the **frame** is driven;
/// 5. the **rail** goes down — `ENABLE = 0x6F`, the settle, `0x4F`;
/// 6. the **panel's power lines** go down.
///
/// This is the **factory's own order** on both edges
/// (`research/unknown-aspects-wave2/VCOM-ORDER.md` §2): the rail is first
/// when the panel comes up **and** first when it goes down. The panel is
/// therefore never left with the high voltage applied while its own supply
/// is already off — the failure the factory's rule exists to prevent
/// (`E-252`).
///
/// The panel and the rail go down **whatever the frame did**: a failed frame
/// must not leave the high-voltage rail up. The same holds for a failed
/// bring-up — the rail goes back down there too.
///
/// **Neither shutdown result is dropped.** The caller gets the drive's own
/// error; a way down that failed beside it is named on the console first
/// (docs/review.md item 5).
#[cfg(not(feature = "vcom-probe"))]
pub fn drive_with_rail<R, S, P>(
    rail: &mut R,
    state: &mut S,
    panel: &mut P,
    vcom_mv: u16,
) -> Result<(), DriveError<R::Error, P::Error>>
where
    R: VcomRail,
    S: BoardState,
    P: PowerPath,
    // The way down's own failures are printed beside the drive's, so their
    // values have to be sayable (docs/review.md item 5).
    R::Error: core::fmt::Debug,
    P::Error: core::fmt::Debug,
{
    // The board's **power state** comes first — before the rail, and so
    // before the chip: the factory's chip was in that state when it
    // answered, and a chip whose supply is not up does not answer (`E-309`).
    state.establish();

    // Before the TPS65185 power edge, after the board's initial state.
    if let Err(error) = panel.prepare_controller() {
        if let Err(shutdown) = panel.power_down() {
            note(&shutdown_failure_line("panel", &shutdown));
        }
        return Err(DriveError::Panel(error));
    }

    let drive = (|| {
        // The **power edge** — the factory probe's own first move, and the one
        // step the drive path lost when `init()` was split into `power_edge()`
        // and `identify()` (`E-400`). Without it the chip is never powered, its
        // I²C interface stays dead and its first transaction comes back `NACK`
        // (`E-291`) — which is exactly what Board40's console printed.
        rail.power_edge().map_err(DriveError::Rail)?;

        // The factory's own gap between the edge and the chip's first
        // transaction — its panel power line comes up at 0.563 s and it reads the
        // chip at 1.105 s (`E-394`). The probe has always held it; the drive path
        // did not, and Board44 is the run that showed the difference matters
        // (`E-404`).
        rail.edge_settle_ms(EDGE_SETTLE_MS)
            .map_err(DriveError::Rail)?;

        rail.power_on().map_err(DriveError::Rail)?;

        // The chip's own word **immediately after power_on**, before anything else
        // touches it. Three readings in the log are what turn "the mask is gone"
        // into "the mask is gone after **this** step": board57 could only see the
        // end of the sequence, where the VCOM code was intact and the mask was not.
        panel.rail_ready(rail, "after power_on");

        rail.program_vcom(vcom_level(vcom_mv))
            .map_err(DriveError::Rail)?;

        // **The chip is asked what it is doing, while its rails are up.** Every
        // step above was reported as taken, but a taken write is a claim about the
        // bus: an EBC can complete a frame and the glass still not move if the
        // part's own rails never came up. This is the panel's moment to look
        // (`E-405`: `power_good` is `0xFA` when they are up, `0x00` when down).
        panel.rail_ready(rail, "after program");

        // The panel's power lines come up. If that fails, the rail must still go
        // back down: a failed bring-up must not leave the high voltage on.
        panel.power_up().map_err(DriveError::Panel)?;

        // **...and once more after the panel's own power lines came up.** Those
        // pins (the enable line among them) are driven by `power_up`, and a drive
        // of that line is another power edge — which is what clears the part's
        // registers (`E-291`). So the mask is asserted again, right before the
        // frame, and the chip is asked whether the rails are up *now*.
        // ...and then **wait**, because a frame started inside the rails' own ramp
        // drives the glass while its bias is still moving. Board63 proved the point
        // the hard way: `power_good` came up at 78.685 s and the frame started at
        // 78.697 s — twelve milliseconds — and the picture came out streaked and
        // half-erased instead of a page. The hold is the factory's own gap between
        // powering the panel and using it.
        panel.rail_ready(rail, "before frame");
        let _ = rail.edge_settle_ms(EDGE_SETTLE_MS);
        panel.rail_ready(rail, "after settle");

        // **The VCOM sweep** (`TEXET_VCOM_SWEEP=<steps>`, diagnostic builds
        // only). Each step lowers the VCOM code by one unit — ten millivolts —
        // and drives *the same frame* again, so the only thing that changes
        // between the photographs is the panel's common voltage.
        //
        // The chip's own mask is written again before every frame: our program
        // path produces a power edge, and the part clears its registers on one
        // (`E-291`). Without that, the sweep would change the voltage and the
        // mask at once, and a change in the glass could belong to either.
        // **The multi-point series is prepared, not admitted.**
        //
        // The plan admits it only when both preconditions are established:
        // the PMIC programming is not an irreversible operation, and a lost
        // observation can stop the next point (a bounded wait for the
        // capture's acknowledgement). The second is not implemented — the
        // watcher only tails the log — so no board image carries the
        // `vcom-sweep` feature, and `TEXET_VCOM_SWEEP` alone drives exactly
        // the one frame it always drove. The validated code below is kept
        // compiled for review behind that feature, never for a night run.
        #[cfg(not(feature = "vcom-sweep"))]
        {
            if vcom_sweep_steps() > 0 {
                note(
                    "vcom sweep: prepared but not admitted (PMIC and capture-ack preconditions unmet); driving one frame",
                );
            }
            panel.frame().map_err(DriveError::Panel)
        }
        #[cfg(feature = "vcom-sweep")]
        {
            let (levels, count) = match vcom_sweep_ladder() {
                Ok(ladder) => ladder,
                Err(reason) => {
                    // **Before the first frame.** A ladder that leaves the
                    // panel's band or overflows the step count is refused as
                    // a whole: no point of it is driven.
                    note(&alloc::format!("vcom sweep refused: {reason}"));
                    return Err(DriveError::Sweep(reason));
                }
            };
            for (step, &level) in levels[..count].iter().enumerate() {
                let code = vcom_code(level as u16);
                if step > 0 {
                    // `program_vcom` speaks the rail's own convention: the level
                    // is **negative** millivolts (`vcom_level`), and the code is
                    // `(-level) / 10` (`vcom_code`). Passing a positive number
                    // here would program a different voltage altogether.
                    rail.program_vcom(-level).map_err(DriveError::Rail)?;
                    rail.power_on().map_err(DriveError::Rail)?;
                    // The settle is a **step of the series**: a failed delay
                    // ends it instead of driving the next frame at an unknown
                    // bias.
                    rail.edge_settle_ms(EDGE_SETTLE_MS)
                        .map_err(DriveError::Rail)?;
                    panel.rail_ready(rail, "sweep");
                }
                // **What the chip holds, not what was written.** A photograph
                // of a point whose code did not land is evidence of neither
                // this voltage nor the last one.
                match rail.registers() {
                    Some(r) if r.vcom_code() == code && r.power_is_good() => {}
                    Some(r) => {
                        note(&alloc::format!(
                            "vcom sweep stop step={step}: chip holds code={} enable=0x{:02X} power_good=0x{:02X}",
                            r.vcom_code(),
                            r.enable,
                            r.power_good
                        ));
                        return Err(DriveError::Sweep(
                            "the chip does not hold the code that was written",
                        ));
                    }
                    None => {
                        note(&alloc::format!(
                            "vcom sweep stop step={step}: the chip did not answer a read-back"
                        ));
                        return Err(DriveError::Sweep("the chip did not answer a read-back"));
                    }
                }
                note(&alloc::format!(
                    "vcom sweep step={step} code={code} mv={level} held"
                ));
                panel.frame().map_err(DriveError::Panel)?;
                note(&alloc::format!("PHOTO vcom-{level}"));
                rail.edge_settle_ms(crate::display::photo_pause_ms() as u32)
                    .map_err(DriveError::Rail)?;
            }
            Ok(())
        }
    })();

    // The factory's way down: **the rail first**, then the panel's power
    // lines — and **both of them**, whatever the frame did.
    let rail_down = rail.power_off();
    let panel_down = panel.power_down();

    // **Neither result is dropped.** Only one error can be returned, so each
    // failure is named on the console before the drive's own error leaves
    // (docs/review.md item 5).
    if let Err(error) = &rail_down {
        note(&shutdown_failure_line("rail", error));
    }
    if let Err(error) = &panel_down {
        note(&shutdown_failure_line("panel", error));
    }

    drive?;
    rail_down.map_err(DriveError::Rail)?;
    panel_down.map_err(DriveError::Panel)?;
    Ok(())
}

/// Drives the panel **with the rail around it** — in the **probe mode**
/// (`vcom-probe`) the panel is not driven at all.
///
/// The probe **replaces** the whole drive: the **rail** up, the **VCOM**
/// programmed and read back, the rail held up for the measurement window,
/// the rail down — and the **panel is never touched**: no power lines, no
/// EBC write, no frame, no panel excitation of any kind. That is the point
/// of the mode: the VCOM voltage is still `UNKNOWN`, so the rail may be
/// brought up to be **measured**, but the panel may not be driven with an
/// unverified bias.
///
/// The console carries the whole story — see [`vcom_probe`] — and the
/// failure modes are the bus's own: if the rail does not come up or the
/// chip does not answer, the probe says so, brings the rail back down and
/// reports the error.
#[cfg(feature = "vcom-probe")]
pub fn drive_with_rail<S, P>(
    rail: &mut VcomHw,
    state: &mut S,
    panel: &mut P,
    vcom_mv: u16,
) -> Result<(), DriveError<VcomHwError, P::Error>>
where
    S: BoardState,
    P: PowerPath,
{
    // The panel is not part of this mode: it is never powered up, never
    // driven and never powered down.
    let _ = panel;

    let mut console = probe_console();
    let mut out = crate::uart::UartWriter::new(&mut console);
    let mut delay = BoardDelay;
    vcom_probe(rail, state, &mut delay, &mut out, vcom_mv).map_err(DriveError::Rail)
}

/// The **host** tests of this module.
///
/// The test file lives in `tests/` — next to the crate's other integration
/// tests — and is pulled in here as a **module**, so that the gate that
/// actually runs (`cargo test --lib`, `scripts/check-kernel-tests.sh`)
/// executes it.
#[cfg(test)]
#[path = "../tests/vcom_hw.rs"]
mod vcom_hw_tests;

/// The host tests of what the review found unrecorded (`docs/review.md` 4-5).
#[cfg(all(test, not(feature = "vcom-probe")))]
mod shutdown_guard_tests {
    use super::*;
    use std::cell::Cell;
    use std::rc::Rc;

    /// One fake for both sides: the rail's and the panel's way down both
    /// fail, and both count themselves in the same counter.
    struct Fakes {
        downs: Rc<Cell<u32>>,
    }

    impl VcomRail for Fakes {
        type Error = &'static str;
        fn power_on(&mut self) -> Result<(), Self::Error> {
            Ok(())
        }
        fn power_off(&mut self) -> Result<(), Self::Error> {
            self.downs.set(self.downs.get() + 1);
            Err("the rail's ENABLE did not come down")
        }
        fn program_vcom(&mut self, _level: i32) -> Result<(), Self::Error> {
            Ok(())
        }
    }

    impl PowerPath for Fakes {
        type Error = &'static str;
        fn prepare_controller(&mut self) -> Result<(), Self::Error> {
            Ok(())
        }
        fn power_up(&mut self) -> Result<(), Self::Error> {
            Ok(())
        }
        fn frame(&mut self) -> Result<(), Self::Error> {
            Err("the frame did not complete")
        }
        fn power_down(&mut self) -> Result<(), Self::Error> {
            self.downs.set(self.downs.get() + 1);
            Err("the panel's power lines stayed up")
        }
    }

    struct NoState;

    impl BoardState for NoState {
        fn establish(&mut self) {}
    }

    /// **Both ways down are attempted, and the frame's own error survives** a
    /// rail and a panel that failed after it (`docs/review.md` 5).
    #[test]
    fn a_failed_shutdown_keeps_the_frames_own_error() {
        let downs = Rc::new(Cell::new(0));
        let mut rail = Fakes {
            downs: Rc::clone(&downs),
        };
        let mut panel = Fakes {
            downs: Rc::clone(&downs),
        };

        let outcome = drive_with_rail(&mut rail, &mut NoState, &mut panel, 4_700);

        assert_eq!(downs.get(), 2, "both ways down were attempted");
        assert_eq!(
            outcome,
            Err(DriveError::Panel("the frame did not complete")),
            "the frame's error is the one returned"
        );
    }

    /// A planned frame is not a driven one (`docs/review.md` 4).
    #[test]
    fn a_frame_that_did_not_complete_is_not_done() {
        let report = |frame_done: bool| crate::display::HwReport {
            mode_id: 3,
            staged_chunks: 54,
            staged_bytes: 54 * 64,
            table: Default::default(),
            frame_done,
            refresh_ns: None,
            message: None,
        };

        assert!(!frame_completed(Some(&report(false)), true));
        assert!(frame_completed(Some(&report(true)), false));
        assert!(frame_completed(None, true));
    }
}
