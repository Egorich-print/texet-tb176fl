# Battery hardware deep-dive — teXet TB-176FL

**Deliverable for:** unknown-aspects deep dive, battery/charger/ADC.  
**Date of consolidation:** 2026-11-06.  
**Scope:** ACT8931 charger/PMIC domain, its I²C attachment, the SoC SAR-ADC voltage
measurement path, the firmware charge curve (`3540 mV → 4200 mV`), and the
consequent risks. **No code or firmware artefacts were modified.**

Confidence legend used throughout: **VERIFIED** (bytes/symbol/string from the
device or factory kernel), **CORROBORATED** (checked against an
independent source), **INFERRED** (derived), **UNKNOWN** (needs the device
or a datasheet). Cross-references are to files in this repository unless
stated otherwise.

---

## 1. Executive summary

The board's charger/PMIC is an **Active-Semi ACT8931A** (`E-047`,
`E-114`). It is not a bare regulator: the same die implements the Li-ion
charger (ActivePath™ system-power selection), exposes **3 DC/DC** + **4 LDO**
rails, and carries a thermal/fault subsystem, all over one I²C link.
The kernel that actually ships on the book confirms this directly through
symbols `act8931_charge_init`, `act8931_charge_timer_callback`,
`act8931_charge_io_init` sitting beside the regulator API
(`act8931_ldo_*`, `act8931_dcdc_*`).

The battery level is **not** reported by a fuel gauge. The kernel derives it
from a **terminal voltage measurement**: the 10-bit SAR-ADC (`raw * 5000 /
1024 mV`) is looked up in a flat `(mV → mAh)` table. That table tops out at
**4120 mAh at 4200 mV** and declares the pack **empty below 3420 mV**; the
curve is non-linear and spends most of its span above 3800 mV.

Two load-bearing unknowns remain (`Q-007`): the **ADC channel** the pack is
read from is a runtime property, and the **`ACT_DCDC3`** rail is declared by
the board blob but is not named by the kernel's own ACT8931 driver table.

---

## 2. ACT8931 — identity and I²C domain

### 2.1 Part and function

| Property | Value | Confidence | Source |
|---|---|---|---|
| Part | Active-Semi / Qorvo **ACT8931A** "Advanced PMIC for Rockchip RK2928/RK2926" | CORROBORATED | Qorvo product page; Active-Semi PSG (Mouser `347238`); comparing-the-product matrix caption "Rockchip RK2918, RK2926, RK2928, RK3026 and RK3028" |
| Interface | I²C slave, **7-bit address + 1 byte internal register address + 1 data byte**, up to ~400 kHz Fast mode | CORROBORATED (Active-Semi family behaviour; not ACT8931A-specific datasheet) | Microchip "Powering MPUs with ActivePMU" application note; SAMA5D2 note |
| DC/DC | 3 bucks (1.1 A, 1.1 A, 1.2 A, family rating) | INFERRED (family) | product matrix |
| LDO | 4 low-noise LDOs (320 mA, family rating) | INFERRED (family) | product matrix |
| Charger | **ActivePath™** single-cell Li-ion/Li-poly charger, with system-power selection (battery vs. wall vs. VBUS) and a `CHGLEV` pin that selects nominal vs. preconditioning current | CORROBORATED (family; pin functions are Active-Semi standard) | SAMA5D2 powering note; product matrix |
| Sleep/supervision | watchdog, multiple sleep modes, DVS, interrupt controller `nIRQ`, reset `nRSTO` | INFERRED (family) | family overview |
| Package | 5 mm × 5 mm TQFN55-40 (family) | INFERRED | product matrix |

The board-side facts that are device-verified:

