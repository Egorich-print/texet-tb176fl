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

* **Micron 32 Gbit (4 GB) x8 MLC NAND in 48-pin TSOP-I — `VERIFIED` (2026-11-03).**
  The teardown photo of the package top reads `29F32G08CBACA` (package code `WP`
  printed separately). Decoded against Micron's own part-numbering guide this is
  the `32G` / `08` / `C`(MLC) family, i.e. the published part line
  `MT29F32G08CBADBWPR` — *"32 Gb, x8, MLC, 48-pin TSOP"*. Source and method:
  `research/device/TEARDOWN-EVIDENCE.md` §2.2.
* ~~**Hynix-family evidence (strong, INFERRED)**~~ — **RETRACTED 2026-11-03.**
  The decrypted factory bootloader (`FlashBoot`, RC4-off) does contain
  Hynix-specific read-retry strings (`Hynix row=0x%x offset = %d , try count =
  %d ,status=%x`), and the public tree's `rk29_nand.c` has no vendor retry tables
  (grep-verified absence), so the earlier reading was "a factory addition matched
  to the fitted flash". The teardown shows the fitted flash is **Micron**, so those
  strings are **generic Rockchip SDK loader code** shipped for all vendors — they
  are evidence about the *loader*, not about the *board*.
* **Exact geometry (page size, OOB, block count): still `UNKNOWN`** — the top mark
  fixes the density and organisation, not the geometry. `NANDC` reports the chip
  id and geometry at probe; read them on the device.

## How to close it (hardware day)

1. Attach a 3.3 V USB-TTL adapter to the board's `TX`/`RX`/`GND` test pads
   (`E-091`) and read `/proc/mtd` + `dmesg` — the driver prints the detected chip
   id, page size, OOB and block count at probe.
2. Or read `NANDC_VER` at `0x10500160` from a bare-metal probe.

Until then every layout statement beyond the ten `PARMw` partitions stays
`UNKNOWN`.
