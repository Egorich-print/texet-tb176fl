# Research Evidence Index — teXet TB-176FL

Every hardware fact used by this project is listed here with its source, the
exact location inside that source, and a confidence level. Facts recovered
from the **teXet factory firmware** are kept separate from facts that come
from **PocketBook or other A13 devices**, because the two are different
hardware and mixing them is the classic way to build a plausible, wrong
firmware.

## Confidence vocabulary

| Level | Meaning |
|---|---|
| `VERIFIED` | Confirmed directly by the factory firmware, by the repository's own code, or by a reproducible experiment in this repo. |
| `CORROBORATED` | Confirmed by several independent public sources, but not by the device itself. |
| `INFERRED` | A reasoned conclusion from indirect evidence. |
| `HYPOTHESIS` | A technical guess that still needs a test. |
| `UNKNOWN` | No trustworthy data available yet. |
| `BLOCKED_HARDWARE` | Cannot be settled without the physical device. |
| `REJECTED` | Proposed and disproved. |

---

## 1. Source artefacts

| ID | Artefact | SHA-256 | Size | Notes |
|---|---|---|---|---|
| `SRC-IMG` | `teXet_TB-176FL_firmware_v1.0.img` | `1804e8b441945b903fc1889c8f8076f98cf1f247647746cf773b7976b884665c` | 162 494 052 | Rockchip RKFW container. Extracted from the vendor archive. |
| `SRC-RAR` | `teXet_TB-176FL_firmware_v1.0_1403679383.rar` | `8678f98b1400f05d5f42f7dd85e42f17ec234f8bbfba8ad1e797a317ebab663a` | 94 696 598 | Vendor archive as supplied by the owner. |
| `SRC-APK` | `AlReaderTexet_20140819_1409134290.apk` | `0039d18060f56b02cc2bfad9ea9dde5705afbe11120a857a9568edbf3504e5b2` | 4 742 914 | The teXet reader app (AlReader), Android build. Not yet analysed. |
| `SRC-UPD` | `teXet FW updater.exe` | see `MANIFEST.json` | 966 656 | Stock Rockchip Upgrade Tool v1.5 (Fuzhou Rockchip). Static analysis only. |
| `SRC-MAN` | `research/factory-firmware/original/` | — | — | Extracted vendor files. Excluded from Git by design; hashes live in `MANIFEST.json`. |

### The two configuration documents

| Document | Offset | Extracted to |
|---|---|---|
| `PARMw` parameter block | `0x57640` | `research/factory-firmware/extracted/parameter.txt` |
| `RKAF` package descriptor | `0x2ae40` | `research/factory-firmware/extracted/RKAF.json` |

They **disagree** on the kernel address, the storage driver name and the
partition table. Both are reproduced by the extractor; see
`research/rk29-reference/P0-FACTORY-EVIDENCE.md`.

The proprietary blobs are **not** committed. `tools/firmware-extract/extract_firmware.py`
re-derives everything from the vendor archive, and `MANIFEST.json` records the
offsets and hashes so any artefact can be traced back to `SRC-IMG`.

---

## 2. Platform identification

