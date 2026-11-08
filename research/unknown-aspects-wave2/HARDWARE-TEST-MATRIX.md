# Hardware Test Matrix — Wave 2

## teXet TB-176FL (RK2906)

**Deliverable:** `research/unknown-aspects-wave2/HARDWARE-TEST-MATRIX.md`
**Date:** 2026-11-06.
**Scope:** expansion of the twelve hardware-test categories in
`research/device/hardware-tests.json` / `research/device/HARDWARE-TESTS.md`
(mission §20.5) with facts settled without claiming any hardware test result.
**No code, firmware or manifest was edited.**

### 0. How to read this matrix

Two statuses sit side by side:

1. **Manifest status** (`research/device/hardware-tests.json`, field `status`) — enforced mechanically by `scripts/check-hardware-tests.py`. Every test is `NOT RUN — HARDWARE REQUIRED`. Unchanged by this document.
2. **Repository-side coverage** — what the factory firmware, the device's own
   LOADER bytes, teardown and recovered host/QEMU chain have already settled
   or constrained for that category. This is a research summary, not a
   `PASS`/`FAIL`/`PARTIAL` of a hardware test.

Confidence labels follow `research/EVIDENCE-INDEX.md`.

### Summary — the twelve categories

| ID | Category | Manifest status | Repository-side coverage | Settles | Evidence |
|---|---|---|---|---|---|
| `H-001` | `uart` | `NOT RUN — HARDWARE REQUIRED` | `PARTIAL` — console pads and parameters from factory image; live capture absent | `Q-001`, `Q-002` | `E-091`, `E-145`, `E-160` |
| `H-002` | `timer` | `NOT RUN — HARDWARE REQUIRED` | `PARTIAL` — CPU DVFS table recovered; clocks not measured | — | `E-175`, `E-002b` |
| `H-003` | `ram` | `NOT RUN — HARDWARE REQUIRED` | `PARTIAL` — DRAM density and peripheral windows recovered; base map not measured | `Q-002` | `E-029b`, `E-092`, `E-160`, `E-175` |
| `H-004` | `storage` | `NOT RUN — HARDWARE REQUIRED` | `MEASURED` — NAND geometry and layout from device LOADER | `Q-001` | `E-008b`, `E-146`, `E-147`, `E-161`, `E-150` |
| `H-005` | `wifi` | `NOT RUN — HARDWARE REQUIRED` | `PARTIAL` — part identity by teardown; runtime unmeasured | — | `E-045`, `E-172` |
| `H-006` | `touch` | `NOT RUN — HARDWARE REQUIRED` | `PARTIAL` — family, address, bus, protocol recovered; part number unknown | `Q-006` | `E-169`, `E-170`, `E-175`, `E-177`, `E-094` |
| `H-007` | `display` | `NOT RUN — HARDWARE REQUIRED` | `PARTIAL` — controller, registers, ABI, geometry recovered; panel identity/timings unknown | `Q-003`, `Q-004` | `E-043`, `E-043b`, `E-095`, `E-115`, `E-116`, `E-117`, `E-120`, `E-122`, `E-130`, `E-132`, `E-150`, `E-160`, `E-172` |
| `H-008` | `frontlight` | `NOT RUN — HARDWARE REQUIRED` | `PARTIAL` — PWM channel, control GPIO, poll, ceiling recovered | `Q-005` | `E-175` |
| `H-009` | `vpu` | `NOT RUN — HARDWARE REQUIRED` | `PARTIAL` — VPU core, clocks, power, interrupts recovered; runtime decode corroborated only | — | `E-002b`, `E-050`, `E-123`, `E-124`, `E-125`, `E-126`, `E-127` |
| `H-010` | `suspend-resume` | `NOT RUN — HARDWARE REQUIRED` | `UNKNOWN` — no suspend evidence in repository | — | — |
| `H-011` | `battery` | `NOT RUN — HARDWARE REQUIRED` | `PARTIAL` — PMIC, charger, GPIOs, charge curve recovered; rails and capacity unmeasured | `Q-007` | `E-047`, `E-175` |
| `H-012` | `usb-fel` | `NOT RUN — HARDWARE REQUIRED` | `MEASURED` — loader accepted the board and read it | `Q-001` | `E-144`, `E-145`, `E-146`, `E-147`, `E-148`, `E-150` |

