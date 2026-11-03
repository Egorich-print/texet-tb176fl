# RK29 chip identification (teXet TB-176FL)

> ⚠️ **SoC correction (2026-11-03, teardown):** the SoC on this board is a **Rockchip
> RK2906** — `VERIFIED`, from the chip's top mark `Rockchip RK2906 APSB284 1347` —
> **not** an RK2918. RK2906 and RK2918 are different dies, so every address mined
> from the public RK2918 tree is *RK2918-flavoured* and unconfirmed for this board.
> The NAND is a **Micron 4 GB x8 MLC TSOP-48**, the DRAM is **256 MiB**, and the
> board carries `TX/RX/3.3V/GND` serial-console pads. Full evidence:
> `research/device/TEARDOWN-EVIDENCE.md`; index rows `E-002b`, `E-008b`, `E-029b`,
> `E-090`–`E-095`.

**Updated:** 2026-10-31 (MISSION-002 P0.1) · supersedes the 2026-10-30 draft verdict.

## Evidence assembled

| # | Signal | Value | Says | Source |
|---|---|---|---|---|
| 1 | RKFW header `emSupportChip` | `0x50` = `RK29_DEVICE` | RK29xx family, no sub-chip selector | `rkdeveloptool` `RKBoot.h`/`boot_merger.h` structs; image bytes at `0x7B` |
| 2 | `PARMw` / `RKAF` machine | `rk29sdk` / `MACHINE: 2929` / template `rk2818sdk` | RK29 SDK board generation | image `0x57640` / `0x2AE40` |
| 3 | Factory kernel CPU init | `__v7_setup`, `v7_processor_functions`, `cpu_arch_name` | ARMv7-A core | kernel kallsyms (`System.map`) |
| 4 | Factory kernel machine layer | `mach-rk29` symbol population; EBC at `0x10114000` = tree `RK29_EBC_PHYS`; IRQ 47 = tree `IRQ_EBC` | the mach-rk29 (RK2908/RK2918-class) platform | kernel board data vs tree `rk29_iomap.h`/`irqs.h` |
| 5 | Kernel version | Linux 2.6.32.27, `#1870 PREEMPT` | same generation as the RK2918 SDK trees | kernel banner |
| 6 | DDR init blob | `Loader DDR Init Version 2.06`, DDR3/DDR2/LPDDR detect | RK29xx-generation DDR init (SDK blob is v2.02) | decrypted code471 blob |
| 7 | Bootloader self-id | string `RK28XX` in decrypted `FlashBoot` | Rockchip RK28/29 loader lineage | decrypted `flashboot_loader.bin.rc4per512` |

## Verdict

**The SoC is an RK29xx-generation Rockchip part running the `mach-rk29`
platform — RK2908/RK2918 class, Cortex-A8, ARMv7-A.** The image and the
factory kernel cannot distinguish RK2908 from RK2918: they are the same
silicon under two market names (the loader family string is `RK29xxLoader`,
the bootloader self-identifies `RK28XX`, and no sub-chip selector exists in
any header). RK2926/RK2928 are excluded: those are Cortex-A9 parts with a
different mach layer, while this kernel is `mach-rk29`/A8 and its EBC sits at
the `mach-rk29` address.

* "RK29xx, `mach-rk29`, Cortex-A8": **`VERIFIED`** (items 1, 3, 4).
* "RK2918 (as the marketing name of this silicon)": **`INFERRED` (high)** —
  the E-Ink hardware (EBC block at the mach-rk29 address + TPS65185 panel
  power) matches the RK2918 datasheet's EPD chapter; a hardware chip-id read
  (`/proc/cpuinfo` on device) remains the only way to upgrade it.

Confidence that the part is *not* RK2928/2926: high (core + mach layer).
Confidence RK2908 vs RK2918: not resolvable from software alone — and not
load-bearing for the project (same silicon, same SDK).

## Loader header decode (complete, authoritative layout)

The RKFW container decodes cleanly against `rkdeveloptool`
(`STRUCT_RKIMAGE_HEAD` @0, `STRUCT_RKBOOT_HEAD` @0x66, `STRUCT_RKBOOT_ENTRY`
arrays inside the BOOT section):

```
RKFW @0x00:  tag "RKFW", hdrSize 0x66, version 0x01000001,
             merge 0x01050000, released 2013-03-25 10:06:06, chip 0x50,
             BOOT @0x66 size 0x2ADDA, FW @0x2AE40 size 0x9ACC804
BOOTf @0x66: tag "BOOT", size 0x66, version 0x237, merge 0x01030000,
             released 2013-03-08 17:18:55, chip 0x50, rc4 enabled
entries (BOOT-relative offsets, sizes verified contiguous):
  471 "RK29XX_DDR_USB_V2.0"  @0x14A  size 0xF00    (DDR init, RC4, v2.06)
  472 "rk29usbplug"          @0x104A size 0xDB8C  (USB loader)
  loader "FlashData"         @0xEBD6 size 0x1000  (DDR init for flash boot)
  loader "FlashBoot"         @0xFBD6 size 0x1B200 (bootloader, RC4)
CRC 4 bytes end the BOOT section at 0x2AE40 exactly.
```

The factory loader blobs are **RC4-encrypted** (Rockchip standard key, applied
whole-blob for the 471 entry and per-512-byte-sector for the loader entries;
key from `rkdeveloptool` `crc.cpp P_RC4`). Decrypted sizes and strings are
recorded in `/tmp/texet-work/` and the method in
`research/eink/EPD-REVERSE-METHOD.md`.

## The `machine_id` question (`007` vs `1616`)

`MACHINE_ID 007` (`PARMw` + `RKAF` header) and `machine_id=1616`
(`RKAF MACHINE_INFO`, with `machine_model=rk2818sdk`) are **two different
name-spaces**: `007` is the *package/board* id in the upgrade-tool parameter
space; `1616` rides inside the SDK template section that also names a
different machine model. No authoritative `machine_id → part` mapping exists
in the tree or the tools; the values identify *package lineage*, not silicon.
The question is therefore closed as **not-a-chip-id** — the sub-identification
burden rests on the kernel/mach evidence above, which is sufficient for the
RK2918-class verdict.

---

## Addendum (2026-10-30): independent confirmation via the vendor's own tooling

`rkparameters` v6.1 (installed at `/opt/homebrew/bin/rkparameters`) regenerates
the factory parameter block byte-compatibly and shows that the block's
`MACHINE: 2929` is a **constant of the RK29SDK template** — the tool emits
the identical value for its own default reference board. That is an
independent confirmation of the verdict above, from the vendor's code rather
than from the kernel tree.

See `research/rk29-reference/PARAMETER-BLOCK-VALIDATION.md`.
