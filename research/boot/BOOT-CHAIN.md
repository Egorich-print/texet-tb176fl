# Boot chain — teXet TB-176FL (Rockchip RK29xx)

## Sequence (confidence: medium-high)
1. **BootROM** in SoC reads the IDB (ID Block) from NAND flash. If valid, loads the **loader** ("usbplug"/FlashBoot) stage.
2. If IDB/loader is invalid or recovery key held: device enters **MASKROM mode** (ROM USB protocol, VID 0x2207).
3. **Loader (usbplug)** stage is downloaded (RAM) by Rockchip tool; it initializes DDR and exposes **LOADER mode** USB (Rockusb).
4. Loader loads U-Boot/Android bootloader from `boot`/`system` partitions → **kernel** (Linux 2.6.32.27) with cmdline above.
5. Kernel mounts rootfs/ramdisk (`init=/init`, initrd), starts Android init, then E-Ink/HW services.

## Key distinctions
- **BootROM**: on-chip, immutable, supports MASKROM USB recovery.
- **MASKROM**: ROM-level USB mode; device enumerates as VID 0x2207, supported by Rockchip maskrom tools. Used when loader/IDB destroyed.
- **Loader / usbplug**: small DDR-init + USB protocol downloaded into RAM by the tool; runs from RAM, not flash. This is why "ldr" (load into RAM) is non-destructive.
- U-Boot/Android bootloader in `boot` partition is the next stage after loader.

## Evidence
- Kernel cmdline in image: `console=ttyS1,115200n8n ... init=/init ... mtdparts=rk29xxnand:...`
- Kernel: Linux 2.6.32.27
- Drivers: rockusb (Driver/), tool strings "IDB", "Maskrom"/"Loader".
- UART: ttyS1 @ 115200 → collect boot log over UART.

## Two kernel copies
- `kernel` partition + `recovery` partition = two kernel images (primary + recovery). `backup` partition (0x78000) likely stores an additional backup of boot/system for OTA/failsafe. Needs live verification.