| Fact | Value | Evidence |
|---|---|---|
| 7-bit I²C address | `0x5B` | `E-169` (board init record `0x1EBA0`); corroborated against the Active-Semi family's documented slave address `0x5B` (`E-169`) |
| I²C bus | **bus 1** | `E-169` (registration sequence carries `mov r2, #1` before the call) |
| Driver names only `act_ldo1..4` and `act_dcdc1..2` | — | `E-114` |
| Board blob declares `ACT_LDO1..4` **and** `ACT_DCDC1..3` | 600 000 – 3 900 000 µV each | `E-114`, `research/hardware/BOARD-DATA-RESOURCES.md` |
| Regulator/charger symbols | `act8931_charge_init`, `act8931_charge_timer_callback`, `act8931_charge_io_init`, `act8931_ldo_set_voltage/mode/enable`, `act8931_dcdc_*`, `act8931_device_shutdown` | `E-114`, strings in `research/device/rkflashtool/kernel-from-device.bin` |

### 2.2 I²C placement (co-residents)

The board registers its I²C clients as follows (`E-169`,
`research/kernel/BOARD-CONFIG.md` §2). Bus numbers come from the registration
sequence, not from an assumption.

| Client | 7-bit address | Bus | Flags | Co-resident with ACT8931? |
|---|---|---|---|---|
| `rtc_hym8563` | `0x51` | 1 | 3 | **same bus** |
| `act8931` | `0x5B` | 1 | 0 | self |
| `cytts_touch` (Cypress/Infineon CYTOPS) | `0x71` | 1 | 2 | **same bus** |
| `tps65185` (panel PMIC, "papyrus") | `0x68` | 2 | 0 | different bus |
| `encrypt` ("secret/key" serial chip, `ENCRYPT_*`) | `0x3D` | not registered by the board init (record present) | 0 | **same physical address space; not claimed by the init** |

Consequences:

- ACT8931 is on **I²C1** together with the RTC and the touch controller. A
  bus stall or a misaddressed transaction therefore affects three subsystems,
  not just the charger.
- The `encrypt` device (0x3D) is **not registered** by the board init, but it
  is the chip the VCOM selection runs through and it is *present in the
  address space*. Any generic I²C scan that probes 0x3D, 0x5B, 0x51, 0x71
  simultaneously with normal traffic risks colliding with the touch and RTC
  driver stacks.
- `tps65185` is deliberately on **bus 2**, isolated from the charger.

Co-controller (RK29-flavoured, **not** device-verified for the RK2906 die):

