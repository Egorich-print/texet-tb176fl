# GPIO Pinmap — teXet TB-176FL (RK2906)

> ⚠️ **SoC correction (2026-11-03, teardown):** the SoC on this board is a **Rockchip
> RK2906** — `VERIFIED`, from the chip's top mark `Rockchip RK2906 APSB284 1347` —
> **not** an RK2918. RK2906 and RK2918 are different dies, so every address mined
> from the public RK2918 tree is *RK2918-flavoured* and unconfirmed for this board.
> The NAND is a **Micron 4 GB x8 MLC TSOP-48**, the DRAM is **256 MiB**, and the
> board carries `TX/RX/3.3V/GND` serial-console pads. Full evidence:
> `research/device/TEARDOWN-EVIDENCE.md`; index rows `E-002b`, `E-008b`, `E-029b`,
> `E-090`–`E-095`.

> ✅ **Updated 2026-11-04: the pinmux table IS in the firmware.** The factory
> image's `kernel` partition holds an **uncompressed** RKAF payload whose string
> table carries the SoC's pin-mux function names — 144 pins, one name each,
> `gpio<bank><group><bit>_<function>_name`. This document was a placeholder
> saying the table was absent; it is not. Full table and method:
> `research/hardware/RK29-PIN-FUNCTIONS.md` (index `E-100`).

Source: `research/hardware/RK29-PIN-FUNCTIONS.md`,
`research/device/TEARDOWN-EVIDENCE.md`, `research/eink/EBC-PANEL-INTERFACE.md`,
`research/EVIDENCE-INDEX.md` (E-048, E-100…E-107).

## What is known

The factory firmware confirms the RK29 SoC has **7 GPIO banks (A..G)** and sets them up at
boot via `rk29_gpio_irq_setup`:

```
rk29_gpio_irq_setup: %d gpio irqs in 7 banks    (image offset 0x4c18ad; VERIFIED)
```

And now, from the same kernel binary, the **per-pin function names** (144 of them).

### The E-Ink block — GPIO0 (22 pins)

The EBC (E-Ink bridge controller) takes over GPIO0. The panel interface is an
**8-bit parallel bus**, *not* SPI (`E-102`):

| pin | EBC function | also muxable as |
|---|---|---|
| GPIO0b0 | `ebcsdce0` | `smcaddr0` / `hostdata0` |
| GPIO0b1 | `ebcsdce1` | `smcaddr1` / `hostdata1` |
| GPIO0b2 | `ebcsdce2` | `smcaddr2` / `hostdata2` |
| GPIO0b3 | `ebcborder0` | `smcaddr3` / `hostdata3` |
| GPIO0b4 | `ebcborder1` | `smcwen` |
| GPIO0b5 | `ebcvcom` | `smcblsn0` |
| GPIO0b6 | `ebcsdshr` | `smcblsn1` / `hostint` |
| GPIO0b7 | `ebcgdoe` | `smcoen` |
| GPIO0c0 | `ebcgdsp` | `smcdata8` |
| GPIO0c1 | `ebcgdr1` | `smcdata9` |
| GPIO0c2 | `ebcsdce0` | `smcdata10` |
| GPIO0c3 | `ebcsdce1` | `smcdata11` |
| GPIO0c4 | `ebcsdce2` | `smcdata12` |
| GPIO0c5 | `ebcsdce3` | `smcdata13` |
| GPIO0c6 | `ebcsdce4` | `smcdata14` |
| GPIO0c7 | `ebcsdce5` | `smcdata15` |
| GPIO0d0 | `ebcsdoe` | `smcadvn` |
| GPIO0d1 | `ebcgdclk` | `smcaddr4` / `hostdata4` |

Plus `ebc_sddo0..7` (8 data-out lines), `ebc_sdclk`, `ebc_sdle` (latch enable),
`ebc_gdpwr0..2` (panel power), `ebc_vcom`, `ebc_border0/1` — the EBC's own
signal set.

### The rest of the board's likely routing

| Function | Pins (SoC function names) | Confidence |
|---|---|---|
| **UART0** | `GPIO1b6` uart0sin, `GPIO1b7` uart0sout, `GPIO1c1` uart0ctsn/rtsn | `VERIFIED` names (`E-101`) |
| **UART1 = factory console** (`ttyS1`) | `GPIO2a4` uart1sin, `GPIO2a5` uart1sout | `VERIFIED` names + `PARMw` cmdline (`E-101`) |
| UART2 / UART3 | `GPIO2b0`/`2b1`, `GPIO2b2`/`2b3` (+ cts/rts `GPIO2a6/a7`, `2b4/2b5`) | `VERIFIED` names |
| SPI0 / SPI1 | `GPIO2c0`–`2c3` / `GPIO2c4`–`2c7` | `VERIFIED` names |
| I²C0 / I²C1 / I²C3 | `GPIO2b6/2b7` / `GPIO1a6/1a7` / `GPIO2b4/2b5` | `VERIFIED` names |
| SDMMC0 / SDMMC1 | `GPIO1d0`–`1d7` / `GPIO1c2`–`1c7` | `VERIFIED` names |
| EMMC | `GPIO1a*`, `GPIO1b*` | `VERIFIED` names |
| NAND flash chip-selects | `GPIO0d2`–`0d7` (csn1-6), `GPIO1a0` (cs7) | `VERIFIED` names |
| Ethernet MII / RMII | `GPIO0a6`, `GPIO0a7` + RMII group | `VERIFIED` names |
| PWM0 / PWM2 / PWM3 | `GPIO1b5` / `GPIO2a3` / `GPIO1a5` | `VERIFIED` names |
| Video-in (VIP) | `GPIO1b0`–`1b4` | `VERIFIED` names |

