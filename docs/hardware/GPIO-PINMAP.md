# GPIO Pinmap — teXet TB-176FL (RK2918)

Source: `research/hardware/GPIO-PINMAP.md`, `research/hardware/HARDWARE-UNKNOWNS.md`,
`research/EVIDENCE-INDEX.md` (E-048).

## What is known

The factory firmware confirms the RK29 SoC has **7 GPIO banks (A..G)** and sets them up at
boot via `rk29_gpio_irq_setup`:

```
rk29_gpio_irq_setup: %d gpio irqs in 7 banks    (image offset 0x4c18ad; VERIFIED)
```

That is the full extent of recoverable pin information from the image. No per-pin function,
mux, or interrupt mapping is present in the carved user-space binaries or in the kernel
command line. All specific mappings below are `UNKNOWN` until the PCB / device tree /
`/proc/iomem` are inspected on the real device (`Q-002`).

## Assignment table (ALL entries UNKNOWN unless noted)

| Function | Pin / bank | IRQ? | Polarity / level | Confidence | Source |
|---|---|---|---|---|---|
| CPU reset / power | n/a | — | — | UNKNOWN | Q-002 |
| Power key | UNKNOWN | UNKNOWN | UNKNOWN (likely active-low) | UNKNOWN | `rk29_send_power_key` (offset `0x44849e`); pin not decoded |
| EPD control (panel busy / reset / DC) | UNKNOWN | UNKNOWN | UNKNOWN | UNKNOWN | no `epdc` string in carved ELF |
| Frontlight PWM / enable | UNKNOWN | n/a | UNKNOWN | UNKNOWN | Q-005 |
| Touch IRQ / reset (`CYTTSP`) | UNKNOWN | UNKNOWN | UNKNOWN | UNKNOWN | Q-006 |
| Wi-Fi enable / reset (RTL8188EU USB) | USB-attached (likely) | n/a | UNKNOWN | INFERRED | `8188eu` strings; bus address UNKNOWN |
| SD card (if present) | UNKNOWN | — | UNKNOWN | UNKNOWN | no `sdio` gfx string decoded |
| USB OTG ID / VBUS | DWC OTG (`dwc_otg`) | n/a | UNKNOWN | CORROBORATED | driver strings |
| UART0 / console (`ttyS1`) | UNKNOWN (UART1 group) | — | 115200 baud | VERIFIED protocol, base UNKNOWN | E-027; E-049 provisional only |
| I2C0 / I2C1 (`rk29_i2c.0/1`) | UNKNOWN | — | UNKNOWN | presence VERIFIED, bases UNKNOWN | SOC-REGISTER-MAP source |
| SPI to panel / LUT | UNKNOWN | — | UNKNOWN | UNKNOWN | WAVEFORMAT notes LUT medium unknown |

## Pinmux notes

- The RK29 pin controller is a multi-function mux: each pad can be GPIO, alternate function
  or (for some) analog. The factory firmware does NOT embed the full pinmux table
  (no `rk29_mux`/pinctrl dump in kernel zImage strings recovered).
- Base address of the GPIO register block is `UNKNOWN` (E-048). The public RK29 value
  (if any) is NOT included here — see `docs/hardware/SOC-REGISTER-MAP.md` ADR 0009.
- E-Ink controller is driven by the SoC's EBC/EPD engine (`rk28_fb`/`rk29_ebc`,
  `rk29fb_probe` at image 0x43e270). Which pads carry panel video/control is UNKNOWN.

## How this table gets filled

1. Boot Android on the device (preferred, via stock firmware + UART).
2. Read `/sys/kernel/debug/gpio` or `/proc/iomem` for base addresses and pin assignments.
3. Capture `dmesg` for `rk29_gpio`, `rk29fb`, `rk29_ebc`, `papyrus`/`tps65185` probe lines.
4. Inspect the kernel's `arch/arm/mach-rk29/board-*.c` ( RK903 / rk29 sdk board file) to recover
   `rk29_mux_api_set` calls and GPIO macros (`RK29_PIN*`).

None of the above has been done (`HARDWARE REQUIRED`). Until then this document is a placeholder
for an engineer to *not* invent pin numbers. Do not write to any RK2918 pad from firmware.

Cross-ref: `docs/hardware/HARDWARE-UNKNOWNS.md`, `docs/hardware/SOC-REGISTER-MAP.md`.
