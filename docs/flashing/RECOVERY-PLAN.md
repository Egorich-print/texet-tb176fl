# Recovery plan — TB-176FL

## Strategy: RAM-only first
Prefer non-destructive steps before any flash write:
1. Connect UART (ttyS1, 115200 8N1). Capture boot log. Confirm partition layout via `/proc/mtd`, `cat /proc/cmdline`, `dmesg`.
2. Use `rkdeveloptool ldr <loader>` to load the USB plug into RAM only — boots loader, no flash write. Collect device info, chip ID, flash size.
3. Optionally `rkdeveloptool rd` to read sectors / download partitions to host for backup (no writes).
4. Only if backup images captured and verified: consider `up`/flash commands — each is **DESTRUCTIVE / NOT VERIFIED ON DEVICE**, requires explicit human approval.

## Brick scenarios
- Corrupt kernel/boot: boot into recovery partition; UART shows init failure → reflash kernel via LOADER/MASKROM path (official).
- Corrupt IDB/loader: device in MASKROM; use official procedure (LOADER → Erase IDB → MASKROM → Upgrade).
- Total brick: MASKROM; full reflash with factory .img.

## Evidence checklist (live device)
- UART boot log, `cat /proc/mtd`, `cat /proc/cmdline`, `dmesg`, `ls /dev/block`, flash chip ID (rkdeveloptool), bad-block count, sha256 of read-back partitions.
