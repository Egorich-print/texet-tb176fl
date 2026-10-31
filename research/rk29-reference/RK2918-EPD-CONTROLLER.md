# RK2918 EPD (E-Book Display) controller (datasheet chapter 1.1.10)

Source: `RK2918 datasheet V1.0.pdf`, Rockchip, preliminary, Jan 2011, p.16; block diagram p.20.

## EPD interface capabilities (p.16)

- System side: AHB slave for register configuration; AHB master with DMA for frame data transfer; interrupt output.
- EPD (Electrophoretic Display) interface:
  - up to 2048x2048 resolution
  - up to 16 level gray scale
  - LUT can be updated
  - direct mode and LUT mode
  - all-update mode and diff-update mode
  - single-phase and multi-phase modes
  - window display
  - source driver interface
  - gate driver interface

## Related feature lines

- §1.1.10 lists "eBook display interface with 2048x2048 maximum resolution" (p.6 area, table of contents line 149).
- §1.1.5 system component mentions "eBook display controller" separately from LCD controller (p.~14).
- LCDC provides 3 x 256 x 8 bits display LUTs and overlays; not the EPD controller.

## Claims NOT in the datasheet

- No register map, no ioctls, no panel timing I2C/TPS details, no waveform LUT format. Those come from kernel code (IRQ_EBC, RK29_EBC_PHYS=0x10114000) and reverse-engineered vendor drivers; see REFERENCE-MINING.md. RK29 kernel tree contains no EBC/EPD driver (only base address/IRQ definitions and pin mux constants GPIO0L_EBC_*).

## Kernel block identification

- RK29_EBC_PHYS = 0x10114000, RK29_EBC_SIZE = SZ_16K (`rk29_iomap.h`).
- IRQ_EBC = RK29XX_IRQ(15) (`irqs.h`).
- No in-tree driver references RK29_EBC; vpu_service exists as a prebuilt uuencoded object.