---

## H-001 — UART

- Pads `TX/RX/3.3V/GND` (E-091).
- Factory `console=ttyS1,115200n8n`; device block matches (E-145).
- Kernel resource list names console as `gpio2a5_uart1sout` (E-160).
- No live `dmesg`, ATAG or `/proc/iomem` captured.

Still required: 3.3 V USB-TTL session (no hub) and `/proc/iomem`.

## H-002 — Timer

- CPU DVFS table: 1.049 V/102 MHz, 1.100 V/408 MHz, 1.149 V/816 MHz, 1.249 V/1008 MHz (E-175).
- RK2906, A8-class (E-002b, E-009); QEMU target `realview-pb-a8`.
- CRU clock-gate map derived (E-125).
- No frequency measured.

Still required: `/sys/devices/system/clocks`, `/proc/cpuinfo`, timed interval.

## H-003 — RAM

- Fitted part WINS 2 Gbit DDR3 ⇒ 256 MiB at `0x60000000` (E-029b, E-092).
- Seven memory windows and seventeen IRQs named by the kernel (E-160, E-175).
- `win1 buf` and `ebc buf` from board data (E-113).
- `/proc/iomem` never read.

Still required: `/proc/iomem` cross-checked against ATAG and part.

## H-004 — Storage (NAND)

- Part Micron 4 GB x8 MLC, TSOP-48, `29F32G08CBACA`, package `WP` (E-008b).
- LOADER geometry: 4096 MB, 4 KB page, 1024 KB block, 24-bit ECC (E-146) — *corrected 2026-11-08 to **18-bit** by the live kernel, `E-187`*.
- Partition layout from device `mtdparts=` (E-147).
- `rknand_base.c` v4.40 20120824, 44-entry table, Micron `0x2C` (E-161).
- Waveform not in NAND (E-150).

Still required: `/proc/mtd` and `dmesg` cross-check; recovery partition checksum.

## H-005 — Wi-Fi

- Part Realtek RTL8188EUS (USB), blue daughterboard, markings and antenna (E-045).
- `GPIO_WIFI_POWER` = GPIO `0xCA` (E-172).
- No bare-metal driver; LAN route blocked by missing DHCP lease.

Still required: `wlan0` bring-up, driver logs, beacon capture.

## H-006 — Touch

- `cytts_touch` at `0x71`, bus 1; Cypress/Infineon InTouch (CYTOPS) (E-169, E-170).
- Reset GPIO 205, IRQ GPIO 2 ⇒ Linux IRQ 102 (E-175).
- 13-byte report via I2C repeated START; standby `0x00 0x02`;
  800×600 landscape vs 600×800 portrait panel (E-177).
- Probe/reset/IRQ timing recovered (E-177).
- Part number illegible (`-01A-V2`); resolution and rate unknown (E-094).

Still required: `/proc/bus/input/devices`, controller id, report rate.

## H-007 — Display

- Controller on panel module, not main board (E-095).
- EBC `0x10114000`, IRQ 47, waveform `0x6BE00000`..`+1 MiB`,
  panel 600×800, 4 bpp (E-043, E-043b, E-160).
- `/dev/ebc`: ioctls `0x7000`..`0x7003`, 13 modes `EPD_AUTO`..`EPD_A2`
  (E-043, E-115).
- Register surface and DSP phase encoding recovered (E-121, E-122).
- Factory init sequence in `crates/platform-rk29`, 13 of 18 differences
  closed (E-174).
- Waveform container recovered on RK2906 reference, phase counts 10..145
  (E-116, E-117, E-119, E-120, E-130, E-132, E-140, E-141).
