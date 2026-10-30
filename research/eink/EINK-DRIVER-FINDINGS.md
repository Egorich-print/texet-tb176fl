# E-Ink Driver Findings (TB-176FL, RKFW firmware v1.0)

Source image: research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img (162494052 bytes). Extracted under /tmp/eink-work/elfs (carved by ELF magic, not executed).

| # | offset in image | image-relative sha256 | role (evidence) |
|---|---|---|---|
| 0 | 0x0172CE40 | see tmp | FRONTLIGHT/LCD UI HAL: strings "/sys/class/leds/lcd-backlight/brightness", "/sys/class/leds/lcd-backlight/als", "/sys/class/leds/lcd-backlight/registers", "LCD driver registers:", "LCD brightness=" (elf_00_0172ce40.bin, 36045 bytes). |
| 8 | 0x0175EE40 | — | Android APK/resources jar (ic_btn_close_panel, Refresh UI assets). Not a driver. |
| 9 | 0x0180A640 | — | Android APK bundle. Not a driver. |
| 10 | 0x018C1A40 | — | DISPLAY HARDWARE LAYER: ELF shared object, stripped. Strings: android::DisplayHardware::requestEpdMode(int), android::FramebufferNativeWindow::requestEpdMode(int), ioctl, "/dev/graphics/fb0", "SurfaceFlinger's main thread ready to run. Initializing graphics H/W..." (elf_10). |
| 11 | 0x018F2240 | — | LOGGING/IO: ELF shared object. String: "+++ LOG: write partial (%d of %d)" (elf_11). |
| 14 | 0x0196A240 | — | LIB (stripped): "partial character". |
| 15 | 0x0197E240 | — | INPUT/FRAMEBUFFER: ELF shared object (not stripped partial). Strings: android::FramebufferNativeWindow::requestEpdMode(int), "/dev/graphics/fb0", "Hdmi_Display_Cursor open fb0 fail", "MultiTouchInputMapper open fb0 fail" (elf_15). |
| others | — | — | remaining offsets are executables/shared objects without E-Ink-related strings in the searched set; role UNKNOWN. |

Key interface symbol (demangled):
- `_ZNK7android15DisplayHardware14requestEpdModeEi`
- `_ZN7android23FramebufferNativeWindow14requestEpdModeEi`
These indicate an Android extension "EPD mode" that drives /dev/graphics/fb0 via ioctl. Kernel-level controller/driver NOT present in this image portion (RKFW container ships Android user-space; kernel zImage would need separate carve). Marked UNKNOWN for controller type.

CONSTRAINTS: No binary executed. Work performed on copies. Image untouched.