| ID | Claim | Confidence | Source / location |
|---|---|---|---|
| `E-001` | The device is a **Rockchip** platform, not Allwinner. The original mission brief assumed Allwinner A13; that assumption is wrong. | `VERIFIED` | `SRC-IMG` offset `0x00` = `RKFW` magic; offset `0x66` = `BOOT` entry; UTF-16 strings `RK29XX_DDR_USB_V2.0`, `rk29usbplug`, `FlashBoot` in the same header. |
| `E-002` | The device runs the **Rockchip RK29xx generation**; the board model is `rk29sdk`. | `VERIFIED` | `PARMw` block at `0x57640` (`MACHINE_MODEL: rk29sdk`, `MACHINE: 2929`, `MACHINE_ID: 007`) **and** the independent `RKAF` package descriptor at `0x2ae40` (header `rk29sdk` / `007` / `RK29SDK`; loader `RK29xxLoader(L)_V2.37.bin`). |
| `E-002c` | The loader header's `emSupportChip` field = **`0x50`** = `RK29_DEVICE` in `rkdeveloptool`'s `ENUM_RKDEVICE_TYPE` (RK27=0x10, RK28=0x20, **RK29=0x50**, RK30=0x60, RK31=0x70, RK32=0x80). It identifies the **RK29 family**, not RK2918. | `VERIFIED` | `BOOTf` header at `SRC-IMG` offset `0x66`, field at byte +21; struct `STRUCT_RKBOOT_HEAD` + `STRUCT_RKTIME` in rockchip-linux/rkdeveloptool `RKBoot.h` / `DefineHeader.h`. See `research/rk29-reference/RK29-CHIP-IDENTIFICATION.md`. |
| `E-002b` | The physical part is most likely **RK2918**. | `INFERRED` | `MACHINE: 2929` is a *machine id*, not a part number. The package's own reference template says `machine_model=rk2818sdk` (RK2818 and RK2918 are the same silicon under two names). Needs a hardware chip id or an authoritative chip-code table — see `research/rk29-reference/RK29-CHIP-IDENTIFICATION.md`. **The first pass called this "confirmed"; that was too strong.** |
| `E-003` | The image is a **Rockchip RKFW/RKPACK-style update package**, not a raw flash dump. | `VERIFIED` | `RKFW` header with a `BOOT` (USB-plug loader) entry; `tools/firmware-extract/extract_firmware.py` parses it. See `research/boot/RKFW-FORMAT.md`. |
| `E-004` | The USB flashing path uses Rockchip **MASKROM / LOADER** modes, with the `rockusb` driver family. | `CORROBORATED` | `Driver/{x86,x64}/{xp,2000,vista,win7}/rockusb.{cat,inf,sys}` in the vendor archive; `config.ini` fields `RKUSB_VID`, `RKUSB_PID`, `MSC_VID`, `MSC_PID`. |
| `E-005` | The vendor updater is the **stock Rockchip Upgrade Tool v1.5** (Fuzhou Rockchip), not a teXet-specific wrapper. | `CORROBORATED` | `research/boot/FLASHING-PROCEDURE.md`. |
| `E-006` | The device runs **Android** (Linux 2.6.32.27, `init=/init`). | `VERIFIED` | Kernel banner in `SRC-IMG`; `CMDLINE:` in the `PARMw` block contains `init=/init initrd=0x62000000,0x800000`. |
| `E-007` | The kernel was built 2014-01-23 by `songhongyang@xrz123-OptiPlex-780` with GCC 4.4.0. | `VERIFIED` | `Linux version 2.6.32.27 (songhongyang@xrz123-OptiPlex-780) ... #1870 PREEMPT Thu Jan 23 10:16:11 CST 2014` in `SRC-IMG`. |
| `E-008` | The internal storage is behind an **NAND-style MTD driver**, partitioned by `mtdparts`. | `VERIFIED` | `mtdparts=rk29xxnand:...` in the kernel command line (`PARMw` block); `mtd_id=rk28xxnand` in the `RKAF` template. |
| `E-008b` | The **physical** NAND part, its geometry and capacity. | `UNKNOWN` | `mtd_id` / `mtdparts` name a Rockchip **driver family**, not a physical part — and the image contains **two conflicting names** (`rk29xxnand` and `rk28xxnand`). |
| `E-008c` | The image carries **two** partition tables: the device's (`PARMw` cmdline) and the SDK template's (`RKAF`, `rk2818sdk`). They agree on `misc` and `kernel` and diverge from `boot` onwards. | `VERIFIED` | `research/rk29-reference/P0-FACTORY-EVIDENCE.md` §5. |
| `E-009` | The SoC has a **single** ARM Cortex-A8 core (ARMv7-A). | `CORROBORATED` | RK2918 device profile; `mach-rk29` in the kernel build. Not counted from the image — treat the core count as corroborated, not verified. |
| `E-010` | The image contains **two** copies of the kernel and initramfs (main + backup partition). | `VERIFIED` | Linux banners at `SRC-IMG` offsets `0x408B90` and `0x9C8B90` (delta `0x600000`); gzip streams at `0x57FE40` and `0xB3FE40`; cpio archives at `0x84AE0` and `0x644AE0`. Matches the `kernel` + `backup` partitions. |

---

## 3. Memory map and boot parameters

All values below are read **verbatim** from the `PARMw` parameter block at
`SRC-IMG` offset `0x57640`. Confidence `VERIFIED`.