- Device's own waveform not in NAND; candidate SPI NOR on panel (E-150).
- Panel pins from mux table (E-172); temperature from TPS65185 or NTC
  (E-044).
- Panel part number unknown; timings and register obedience unprobed.

Still required: part number, timing validation, logic analyser, reading SPI
flash.

## H-008 — Frontlight

- Driver `rk29_backlight`, class `rk28_bl`.
- PWM channel 0 on `gpio1b5`; control GPIO 186; poll 100 ms; ceiling 52
  (E-175).
- Control line shared with panel power ⇒ leakage (frontlight deep note).
- PWM registers base `0xFED50000`, duty +0x04, period +0x08, control +0x0C
  (frontlight deep note).
- Levels, frequency and wiring unmeasured.

Still required: step tests, metered observations, frequency measurement.

## H-009 — VPU

- Hantro VEPU/VDPU, window `0x10104000`, 60-word register file, IRQs
  42/43, HW-ID words, `/dev/vpu_service` and `/dev/vpu_mem` ioctls (E-050).
- Clock-gate map, power-up (PD_VCODEC), done-interrupt protocol, software
  register file recovered (E-123–E-126).
- Vivante Galcore GC800 ⇒ RK2906 (E-002b).
- Carveout base `0x70000000`; size unknown (E-127).
- Runtime decode capability CORROBORATED only.

Still required: timed H.264 decode with interrupt counting.

## H-010 — Suspend/resume

- No suspend path, wake source or rail behaviour in recovered evidence.
- DU/DU4 fast modes absent; only `EPD_A2` is fast (E-115).
- Safe state enforced in code but never exercised across sleep.

Still required: `/sys/power`, logs, timing, safe-state proof.

## H-011 — Battery

- PMIC TPS65185 (`0x68`, bus 2); charger ACT8931 (`0x5B`, bus 1)
  (E-047, E-169, E-171).
- `rk2906-battery`: low-battery GPIO 130, charge-ok GPIO 131, ADC
  `raw * 5000 / 1024`, charge curve 3540→3610..4144→4120,
  4200→4120, empty below 3420 mV (E-175).
- Init residues detailed in TPS65185-REGS.md.
- Capacity, charger current, fuel gauge, VCOM, rails unmeasured.

Still required: `/sys/class/power_supply`, rail voltages, charger behaviour.

## H-012 — USB FEL (loader)

- Two USB personalities; only LOADER works on macOS via direct cable
  (LIVE-DEVICE-EVIDENCE.md).
- Chip family `290X-2010.10.01-V100` (E-148).
- Flash ID `2c 68 04 4a a9`, 4096 MB, 4 KB page, 1024 KB block, 24-bit ECC
  (E-146).
- Parameter block identical, including `WAV_ADDR 0x6be00000` (E-145).
- Partition table (E-147).
- Kernel byte-for-byte (E-144).
- Waveform absent (E-150).
- Only read-only verbs used (SAFE-RECOVERY posture).

Still required: an on-demand rerun (physical button + direct cable).

---

## Upgrade candidates (manifest untouched)

| ID | Candidate status | Justifying evidence |
|---|---|---|
| `H-004` | `PASS` (geometry + layout), pending live `/proc/mtd` cross-check | `E-146`, `E-147` |
| `H-012` | `PASS` (loader accepts the board and reads it) | `E-144`, `E-145`, `E-146`, `E-147`, `E-148`, `E-150` |

All other categories require a physical measurement not yet in the repository.

### Closure

- `research/device/hardware-tests.json` — manifest: twelve categories,
  all `NOT RUN — HARDWARE REQUIRED`, no evidence, per gate.
- This document — repository-side expansion of settled facts.
- `research/device/BRING-UP-RUNBOOK.md` — procedure to convert into a real
  result.

Nothing writes to the RK2906 silicon. Every "MEASURED" claim is read-only;
no destructive `rkflashtool` verb is invoked anywhere in the tree (verified
by `scripts/check-mission-rules.sh`).
