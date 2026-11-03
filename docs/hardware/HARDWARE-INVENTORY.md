# Hardware Inventory — teXet TB-176FL

> **SoC identification (revised 2026-10-30).** The factory image identifies the
> **Rockchip RK29xx generation** and the board model `rk29sdk` — `VERIFIED`, from two
> independent configuration documents. The **physical part is most likely RK2918** —
> `INFERRED`, not verified: `MACHINE: 2929` is a machine id, and the package's own SDK
> template names `rk2818sdk` (RK2818 and RK2918 are the same silicon under two names).
> "RK2918" is used throughout this document as a working label. See
> `research/rk29-reference/P0-FACTORY-EVIDENCE.md` and
> `research/EVIDENCE-INDEX.md` (`E-002`, `E-002b`).


Source consolidated from `research/hardware/HARDWARE-INVENTORY.md`,
`research/hardware/SOC-IDENTIFICATION-EVIDENCE.md`, and `research/EVIDENCE-INDEX.md`.
Confidence tags per EVIDENCE-INDEX vocabulary (VERIFIED / CORROBORATED / INFERRED / UNKNOWN).
Image-derived claims cite `SRC-IMG` (sha256 `1804e8b4…884665c`) or offset.

> ⚠️ **Superseded 2026-10-31 (MISSION-002):** the 128 MiB figure is the RKAF *SDK template's* value, not this board's DRAM. The board's DRAM must cover `0x6BF00000` (≥ 192 MiB, likely a 256 MiB part), and `WAV_ADDR 0x6BE00000` is the EBC waveform buffer. See `research/rk29-reference/RK2918-MEMORY-MAP.md` and `research/EVIDENCE-INDEX.md` (`E-029b`, `E-024`).

## SoC and core

| Item | Value | Confidence | Evidence / source |
|---|---|---|---|
| SoC | **Rockchip RK29xx generation**, board model `rk29sdk` | VERIFIED | `MACHINE_MODEL=rk29sdk`, `MACHINE=2929` (PARMw @ 0x57640) + `RKAF` descriptor @ 0x2ae40, loader `RK29xxLoader(L)_V2.37.bin` (E-002) |
| Physical part | most likely **RK2918** | INFERRED | machine id only; SDK template says `rk2818sdk`; needs a hardware chip id (E-002b) |
| CPU | ARM Cortex-A8, ARMv7-A (single core) | CORROBORATED | RK2918 profile (E-009); `rk29_cpufreq` symbols; kernel string `CPU architecture` (HARDWARE-INVENTORY) |
| RAM | **≥ 192 MiB** (likely a 256 MiB part; exact total `UNKNOWN`) @ physical base `0x60000000` | `INFERRED` (strong) | base `VERIFIED` (`RKAF` `base_addr=0x60000000`, kernel tree `RK29_SDRAM_PHYS`); size: the kernel's `"ebc buf"` resource at `0x6BE00000..0x6BEFFFFF` requires DRAM ≥ `0x6BF00000` (E-029, E-029b) |
| RAM (ATAGS) | ATAG block `0x60000800`; kernel load `0x60408000` | VERIFIED | `PARMw` at SRC-IMG offset `0x57640` (E-022, E-023) |
| Waveform/LUT | `WAV_ADDR = 0x6be00000` | VERIFIED | `PARMw` (E-024); contents UNKNOWN until read from device |
| Internal storage | NAND-style MTD storage | VERIFIED | `mtdparts=rk29xxnand:` cmdline (E-008) |
| Physical NAND part | — | UNKNOWN | the image carries **both** `mtd_id=rk28xxnand` and `mtdparts=rk29xxnand` — driver-family names, not a part (E-008b) |
| Display transport | `/dev/graphics/fb0` + `requestEpdMode(int)` ioctl | VERIFIED | carved `elf_10` @ `0x018C1A40`, `elf_15` @ `0x0197E240` (E-040, E-042) |
| Frontlight | sysfs LED `/sys/class/leds/lcd-backlight/brightness` | VERIFIED | `elf_00` @ `0x0172CE40` (E-041) |
| Wi-Fi | Realtek RTL8188EU(S) (USB dongle) | CORROBORATED | `8188eu`, `rtl8188e_iol_efuse_patch` strings (E-045) |
| Touch | Cypress TrueTouch CYTTSP | CORROBORATED | `cytts_touch_ts_resume` strings (E-046) |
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

- RK2918 peripheral **base addresses are UNKNOWN** (`E-048`). No driver in this repo writes any RK2918 register. See `docs/hardware/SOC-REGISTER-MAP.md` (ADR 0009).
- The original Allwinner-A13 assumption was REFUTED by the factory firmware (E-001). PocketBook/A13 material is an *architecture* reference only.
- No E-Ink controller type, waveform/LUT or refresh-mode set has been recovered (E-043, E-044).

## Partition map (pointer)

See `docs/hardware/MEMORY-MAP.md` for the NAND `mtdparts` layout and `research/factory-firmware/extracted/PARTITION-MAP.md` for the raw block.

Related: `research/hardware/HARDWARE-UNKNOWNS.md`, `docs/research/FIRMWARE-ANALYSIS.md`.

## Cross-references

- Memory layout: `MEMORY-MAP.md`.
- Register bases: `SOC-REGISTER-MAP.md` (UNKNOWN bases per ADR 0009).
- Bring-up questions: `HARDWARE-UNKNOWNS.md` (Q-001 .. Q-007).
- Power: `POWER-TREE.md`.