| ID | Parameter | Value |
|---|---|---|
| `E-020` | `MAGIC` | `0x5041524B` (`PARK`) |
| `E-021` | `FIRMWARE_VER` | `1.0.1` (note: the file is named `v1.0`, the internal version is `1.0.1`) |
| `E-022` | `ATAG` | `0x60000800` — ATAGS block address |
| `E-023` | `KERNEL_IMG` | `0x60408000` — kernel load address |
| `E-024` | `WAV_ADDR` | `0x6be00000` — **E-Ink waveform/LUT address**. ⚠️ **This lies 190 MiB into DRAM, i.e. 62 MiB past the end of the 128 MiB DRAM window (`0x60000000..0x68000000`).** The value is `VERIFIED`; its *interpretation* on this configuration is `UNKNOWN` — it is most likely a stale template field, or an address in a non-DRAM window. See `research/rk29-reference/P0-FACTORY-EVIDENCE.md` §3. |
| `E-025` | `CHECK_MASK` | `0x80` |
| `E-026` | `COMBINATION_KEY` | `0,6,A,1,0` — Rockchip layout key, `A` = Android-style partition set |
| `E-027` | Console | `ttyS1`, `115200n8n` — UART1, 115200 baud, 8 data bits, no parity, 1 stop bit |
| `E-028` | Initrd | `0x62000000`, length `0x800000` (8 MiB) |
| `E-029` | DRAM base | `0x60000000` — `VERIFIED` (`RKAF` `BEGIN RAM` `base_addr=0x60000000`) |
| `E-029b` | DRAM size | **128 MiB** — `VERIFIED` (`RKAF` `BEGIN RAM` `size=128`). The first pass had this as `CORROBORATED` only. |
| `E-029c` | Kernel load address | `PARMw` `KERNEL_IMG=0x60408000` vs `RKAF` `krnl_addr=0x60008000` — **two different values for the same field name**; the ATAG address (`0x60000800`) agrees in both. Which boot stage each describes is `UNKNOWN`. |

### NAND partition table (from `mtdparts`)

`VERIFIED` — reproduced by `tools/firmware-extract/extract_firmware.py` into
`research/factory-firmware/extracted/PARTITION-MAP.md`.

| # | Name | Size (sectors) | Offset (sectors) | Size (hex) | Offset (hex) |
|---|---|---|---|---|---|
| 0 | `misc` | 8192 | 8192 | `0x2000` | `0x2000` |
| 1 | `kernel` | 16384 | 16384 | `0x4000` | `0x4000` |
| 2 | `boot` | 32768 | 32768 | `0x8000` | `0x8000` |
| 3 | `recovery` | 32768 | 65536 | `0x8000` | `0x10000` |
| 4 | `backup` | 491520 | 98304 | `0x78000` | `0x18000` |
| 5 | `cache` | 237568 | 589824 | `0x3a000` | `0x90000` |
| 6 | `userdata` | 1048576 | 827392 | `0x100000` | `0xca000` |
| 7 | `kpanic` | 8192 | 1875968 | `0x2000` | `0x1ca000` |
| 8 | `system` | 8192 → `0x80000` | 1884160 | `0x80000` | `0x1cc000` |
| 9 | `user` | rest of device | 2342912 | `-` | `0x24c000` |

> The sector unit is 512 bytes on this platform (`CORROBORATED`); the raw
> sector counts above are the factory values and are the authoritative form.

---

## 4. Peripherals

