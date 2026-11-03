# Hardware Inventory — teXet TB-176FL

> **SoC identification (revised 2026-11-03 — teardown).** The factory image identifies the
> **Rockchip RK29xx generation** and the board model `rk29sdk` — `VERIFIED`, from two
> independent configuration documents. The **physical part is Rockchip RK2906** —
> `VERIFIED`: the chip's own top mark reads `Rockchip RK2906 APSB284 1347`, and the
> factory kernel's GPU is Vivante Galcore (RK2906's GC800), not RK2918's Mali-400.
> The earlier "most likely RK2918" label is **REJECTED** — RK2906 and RK2918 are
> different dies, so addresses taken from the public RK2918 tree are *RK2918-flavoured*
> and must be re-derived for RK2906 before use. See
> `research/device/TEARDOWN-EVIDENCE.md` and
> `research/EVIDENCE-INDEX.md` (`E-002`, `E-002b`, `E-090`..`E-095`).


Source consolidated from `research/hardware/HARDWARE-INVENTORY.md`,
`research/hardware/SOC-IDENTIFICATION-EVIDENCE.md`, and `research/EVIDENCE-INDEX.md`.
Confidence tags per EVIDENCE-INDEX vocabulary (VERIFIED / CORROBORATED / INFERRED / UNKNOWN).
Image-derived claims cite `SRC-IMG` (sha256 `1804e8b4…884665c`) or offset.

> ⚠️ **Superseded 2026-10-31 (MISSION-002):** the 128 MiB figure is the RKAF *SDK template's* value, not this board's DRAM. The board's DRAM must cover `0x6BF00000` (≥ 192 MiB, likely a 256 MiB part), and `WAV_ADDR 0x6BE00000` is the EBC waveform buffer. See `research/rk29-reference/RK2918-MEMORY-MAP.md` and `research/EVIDENCE-INDEX.md` (`E-029b`, `E-024`).

## SoC and core

