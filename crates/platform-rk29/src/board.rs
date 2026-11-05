//! The board's own configuration, read out of the factory kernel.
//!
//! The Rockchip RK29 SDK has **no device tree**: every I2C client, every
//! GPIO and every power rail the board uses is a static structure compiled
//! into the board file of the kernel the book actually runs (evidence
//! `E-144`). This module is those structures as code — the facts, with the
//! evidence that produced them.
//!
//! Nothing here writes to hardware. The I2C addresses are facts about the
//! *board's* wiring; the bus numbers are the ones the board's own init
//! function passes to the registration helper.
//!
//! Evidence: `research/kernel/BOARD-CONFIG.md`, `tools/kernel-recover/
//! recover_board_config.py` (the tool re-measures the file -> address
//! mapping against the kernel's own symbol table and fails if the decoded
//! table disagrees with the one below).

/// A 7-bit I2C address, as the board's client table stores it.
pub type I2cAddr = u8;

/// The board's I2C clients, in the order the client table holds them.
///
/// The table is a run of 0x28-byte records in the kernel's `.rodata`: a
/// 16-byte name, the 7-bit address at +0x16, a data pointer at +0x18 and a
/// flags word at +0x20. The board init registers four of the five rows;
/// the fifth (`encrypt`) is claimed elsewhere in the tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct I2cClient {
    /// The kernel's name for the device, e.g. `"cytts_touch"`.
    pub name: &'static str,
    /// The 7-bit I2C address.
    pub addr: I2cAddr,
    /// The I2C bus the board's init registers it on, if it registers it at
    /// all.
    pub bus: Option<u8>,
    /// The record's flags word.
    pub flags: u32,
}

/// The I2C bus the board's RTC, the touch controller and the PMIC sit on.
pub const I2C_BUS_1: u8 = 1;

/// The I2C bus the e-paper power chip sits on.
pub const I2C_BUS_2: u8 = 2;

/// The real-time clock: a Micro Crystal HYM8563 on bus 1.
pub const RTC_HYM8563: I2cClient = I2cClient {
    name: "rtc_hym8563",
    addr: 0x51,
    bus: Some(I2C_BUS_1),
    flags: 3,
};

/// The e-paper power/VCOM chip: a Texas Instruments **TPS65185** on bus 2.
///
/// The TPS65185 is an e-paper display driver (source and gate outputs) with
/// a PMIC (dual-rail VCOM) built in — which is why the board has it at all.
pub const TPS65185: I2cClient = I2cClient {
    name: "tps65185",
    addr: 0x68,
    bus: Some(I2C_BUS_2),
    flags: 0,
};

/// The touch controller: a Cypress/Infinite **InTouch (CYTOPS)** part on
/// bus 1.
///
/// The kernel ships exactly one touch driver — `cytts_touch`, whose working
/// symbols are named `inferpoint_*` — and no ft5x, cst, sitronix, goodix,
/// ilitek or elan driver at all, so the family is not in doubt. The exact
/// part number is not: it is read from the chip at probe time, and the
/// factory firmware does not state it.
pub const CYTTS_TOUCH: I2cClient = I2cClient {
    name: "cytts_touch",
    addr: 0x71,
    bus: Some(I2C_BUS_1),
    flags: 2,
};

/// The power management / charger IC: an **ACT8931** on bus 1.
pub const ACT8931: I2cClient = I2cClient {
    name: "act8931",
    addr: 0x5B,
    bus: Some(I2C_BUS_1),
    flags: 0,
};

/// The OEM's own "encrypt" device on bus 1's address space — the chip that
/// carries the VCOM voltage state.
///
/// The kernel's driver for it lives in `drivers/hwmon/encrypt/` and its
/// messages name the VCOM voltage levels (`vcom_voltalge1` … `vcom_voltalge5`)
/// and the ioctl that selects them (`IOCTL_VCOM_VOLTAGE_STATE`).
pub const ENCRYPT: I2cClient = I2cClient {
    name: "encrypt",
    addr: 0x3D,
    bus: None,
    flags: 0,
};

/// The board's I2C client table, in table order.
pub const I2C_CLIENTS: [I2cClient; 5] = [RTC_HYM8563, TPS65185, ENCRYPT, CYTTS_TOUCH, ACT8931];