| ID | Claim | Confidence | Source |
|---|---|---|---|
| `E-040` | The E-Ink panel is driven through **`/dev/graphics/fb0`** with an "EPD mode" extension. | `VERIFIED` | Strings in the carved Android ELF binaries: `android::DisplayHardware::requestEpdMode` (carved `elf_10` @ `0x018C1A40`, `elf_15` @ `0x0197E240`), `/dev/graphics/fb0`, and `"+++ LOG: write partial (%d of %d)"` (carved `elf_11` @ `0x018F2240`). See `research/eink/EINK-DRIVER-FINDINGS.md`. |
| `E-041` | The frontlight is a **sysfs LED**: `/sys/class/leds/lcd-backlight/brightness`. | `VERIFIED` | Carved `elf_00` @ `0x0172CE40`; also `/als`, `/registers`. |
| `E-042` | The panel supports a **partial-write** path. | `VERIFIED` | `"write partial"` log string, see `E-040`. |
| `E-043` | The panel's controller type, waveform/LUT format, register map and refresh-mode set are **not** recovered. | `UNKNOWN` | No `epdc`/waveform/LUT strings in the carved user-space binaries; the RK29 EPDC **kernel** driver is not in the user-space portion of the image. |
| `E-044` | Fast monochrome refresh, ghost-removal sequences and temperature compensation are **not evidenced**. | `UNKNOWN` | Absence of evidence in the carved binaries; absence is not proof, so this stays UNKNOWN rather than REJECTED. |
| `E-045` | Wi-Fi is an **RTL8188EU** USB dongle. | `CORROBORATED` | `research/hardware/HARDWARE-INVENTORY.md` (agent A02). |
| `E-046` | The touch controller is a **CYTTSP** (Cypress) controller. | `CORROBORATED` | `research/hardware/HARDWARE-INVENTORY.md` (agent A02). |
| `E-047` | The PMIC/charger is a **TPS65185**. | `CORROBORATED` | `research/hardware/HARDWARE-INVENTORY.md` (agent A02). |
| `E-048` | **RK2918 peripheral base addresses are UNKNOWN** and were not recoverable from the factory image. | `UNKNOWN` | `research/hardware/SOC-REGISTER-MAP.md` states this explicitly. |
| `E-049` | UART0 at `0x11000000` (RK29 public documentation). | `PROVISIONAL` | Public RK29 documentation only — **not** confirmed against this device. Compiled only behind the `rk2918` feature, which is OFF by default. |
| `E-050` | Hardware video decode (VPU) capability of the RK2918. | `UNKNOWN` | Under investigation; see `research/media/H264-VPU.md`. |
| `E-051` | NAND flash size (and therefore the size of the `user` partition). | `UNKNOWN` | The parameter block gives the offset but not the total device size. The `RKAF` template marks `user` as `0xFFFFFFFF` (rest of device) too. |
| `E-052` | The image contains a **second, independent configuration document** (`RKAF` package descriptor at `0x2ae40`) that the first pass did not read. | `VERIFIED` | `research/factory-firmware/extracted/RKAF.json`; parsed by `tools/firmware-extract/extract_firmware.py`. |

---

## 5. Software architecture decisions that rest on the above

| ID | Decision | Depends on |
|---|---|---|
| `E-060` | The firmware is bare-metal Rust 2024 on `armv7a-none-eabihf`; there is no Linux and no Android in the product. | `E-002`, `E-009` |
| `E-061` | The E-Ink compositor is hardware-independent and talks to the panel through a `PanelBackend` trait, so the real driver and the host simulator are interchangeable. | `E-040`, `E-043` |
| `E-062` | The verification target is QEMU's `realview-pb-a8` (ARM Cortex-A8), because it matches the device's core architecture. | `E-009` |
| `E-063` | No RK2918 register is written until its address is confirmed on the physical device. | `E-048`, `E-049` |
| `E-064` | The boot milestone protocol never allocates, because it must work before a heap exists. | `E-027` (early serial console) |

---

## 6. Open items that need the physical device

| ID | Question | How to settle it |
|---|---|---|
| `Q-001` | Exact NAND size, geometry and partition layout on the real device. | Read the NAND id and the MTD partition table over UART. |
| `Q-002` | RK2918 peripheral base addresses (UART, GPIO, I2C, SPI, ADC, PWM). | RK2918 TRM cross-checked against `/proc/iomem` on the running Android system. |
| `Q-003` | E-Ink panel part number, controller type, register map and waveform format. | Read the EPDC kernel driver out of the device's `/system`, or capture SPI/I2C traffic while the panel updates. |
| `Q-004` | Which refresh modes the panel really implements and their timings. | Time a full and a partial update with a logic analyser on the panel's control lines. |
| `Q-005` | Frontlight PWM channel and brightness levels. | Read the sysfs backlight driver on the device; drive it in small steps and observe. |
| `Q-006` | Touch controller resolution and report rate. | Read the input driver on the device. |
| `Q-007` | Battery capacity, charger IC behaviour, power rails. | Read `/sys/class/power_supply` on the device. |

---

## 7. Sources consulted (public)

Recorded with commit SHAs and access dates in
`research/references/REFERENCES-MANIFEST.md`. The most load-bearing ones:

* Rockchip RK29 SDK / `rkdeveloptool` / `rkbin` — the update-package format and the USB MASKROM/LOADER protocol.
* PocketBook `pb515-bsp`, `pb515-doc`, `Platform_A13` — **A13 hardware**, useful only as an architecture reference for E-Ink Linux integration, never as a source of teXet facts.
* `linux-sunxi.org` PocketBook Touch Lux 3 — published E-Ink driver behaviour (DEBE/TCON0/waveform framing).
* `fread-ink/inkwave` — the wave-table container format (`research/references/WAVETABLE-FORMAT.md`).
* KOReader, PocketMage PDA, Penkesu, Micro Journal — E-Ink UX and firmware-structure references (`research/references/EINK-READER-LANDSCAPE.md`).
