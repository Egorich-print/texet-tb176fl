# E-Ink Host Interface (TB-176FL)

- Display surface: /dev/graphics/fb0 (string in elf_10 and elf_15, offsets 0x018C1A40 / 0x0197E240).
- Control: EPD mode requested through android::DisplayHardware::requestEpdMode(int) and android::FramebufferNativeWindow::requestEpdMode(int) (demangled symbols).
- Transport from user-space to kernel: ioctl (string present; exact ioctl number/struct NOT recovered -> UNKNOWN).
- Front light: sysfs /sys/class/leds/lcd-backlight/brightness (path confirmed, elf_00 offset 0x0172CE40); also /als, /registers.
- Console/VT: /dev/tty0, ioctl KDSETMODE/KD_GRAPHICS, VT_ACTIVATE/WAITACTIVE/RELDISP/SETMODE (elf_10).
- SurfaceFlinger graphics init (string in elf_10).
- Partial update evidence: "+++ LOG: write partial (%d of %d)" (elf_11 offset 0x018F2240) -> code implements partial writes.

NOT FOUND: exact EPD ioctl nr, waveform sysfs path, temperature sensor channel, GPIO/PWM for frontlight brightness levels.
