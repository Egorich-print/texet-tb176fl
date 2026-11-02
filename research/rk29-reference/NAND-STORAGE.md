# NAND storage — TB-176FL

**Date:** 2026-10-31 (MISSION-002 P0.3) · closes the P0.3 question as far as
software evidence allows.

## Controller (VERIFIED)

The storage is behind Rockchip's **NAND controller block (NANDC)** of the
RK29xx generation:

* Base `0x10500000`, 16 KiB (`RK29_NANDC_PHYS`, `arch/arm/mach-rk29/include/
  mach/rk29_iomap.h` — see `RK2918-PERIPHERAL-MAP.md` §1).
* Driver `drivers/mtd/nand/rk29_nand.c` (in-tree, GPL — study only, never
  copy): FMCTL/FMWAIT/FLCTL/BCHCTL/BCHST register set, per-CS command/address/
  data ports, 2 KiB page + spare SRAM, **BCH hardware ECC** (1024 B data /
  28 B ECC, OOB bytes 4–31) or SW ECC 256/3, FMCTL chip-select bits 0–7,
  `NANDC_VER` id register at `+0x160`.
* Both config documents in the factory image name the **driver family**, not
  a part: `mtdparts=rk29xxnand` (running cmdline) vs `mtd_id=rk28xxnand`
  (RKAF SDK template).

## Physical part

* **Hynix-family evidence (strong, INFERRED):** the decrypted factory
  bootloader (`FlashBoot`, RC4-off) contains Hynix-specific read-retry
  strings — `Hynix row=0x%x offset = %d , try count = %d ,status=%x` — i.e.
  the shipped loader carries the Hynix OTP read-retry path. The public tree's
  `rk29_nand.c` has **no** vendor retry tables (grep-verified absence), so
  this logic is a factory addition matched to the fitted flash.
* **Exact part number, capacity, geometry: `UNKNOWN`.** Nothing in the image
  states a density; the `"user"` partition is `-@0x0024c000` ("rest of
  device"), which is itself size evidence only at runtime.

## How to close it (hardware day)

1. Boot to RAM, read `/proc/mtd` + `dmesg` (the driver prints the detected
   chip id, page size, OOB and block count at probe).
2. Or read `NANDC_VER` at `0x10500160` from a bare-metal probe.

Until then every layout statement beyond the ten `PARMw` partitions stays
`UNKNOWN`.
