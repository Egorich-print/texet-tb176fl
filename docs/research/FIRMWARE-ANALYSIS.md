# Firmware Analysis — teXet TB-176FL Factory Image

Consolidates `research/boot/RKFW-FORMAT.md`, `research/boot/FLASH-PARTITION-MAP.md`,
`research/boot/FLASHING-PROCEDURE.md`, `research/factory-firmware/extracted/PARTITION-MAP.md`,
`research/hardware/SOC-IDENTIFICATION-EVIDENCE.md`, `research/EVIDENCE-INDEX.md`.

## Image identity

| Field | Value |
|---|---|
| File | `teXet_TB-176FL_firmware_v1.0.img` |
| Size | 162 494 052 bytes |
| SHA-256 | `1804e8b441945b903fc1889c8f8076f98cf1f247647746cf773b7976b884665c` |
| Container | Rockchip RKFW with a `BOOT` (usbplug loader) entry (E-001, E-003) |
| Vendor archive | `teXet_TB-176FL_firmware_v1.0_1403679383.rar` (RAR5; extracted with `unar`, p7zip/7-Zip refuse methods m3:22/m3:17) |
| Updater | Stock Rockchip Upgrade Tool v1.5 (Fuzhou Rockchip), not teXet-specific (E-005) |
| Flashing mode sequence | LOADER → Erase IDB → MASKROM → Upgrade (research/boot/FLASHING-PROCEDURE.md, p.1–6) |

## Platform identification (the load-bearing correction)

The original mission brief (Allwinner A13 / sun5i) was REFUTED: the factory firmware is
Rockchip RK2918 (`rk29sdk` / machine `2929` / NAND `rk29xxnand`). Evidence:

- RKFW magic `RKFW` at offset `0x00`; `BOOT` entry at `0x66` (SRC-IMG offset `0x00`/`0x66`) (E-001).
- UTF-16 strings in header: `RK29XX_DDR_USB_V2.0`, `rk29usbplug`, `FlashBoot`.
- `PARMw` block at SRC-IMG offset `0x57640`: `MACHINE_MODEL: rk29sdk`, `MACHINE: 2929`,
  `MANUFACTURER: RK29SDK`, `MACHINE_ID: 007` (E-002).
- Kernel command line `mtdparts=rk29xxnand:...` (E-008).
- Kernel arch `mach-rk29`, drivers `rk29_gpio`, `rk29_cpufreq`, `mach-rk29/vpu_mem.c`,
  `rk29_ebc` (SOC-IDENTIFICATION-EVIDENCE).
- Kernel banner: Linux 2.6.32.27, `songhongyang@xrz123-OptiPlex-780`, gcc 4.4.0, #1870 PREEMPT 2014-01-23.
- A secondary parameter block at `0x2b600` says `rk2818sdk`/`rk28xxnand` — a naming artifact
  of the rk28xx NAND driver, not a contradiction; corroborated (SOC-IDENTIFICATION-EVIDENCE).

## Extracted partition & load parameters (PARMw @ 0x57640)

- `FIRMWARE_VER` `1.0.1` (file named v1.0, internal 1.0.1)
- `ATAG` `0x60000800`, `KERNEL_IMG` `0x60408000`, `WAV_ADDR` `0x6be00000`, `CHECK_MASK` `0x80`
- `COMBINATION_KEY` `0,6,A,1,0` (A = Android-style partition set)
- Console `ttyS1`, `115200n8n`, `init=/init`, initrd `0x62000000,0x800000` (8 MiB)
- 10 partitions: misc/kernel/boot/recovery/backup/cache/userdata/kpanic/system/user (see MEMORY-MAP.md).

## Carved artefacts (tools/firmware-extract/extract_firmware.py, signature-driven, never executes)

- 2 kernels (primary + backup partition copies; delta 0x600000) (E-010).
- 2 gzip initramds.
- 2 cpio archives.
- ~232 ARM ELF binaries from user-space portion.
- Tooling: signature-driven, never executes; MANIFEST.json records offsets + SHA-256 for every blob.
- USB-plug loader entry at offset 102 with UTF-16 strings `RK29XX_DDR_USB_V2.0`, `rk29usbplug`.

## Substance found in the image

- iomem / VPU: `VPU_SERVICE: Compatible HW found`, `vpu_mem`, `hclk_cpu_vcodec`, `pd_vcodec`,
  dec/pp/enc ISRs (H264-VPU source).
- Wi-Fi RTL8188EU(S) (driver strings `8188eu`, `rtl8188e_iol_efuse_patch`).
- Touch CYTTSP (Cypress), PMIC TPS65185 ("papyrus"), Vivante Galcore GPU, DWC OTG USB,
  7 GPIO banks, `rk29_ebc` EPD engine, `rk28_bl` backlight.
- E-Ink host interface: `/dev/graphics/fb0`, `requestEpdMode(int)` ioctl, partial write path
  (`+++ LOG: write partial (%d of %d)`), frontlight sysfs path.
- NO `epdc` string in carved ELF (kernel driver portion absent); NO waveform/LUT strings;
  NO H.264/AV1 codec component names (no `omx`/`MediaCodec`); NO `epd_lut_from_*` register detail.

## Compression / measurement

The only strong codec-ish code in carved ELFs is a PDF/image decoder (`JP2KArithDecoder.cpp`,
JBIG2/JPEG2000 symbols), not video.

## What this document is not

It is consolidation, not new research. Confidence vocabulary unchanged (EVIDENCE-INDEX).
RK2918 peripheral bases remain UNKNOWN (ADR 0009). Cross-ref: `docs/hardware/*`, `docs/research/EINK-RESEARCH.md`.
