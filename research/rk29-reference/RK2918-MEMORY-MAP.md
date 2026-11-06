# RK2918 memory map (teXet TB-176FL)

**Updated:** 2026-10-31 (MISSION-002 P0.2) · superseded the 2026-10-30 draft.

Confidence labels as in `research/EVIDENCE-INDEX.md`. Factory-kernel facts are
`VERIFIED` against the carved kernel image (see
`research/eink/EPD-ABI-AND-MODES.md` §1 for provenance) and the public tree
(`/tmp/clone`, commit `39c3d4980d3a7451d5d7e0d7f64feb03f5516d72`).

## DRAM

| Fact | Value | Confidence | Source |
|---|---|---|---|
| DRAM physical base | `0x60000000` | `VERIFIED` | tree `rk29_iomap.h:40` (`RK29_SDRAM_PHYS`) **and** factory `RKAF BEGIN RAM`, **and** the kernel board data (kernel Image loaded at `0x60408000`, tags at `0x60088000`, initrd at `0x62000000`) |
| ATAG/kernel/initrd addresses | `0x60000800` / `0x60408000` / `0x60800000` | `VERIFIED` | tree `arch/arm/mach-rk29/Makefile.boot`; `PARMw` ATAG/KERNEL_IMG agree; bootimg headers agree |
| DRAM size, this board | **256 MiB** (`VERIFIED`, E-029b/E-092: WINS `VP5TQ2G1635FFP-F9`, 2 Gbit DDR3) | `VERIFIED` | teardown `research/device/TEARDOWN-EVIDENCE.md` §2.3; closed by part number |

**The 128 MiB figure is dead.** `RKAF BEGIN RAM size=128` comes from the same
SDK template that states `rk2818sdk` and a *different* partition table — it is
template evidence, not device evidence. The decisive device-side fact:

* The factory kernel's board data carries the platform resource
  `"ebc buf"` = **`0x6BE00000..0x6BEFFFFF` (1 MiB)** — the waveform buffer the
  kernel ioremaps and reads (`rk29_ebc_probe`, `"ebc buf"` resource; single
  occurrence in the image). The bootloader populates it from NAND
  (`FlashBoot` prints `wav_addr = %x`).
* For that window to hold real data, DRAM must cover `0x6BF00000`, i.e.
  **≥ 192 MiB ⇒ the part is a 256 MiB density** (commercial JEDEC densities
  above 192 MiB start at 256 MiB).

The exact size is closed by the part number: **256 MiB** (2 Gbit), no
further device read is required. (`/proc/iomem` remains useful for confirming
the region, but it cannot change this value.)

Datasheet context (RK2918 V1.0 §1.1.2): DDR interface supports up to 2 ranks ×
1 GiB addressing — so the *SoC* ceiling is unrelated to the board's part.

## WAV_ADDR = 0x6BE00000 — RESOLVED

`WAV_ADDR` in the `PARMw` parameter block is **the EPD waveform buffer**: the
same address as the kernel's `"ebc buf"` platform resource, filled by the
bootloader from NAND, ioremapped by `rk29_ebc_probe`, and parsed by the EBC
driver as the waveform/LUT source (`epd_lut_from_nand_init`). The old
contradiction ("62 MiB past the end of a 128 MiB DRAM") dissolved: the 128 MiB
was the wrong document's figure. `VERIFIED` (kernel board data + driver
behaviour).

## Peripheral resources of the EBC subsystem (factory board data)

| Resource | Value | Confidence |
|---|---|---|
| `"ebc reg"` | `0x10114000..0x10117FFF` (16 KiB), IORESOURCE_MEM | `VERIFIED` (factory kernel; agrees with tree `RK29_EBC_PHYS`/`SZ_16K`) |
| `"ebc irq"` | IRQ **47**, IORESOURCE_IRQ | `VERIFIED` (agrees with tree `IRQ_EBC = RK29XX_IRQ(15)`) |
| `"ebc buf"` | `0x6BE00000..0x6BEFFFFF` (1 MiB), IORESOURCE_MEM | `VERIFIED` |
| EBC clocks | `aclk_lcdc` (re-parented to `general_pll`, rate from board data), `hclk_lcdc`, `hclk_disp_matrix`, `aclk_ddr_lcdc`, `aclk_disp_matrix`, `hclk_cpu_display`, power domain `pd_display` | `VERIFIED` (clk_get name arguments in `rk29_ebc_probe`) |

## Boot constants (kernel)

* zreladdr `0x60408000`, params_phys `0x60088000`, initrd_phys `0x60800000`
  (`VERIFIED`, tree `Makefile.boot`; the bootimg headers use
  kernel `0x60408000`, ramdisk `0x62000000`, tags `0x60088000`).
* Kernel VA base: `0xC0000000 + (PA − 0x60000000)`; Image VA `0xC0408000`
  (`VERIFIED`, kallsyms first entry).

## Related boot constants (loader)

* `KERNEL_IMG 0x60408000` (`PARMw`) = bootimg `kernel_addr` — consistent.
* `RKAF krnl_addr 0x60008000` — the SDK-template load address, 32 KiB into
  DRAM (immediately after the ATAG block). Remains template-only.
* The full tree-derived peripheral base/IRQ table lives in
  `research/rk29-reference/RK2918-PERIPHERAL-MAP.md`.
