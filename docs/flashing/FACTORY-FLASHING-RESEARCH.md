# Factory flashing research — teXet TB-176FL

## Updater tool identity
`teXet FW updater.exe` (966,656 bytes) is the **stock Rockchip "Upgrade Tool" v1.5** (Russian UI "Rockchip Development Tool", English dialog titles, Copyright by Fuzhou Rockchip), not a custom wrapper. Strings include "Download Boot/IDB/Firmware", "Maskrom", "Loader", "RK29", "rockusb", ".ini/.img". It reads `config.ini` (RKUSB_VID/PID, MSC_VID/PID blank → Rockchip defaults 0x2207 / 0x330x).

## Modes used (from PDF)
LOADER → (Erase IDB) → MASKROM → Upgrade. Evidence: manual p.4–5.

## Partition map
See `research/boot/FLASH-PARTITION-MAP.md`. 10 partitions including misc/kernel/boot/recovery/backup/cache/userdata/kpanic/system/user. Kernel cmdline in image.

## DESTRUCTIVE warning
- All writes to flash (Erase IDB, LowerFormat, DownloadImage) are **DESTRUCTIVE / NOT VERIFIED ON DEVICE** here. We have not run them; only static + manual review.
- Never run the .exe or flash without a live recovery plan and a UART capture.
