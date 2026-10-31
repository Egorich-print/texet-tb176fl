# RK29 chip identification (teXet TB-176FL loader)

## Loader header decode

Source: `rkdeveloptool` `RKBoot.h` / `DefineHeader.h` (rockchip-linux/rkdeveloptool), struct `STRUCT_RKBOOT_HEAD` + `STRUCT_RKTIME`.

Parsed from factory image BOOT entry header at file offset 0x66:
- uiTag = `BOOT` (0x544F4F42)
- usSize = 0x0066
- dwVersion = 0x237
- dwMergeVersion = 0x01030000
- stReleaseTime = 2013-03-08 17:18:55
- emSupportChip = 0x50

`0x50` is `RK29_DEVICE` in `ENUM_RKDEVICE_TYPE` (RK27=0x10, RK28=0x20, RK29=0x50, RK30=0x60, RK31=0x70, RK32=0x80). Source: DeepWiki/rkdeveloptool "Device Type and USB Type System".

The bytes `37 50` in the candidate sequence are coincidental adjacencies: `0x37` is the release-time seconds field, `0x50` is emSupportChip. The actual chip-type field offset is byte +21 (0-based within the header), value 0x50.

## Chip-code table

| Value | SoC family | Source |
|---|---|---|
| 0x10 | RK27 | rkdeveloptool ENUM_RKDEVICE_TYPE (DeepWiki) |
| 0x20 | RK28 | same |
| 0x50 | RK29xx (RK2908/RK2918/RK2928/RK2929) | same |
| 0x60 | RK30xx | same |
| 0x70 | RK31xx | same |
| 0x80 | RK32xx | same |

## Verdict

The loader header identifies the device as **RK29 family generically (0x50), not RK2918 specifically**. There is no sub-chip selector in `STRUCT_RKBOOT_HEAD`. The `MACHINE_MODEL:rk29sdk` and "MACHINE: 2929" text also name the RK29 SDK/platform, not a unique SoC. The kernel revision (Linux 2.6.32.27, mach-rk29) is consistent with RK29xx but shared across the family. Confidence that the SoC is an RK29xx member: HIGH. Confidence that it is specifically RK2918 (versus RK2908/RK2928/RK2929): MEDIUM, inferred only from the E-Ink/EPD block presence and RK2918 datasheet match; the header itself does not settle it. UNKNOWN whether byte-level sub-identification exists beyond 0x50.
