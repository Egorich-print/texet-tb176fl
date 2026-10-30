# Boot Chain — teXet TB-176FL (Rockchip RK2918)

Source: `research/boot/BOOT-CHAIN.md`, `research/boot/FLASHING-PROCEDURE.md`,
`research/boot/RKFW-FORMAT.md`, `research/EVIDENCE-INDEX.md`.

## Sequence

1. **BootROM** (on-chip) reads the ID Block from NAND. If valid, loads the **loader** stage ("usbplug"/FlashBoot).
2. If IDB/loader invalid or recovery key held: device enters **MASKROM mode** — ROM USB protocol, VID 0x2207. The ROM-level recovery path.
3. **Loader (usbplug)** stage is downloaded into RAM by the Rockchip tool; initializes DDR and exposes **LOADER mode** USB (Rockusb driver). Running from RAM, not flash — loading it is non-destructive ("ldr").
4. Loader pulls the Android bootloader/kernel from `boot`/`system` partitions, starts
   **kernel** Linux 2.6.32.27, cmdline shown below.
5. Kernel mounts rootfs/ramdisk (`init=/init`, `initrd=0x62000000,0x800000`), launches Android init, then HW services (E-Ink, input, etc).
6. UART console `ttyS1` @ 115200n8nn carries the boot log — the probe point for everything.

## Kernel command line (from PARMw)

```
console=ttyS1,115200n8n androidboot.console=ttyS1 init=/init
initrd=0x62000000,0x800000
mtdparts=rk29xxnand:<10 partitions, see MEMORY-MAP.md>
```

## MASKROM vs LOADER (critical distinction)

- **MASKROM** = ROM USB protocol; VID 0x2207; works even when IDB is destroyed. Rockchip tool calls this step after `Erase IDB`.
- **LOADER** = RAM-downloaded DDR init + USB protocol. Non-destructive: load into RAM only.
- The stock updater does both deliberately: it goes LOADER → "Erase IDB" → wait for mode switch to MASKROM → Upgrade. A full low-level reflash path.

## Two kernel copies (observed, not fully verified)

- `kernel` partition + `recovery` partition = primary + recovery kernels (image contains 2 copies,
  delta 0x600000 between them) (E-010).
- `backup` partition (large, 0x78000) likely holds an extra boot/system pair for OTA/failsafe.
  Live verification (UART + `/proc/mtd`) still required (Q-001).

## Flashing procedure (stock, for reference only — DESTRUCTIVE)

From the Russian manual PDF (`Обновление ПО_teXet_TB-176FL.pdf`):

1. Back up all data on the device.
2. Extract archive; run `teXet FW updater.exe` as Administrator.
3. Power off device; hold "enter main menu" button; connect USB; release.
4. Install driver from `Driver/x86|win7|vista` etc (Rockchip `rockusb`, x86/x64, Win2000–Win7).
5. Tool reports LOADER mode → click "Erase IDB".
6. Wait several minutes for mode switch to MASKROM → click "Upgrade". Do not press buttons/unplug.
7. On SUCCESS disconnect; device runs post-flash update load; select menu language.

USB VID/PID default Rockchip 0x2207 / 0x330x (resolved at runtime from config.ini).

## Consequences for our bring-up

- **All flashing / IDB erase / partition changes are DESTRUCTIVE and NOT VERIFIED ON DEVICE**
  (see HARDWARE-BRINGUP.md). RAM-boot first; no flash write before a RAM-only boot works.
- The IDB ("Loader" entry) is removable by design; erasing it forces MASKROM and leaves a
  recoverable state — but only if one has the tool + image + drivers, which we do have offline.

Cross-ref: `docs/hardware/MEMORY-MAP.md`, `docs/development/HARDWARE-BRINGUP.md`.

## Verification note
QEMU smoke (realview-pb-a8) boots our own ARMv7 kernel and emits 12 milestones; it does NOT
replay the factory MASKROM/LOADER sequence — that path can only be exercised on the real device.
