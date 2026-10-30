# Flash partition map — TB-176FL (RK29xx NAND)

Source: `mtdparts=rk29xxnand:...` found in factory image `teXet_TB-176FL_firmware_v1.0.img` (string "CMDLINE: console=ttyS1,115200n8n ...").

Raw mtdparts:
```
rk29xxnand:0x00002000@0x00002000(misc),
0x00004000@0x00004000(kernel),
0x00008000@0x00008000(boot),
0x00008000@0x00010000(recovery),
0x00078000@0x00018000(backup),
0x0003a000@0x00090000(cache),
0x00100000@0x000ca000(userdata),
0x00002000@0x001ca000(kpanic),
0x00080000@0x001cc000(system),
-@0x0024c000(user)
```

Units: NAND blocks/sectors as emitted by kernel cmdline; sizes/offsets in hex number of 512-byte? Unknown; report raw. Treat as logical flash partition descriptors only.

| # | Name | Size (raw) | Offset (raw) | Notes |
|---|------|-----------|-------------|-------|
| 1 | misc | 0x2000 | 0x2000 | misc/boot flag |
| 2 | kernel | 0x4000 | 0x4000 | main kernel (Linux 2.6.32.27) |
| 3 | boot | 0x8000 | 0x8000 | ramdisk/boot (init=/init, initrd=0x62000000,0x800000) |
| 4 | recovery | 0x8000 | 0x10000 | recovery kernel+ramdisk |
| 5 | backup | 0x78000 | 0x18000 | large backup area — likely holds a second kernel/boot pair (A/B-like or OTA backup). "Two kernel copies seen in the image" likely = kernel + recovery, plus backup acting as reserve; needs live evidence |
| 6 | cache | 0x3a000 | 0x90000 | cache |
| 7 | userdata | 0x100000 | 0xca000 | user data |
| 8 | kpanic | 0x2000 | 0x1ca000 | kernel panic log |
| 9 | system | 0x80000 | 0x1cc000 | system image |
| 10 | user | - (to end) | 0x24c000 | user storage (FAT volume "TB-176FL") |

Confidence: high for names/offsets (directly from image strings). Exact physical units / bad-block handling: medium. Whether `backup` holds a duplicate kernel: unverified (live UART + `cat /proc/mtd` needed).
