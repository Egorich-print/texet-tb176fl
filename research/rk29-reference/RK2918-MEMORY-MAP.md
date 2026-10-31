# RK2918 memory map (teXet TB-176FL)

## DRAM base and supported sizes

- DRAM physical base: 0x60000000 (`RK29_SDRAM_PHYS`, `arch/arm/mach-rk29/include/mach/rk29_iomap.h` line 40).
- RK2918 datasheet §1.1.2 / §1.1.4 (p.7-8): DDR interface supports DDRIII/DDRII/LPDDR, 16/32-bit data width, up to 2 ranks (chip selects), up to 1 GB address space per rank.
- Kernel config knob `RK29_MEM_SIZE_M` (Kconfig default 512 MB; configs ship 512/1024 MB) shows the size is board-configured, not fixed by the SoC. Source: `/tmp/clone` `arch/arm/mach-rk29/Kconfig:158`.
- No table in the 68-page preliminary datasheet gives a full linear memory map above 0x60000000; only the per-rank maximum. Claim on exact ceiling: UNKNOWN beyond "up to 2 GB total addressable DRAM" (datasheet §1.1.2).

## WAV_ADDR = 0x6be00000

Offset from DRAM base: 0x6be00000 - 0x60000000 = 0x0BE00000 = 190 MiB.

- A 128 MiB DRAM ends at 0x68000000. 0x6be00000 lies 62 MiB past that end, so a 128 MiB RK2918 configuration is inconsistent with this parameter. The device must ship with >= 256 MiB of DRAM if WAV_ADDR is DRAM-resident. Confidence: MEDIUM-HIGH.
- Meaning of WAV_ADDR in Rockchip's parameter format is not documented in RK29 kernel sources or the preliminary datasheet searched (no matching symbol). Name and the onyx-rc2 convention (waveform_addr=0x7ff00000 window holding waveform binary) suggest it is a DRAM buffer/base used for waveform/LUT-related data, not a wave file's storage location. Exact semantics: UNKNOWN. Do not treat as definitively a "waveform LUT" address; E-Ink waveform formats are handled by the EBC driver, and WAV_ADDR is not consumed by any code present in this kernel tree.

## Related boot constants (kernel)

- zreladdr = 0x60408000, params_phys = 0x60088000, initrd_phys = 0x60800000 (`arch/arm/mach-rk29/Makefile.boot`).
- ATAG param block (PARAM) reports WAV_ADDR:0x6be00000, KERNEL_IMG:0x60408000 (matches zreladdr).
