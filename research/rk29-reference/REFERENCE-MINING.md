# Reference mining for RK2918 E-Ink work

## A. DJNoXD/rockchip-kernel-rk2918

- Commit inspected: 39c3d4980d3a7451d5d7e0d7f64feb03f5516d72 (depth-1 clone, 2026-10-30).
- URL: https://github.com/DJNoXD/rockchip-kernel-rk2918 (Linux 3.0.8 tree).

Concrete facts:
- Architecture: `arch/arm/mach-rk29/`; DRAM base RK29_SDRAM_PHYS=0x60000000; EBC block RK29_EBC_PHYS=0x10114000, size 16 KiB.
- Boot constants: zreladdr 0x60408000, params_phys 0x60088000, initrd_phys 0x60800000.
- Interrupt map: IRQ_EBC = RK29XX_IRQ(15) (IRQ 47); also IRQ_VEPU (10), IRQ_VDPU (11), IRQ_LCDC (13), IRQ_NANDC (27).
- VPU: prebuilt `vpu_service.uu` / `vpu_mem.uu` (uuencoded ARM objects) plus headers `vpu_service.h`, `vpu_mem.h`, `vpu.h`; symbols vepu_isr/vdpu_isr present. So the "VPU driver" is a closed blob, not readable C.
- NAND: `drivers/mtd/nand/rk29_nand.c` exists; rk29_nand handles NAND controller. Nand command register constants in `rk29_nand.h`.
- Clocks: provided as uuencoded `clock.uu`; DDR init as uuencoded `ddr.uu` (closed blobs).
- Display fb driver: `drivers/video/rk29_fb.c` (ioctl-based LCD/overlay, no EPD mode API). EBC/EPD has no in-tree driver.
- EPD pins: `arch/arm/mach-rk29/include/mach/iomux.h` constants GPIO0L_EBC_*.

Transferable: mach-level constants, IRQ numbers, bootloader addresses, the fact that VPU/NAND/EBC exist as hardware blocks; reverse-engineering methodology using the public `.uu` blobs.
Not transferable / unavailable: readable EPD driver code (absent); RK29 register details beyond those constants.

## B. hsw/onyx-rc2-ebc

- Commit inspected: 99ce0fbaa96741a66aabe50f5d877596111bdb7f.
- Scope: reverse engineering of the stock **RK3026** EBC driver in ONYX Robinson Crusoe 2. Methodology: static analysis of the raw kernel Image (disassembly/decompilation), Unicorn emulation of single functions, device register readback, kallsyms recovery.

Transferable structure:
- /dev/ebc ioctl ABI and struct ebc_buf_info; userspace mode numbers 0-6,8-12,15 (7,13,14 invalid; 16 internal only).
- Buffer model: 4 slots, 8 MB pool base 0x7f700000, mode 16/10 etc.
- LUT pipeline details (5-bit tbl[f][32][32], even-index packing) and temperature quirks.
- REAGL algorithm (mode 15): two-pass halo/threshold, internal mode 16.
- Methodology directly reusable: Unicorn checks, kallsyms, Ghidra headless recipes, struct offset tables.

RK3026-specific and must NOT be transferred to RK2918 without verification:
- register map/values (base, masks, INT layout), timing numbers (1448x1072, 40 MHz, 11.96 ms/frame);
- panel/PMIC (TPS65185) sequence and addresses;
- memory addresses (0x7f700000 pool, 0x7ff00000 waveform) and panel size;
- SoC variant differences (RK3026 vs RK2918 EBC register feature set).

## C. Linux ARM DRM EBC RFC (Samuel Holland)

- Source: https://lists.infradead.org/pipermail/linux-arm-kernel/2022-April/733522.html (RFC PATCH 03/16).
- Describes upstream kernel's view of the EBC as a timing controller sending timing signals and pixel waveforms to EPD; direct mode reads precomputed source-driver polarity from RAM buffers, LUT modes read pixel luminance and compute polarity via LUT.
- Register map published in that patch is for **RK3568-class** EBC (EBC_DSP_START 0x0000 ... EBC_LUT_DATA 0x1000, 0x4ffc max register). It cannot be ported to RK2918 without verification; addresses/masks/bits may differ. The onyx doc confirms later `ebc-dev` gets the RK3026 INT/WIN_CTRL/frame count/LUT size wrong, reinforcing that register maps are SoC-generation-specific.