> These are the **SoC's** function names per pin. They say what each pad *can*
> be, not what the board wired it to. Which of them the teXet board actually
> uses (and whether the console pads are UART1, UART0 or the Bluetooth UART)
> still needs the board or a live `/sys/kernel/debug/gpio`.

## Assignment table

| Function | Pin / bank | IRQ? | Polarity / level | Confidence | Source |
|---|---|---|---|---|---|
| CPU reset / power | n/a | — | — | UNKNOWN | Q-002 |
| Power key | UNKNOWN | UNKNOWN | UNKNOWN (likely active-low) | UNKNOWN | `rk29_send_power_key` (offset `0x44849e`); pin not decoded |
| **EPD / panel bus** | **GPIO0b0–GPIO0d1 (EBC 8-bit parallel)** | — | — | `VERIFIED` names, board routing `UNKNOWN` | `E-102`; `research/eink/EBC-PANEL-INTERFACE.md` |
| EPD control (VCOM / border / panel power) | `GPIO0b5` vcom, `GPIO0b3/0b4` border, `GPIO0*` gdpwr | — | UNKNOWN | `VERIFIED` names | `E-102` |
| Frontlight PWM / enable | `GPIO1b5`/`GPIO2a3`/`GPIO1a5` (pwm0/2/3 candidates) | n/a | UNKNOWN | `INFERRED` (candidates only) | `E-100`; `Q-005` |
| Touch IRQ / reset (`CYTTSP`) | UNKNOWN | UNKNOWN | UNKNOWN | UNKNOWN | Q-006 |
| Wi-Fi enable / reset (RTL8188EUS, USB) | USB-attached | n/a | UNKNOWN | INFERRED | `8188eu` strings; bus address UNKNOWN |
| SD card | `GPIO1d*` (SDMMC0) / `GPIO1c*` (SDMMC1) candidates | — | UNKNOWN | `INFERRED` (candidates only) | `E-100` |
| USB OTG ID / VBUS | DWC OTG (`dwc_otg`) | n/a | UNKNOWN | CORROBORATED | driver strings |
| **UART1 / console (`ttyS1`)** | **GPIO2a4 / GPIO2a5** | — | 115200 8N1 | `VERIFIED` | `E-101`, `E-027` |
| UART0 | GPIO1b6 / GPIO1b7 | — | UNKNOWN | `VERIFIED` names | `E-101` |
| I²C0 / I²C1 / I²C3 | GPIO2b6/b7 / GPIO1a6/a7 / GPIO2b4/b5 | — | UNKNOWN | `VERIFIED` names | `E-100` |
| SPI0 / SPI1 | GPIO2c0-2c3 / GPIO2c4-2c7 | — | UNKNOWN | `VERIFIED` names | `E-100` |

## Pinmux notes

- The RK29 pin controller is a multi-function mux: each pad can be GPIO, an
  alternate function or (for some) analog. The function names above come from
  the kernel's own pin-mux table.
- Base address of the GPIO register block is `UNKNOWN` (E-048). The public RK29
  value (if any) is NOT included here — see `docs/hardware/SOC-REGISTER-MAP.md`
  ADR 0009.
- The E-Ink controller is driven by the SoC's EBC engine (`rk29_ebc`,
  `rk29_ebc_probe`, driver version `RK29_EBC_DRIVER_VERSION_1.00`), which drives
  the 8-bit parallel bus on GPIO0 and takes its clock from `hclk_lcdc`.
- The kernel embeds a **JPEG2000 decoder** with an E-Ink-specific EBCOT path
  (`E-103`), so the panel path speaks JP2K.

## How the remaining gaps get filled

1. Put the book into recovery and read `/sys/kernel/debug/gpio` (or
   `/proc/iomem`) — it lists the pins each driver actually claimed.
2. Read the device-tree (`/proc/device-tree/`) for the board's own pin
   assignments.
3. Match the recovered SoC names against the board photo to see which pads are
   physically routed where — in particular whether the `TX`/`RX` test pads are
   UART1 (GPIO2a4/a5), UART0 (GPIO1b6/b7) or the Bluetooth UART.
4. Inspect the RK29 SDK's `arch/arm/mach-rk29/board-*.c` for the reference
   board's `rk29_mux_api_set` calls and `RK29_PIN*` macros.

Do not write to any RK2906 pad from firmware on the strength of the SoC names
alone — they are mux options, not the board's wiring (ADR 0009).

Cross-ref: `docs/hardware/HARDWARE-UNKNOWNS.md`, `docs/hardware/SOC-REGISTER-MAP.md`,
`research/hardware/RK29-PIN-FUNCTIONS.md`, `research/eink/EBC-PANEL-INTERFACE.md`.