/// A GPIO the board's init function requests by name.
///
/// The number is the kernel's own GPIO number; the *name* is the string the
/// board passes to the GPIO request call, which is what identifies the pin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GpioRequest {
    /// The kernel's GPIO number.
    pub gpio: u8,
    /// The name the board gives the pin.
    pub name: &'static str,
}

/// The GPIO that switches the Wi-Fi power rail (`GPIO_WIFI_POWER`).
pub const GPIO_WIFI_POWER: GpioRequest = GpioRequest {
    gpio: 0xCA,
    name: "GPIO_WIFI_POWER",
};

/// The GPIO that drives the charge LED.
pub const GPIO_CHARGE_LED: GpioRequest = GpioRequest {
    gpio: 0x81,
    name: "charge led",
};

/// The GPIOs the board's init function requests.
pub const GPIO_REQUESTS: [GpioRequest; 2] = [GPIO_WIFI_POWER, GPIO_CHARGE_LED];

/// A pin of the E-Ink (EBC) controller's bus and control lines, as the
/// kernel's own GPIO mux table names it.
///
/// The table gives every pin the *functions* it can carry. The E-Ink
/// entries are the ones that matter here: the panel is not wired to a
/// proprietary bus but to the SoC's **SMC (asynchronous memory) interface**
/// — `smcaddr0..6`, `smcdata0..15`, `smcblsn0/1`, `smcwen`, `smcadvn`,
/// `smcoen` — with the EBC controller's own control lines multiplexed onto
/// the same pins. Twenty-eight pins carry an `ebc` function.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EbcPin {
    /// The kernel's name for the pin, e.g. `"gpio0b5"`.
    pub pin: &'static str,
    /// The E-Ink function the pin carries.
    pub function: &'static str,
}

/// The E-Ink controller's VCOM line — `gpio0b5`, muxed as `ebcvcom`.
///
/// The same pin can also be `smcblsn0`, the SMC bus's first chip select.
pub const EBC_PIN_VCOM: EbcPin = EbcPin {
    pin: "gpio0b5",
    function: "ebcvcom",
};

/// The E-Ink controller's gate-drive output enable — `gpio0b7`, `ebcgdoe`.
pub const EBC_PIN_GDOE: EbcPin = EbcPin {
    pin: "gpio0b7",
    function: "ebcgdoe",
};

/// The E-Ink controller's source-drive shift line — `gpio0b6`, `ebcsdshr`.
pub const EBC_PIN_SDSHR: EbcPin = EbcPin {
    pin: "gpio0b6",
    function: "ebcsdshr",
};

/// The E-Ink controller's first border line — `gpio0b4`, `ebcborder1`.
pub const EBC_PIN_BORDER1: EbcPin = EbcPin {
    pin: "gpio0b4",
    function: "ebcborder1",
};

/// The E-Ink controller's second border line — `gpio0b3`, `ebcborder0`.
pub const EBC_PIN_BORDER0: EbcPin = EbcPin {
    pin: "gpio0b3",
    function: "ebcborder0",
};

/// The E-Ink controller's source-drive chip-enable lines, `gpio0b0..0b2`
/// (`ebcsdce0..2`), which also carry the SMC address lines.
pub const EBC_PIN_SDCE: [EbcPin; 3] = [
    EbcPin {
        pin: "gpio0b0",
        function: "ebcsdce0",
    },
    EbcPin {
        pin: "gpio0b1",
        function: "ebcsdce1",
    },
    EbcPin {
        pin: "gpio0b2",
        function: "ebcsdce2",
    },
];

/// The E-Ink controller's source-drive output enable — `gpio0d0`,
/// `ebcsdoe` (the bus's address-valid line).
pub const EBC_PIN_SDOE: EbcPin = EbcPin {
    pin: "gpio0d0",
    function: "ebcsdoe",
};

/// The E-Ink controller's gate-drive clock — `gpio0d1`, `ebcgdclk`.
pub const EBC_PIN_GDCLK: EbcPin = EbcPin {
    pin: "gpio0d1",
    function: "ebcgdclk",
};

/// The E-Ink controller's source-drive output — `gpio0c0`, `ebcgdsp`.
pub const EBC_PIN_GDSP: EbcPin = EbcPin {
    pin: "gpio0c0",
    function: "ebcgdsp",
};

/// The E-Ink controller's gate-drive line 1 — `gpio0c1`, `ebcgdr1`.
pub const EBC_PIN_GDR1: EbcPin = EbcPin {
    pin: "gpio0c1",
    function: "ebcgdr1",
};

