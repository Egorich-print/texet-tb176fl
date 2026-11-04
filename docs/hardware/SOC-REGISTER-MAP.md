# SoC Register Map — RK2906 (PROVISIONAL; addresses mined from the RK2918 tree)

> ⚠️ **SoC correction (2026-11-03, teardown):** the SoC on this board is a **Rockchip
> RK2906** — `VERIFIED`, from the chip's top mark `Rockchip RK2906 APSB284 1347` —
> **not** an RK2918. RK2906 and RK2918 are different dies, so every address mined
> from the public RK2918 tree is *RK2918-flavoured* and unconfirmed for this board.
> The NAND is a **Micron 4 GB x8 MLC TSOP-48**, the DRAM is **256 MiB**, and the
> board carries `TX/RX/3.3V/GND` serial-console pads. Full evidence:
> `research/device/TEARDOWN-EVIDENCE.md`; index rows `E-002b`, `E-008b`, `E-029b`,
> `E-090`–`E-095`.

**Honest statement first (ADR 0009, E-048):** the factory firmware image does NOT contain the
RK2918 peripheral base addresses, and there is no physical device to read them from. No numeric
base address in this repository is VERIFIED against this device. The `rk2918` Cargo feature is
off by default and `firmware/kernel` only *compiles* it; nothing writes a register.

If a value below is marked `PROVISIONAL`, it comes from public RK29xx documentation only and MUST
NOT be used to write to hardware. If it is marked `UNKNOWN`, no value exists at all.

## Peripheral blocks evidenced to exist (presence, not address)

Confirmed by kernel strings / driver names in SRC-IMG (VERIFIED presence unless noted). Bases
are **not** recovered from the image.

| Block | Evidence in image | Status of base address |
|---|---|---|
| UART (`ttyS1`, 115200n8n) | console in CMDLINE; `rk29` path strings | base `0x11000000` = PROVISIONAL only (E-049); label `RK29_UART0_BASE_PROVISIONAL` in kernel source |
| GPIO controller (7 banks A..G) | `rk29_gpio_irq_setup` (offset `0x4c18ad`) | base UNKNOWN (E-048) |
| I2C controllers (`rk29_i2c.0`, `.1`) | kernel strings | base UNKNOWN |
| SPI0 / SPI1 (not the panel path) | `GPIO2c0-2c3` / `GPIO2c4-2c7` by pin-mux name (E-100); the **panel** path is the EBC's 8-bit parallel bus on GPIO0 (E-102) | base UNKNOWN |
| ADC | not evidenced | base UNKNOWN |
| EBC / EPD display engine (`rk29_ebc`, `rk29fb`) | `rk29fb_probe`, `rk29_ebc_set_auto_power_off` (offset `0x43e270`) | base UNKNOWN |
| VPU service (`VPU_SERVICE`, `vpu_mem`) | `arch/arm/mach-rk29/vpu_mem.c` strings (offset `0x4c211e`+) | base UNKNOWN |
| GPU (`Galcore` / Vivante) | `galcore.baseAddress` runtime param | base INFERRED configurable; not a fixed map |
| USB OTG (`dwc_otg`) | driver strings (offset `0x447a05`) | base UNKNOWN |
| Backlight (`rk28_bl`) | `/sys/class/backlight/rk28_bl/brightness` | base UNKNOWN |
| Power management (PMIC TPS65185 over I2C) | `pmic-tps65185-i2c.c` strings | bus address / I2C base UNKNOWN |
| SDMMC (if present) | not evidenced (no `sdio` strings decoded) | base UNKNOWN |
| Timers / system controller | not evidenced | base UNKNOWN |
| Interrupt controller | not evidenced | base UNKNOWN |

## Explicitly PROVISIONAL numeric values

Two published values are carried anywhere in this repo, and they are labelled:

```
RK29_UART0_BASE_PROVISIONAL = 0x20030000   // E-049, RK29xx tree rk29_iomap.h:143 (APB window)
RK29_UART1_BASE_PROVISIONAL = 0x20060000   // E-049, rk29_iomap.h:182 — the console UART (ttyS1)
```

Compiled only behind the `rk2918` feature (OFF by default). **Corrected 2026-11-03:** the
previous value `0x11000000` was wrong for this platform — in the RK29 IO map `0x11000000`
is **SMC Bank0**, not a UART. The UARTs sit in the APB window (physical `0x20000000`,
640 KiB). `ttyS1` is **UART1**: the tty index is the Linux platform-device id
(`rk_serial.c:1746`), and `rk29_device_uart1` has `.id = 1` (`devices.c:405-412`).

The console UART is also the one wired to the board's `TX`/`RX` test pads
(`E-091`) — so this constant is the one that matters for bring-up. It remains
**PROVISIONAL** for this board: no RK2906 TRM is published (`E-099`), and the
RK2906/RK2918 relationship is family-level, not die-verified. Nothing is written
to it (ADR 0009).

## What is NOT here (on purpose)

- A table of "RK2918 registers and their addresses". That would be fabrication.
- Any clock/PWM/timer divider constant or bitmask.
- EPD controller register map/commands (`docs/research/EINK-RESEARCH.md` states UNKNOWN).

## How to resolve (Q-002)

1. Boot stock Android on the real device; read `/proc/iomem` and `/sys/kernel/debug/...`.
2. Capture rk29 board file (`arch/arm/mach-rk29/board-rk29sdk.c` or similar) from the device's
   kernel source or `/system` partition for `rk29_mux_api_set` and `#define ..._BASE`.
3. Cross-check against the RK2918 TRM / mainline `arch/arm/mach-rockchip`.
4. Update this document and the kernel `rk2918` feature in the same change, citing device evidence.
   Until then: PROVISIONAL or UNKNOWN only.
