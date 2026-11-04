# Power Tree — teXet TB-176FL (RK2906)

> ⚠️ **SoC correction (2026-11-03, teardown):** the SoC on this board is a **Rockchip
> RK2906** — `VERIFIED`, from the chip's top mark `Rockchip RK2906 APSB284 1347` —
> **not** an RK2918. RK2906 and RK2918 are different dies, so every address mined
> from the public RK2918 tree is *RK2918-flavoured* and unconfirmed for this board.
> The NAND is a **Micron 4 GB x8 MLC TSOP-48**, the DRAM is **256 MiB**, and the
> board carries `TX/RX/3.3V/GND` serial-console pads. Full evidence:
> `research/device/TEARDOWN-EVIDENCE.md`; index rows `E-002b`, `E-008b`, `E-029b`,
> `E-090`–`E-095`.

Source: `research/hardware/POWER-TREE.md`, `research/hardware/HARDWARE-INVENTORY.md`,
`research/eink/EINK-DRIVER-FINDINGS.md`; confidence per EVIDENCE-INDEX.

## Confirmed

| Subsystem | Component / interface | Confidence | Source |
|---|---|---|---|
| PMIC (E-ink panel rails) | TI TPS65185 ("papyrus") | CORROBORATED | `pmic-tps65185-i2c.c`, papyrus I2C (offset `0x4da6b9`; E-047) |
| Panel power sequencing | `rk29_ebc_set_auto_power_off` (EBC engine) | VERIFIED (symbol) | `rk29_ebc*` strings (offset `0x43e270`) |
| Panel rails (PMIC) | **`tps65185_probe_after_ebc`** — the TI TPS65185 is probed *after* the EBC, so the E-Ink rail/VCOM sequencing is driven by that PMIC, not by the SoC | VERIFIED (symbol) | kernel symbol table, `System.map` (`E-047`, `E-112`) |
| Battery guard on E-Ink ops | **`rk29_adc_ebc_battery_check`** — the EBC driver measures the battery through the SoC's ADC as part of an E-Ink operation (a refresh on a collapsing VDD can damage the panel) | VERIFIED (symbol) | kernel symbol table (`E-112`) |
| Frontlight | `rk28_bl` via `/sys/class/backlight/rk28_bl/brightness` (also sysfs LED `/sys/class/leds/lcd-backlight/brightness`) | VERIFIED | `elf_00` (offset `0x0172CE40`; E-041) |
| Battery monitoring | voltage + NTC temperature (in EPD path); the E-Ink path additionally checks the battery through the **ADC** (`rk29_adc_ebc_battery_check`) | VERIFIED (symbol) | `ntc temperature = %d` (offset `0x4d9448`); kernel symbol table (`E-112`) |
| SoC VPU clock/power domain | `hclk_cpu_vcodec`, `pd_vcodec` | VERIFIED strings | H264-VPU (offsets `0x4c1648`, `0x4c1669`) |

## Unknown (need datasheet / device)

- Complete rail list: core (VDD_CORE), IO (VDD_IO), DDR (VDD_DDR), panel high-voltage
  (AVDD/VPOS/VNEG), VCOM, gate/source driver voltages, mid-/back-bias.
- Regulator topology around the RK2918 (internal LDO vs external LDO/DC-DC).
- Charger IC identity and charge termination behaviour; presence of fuel gauge.
- Battery nominal capacity (mAh) and per-cell chemistry; whether NTC is a 10 kΩ bead.
- Frontlight wiring: LED count, series/parallel arrangement, PWM frequency, max brightness code.
- Whether the frontlight LED controller is controllable via the same PMIC or a separate GPIO/PWM.
- Panel power-on sequencing timings, inrush current, and auto-power-off thresholds.
- E-Ink VCOM voltage setting (software-controllable or factory trim).
- Sleep / deep-sleep entry (RK29 `rk29_pm`? strings not decoded here) and wake sources.

## Notes

- Do NOT assume the PocketBook A13 power tree (AXP209 PMIC, A13 voltage domains)
  applies to teXet — different SoC, different PMIC. Those references are architecture-only.
- TPS65185 is specifically an E-Ink panel PMIC (AVDD/VPOS/VNEG, VCOM, temperature sensor
  interface); which rails on this PCB are actually wired to the panel is unconfirmed without
  schematic/board probe (`Q-007`).
- Until confirmed, treat all power-domain writes as `HARDWARE REQUIRED` / DESTRUCTIVE.

Cross-ref: `docs/hardware/HARDWARE-UNKNOWNS.md`, `docs/development/HARDWARE-BRINGUP.md`.

## Measurement approach (future)

- Step the frontlight PWM code while measuring LED current and confirm no over-current.
- Log `ntc temperature` vs ambient to calibrate the inferred NTC thermistor (offset `0x4d9448`).
- Capture VCOM on the ribbon cable during a full refresh to see whether software sets it.

## What NOT to do

- Do not inherit the A13/AXP209 rail list; RK2918 + TPS65185 is a different PMIC.
- Do not write a regulator driver from public values alone; bases are UNKNOWN (E-048).
