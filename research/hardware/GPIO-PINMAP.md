# GPIO pinmap — teXet TB-176FL

**Updated 2026-11-05.** The earlier version of this file said that no
concrete pin assignments were recoverable from the firmware image. That is no
longer true: the RK29 SDK has no device tree, so the board's pin usage is
**compiled into the factory kernel**, and it reads out cleanly (`E-169`,
`E-172`, `E-175`, `E-177`).

## The numbering

`GPIO number = port * 32 + pin index`, where the index inside a port runs
A = 0-7, B = 8-15, C = 16-23, D = 24-31. The kernel's own names confirm it:
`RK29_PIN5_PD2` → 5·32 + 26 = **186**, and `RK29_PIN6_PB0` → 6·32 + 8 =
**200** — the numbers the factory's code uses.

The kernel also carries the SoC's **GPIO mux table**: a string per pin naming
the functions it can carry (`gpio0b5_ebcvcom_smcblsn0_name`,
`gpio2a5_uart1sout_name`, …). It says what a pin *can* do; the board's choice
is what the drivers request by name.

## What the board uses

| pin | number | what | where it comes from |
|---|---|---|---|
| `gpio2a5` | 2·32+5 = 69 | **UART1 TX** — the console | the mux table |
| `gpio2a4` | 68 | **UART1 RX** | the mux table |
| `gpio1a7` / `gpio1a6` | 55 / 54 | **I²C1 SCL / SDA** — the RTC, the touch, the PMIC | the mux table |
| `gpio1b5` | 53 | **PWM0** — the front light's brightness | the mux table + the backlight driver |
| `gpio0b5` | 13 | **EBC VCOM** (the panel's high-voltage drive) | the mux table |
| `gpio0b7` / `gpio0b6` | 15 / 14 | **EBC gate-drive output enable** / **source-drive shift** | the mux table |
| `gpio0b4` / `gpio0b3` | 12 / 11 | **EBC border 1 / border 0** | the mux table |
| `gpio0b0..0b2` | 8..10 | **EBC source-drive chip-enable 0..2** | the mux table |
| `gpio0c0..0c7` | 16..23 | **EBC data 8..15** (`smcdata8..15`) | the mux table |
| `gpio5c0..5c7` | 160..167 | **EBC data 0..7** (`smcdata0..7`) | the mux table |
| `gpio4b0..4b7` | 136..143 | **NAND data 8..15** (`flashdata8..15`) | the mux table |
| `gpio0d2..0d7` | 26..31 | **NAND chip selects 1..6** | the mux table |
| `gpio1a0` | 32 | **NAND chip select 7** | the mux table |

## What the drivers request by name

| number | name | what | where |
|---|---|---|---|
| 0xCA = 202 | `GPIO_WIFI_POWER` | the Wi-Fi power rail | the board init |
| 0x81 = 129 | `charge led` | the charge LED | the board init |
| 200 | `phy_power_en` | the PHY's power enable | `RK29_PIN6_PB0` |
| 186 | `RK29_PIN5_PD2` | the **panel's power line** — **active low** | `ebc_power_off` |
| 152 | `FB_LCD_CABC_EN_PIN` | the panel's backlight enable | `ebc_power_on` |
| 209 | `papyrus-vcom-ctl` | the e-paper VCOM control (the TPS65185's line) | `ebc_power_on` |
| 217 | `papyrus-pwr` | the e-paper power chip's enable | `papyrus_probe` |
| 205 | — | the **touch controller's reset** | the touch driver (hardcoded) |
| 2 | — | the **touch controller's IRQ** | the touch driver (hardcoded) |
| 130 | — | the battery's "low" flag | the battery driver |
| 131 | — | the charger's "ok" flag | the battery driver |

## Still unknown

* Which way the **touch** controller is mounted relative to the panel — its
  coordinate space is landscape 800 × 600 while the panel is portrait
  600 × 800, so the two are a quarter turn apart (`research/hardware/
  TOUCH-PROTOCOL.md` §5).
* The **front light's** brightness steps and the PWM period: the driver
  polls every 100 ms with a ceiling of 52, but the mapping from the
  brightness value to the duty is not in the firmware.
* The **Wi-Fi chip** and its own pins: only the power rail is visible here.