| Item | Value | Source | Confidence |
|---|---|---|---|
| I²C1 physical base | `0x20054000`, SZ_16K | RK2918 tree (`rk29_iomap.h:173`) | RK2918-flavoured; RK2906 not confirmed (`E-002b`, `Q-002`) |
| I²C1 IRQ | 73 (`IRQ_I2C1`) | RK2918 tree (`irqs.h:68`, formula x+32) | same caveat |
| I²C0 (the rk29-adc host's neighbour) | `0x2002C000`, IRQ 72 | RK2918 tree | same caveat |

So the *address* `0x5B` and the *bus number* 1 are VERIFIED; the *MMIO base*
behind bus 1 is only RK2918-flavoured and must be re-derived on the running
device (`/proc/iomem`) before any MMIO work.

### 2.3 What the charger code is known to do

From `kernel-from-device.bin` strings and the symbol table (`E-114`):

- `shy 1224 act8931_set_init` — an initialiser entry point (the `shy`
  prefix is the OEM's own debug logging).
- I/O initialisation requests two GPIOs: **`gpio_acin`** and **`gpio_chglev`**
  (`act charge %s(%d): request gpio :%d fail.`, `gpio_chglev`). These map to
  Active-Semi's standard `ACIN` and `CHGLEV` functions.
  - `ACIN` — charge-source (adapter) detect. The kernel also has a
    `"dc charge det"` / `"charge ok"` path (§3).
  - `CHGLEV` — charge-current level select (nominal vs. preconditioning,
    i.e. high/low current). This is a **hardware pin**, not an I²C register,
    per the Active-Semi family behaviour; the OEM's code drives it as a GPIO.
- `act8931 set 0x00 error!` — a write to internal register `0x00` is treated
  as potentially failing. Register `0x00` is therefore part of the OEM's
  power-on sequence.
- `reg write 0x%02x -> 0x%02x`, `2 reg read 0x%02x -> 0x%02x` — generic
  I²C read/write tracing is available behind `act8931.debug_mask`.
- Regulator supplies are listed with `min_uV`/`max_uV` limits and mode
  assertions (`error:pmu_act8931 only powersave and pwm mode`,
  `error:pmu_act8931 only lowpower and nomal mode`).
- `act8931_dcdc1_shutdown` and `act8931_device_shutdown` exist; the shutdown
  path is explicit, not implicit.

### 2.4 The third-DCDC discrepancy (`E-114`)

The kernel's own ACT8931 driver names `act_ldo1..4` and `act_dcdc1..2`.
The board-data blob declares `ACT_LDO1..4` **and** `ACT_DCDC1..3`, all in the
same 600 mV – 3.9 V window. Either:

1. the third buck is wired but unused on this board (the driver never names
   it), or
2. the driver predates the part revision fitted (the board blob declares what
   the platform expects, possibly aspirationally).

Both are live hypotheses; the truth comes from the running device (read the
regulator list, or probe the rail). **Do not** resolve this by writing to
regulator 3.

---

## 3. Voltage measurement pipeline

There is no fuel gauge. The kernel's `rk29_adc_battery` driver measures
terminal voltage and synthesises everything the OS battery class needs.

### 3.1 Hardware (RK29 SAR-ADC, RK2918-flavoured)

| Item | Value | Confidence | Source |
|---|---|---|---|
| ADC block | SAR-ADC ("successive approximation") at `0x2006C000`, SZ_16K | RK2918-flavoured | `RK29_ADC_PHYS` (`rk29_iomap.h:190-191`), `IRQ_SARADC`=58 (`irqs.h:50`) |
| Resolution/transfer function used by this driver | 10 bit | VERIFIED (from the constant) | `raw * 5000 / 1024` (`research/kernel/BOARD-CONFIG.md` §8; `E-175`) |
| Reference / full-scale | **5000 mV** | VERIFIED (same constant) | driver conversion `raw * 5000 / 1024` mV (`E-175`) |
| LSB | `5000 / 1024 = 4.8828125 mV` | DERIVED | arithmetic |
| Input range implied | 0 – 5000 mV (headroom above the 4.2 V pack maximum, plus margin) | INFERRED | arithmetic + cell max |
| ADC channel | **UNKNOWN — a runtime property** | UNKNOWN | `E-175`, `BOARD-CONFIG.md` §8/§11 |
| `rk29-adc` integration | driver announced as `rk29 adc: driver initialized`; it sits on the ADC *core* (`drivers/adc/core.c`) queue model; string `adc host has not initialized` indicates a registered host/client split | VERIFIED (strings) | `kernel-from-device.bin` (`adc_value: %d`, `get_adc_value`, error strings) |

The conversion constant is the single most important measurement fact: every
`raw` the OS reports is `raw = round(mV × 1024 / 5000)`, with a quantisation
step of **4.88 mV**. The curve (§4) is expressed in the same millivolts, so the
round-trip code/level table in §4 is exact up to rounding.

### 3.2 Driver-side wiring and state machine (strings from the device kernel)

`rk29_adc_battery` (the platform device is named `rk2906-battery`,
`E-149`):

- **Low-battery GPIO 130** (`batt low`, `failed to request/set batt_low_pin gpio`).
- **Charge-ok GPIO 131** (`charge ok`, `failed to request/set charge_ok gpio`).
- **Adapter/DC detector** (`dc charge det`, `failed to request/set dc_det gpio`);
  combined with `gpio_acin`/`gpio_chglev` from the ACT8931 charge path
  (§2.3).
- A **`batt_low_irq`** on the low pin (`failed to request irq`), which feeds
  both the OS battery class and an over-current/low handling path.
- Persistence: `/data/bat_last_capacity.dat` (`rk29_adc_battery_load_capacity`,
  `rk29_adc_battery_put_capacity`); a discharge/charge counter is maintained
  (`dischargecnt`, `chargecnt`) and a level (`gBatVol`, `gBatCap`,
  `RealCapacity`).
- Status print: `Status = %d, RealAdcVal = %d, RealVol = %d, gBatVol = %d,
  gBatCap = %d, RealCapacity = %d, dischargecnt = %d, chargecnt = %d`.
- Charging states reported to the OS power-supply subsystem:
  `Trickle`, `Fast`, `Charging`, `Discharging`, `Not charging`; source:
  `Battery`, `Mains`, `USB_DCP`, `USB_CDP`, `USB_ACA`.
- Low-battery handling: `"too low battery, shutdown now  1111 "` and
  `"too low battery, shutdown now 22222 "`. Under a low battery the driver
  also gates USB: `"too low, usb can't connect  can't open  "` /
  `"too low, usb connect  opening :"` / `"shy too lower no usb"` /
  `"shy too lower connect usb"`.
- E-Ink guard: the vendor EBC driver calls `rk29_adc_ebc_battery_check`
  before an E-Ink operation (`POWER-TREE.md`, `IRREVERSIBLE-FAILURES.md` P4).
- Concurrency caveat: the adc core warns `ADC queue is full, dropping request`
  and `adc irq: ADC queue empty!`; battery reads can therefore be dropped
  under load (the ADC is shared between the battery path and the E-Ink path).

### 3.3 GPIO polarity is not settled

The low pin (GPIO 130) and the charge-ok pin (GPIO 131) are requested as
inputs, but their **active levels are not in the strings**. Whether the ACT8931
drives them low-active or high-active is a hardware property, and the
`isLowBatteryAndnoUsb` branch in the OEM logging shows the firmware *combines*
the two senses — but not the polarity. Assume unknown until read from `/sys`
or the schematic.

---

## 4. The `3540 → 4200` charge curve — translation

The driver stores the pack's characteristic as a flat table
`(terminal voltage mV, remaining capacity mAh)`:

```text
3540→3610  3715→3672  3798→3705  3825→3734  3841→3764  3864→3808
3930→3845  3997→3964  4047→4034  4144→4120  4200→4120     (empty below 3420 mV)
```

Reproduced verbatim in `crates/platform-rk29/src/board.rs` as
`BATTERY_CAPACITY_CURVE`, with `BATTERY_ADC_FULL_SCALE_MV = 5000`,
`BATTERY_EMPTY_MV = 3420`. The curve is the firmware's own statement about the
pack, and **4120 mAh at the top is the pack rating** (`E-175`), not a guess.

### 4.1 Scaled / translated table

`raw` is the 10-bit SAR-ADC code that produces each voltage
(`raw = V × 1024 / 5000`), `cap %` is `mAh / 4120`.

| V (mV) | ADC code (10 bit) | Capacity (mAh) | Cap % | Segment ΔV / Δcap | mAh/mV |
|---:|---:|---:|---:|---|---:|
| 3540 | 725 | 3610 | 87.6 % | — | — |
| 3715 | 761 | 3672 | 89.1 % | 175 mV / 62 mAh | 0.35 |
| 3798 | 778 | 3705 | 89.9 % | 83 mV / 33 mAh | 0.40 |
| 3825 | 783 | 3734 | 90.6 % | 27 mV / 29 mAh | 1.07 |
| 3841 | 787 | 3764 | 91.4 % | 16 mV / 30 mAh | 1.88 |
| 3864 | 791 | 3808 | 92.4 % | 23 mV / 44 mAh | 1.91 |
| 3930 | 805 | 3845 | 93.3 % | 66 mV / 37 mAh | 0.56 |
| 3997 | 819 | 3964 | 96.2 % | 67 mV / 119 mAh | 1.78 |
| 4047 | 829 | 4034 | 97.9 % | 50 mV / 70 mAh | 1.40 |
| 4144 | 849 | 4120 | 100.0 % | 97 mV / 86 mAh | 0.89 |
| 4200 | 860 | 4120 | 100.0 % | 56 mV / 0 mAh | 0.00 |

Empty threshold: `3420 mV` → ADC code `700`.

### 4.2 What the translation implies

1. **The curve is not linear and not deep.** The lowest tabulated voltage
   already represents **87.6 %** of the rated capacity. The whole reported
   range spans only ~12.4 % of capacity (3610 → 4120 mAh). Whatever the driver
   does for the 3420 – 3540 mV band is not in this table — it is an
   extrapolation or a flat "empty" result. That gap is the largest quantitative
   risk in §5.
2. **The top is flat.** From 4144 mV to 4200 mV the capacity stays at 4120 mAh
   (0 mAh/mV), i.e. the charger's CV (constant-voltage) tail is where the
   pack idles at "100 %". The UI therefore cannot distinguish 4144 mV from
   4200 mV by capacity.
3. **A single cell's behaviour is assumed.** `4.20 V` top-of-charge is
   classic single-cell Li-ion/Li-poly. The teardown confirms a LiPo pouch
   with red/black leads and a third grey wire (likely NTC, `TEARDOWN-EVIDENCE`
   §2.8), but the cell's capacity, internal resistance ageing, and whether the
   grey wire is an NTC are not on-file.
4. **Quantisation is coarse in capacity terms.** 4.88 mV per LSB sits inside a
   region where 16 – 27 mV buys 29 – 30 mAh, so 1 LSB ≈ 1.5 – 2 mAh near the
   middle. Reporting smoother than that needs interpolation, which the kernel's
   (unknown) lookup may or may not do — the strings only show `RealVol`/
   `RealCapacity`, not the interpolation rule.
5. **The ADC code is well inside range.** Full scale is 1024, and the highest
   pack voltage uses code ~860, leaving ~16 % headroom. That headroom is what
   lets the same reference serve the charger's own ADC (if any) and keeps a
   malformed high reading distinguishable from saturation.

### 4.3 What could not be recovered

- The interpolation rule between table points (none/step/linear).
- Whether the low band 3420 – 3540 mV is reported as empty, as the first
  table point, or interpolated from a hidden anchor.
- Whether `gBatVol` (the long-term smoothed voltage) differs from `RealVol`
  (instantaneous) and by what filter/constant.
- The persisted capacity logic (`bat_last_capacity.dat`) and how `chargecnt`/
  `dischargecnt` weight capacity.

---

## 5. Risks

Ranking is by *consequence on hardware*, not by likelihood.

### R1 — Destroying the E-Ink panel by refreshing on a collapsing battery
E-Ink refreshes are long and draw real current; a refresh started at low
battery that finishes flat can leave permanent artefacts. The vendor guard
`rk29_adc_ebc_battery_check` (ADC, not a pin) exists for exactly this
reason (`POWER-TREE.md`, `IRREVERSIBLE-FAILURES.md` P4). **Our firmware
runtime must replicate it before every backend refresh.** Without the ADC
channel (§3.1) we cannot even name the input the guard reads.

### R2 — Writing a regulator or charger register we do not understand
ACT8931's register map is not in the repository; only the family behaviour and
the symbol names are. The user-visible failure modes are irreversible:
- `ACT_DCDC3` exists in the board data but not in the driver table (§2.4);
  its wiring and voltage are unknown.
- `act8931 set 0x00 error!` indicates that register `0x00` participates in
  power-on and that a failed write there is anticipated — i.e. the OEM does
  not treat it as benign.
- Rails are programmed 600 mV – 3.9 V; the actual per-rail targets (core, IO,
  DDR, panel HV, VCOM, gate/source drivers) are unknown (`POWER-TREE.md`
  §"Unknown").
Mitigation: treat the whole ACT8931 programming surface as `HARDWARE
REQUIRED`/destructive; the firmware crates make no MMIO writes at all
(ADR-0009).

### R3 — Mis-handling ActivePath™ power-path selection
Active-Semi's architecture routes system power from one of battery / wall
adapter / VBUS and only charges when safe. The OEM hooks into this through
`gpio_acin` (adapter detect) and `gpio_chglev` (charge-current level). If our
runtime drives those pins without understanding the `ACT8931` state machine
(or if it leaves CHGLEV floating), the consequence is charging at the wrong
current or charging while on a charge-only adapter — a PMIC protection latch
(`IRREVERSIBLE-FAILURES.md` F6). The project must never drive USB power
directly.

### R4 — Fuel-gauge error from battery ageing / temperature
The table assumes a fresh cell of unknown nominal capacity. Chemistries drift:
internal resistance rise shows up as a voltage depression under load, which the
`RealVol` measurement will read as lower capacity than actual. The 10-bit step
(4.88 mV ≈ 1.5–2 mAh in the mid region) means the reported level can jump by
whole percent points. The fourth "grey wire" is probably an NTC, but this is
INFERRED; if it is *not* an NTC, the OEM's temperature clamp
(`ntc temperature = %d`) is itself wrong.

### R5 — Unsettled ADC channel
The ADC channel is a runtime property and is not in the board blob, the
resources, or the strings (`E-175`, `BOARD-CONFIG.md` §8/§11). Using a wrong
channel reads a different rail (possibly the Wi-Fi rail, frontlight PWM
aggregate, or a floating pin) and produces plausible but wrong percentages.
Without `/sys` evidence, the channel cannot be named.

### R6 — Shared ADC / bus contention drops readings
The adc core warns about a full queue dropping requests and an empty queue in
the IRQ path. The E-Ink guard and the OS battery class can both ask the ADC
within milliseconds during a refresh. A dropped battery read must be treated
as "unknown" and **not** as "empty"; conflating the two is what makes P4 in
`IRREVERSIBLE-FAILURES.md` happen.

### R7 — Low/charge-ok polarity assumption
Until the level semantics of GPIO 130/131 are read, a inverted interpretation
would make a charging-empty pack look full, and vice versa. The `isLowBattery-
AndnoUsb` branch in the OEM code proves the firmware combines these senses,
but does not publish the polarity (`BOARD-CONFIG.md` §11).

### R8 — Capacity persistence across partitions
`bat_last_capacity.dat` lives under `/data`, which is on the `user`/`userdata`
partition holding the book library (`IRREVERSIBLE-FAILURES.md` F5 — wear). A
corrupt or stale persisted value can anchor the reported capacity to a
long-gone state; the driver's behaviour on a bad file (it only logs
`open … failed`) is not a safe recovery. Any persistence we add must be
atomic and must fall back to the curve, not to the stale file.

### R9 — Bus-level hazards
- ACT8931 shares I²C1 with the RTC and the touch controller. Blocking or
  slow transactions on the PMIC can stall touch input and RTC reads.
- The `0x5B`/`0x3D`/`0x51`/`0x71` addresses are all legal 7-bit; an I²C
  scan or an off-by-one in a driver's address would silently talk to the wrong
  chip.
- There is no evidence of an I²C timeout/locking contract in the repo for the
  charger beyond the driver's own `io_lock` mutex (`&act8931->io_lock`).

### R10 — Boot/vendor-image behaviour
`act8931_charge_timer_callback` plus `act8931_charge_io_init` implies a
**periodic timer-driven** charge policy with a mod_timer that can fail
(`Error in mod_timer`). A mis-tuned or double-initialised timer in our
runtime (if we ever run a second kernel) would re-enter the charger state
machine. We should not run a second charger manager while the vendor kernel
owns the hardware.

---

## 6. What remains blocked on hardware / documentation (Q-007 and neighbours)

1. **ADC channel** for the pack (`UNKNOWN`, runtime property).
2. **Per-rail voltages and topology** (core/IO/DDR/panel HV/VCOM/gate-source)
   — `UNKNOWN` (datasheet + device).
3. **ACT8931 register map** (the part's own datasheet; family behaviour only
   in-repo).
4. **Whether `ACT_DCDC3` is wired** and, if so, to which load.
5. **Charge-current programming**: `CHGLEV` is a GPIO on this board; its pin
   number and the R_ISET-derived nominal current are not in the repository.
6. **Li-ion chemistry / cycle life / NTC**: cell capacity 4120 mAh is a
   software rating; the grey wire's function is INFERRED.
7. **ACIN / CHGLEV / charge-ok / batt-low pin numbers** (only `dc charge det`,
   `gpio_acin`, `gpio_chglev`, `charge ok`, `batt low` are named; the GPIO
   numbers are not in the strings).
8. **Low/charge-ok polarity** (§3.3).
9. **Interpolation and low-band handling** in the kernel lookup (§4.3).

The unblocking action is consistently the same one named in the mission docs:
boot or probe the actual device, read `/sys/class/power_supply`,
`/sys/kernel/debug/gpio`, and the ACT8931's register dump, and re-derive; do
not fabricate.

---

## 7. Evidence and source index

| Evidence | Claim supported | Where |
|---|---|---|
| `E-047` | PMIC is TPS65185 (panel) plus an ACT89xx with `ACT_LDO1` at 600 000 µV | `research/EVIDENCE-INDEX.md` |
| `E-114` | ACT8931 is also the charger; board declares `ACT_LDO1..4` + `ACT_DCDC1..3`, 600 mV – 3.9 V; driver names only `act_ldo1..4`/`act_dcdc1..2` | `research/EVIDENCE-INDEX.md`, `docs/hardware/POWER-TREE.md` |
| `E-149` | power tree includes `act_ldo1..act_dcdc3`, `rk2906-battery` resource naming | `research/EVIDENCE-INDEX.md` |
| `E-169` | Board I²C table: `act8931` `0x5B` on bus 1; bus numbers from registration | `research/EVIDENCE-INDEX.md`, `research/kernel/BOARD-CONFIG.md` §2 |
| `E-171` | `encrypt` device and VCOM; ACT8931 = PM/charger IC | `research/EVIDENCE-INDEX.md` |
| `E-172` | `charge led` = GPIO `0x81` (129); Wi-Fi rail GPIO `0xCA` | `research/EVIDENCE-INDEX.md` |
| `E-175` | Battery: low GPIO 130, charge-ok GPIO 131, conversion `raw*5000/1024` mV, charge curve `3540→3610 … 4200→4120`, empty below 3420 mV; capacity rating 4120 mAh; ADC channel unknown | `research/EVIDENCE-INDEX.md`, `research/kernel/BOARD-CONFIG.md` §8, `crates/platform-rk29/src/board.rs` |
| `Q-007` | Battery/charger/power rails partly answered | `research/EVIDENCE-INDEX.md`, `docs/hardware/HARDWARE-UNKNOWNS.md` |
| `K-001` equivalent battery strings | `Status = … RealAdcVal …`, GPIO names, charging states, capacity persistence | `research/device/rkflashtool/kernel-from-device.bin` (strings at ~0x483420–0x483790), this document §3.2 |
| Board data resources | `ACT_LDO1..` regulator ranges; EBC/PMIC context | `research/hardware/BOARD-DATA-RESOURCES.md` |
| Irreversible-failure register | E-Ink refresh guard on collapsing battery; USB power-path risk | `docs/flashing/IRREVERSIBLE-FAILURES.md` P4, F6 |
| Project constants | `BATTERY_CAPACITY_CURVE`, `BATTERY_ADC_FULL_SCALE_MV`, `BATTERY_EMPTY_MV`, `BATTERY_LOW_GPIO`, `BATTERY_CHARGE_OK_GPIO`, `ACT8931` I²C client | `crates/platform-rk29/src/board.rs` |
| RK29 ADC/I²C map | SARADC `0x2006C000`/IRQ 58, I²C1 `0x20054000`/IRQ 73 (RK2918-flavoured) | `research/rk29-reference/RK2918-PERIPHERAL-MAP.md`, `research/device/RK2906-SOFTWARE-RECON.md` |

### Interpretation caveat

Where this document restates a fact mined from the public RK2918 tree (ADC and
I²C bases, IRQ numbers) for the RK2906 die, it is labelled
RK2918-flavoured and must not be treated as device-verified (`E-002b`,
ADR-0009). Where it restates a family-level ACT8931A capability, it is
labelled INFERRED/CORROBORATED from the Active-Semi family documentation, not
from the ACT8931A datasheet itself, which is not in the repository. The
repository's own device bytes (board config, kernel strings) are the
authoritative layer for everything that is VERIFIED here.
