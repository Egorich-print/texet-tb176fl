# E-Ink Reader Landscape — Comparison

Date accessed: 2026-10-30. Source repos shallow-cloned in /tmp/eink-research. Every license/structure claim verified against actual LICENSE file.

## Comparison table

| Project | Platform (SoC / arch / RAM) | UI | Formats | E-Ink specifics | License (SPDX) | Transferable to bare-metal Rust (no_std)? |
|---|---|---|---|---|---|---|
| PocketMage PDA | ESP32-S3 (Xtensa LX7), 8MB PSRAM, 16MB flash | E-Ink 320x240 (GDEQ031T10 SPI) + SSD1326 OLED fast layer | TXT + Wrench apps | Panel has integrated driver; OLED overlay for immediate feedback | Apache-2.0 | Concepts + interaction model; ESP32 HW specifics NOT portable |
| Penkesu Computer | RPi Zero 2 W (Cortex-A53), Linux, 7.9" 1280x400 LCD via HDMI | Desktop Linux | Anything Linux runs | None (LCD) | MIT | Industrial design only; zero SW relevance |
| Micro Journal (Rev.7) | ESP32 + e-ink panel | Typewriter editor | TXT | ESP32 e-ink module | CC BY-NC 4.0 | Layout/input ideas only; non-commercial license blocks code reuse |
| KOReader | Embedded Linux (Kindle/Kobo/PocketBook/reMarkable), Android, desktop | Lua UI, paginated menus | PDF, DjVu, CBT/CBZ, EPUB, FB2, Mobi, DOC, RTF, HTML, CHM, TXT | MuPDF + fonts; waveform modes via device ioctls; merged refresh | AGPL-3.0 | Design reference only; AGPL trap if linked |
| CrossPoint Reader | ESP32-C3 (RISC-V) / S3 (Xtensa) | Themes, settings, reader | EPUB 2/3, TXT, XTC/XTCH, BMP | Waveform cadence, full/partial refresh schedules | MIT | MOST valuable: MIT, small embedded, font loading, refresh cadence |
| PocketBook Platform A13 | Allwinner A13 (Cortex-A8, ARMv7-A), Linux 3.0 | Linux FB | Vendor | E-Ink on A13 sunxi; kernel EPDC | GPL-2.0 (kernel) | DIFFERENT SoC (not RK28xx); architecture template for Linux-on-e-reader |
| pkoscik/pb515-bsp + pb515-doc | Allwinner A13 + PB Mini 515 | Mainline Linux on PB515 | Reader | NOT solved: e-ink is the one subsystem that does NOT work in mainline | Kernel GPL; docs no license | HW init docs (AXP209 PMIC, MMC) only if ever on A13 |
| fread-ink/inkwave | Host CLI | CLI | .wbf <-> .wrf waveforms | Defines WBF/WRF container incl. header, mode/temp tables, pointers | GPL-2.0 | FORMAT spec reusable; tool GPL so re-implement in Rust |

## Commit SHAs

| Repo | SHA |
|---|---|
| TalismanDesign/PocketMage_PDA | c34925954c39abc69cd2af34f98cf6d631e6c1d0 |
| penk/penkesu | 6f41aca045205de2c44e62aad6f0885910db5539 |
| unkyulee/micro-journal | 99985fa56d81a1e50500f62073f52e5e810f0d52 |
| koreader/koreader | 54eb77e09dc0d9f895512089e4383ba0c502c031 (gh API) |
| crosspoint-reader/crosspoint-reader | d663dcc6fee1c9ddd5c0db2f1db1101953aed300 |
| pocketbook/Platform_A13 | 92e3ebdfc4db2a3f641e53ecf908063dbeb313ee |
| pkoscik/pb515-bsp | 4097e6c80e63f9a0eb08fec788f6fd984f75d791 |
| pkoscik/pb515-doc | f3fcb20f0746d5dcbdeadac793aad6b3842ae1ed |
| fread-ink/inkwave | ebc27ae10a3ede08a417549421ba68a19327a7bd |

## Notes

- PocketMage closest concept match (display+input+power+apploader) but ESP32/Xtensa; reuse interaction model, not HW.
- KOReader AGPL cannot be linked without source publication; use only as design ref (waveform ioctls, page-turn latency, fonts).
- CrossPoint (MIT) = most valuable code reference for embedded E-Ink reader.
- inrwave WBF/WRF FORMAT reusable; tool GPL but container layout is factual data to re-implement freely.
- PocketBook/pb515 are DIFFERENT SoC (Allwinner A13), included only for Linux-on-e-reader integration lessons.
