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
| Main PMIC | **ACT8931** — and it is also the **charger**: the driver exposes `act8931_charge_init`, `act8931_charge_timer_callback`, `act8931_charge_io_init` next to the regulator API (`act8931_ldo_set_voltage/mode/enable`, `act8931_dcdc_*`) | VERIFIED (symbols) | kernel symbol table (`E-114`) |
| Regulator rails declared by the board | `ACT_LDO1..4` **and `ACT_DCDC1..3`**, each with the programmable range **600 000 – 3 900 000 µV** (0.6–3.9 V) | VERIFIED (board data) | the board-data blob of the factory kernel (`tools/kernel-recover/parse_board_data.py`; `E-114`) |
| Rail-name discrepancy | the kernel's ACT8931 driver names only `act_ldo1..4` and `act_dcdc1..2`, while the board data declares a **third DCDC** (`ACT_DCDC3`) | VERIFIED (both) | `E-114` — either the third DCDC is unused on this board or the driver predates it; the live rails come from the device |
| Frontlight | `rk28_bl` via `/sys/class/backlight/rk28_bl/brightness` (also sysfs LED `/sys/class/leds/lcd-backlight/brightness`) | VERIFIED | `elf_00` (offset `0x0172CE40`; E-041) |
| Battery monitoring | voltage + NTC temperature (in EPD path); the E-Ink path additionally checks the battery through the **ADC** (`rk29_adc_ebc_battery_check`) | VERIFIED (symbol) | `ntc temperature = %d` (offset `0x4d9448`); kernel symbol table (`E-112`) |
| SoC VPU clock/power domain | `hclk_cpu_vcodec`, `pd_vcodec` | VERIFIED strings | H264-VPU (offsets `0x4c1648`, `0x4c1669`) |

## The board's own regulator data (2026-11-04)

The board-data blob of the factory kernel declares the ACT8931's rails with
their programmable voltage range, and the kernel's ACT8931 driver implements
both the regulators **and the charger**. Decoded from the blob:

| rail | range | note |
|---|---|---|
| `ACT_LDO1` … `ACT_LDO4` | 600 mV – 3.9 V | four LDOs |
| `ACT_DCDC1` … `ACT_DCDC3` | 600 mV – 3.9 V | three bucks; the driver's own table names only two |

The per-rail *set* voltages are not in the blob — they are programmed at runtime
by the driver, so they belong to the device-side unknown list below.

### The set voltages are known too (2026-11-12, `E-324`)

The factory programs the PMIC in exactly one place — `act8931_set_init` (VA
`0xC0448688`, kernel file `0x400688`) — and the voltages it passes to
`regulator_set_voltage` are the board's own:

| rail | voltage | mode | end state | what it is most likely to be |
|---|---|---|---|---|
| `act_ldo1` | **2.50 V** | normal | on | — |
| `act_ldo2` | **1.80 V** | normal | on | the SoC's I/O or DDR rail |
| `act_ldo3` | **3.00 V** | normal | on | — |
| `act_ldo4` | 3.00 V | normal | **off** (enabled, then disabled) | unused on this board |
| `act_dcdc1` | **3.00 V** | normal | on | — |
| `act_dcdc2` | **1.50 V** | normal | on | the DDR rail |
| **`vcore`** | **1.25 V** | normal | on | **the SoC's core rail** — the top of its DVFS table (`E-175`) |

⇒ **the order is the factory's: the rail is enabled *before* its voltage is
set**, and the whole table is re-derivable from the binary by
`python3 tools/kernel-recover/act8931_rails.py`.

⇒ **and none of these rails can feed the E-Ink PMIC.** The TPS65185's supply
is **3 … 6 V** (TI `SLVSAQ8G` Rev. G §7.2) with an undervoltage lockout at
**2.9 V**: only the two 3.0 V rails are even inside the range, and every
other rail the factory sets is **below** the lockout. The board's silkscreened
**`3.3V`** pad is the only exposed net in the chip's range ⇒ **the ACT8931
is not the E-Ink PMIC's supply**, and the "the ACT8931 might be it" fallback
is demoted (`research/hardware/ACT8931-POWER-RECIPE.md`).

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
