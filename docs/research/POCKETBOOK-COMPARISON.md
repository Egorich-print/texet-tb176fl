# PocketBook (Allwinner A13) vs teXet TB-176FL (Rockchip RK2918) — Comparison

**WARNING:** These are DIFFERENT platforms. PocketBook uses an Allwinner A13 (sun5i, Cortex-A8)
running Linux; teXet TB-176FL uses a Rockchip RK2918 (rk29, Cortex-A8) running Android 2.6.32.
Any characteristic of one must not be transferred to the other — in particular NAND geometry,
peripheral base addresses, PMIC (A13 uses AXP209) and E-Ink driver details. PocketBook material is
an *architecture* reference for Linux-on-e-reader integration only (EVIDENCE-INDEX §7, E-063).

## Platform comparison

| Attribute | teXet TB-176FL | PocketBook (A13) Platform / pb515 | Source for each side |
|---|---|---|---|
| SoC | Rockchip RK2918 (`rk29sdk`, machine 2929) | Allwinner A13 (sun5i, Cortex-A8) | teXet: `PARMw`, kernel banner (VERIFIED); PocketBook: public `pocketbook/Platform_A13` |
| ISA | ARMv7-A, single core | ARMv7-A, single core | both public |
| RAM | ≥ 192 MiB (likely 256 MiB) @ `0x60000000` | varies (PB model) | teXet E-029b; PocketBook board docs |
| OS | Android 2.6.32.27, `init=/init` | Linux 3.0 | teXet E-006; PocketBook public |
| Storage | NAND, `rk29xxnand`, 10-partition mtdparts | MMC / NAND per board | teXet E-008 |
| Flashing | Rockchip MASKROM/LOADER (rockusb) | Allwinner FEL / proprietary | E-004; PocketBook public |
| PMIC | TI TPS65185 (papyrus) (CORROBORATED) | Allwinner AXP209 | E-047; PocketBook docs |
| E-Ink | `/dev/graphics/fb0` + `requestEpdMode` ioctl; rk29 EBC engine | sunxi DEBE/TCON0, kernel EPDC | teXet E-040; PocketBook (public, different SoC) |
| Network | RTL8188EU (USB) (CORROBORATED) | varies | E-045 |
| GPU | Vivante Galcore | (model-dependent) | teXet HARDWARE-INVENTORY |
| Console | `ttyS1` @ 115200n8nn | model-dependent | E-027 |

## What is transferable (design only)

- General Linux-on-e-reader integration *shape*: devicetree / kernel init ordering, input drivers,
  PMIC interaction patterns (PocketBook public BSP attempt, AXP209 notes) — useful only if the project
  ever moves to mainline Linux on a different SoC.
- Waveform temp-range aware update selection (from WBF/WRF tools + KOReader) — pattern only.
- Android-side reader UX (AlReader, KOReader) — interface inspiration; analyze SRC-APK ourselves.
- Ergonomic module partition (Display / Input / Power / Storage / App loader) from PocketMage/Penkesu —
  hardware-agnostic software structure.

## What must NOT be transferred (hardware specifics)

- Allwinner peripheral addresses (sunxi MMC, I2C, SPI, PWM, UART, GPIO bases).
- AXP209 register map, rail list, battery/fuel-gauge behaviour.
- Sunxi DEBE/TCON register layouts and waveform framing details.
- u-boot / sunxi boot rom timing and FEL protocol.
- NAND geometry / bad-block handling as used on A13 boards.

## Reusable references (licenses, see research/references/REFERENCES-MANIFEST.md)

| Repo | SoC | License | Used for |
|---|---|---|---|
| PocketBook Platform_A13 | Allwinner A13 | GPL-2.0 (kernel) | Linux-on-e-reader integration lessons ONLY |
| pkoscik/pb515-bsp + pb515-doc | Allwinner A13 | kernel GPL | HW init docs (AXP209, MMC); e-ink NOT solved upstream |
| crosspoint-reader/crosspoint-reader | ESP32-C3/S3 (RISC-V/Xtensa) | MIT | embedded reader code reference (refresh cadence, fonts) |
| koreader/koreader | many Linux readers | AGPL-3.0 | design only — AGPL trap if linked |
| fread-ink/inkwave | host CLI | GPL-2.0 | WBF/WRF format spec (FACTS; tool re-implemented, not copied) |

## Consequences for the teXet project

- Our bare-metal Rust firmware does not and will not use PocketBook's A13 kernel or drivers.
- No PocketBook-derived fact may appear as a teXet fact or as a number in SOC-REGISTER-MAP.
- Any future E-Ink driver must come from the device's own kernel/driver (Q-003), not from
  pb515 cross-vendor borrowing.

Cross-ref: `docs/hardware/HARDWARE-INVENTORY.md`, `docs/hardware/SOC-REGISTER-MAP.md`.