/// The panel's control lines, as the kernel names them.
pub const EBC_PINS: [EbcPin; 11] = [
    EBC_PIN_VCOM,
    EBC_PIN_GDOE,
    EBC_PIN_SDSHR,
    EBC_PIN_BORDER1,
    EBC_PIN_BORDER0,
    EBC_PIN_SDOE,
    EBC_PIN_GDCLK,
    EBC_PIN_GDSP,
    EBC_PIN_GDR1,
    EBC_PIN_SDCE[0],
    EBC_PIN_SDCE[1],
];

/// The width of the panel's data bus, in bits.
///
/// The mux table shows the SMC data lines `smcdata0..7` on `gpio5c0..5c7`
/// and `smcdata8..15` on `gpio0c0..0c7` — sixteen lines in all.
pub const EBC_DATA_BUS_BITS: u8 = 16;

/// The width of the panel's address bus, in bits.
///
/// Seven address lines: `smcaddr0..3` on `gpio0b0..0b3`, `smcaddr4` on
/// `gpio0d1`, `smcaddr5` on `gpio5d0` and `smcaddr6` on `gpio5d1`.
pub const EBC_ADDRESS_BUS_BITS: u8 = 7;

/// The touch controller's family, as the kernel names it.
pub const TOUCH_DRIVER: &str = "cytts_touch";

/// The VCOM voltage levels the OEM's driver can select.
pub const VCOM_VOLTAGE_LEVELS: u8 = 5;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_i2c_addresses_are_the_ones_the_datasheets_give() {
        // Three of the four registered clients are cross-checked against
        // their own datasheets: HYM8563 = 0x51, TPS65185 = 0x68,
        // ACT8931 = 0x5B. The touch controller's 0x71 is the board's own
        // number; the CYTOPS family is checked by the driver, not by the
        // address.
        assert_eq!(RTC_HYM8563.addr, 0x51);
        assert_eq!(TPS65185.addr, 0x68);
        assert_eq!(ACT8931.addr, 0x5B);
        assert_eq!(CYTTS_TOUCH.addr, 0x71);
        assert_eq!(ENCRYPT.addr, 0x3D);
    }

    #[test]
    fn every_address_is_a_seven_bit_address() {
        for client in I2C_CLIENTS {
            assert!(
                client.addr < 0x80,
                "{} has an address that is not 7-bit",
                client.name
            );
        }
    }

    #[test]
    fn the_e_paper_chip_is_on_its_own_bus() {
        // The RTC, the touch controller and the PMIC are on bus 1; the
        // e-paper power chip is on bus 2.
        assert_eq!(CYTTS_TOUCH.bus, Some(I2C_BUS_1));
        assert_eq!(RTC_HYM8563.bus, Some(I2C_BUS_1));
        assert_eq!(ACT8931.bus, Some(I2C_BUS_1));
        assert_eq!(TPS65185.bus, Some(I2C_BUS_2));
        // "encrypt" is not registered by the board init at all.
        assert_eq!(ENCRYPT.bus, None);
    }

    #[test]
    fn the_client_names_are_unique() {
        for (i, a) in I2C_CLIENTS.iter().enumerate() {
            for b in I2C_CLIENTS.iter().skip(i + 1) {
                assert_ne!(a.name, b.name);
                assert_ne!(a.addr, b.addr, "{} and {} share an address", a.name, b.name);
            }
        }
    }

    #[test]
    fn the_gpio_requests_carry_the_numbers_the_kernel_uses() {
        assert_eq!(GPIO_WIFI_POWER.gpio, 0xCA);
        assert_eq!(GPIO_CHARGE_LED.gpio, 0x81);
    }

    #[test]
    fn the_ebc_pins_are_distinct_and_named() {
        for (i, a) in EBC_PINS.iter().enumerate() {
            assert!(a.pin.starts_with("gpio0"));
            assert!(a.function.starts_with("ebc"));
            for b in EBC_PINS.iter().skip(i + 1) {
                assert_ne!(a.pin, b.pin);
                assert_ne!(a.function, b.function);
            }
        }
    }

    #[test]
    fn the_panel_bus_is_sixteen_bits_wide() {
        assert_eq!(EBC_DATA_BUS_BITS, 16);
        assert_eq!(EBC_ADDRESS_BUS_BITS, 7);
    }
}