| Item | Value | Confidence | Evidence / source |
|---|---|---|---|
| SoC | **Rockchip RK2906** (`APSB284`, date code `1347`) | VERIFIED | Chip top mark in the teardown photo; cross-checked by the factory kernel's Vivante GPU (`galcore.baseAddress`) — RK2906's GC800, not RK2918's Mali-400 (E-002, E-002b, E-009) |
| Board model | SDK `rk29sdk` (from the firmware); PCB `IDIG P020 -V1.1`, built 2013-09-16 | VERIFIED | `PARMw` `MACHINE_MODEL=rk29sdk`; board silkscreen (E-090) |
| CPU | **single ARM Cortex-A8 core** (ARMv7-A, VFPv3 + NEON) | `VERIFIED` (SDK tree) | `CONFIG_VFP=y`, `CONFIG_VFPv3=y`, `CONFIG_NEON=y`, no `CONFIG_VFPv4` in `rk29_LB_defconfig:464-466` — the A8 signature; `__v7_setup` + `v7_processor_functions` (single core) (E-009) |
| RAM | **256 MiB** DDR3, 128-bit wide — part **WINS `VP5TQ2G1635FFP-F9`** (2 Gbit, 128M×16, 96-ball FBGA), @ physical base `0x60000000` | `VERIFIED` (marking) / `CORROBORATED` (list entry) | Top mark in the teardown photo; the same device is √-validated for RK290x in Rockchip's DDR support list; ≥ 192 MiB also required by the kernel's `"ebc buf"` at `0x6BE00000` (E-029b, E-092) |
| RAM (ATAGS) | ATAG block `0x60000800`; kernel load `0x60408000` | VERIFIED | `PARMw` at SRC-IMG offset `0x57640` (E-022, E-023) |
| Waveform/LUT | `WAV_ADDR = 0x6be00000` | VERIFIED | `PARMw` (E-024); contents UNKNOWN until read from device |
| Internal storage | NAND-style MTD storage | VERIFIED | `mtdparts=rk29xxnand:` cmdline (E-008) |
| Physical NAND part | **Micron 32 Gbit (4 GB) x8 MLC NAND, 48-pin TSOP-I** (mark `29F32G08CBACA`, package code `WP`) | VERIFIED | Teardown photo; decoding matches Micron's `MT29F32G08CBADBWPR` family (E-008b). The "Hynix" inference from the loader is **retracted** |
| Debug port | **4 gold test pads `TX`, `RX`, `3.3V`, `GND`** — a 3.3 V serial console, matching `console=ttyS1,115200n8n` | VERIFIED | Teardown photo (E-091, E-027) |
| Display transport | `/dev/graphics/fb0` + `requestEpdMode(int)` ioctl | VERIFIED | carved `elf_10` @ `0x018C1A40`, `elf_15` @ `0x0197E240` (E-040, E-042) |
| Frontlight | sysfs LED `/sys/class/leds/lcd-backlight/brightness` | VERIFIED | `elf_00` @ `0x0172CE40` (E-041) |
| Wi-Fi | **Realtek RTL8188EUS** (802.11n 1×1, USB 2.0) on a blue daughterboard, 24.000 MHz crystal, `ANT` pad + coax, `EARF` element | VERIFIED | Teardown photo, mark `RTL8188EUS / D6J83P1 / GD39 / TAIWAN` (E-045) |
| Touch | capacitive touch flex `-01A-V2` with a COG controller (marking illegible); firmware names Cypress CYTTSP | flex VERIFIED; controller CORROBORATED | Teardown photo (E-094); `cytts_touch_ts_resume` strings (E-046) |
| PMIC / E-ink rails | TI TPS65185 ("papyrus") | CORROBORATED | `pmic-tps65185-i2c.c` (E-047) |
| VPU | RK VPU service present (`VPU_SERVICE`, `vpu_mem`) | CORROBORATED | `arch/arm/mach-rk29/vpu_mem.c`, `VPU_SERVICE: Compatible HW found` (E-050, INVESTIGATED) |
| GPIO | 7 RK29 GPIO banks (A..G) | VERIFIED | `rk29_gpio_irq_setup: %d gpio irqs in 7 banks` (offset `0x4c18ad`) |
| GPU / 3D | Vivante Galcore | VERIFIED | `galcore.baseAddress` runtime param (offset `0x4499f1`) |
| USB | DWC OTG (`dwc_otg`) | VERIFIED | driver strings (offset `0x447a05`) |
| Kernel build | Linux 2.6.32.27, 2014-01-23, gcc 4.4.0, #1870 PREEMPT | VERIFIED | kernel banner (E-006, E-007) |
| Boot console | `ttyS1` @ 115200n8nn (UART1) | VERIFIED | `PARMw` CMDLINE (E-027) |
| NAND storage unit | ~512-byte sectors for partition numbers | CORROBORATED | `research/boot/FLASH-PARTITION-MAP.md` |
| Battery | voltage + NTC temperature (in EPD path) | INFERRED | `ntc temperature = %d` (offset `0x4d9448`) |
| E-Ink LUT | either NAND or SPI flash; both init strings present | UNKNOWN | `epd_lut_from_nand_init`, `epd_lut_from_spi_init` |

## Critical corrections

- The SoC is an **RK2906**, not an RK2918 (`E-002b`). Every address taken from the
  public RK2918 tree is therefore *RK2918-flavoured* and must be re-derived from an
  RK2906 source before use. No driver in this repo writes any RK29 register —
  see `docs/hardware/SOC-REGISTER-MAP.md` (ADR 0009).
- The original Allwinner-A13 assumption was REFUTED by the factory firmware (E-001).
  PocketBook/A13 material is an *architecture* reference only.
- The E-Ink controller type, waveform/LUT format and refresh-mode set **were**
  recovered from the factory kernel on 2026-10-31 (`E-043`, `E-044`) — but the
  controller *chip* itself is still unknown: it lives on the panel module, which
  the teardown did not open (`E-095`).

## Partition map (pointer)

See `docs/hardware/MEMORY-MAP.md` for the NAND `mtdparts` layout and `research/factory-firmware/extracted/PARTITION-MAP.md` for the raw block.

Related: `research/hardware/HARDWARE-UNKNOWNS.md`, `docs/research/FIRMWARE-ANALYSIS.md`.

## Cross-references

- Memory layout: `MEMORY-MAP.md`.
- Register bases: `SOC-REGISTER-MAP.md` (UNKNOWN bases per ADR 0009).
- Bring-up questions: `HARDWARE-UNKNOWNS.md` (Q-001 .. Q-007).
- Power: `POWER-TREE.md`.
