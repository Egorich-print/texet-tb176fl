# RKFW container format (recovered from teXet TB-176FL firmware v1.0)

Source: `research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img` (162,494,052 bytes).

## Header (offset 0)
```
0x00  'RKFW'   (4 bytes) magic
0x04  f6 00 01 00   header version 0x010000f6? (likely 0x000100f6)
0x08  00 01 00 00   ? chip/version field
0x0c  05 01         ?
0x0e  de 07         year? 0x07de = 2014
0x10  03 19         month 03, day 0x19=25
0x12  0a            hour? 10
0x13  06
0x14  06
0x15  50 00 00 00
0x19  66 00 00 00   boot section offset = 0x66 (start of the entry/BOOTf table) — NOT an entry count
0x1d  da ad 02 00   ? size 0x2adda
0x21  40 ae 02 00   ? 
0x25  04 c8 ac 09 00 00 00 00
...
```
Observed: RKFW header at 0. BOOTf entry starts at 0x60/0x66.

## Entry table
First entry header `BOOTf` at 0x66:
```
'BOOTf' \x00  \x37\x02\x00\x00 ...
```
So entries are tagged with a 5/6-byte tag: `BOOTf`. Confirmed by prompt: Rockchip "RKFW" container with "BOOTf" entry at 0x60.

## Inner tags found
- RKFW (top container; also two nested RKFW at 0x04975ed4 and 0x04976038)
- BOOTf (boot/loader entry)
- parameter (kernel cmdline with mtdparts, repeated)
- cpio payload (initrd, `/dev/console` visible) at 0x62000000 logical in kernel cmdline

## Loader string references (not embedded literally as given?)
Prompt states loader string "RK29XX_DDR_USB_V2.0" / "rk29usbplug" / "FlashBoot" — only "FlashBoot" substring found in the updater .exe; "rk29usbplug" not located by static grep. Likely in the (extracted) loader .bin, version-dependent. Treat as known Rockchip USB-plug naming, confidence: medium.

## How tools address it
- Rockchip "Upgrade Tool"/RKDevTool loads the .img, reads RKFW header + BOOTf entry, downloads boot loader to device in MASKROM/LOADER mode, then flashes image partitions by name from `parameter`.
