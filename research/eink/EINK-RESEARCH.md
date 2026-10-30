# E-Ink Research (TB-176FL)

Panel type: UNKNOWN beyond "600x800 grayscale E-Ink" (user spec). Image strings do not contain panel size. Controller type NARROWED but not confirmed: Android EPD-mode extension over /dev/graphics/fb0; kernel epdc driver not in carved user-space. Likely Rockchip e-ink controller (EPDC) family given RK28xx, but no "epdc" string found in carved ELF (NONE). Mark UNKNOWN pending kernel image.

Refresh modes observed in code:
1. Full surface via SurfaceFlinger DisplayHardware (general path).
2. EPD mode request (requestEpdMode) — switches controller behaviour.
3. Partial write ("+++ LOG: write partial (%d of %d)", elf_11 offset 0x018F2240) — partial update implemented.
Fast mono (A2/DU) and ghost-removal/clear: NOT evidenced -> UNKNOWN.

Front light: sysfs lcd-backlight brightness/als/registers (elf_00).

Temperature compensation: NOT found -> UNKNOWN.

Controller register/command map: UNKNOWN (kernel driver absent). See EINK-REGISTERS.md.
