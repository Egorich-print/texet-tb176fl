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
| `SRC-PH1` | `research/device/teardown/photo1-soc-nand.jpg` | `efcd1e5767d6a1f2650833f7008802b2d57d7c1d4e2abd3754f35fbf72fd5643` | 335 241 | Teardown photo 1/3 — SoC, NAND, DRAM. Metadata stripped. |
| `SRC-PH2` | `research/device/teardown/photo2-board-full.jpg` | `00aeeb99aaf9630c8109a4ad12627748cc291e0354d96091701e66613a56c973` | 260 861 | Teardown photo 2/3 — whole main board. Metadata stripped. |
| `SRC-PH3` | `research/device/teardown/photo3-wifi-module.jpg` | `8a2b4e4762b9a6c6c679dd47ac0c29a8a71e2625336d27c2a1ef25bd06244797` | 454 082 | Teardown photo 3/3 — Wi-Fi daughterboard. Metadata stripped. |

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
| `E-002b` | ~~The physical part is RK2918-class silicon~~ **REJECTED 2026-11-03 (teardown): the part is Rockchip RK2906.** The chip's own top mark reads `Rockchip RK2906 APSB284 1347`. Independently, the factory kernel's GPU is **Vivante Galcore** (`galcore.baseAddress` runtime parameter, image offset `0x4499f1`) — RK2906 carries a Vivante GC800, RK2918 a Mali-400. RK2906 and RK2918 are **different dies**, so every address taken from the public RK2918 tree is now *RK2918-flavoured* evidence. | `VERIFIED` (top mark + GPU-family cross-check) | `research/device/TEARDOWN-EVIDENCE.md` §2.1; photos `research/device/teardown/`; mark re-derivable with `tools/teardown-markings/extract-markings.sh`. |
| `E-003` | The image is a **Rockchip RKFW/RKPACK-style update package**, not a raw flash dump. | `VERIFIED` | `RKFW` header with a `BOOT` (USB-plug loader) entry; `tools/firmware-extract/extract_firmware.py` parses it. See `research/boot/RKFW-FORMAT.md`. |
| `E-004` | The USB flashing path uses Rockchip **MASKROM / LOADER** modes, with the `rockusb` driver family. | `CORROBORATED` | `Driver/{x86,x64}/{xp,2000,vista,win7}/rockusb.{cat,inf,sys}` in the vendor archive; `config.ini` fields `RKUSB_VID`, `RKUSB_PID`, `MSC_VID`, `MSC_PID`. |
| `E-005` | The vendor updater is the **stock Rockchip Upgrade Tool v1.5** (Fuzhou Rockchip), not a teXet-specific wrapper. | `CORROBORATED` | `research/boot/FLASHING-PROCEDURE.md`. |
| `E-006` | The device runs **Android** (Linux 2.6.32.27, `init=/init`). | `VERIFIED` | Kernel banner in `SRC-IMG`; `CMDLINE:` in the `PARMw` block contains `init=/init initrd=0x62000000,0x800000`. |
| `E-007` | The kernel was built 2014-01-23 by `songhongyang@xrz123-OptiPlex-780` with GCC 4.4.0. | `VERIFIED` | `Linux version 2.6.32.27 (songhongyang@xrz123-OptiPlex-780) ... #1870 PREEMPT Thu Jan 23 10:16:11 CST 2014` in `SRC-IMG`. |
| `E-008` | The internal storage is behind an **NAND-style MTD driver**, partitioned by `mtdparts`. | `VERIFIED` | `mtdparts=rk29xxnand:...` in the kernel command line (`PARMw` block); `mtd_id=rk28xxnand` in the `RKAF` template. |
| `E-008b` | ~~The **physical** NAND part, its geometry and capacity: `UNKNOWN`~~ **CLOSED 2026-11-03:** a **Micron 32 Gbit (4 GB) x8 MLC NAND in 48-pin TSOP-I**, top mark `29F32G08CBACA` (package code `WP` printed separately on the package). Decoding matches Micron's published family `MT29F32G08CBADBWPR` ("32 Gb, x8, MLC, 48-pin TSOP"). The earlier *"Hynix inferred"* claim (from Hynix read-retry strings in the decrypted `FlashBoot`) is **retracted** — those are generic Rockchip SDK loader strings and say nothing about the fitted part. | `VERIFIED` (marking) | `research/device/TEARDOWN-EVIDENCE.md` §2.2; Micron part-numbering guide; 32 Gb x8 MLC TSOP datasheet. |
| `E-008c` | The image carries **two** partition tables: the device's (`PARMw` cmdline) and the SDK template's (`RKAF`, `rk2818sdk`). They agree on `misc` and `kernel` and diverge from `boot` onwards. | `VERIFIED` | `research/rk29-reference/P0-FACTORY-EVIDENCE.md` §5. |
| `E-009` | The SoC has a **single ARM Cortex-A8 core** (ARMv7-A). **RESOLVED 2026-11-03.** Decisive evidence: the RK29 SDK defconfig builds for an A8-class core — `CONFIG_VFP=y`, `CONFIG_VFPv3=y`, `CONFIG_NEON=y` and **no** `CONFIG_VFPv4` (`arch/arm/configs/rk29_LB_defconfig:464-466`). A7 is architecturally VFPv4-class, so A7 is excluded; the previously "unsound" A8 label was right after all (it was justified by an RK2918 profile, which is itself A8-class). The GPU is **Vivante** (`CONFIG_VIVANTE=y`, `drivers/staging/rk29/vivante/`), which is RK2918/RK2906's Vivante GC800, not a Mali. | `VERIFIED` (tree) + `CORROBORATED` (public sources) | `research/device/RK2906-SOFTWARE-RECON.md` §1.4–1.5; defconfig lines verified against commit `39c3d498`. Practical consequence: the QEMU target `realview-pb-a8` (Cortex-A8) is the **right** one, and the firmware may use VFPv3 + NEON. |
| `E-010` | The image contains **two** copies of the kernel and initramfs (main + backup partition). | `VERIFIED` | Linux banners at `SRC-IMG` offsets `0x408B90` and `0x9C8B90` (delta `0x600000`); gzip streams at `0x57FE40` and `0xB3FE40`; cpio archives at `0x84AE0` and `0x644AE0`. Matches the `kernel` + `backup` partitions. |

---

## 3. Memory map and boot parameters

All values below are read **verbatim** from the `PARMw` parameter block at
`SRC-IMG` offset `0x57640`. Confidence `VERIFIED`.

> ⚠️ **Refinement (2026-10-30): most of these are SDK constants, not device
> facts.** The block was validated against Rockchip's own `rkparameters`
> v6.1 tooling, which reproduces it byte-compatibly (`PARM` + u32 length +
> text). The tool emits the **identical** `MACHINE: 2929`, `MACHINE_ID: 007`,
> `ATAG: 0x60000800`, `KERNEL_IMG: 0x60408000` and `CHECK_MASK: 0x80` for
> *its own default reference board* — so only `MACHINE_MODEL` is
> board-specific, and even that names an **SDK**, not a chip. `MACHINE: 2929`
> therefore carries **no part-level information** and must not be used as
> evidence for a specific SoC. The device-side values that the template does
> not carry come from the RK2918 kernel tree instead. Full comparison:
> [`research/rk29-reference/PARAMETER-BLOCK-VALIDATION.md`](../research/rk29-reference/PARAMETER-BLOCK-VALIDATION.md).

| ID | Parameter | Value |
|---|---|---|
| `E-020` | `MAGIC` | `0x5041524B` (`PARK`) |
| `E-021` | `FIRMWARE_VER` | `1.0.1` (note: the file is named `v1.0`, the internal version is `1.0.1`) |
| `E-022` | `ATAG` | `0x60000800` — ATAGS block address |
| `E-023` | `KERNEL_IMG` | `0x60408000` — kernel load address |
| `E-024` | `WAV_ADDR` | `0x6be00000` — **RESOLVED (2026-10-31): it is the EPD waveform/LUT buffer.** The factory kernel's board data carries the platform resource `"ebc buf"` = `0x6BE00000..0x6BEFFFFF` (1 MiB, IORESOURCE_MEM), ioremapped by `rk29_ebc_probe` and parsed by the EBC driver as its waveform source; the bootloader populates it from NAND (`wav_addr = %x` in the decrypted `FlashBoot`). The old "62 MiB past DRAM" contradiction was an artifact of trusting the RKAF template's 128 MiB figure — see `E-029b`. **Independently confirmed 2026-11-03 (E-096):** Rockchip's own RK2906 OEM data packet loads the E-Ink waveform at exactly `0x6be00000`. `VERIFIED`. |
| `E-025` | `CHECK_MASK` | `0x80` |
| `E-026` | `COMBINATION_KEY` | `0,6,A,1,0` — Rockchip layout key, `A` = Android-style partition set. **But the field is COMMENTED OUT in the factory block** (`#COMBINATION_KEY`), i.e. **not set** on this board. |
| `E-027` | Console | `ttyS1`, `115200n8n` — UART1, 115200 baud, 8 data bits, no parity, 1 stop bit |
| `E-028` | Initrd | `0x62000000`, length `0x800000` (8 MiB) |
| `E-029` | DRAM base | `0x60000000` — `VERIFIED` (`RKAF` `BEGIN RAM` `base_addr=0x60000000`) |
| `E-029b` | DRAM size, this board: **256 MiB** — from "≥ 192 MiB, exact total `UNKNOWN`" to a **measured part** on 2026-11-03 (WINS `VP5TQ2G1635FFP-F9`, 2 Gbit, DDR3, 128M×16; `E-092`). Three independent bounds agree: (a) the kernel reads the waveform from `"ebc buf"` at `0x6BE00000..0x6BEFFFFF`, so DRAM covers ≥ `0x6BF00000` (≥ 192 MiB); (b) Rockchip's DDR support list states RK2906 packages lack address pin A15 and therefore **cannot** use 512M×8 DDR3 — the ceiling is 256M×8 = 256 MB; (c) the board carries exactly **one** square BGA memory package next to the SoC, and RK2906 has no integrated DRAM — and that package's top mark names a 2 Gbit DDR3 part (`E-092`), which pins the density at 256 MiB. The RKAF `size=128` remains the **SDK template's** value, not this board's. No `mem=` in the cmdline; the size arrives via ATAG from the bootloader. | `VERIFIED` (part number states the density) — kernel board data + Rockchip DDR support list + teardown photo | `research/device/TEARDOWN-EVIDENCE.md` §2.3; `research/rk29-reference/RK2918-MEMORY-MAP.md`. The first pass's "128 MiB `VERIFIED`" was **withdrawn** on 2026-10-31. |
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
| `E-043` | ~~Controller type, waveform format, register map, refresh modes~~ **RECOVERED (2026-10-31).** The vendor **EBC driver is built into the factory kernel** (66 symbols, symbol-accurate via recovered kallsyms). Recovered: `/dev/ebc` char device with ioctl commands `0x7000–0x7003` (get-empty-buffer / submit-update / read-LUT-state / get-current-buffer), **13 refresh modes (0–12)**, the EBC register write surface (`0x10114000` block: `+0x04` scan ctrl, `+0x08` DSP ctrl, `+0x0C–0x38` scan/window, `+0x3C` IRQ status/ack, `+0x40–0x4C` border, `+0x50` window lines), the **waveform container** (`rkf:v` header, per-mode temperature tables at `0x91+0x40k` with u32 offset tables at base−0x1D, `{u32 size; zip data}` records decompressing to *phases × 16 grey levels × u32*), 4-bpp buffer pool model, and the userspace `requestEpdMode(int)` mechanism (the int is the raw ioctl command). **Cross-confirmed 2026-11-03 (E-097):** Rockchip's public `ebc-dev` header defines `EBC_GET_BUFFER (0x7000)`, `EBC_SEND_BUFFER (0x7001)`, `EBC_GET_BUFFER_INFO (0x7002)`, `EBC_SET_FULL_MODE_NUM (0x7003)` and the mode enum `EPD_AUTO = 0 … EPD_PART_GCC16 = 11, EPD_A2 = 12` — a byte-for-byte match with the ABI recovered from this device. | `VERIFIED` (code paths) + `CONFIRMED` (vendor ABI) | `research/eink/EPD-ABI-AND-MODES.md`; `research/device/RK2906-SOFTWARE-RECON.md` §4.2. **The 13 mode names are now known:** `EPD_AUTO`, `EPD_OVERLAY`, `EPD_FULL_GC16`, `EPD_FULL_GL16`, `EPD_FULL_GLR16`, `EPD_FULL_GLD16`, `EPD_FULL_GCC16`, `EPD_PART_GC16`, `EPD_PART_GL16`, `EPD_PART_GLR16`, `EPD_PART_GLD16`, `EPD_PART_GCC16`, `EPD_A2`. |
| `E-043b` | The EBC's hardware anchors on this board: registers `0x10114000..0x10117FFF` (16 KiB), IRQ **47**, waveform window `0x6BE00000..0x6BEFFFFF` (1 MiB), clocks `aclk_lcdc` (re-parented to `general_pll`)/`hclk_lcdc`/`hclk_disp_matrix`/`aclk_ddr_lcdc`/`aclk_disp_matrix`/`hclk_cpu_display`/power domain `pd_display`, panel **800×600**, **4 bpp**, temperature from **TPS65185** (`is_use_tps85185()` returns 1) or NTC fallback. | `VERIFIED` | Factory kernel: platform-resource structs (single occurrence of each value in the image), `clk_get` name arguments, `set_epd_info` constants, `epd_lut_data_get` temperature branch. |
| `E-116` | The E Ink **WBF** waveform container encodes the **panel size** at offset `0x14` (`fpl_size`: `0x3C` = 6" 800×600, `0x3D` = 6.1" 1024×768) and the maker at `0x15` — so the panel identity may be readable from the waveform blob itself, even though the Rockchip `rkf` header is a different layout. Recorded as the next thing to check once the blob is pulled from the device's NAND. | `CORROBORATED` (industry format; `rkf` offsets unverified) | `research/eink/VENDOR-LUT-CODEC.md` §5b; `research/references/WAVETABLE-FORMAT.md` |
| `E-115` | The thirteen refresh modes this driver accepts map onto **five** semantic kinds: `AUTO`(0), `OVERLAY`(1), five `FULL_*`(2..=6), five `PART_*`(7..=11), `A2`(12). The vendor's newer enum continues to 21 (`A2_FAST`, `DU`, `DU4`, `RESET`, `SUSPEND`, …) — **so the DU/DU4 fast-monochrome modes do not exist on this device**: its fast-monochrome mode is `EPD_A2` alone. The five suffixes (`GC16`, `GL16`, `GLR16`, `GD16`, `GCC16`) are the **waveform families**, which is why ten ids cover five families. Exposed in code as `ModeId::kind()` → `ModeKind`. | `CORROBORATED` (vendor ABI) | `research/eink/EPD-ABI-AND-MODES.md` §4a; `crates/platform-rk29/src/mode.rs` |
| `E-044` | ~~Temperature compensation not evidenced~~ **Evidenced (2026-10-31):** waveform selection is temperature-indexed (clamped 0–49 °C) via the TPS65185 I²C PMIC or the NTC ADC (`epd_get_temperature`); fast-mono and boot-animation paths exist in the driver (1/3-scale window flag in the submit ioctl; `support_bootup_ani`). | `VERIFIED` | `epd_lut_data_get`/`rk29_ebc_probe` disassembly; `research/eink/EPD-ABI-AND-MODES.md` §7. |
| `E-045` | ~~Wi-Fi is an RTL8188EU USB dongle~~ **VERIFIED 2026-11-03:** the fitted part is a **Realtek RTL8188EUS** (802.11n 1×1, **USB** 2.0 — the `EUS` suffix is USB; the SDIO variant is RTL8188ETV) on a blue daughterboard, chip mark `RTL8188EUS / D6J83P1 / GD39 / TAIWAN`, with a 24.000 MHz crystal, an `ANT` pad + coax pigtail and a gold `EARF` antenna element. The firmware's `rtl8188e_iol_efuse_patch` strings match this family. | `VERIFIED` | `research/device/TEARDOWN-EVIDENCE.md` §2.4. |
| `E-046` | The touch controller is a **CYTTSP** (Cypress) controller. | `CORROBORATED` | `research/hardware/HARDWARE-INVENTORY.md` (agent A02). |
| `E-047` | The PMIC/charger is a **TPS65185** (E-Ink power/VCOM), with an **ACT89xx** PMIC (`ACT_LDO1` regulator, `act8931` strings) also on the board. | `VERIFIED` (was `CORROBORATED`) | Factory kernel strings + `tps65185_probe_after_ebc`, `tps65185_power_set`, `tps65185_temperature_get`, `papyrus_hw_send_powerdown`; board data regulator `ACT_LDO1` @ 600000 µV. |
| `E-048` | ~~RK2918 peripheral base addresses UNKNOWN~~ **Mapped (2026-10-31)** from the public RK2918 tree: ~60 physical bases + all 65 IRQs, every entry cited to `path:line` (`RK2918-PERIPHERAL-MAP.md`). The EBC entries (base/IRQ) are additionally **verified against the factory kernel's own board data**. Remaining gap: the tree is the SDK, not this board — non-EBC addresses carry `VERIFIED`-in-tree confidence, not on-device confirmation (ADR 0009 still applies: nothing is written until hardware confirms). **Downgraded 2026-11-03:** the teardown proves the SoC is an **RK2906**, a different die from RK2918 — so every non-EBC address here is *RK2918-flavoured* and must be re-derived from an RK2906 source (TRM or kernel tree) before use. | tree-`VERIFIED` **but RK2918-flavoured** | `research/rk29-reference/RK2918-PERIPHERAL-MAP.md`; `research/device/TEARDOWN-EVIDENCE.md` §4. |
| `E-049` | ~~UART0 at `0x11000000` (RK29 public documentation)~~ **CORRECTED 2026-11-03:** in the RK29 IO map `0x11000000` is **SMC Bank0**, not a UART. The UARTs live in the **APB window** (physical `0x20000000`, 640 KiB): **UART0 = `0x20030000`** (IRQ 66), **UART1 = `0x20060000`** (IRQ 67), UART2 `0x20064000`, UART3 `0x20068000` (`rk29_iomap.h:143/182/185/187`, `irqs.h:59-62`). `ttyS1` = **UART1**: the tty index is the platform-device id (`rk_serial.c:1746` → `up->port.line = pdev->id`; `devices.c:405-412` → `rk29_device_uart1.id = 1`). Still `PROVISIONAL` for this board — no RK2906 TRM is published, and nothing is written (ADR 0009; the `rk2918` feature stays OFF by default). | tree-`VERIFIED`, board-`PROVISIONAL` | `research/device/RK2906-SOFTWARE-RECON.md` §2.5, §3; `rk29_iomap.h` / `irqs.h` verified against commit `39c3d498`. The firmware's provisional constant was corrected from `0x11000000` to `0x20030000` (`firmware/kernel/src/uart.rs`). |
| `E-050` | ~~VPU UNKNOWN~~ **Resolved (2026-10-31):** the 16 KiB VCODEC window `0x10104000` holds **two Hantro cores** — VEPU `hx280enc` encoder (384 B / 96 swregs) and VDPU decoder (404 B / 101 swregs), IRQs 42/43, HW-ID words `0x6280/0x7280/0x8270` (enc) and `0x8190/0x8170/0x9170/0x9190/0x6731` (dec); user-space ABI `/dev/vpu_service` ioctls `0x40046C01–04` and `/dev/vpu_mem` `0x40047001–09`; the factory kernel ships the same driver lineage (same HW-ID tables present in the Image). H.264/VP8 decode = VDPU. | `VERIFIED` (tree + blob symbols; factory-kernel cross-checked) | `research/media/RK29-VPU-REVERSE.md`. |
| `E-051` | ~~NAND flash size~~ **Known: 4 GB** (Micron 32 Gbit x8 MLC TSOP-48) — see `E-008b`. The size of the `user` partition still follows from the runtime partition table. | `VERIFIED` (marking) | Teardown photo; Micron part-numbering guide. |
| `E-052` | The image contains a **second, independent configuration document** (`RKAF` package descriptor at `0x2ae40`) that the first pass did not read. | `VERIFIED` | `research/factory-firmware/extracted/RKAF.json`; parsed by `tools/firmware-extract/extract_firmware.py`. |
| `E-053` | The `PARMw` block is **byte-compatible with Rockchip's own `rkparametersblock` output** (`PARM` + u32 LE length + text); the image's declared length is 631 bytes and its content matches. The block was produced by the vendor's parameter tool with `MACHINE_MODEL=rk29sdk`, `FIRMWARE_VER=1.0.1`. | `VERIFIED` | Regenerated with `rkparameters`/`rkparametersblock` v6.1 and compared field by field; see `research/rk29-reference/PARAMETER-BLOCK-VALIDATION.md`. |
| `E-054` | The image's **mtdparts string is exactly what `rkparameters` renders** from the same partition list — the partition map is the vendor tool's own output, reproduced. | `VERIFIED` | Same comparison; `research/rk29-reference/PARAMETER-BLOCK-VALIDATION.md` §4. |

---

## 4b. Factory kernel reconstruction (2026-10-31, MISSION-002)

New artefact class: the factory **kernel image itself**, now carved and
symbol-accurate. All facts below are `VERIFIED` against it unless stated.

| ID | Claim | Confidence | Source |
|---|---|---|---|
| `E-070` | Both boot images (normal + recovery) carry the **byte-identical uncompressed kernel Image**: SHA-256 `8d4c01a89bd54ce12adfb9ab8b758a2003c077733c73f1178e64c54e52b74b5c`, 5 339 176 bytes, load VA `0xC0408000`. Carved from `ANDROID!` bootimg headers at image offsets `0x63E40`/`0x623E40` (16 KiB pages; `kernel_addr=0x60408000` = `KERNEL_IMG`, `tags_addr=0x60088000` = tree `params_phys`, `ramdisk_addr=0x62000000` = cmdline `initrd=`). | `VERIFIED` | `research/eink/EPD-ABI-AND-MODES.md` §1; `research/eink/EPD-REVERSE-METHOD.md` (carve method). |
| `E-071` | The kernel keeps a full **kallsyms table (28 604 symbols)**, recovered to a symbol-accurate `System.map` (marker-anchored parse; >99 % identifier-valid). | `VERIFIED` | Recovery method + validation in `research/eink/EPD-REVERSE-METHOD.md` Part 1 Step 4. |
| `E-072` | The RKFW container decodes exactly against `rkdeveloptool` structs: BOOT section `[0x66, 0x2AE40)` with four loader entries (DDR init `RK29XX_DDR_USB_V2.0` 3 840 B; `rk29usbplug` 56 204 B; `FlashData` 4 096 B; `FlashBoot` 111 104 B), perfectly contiguous + 4 CRC bytes. | `VERIFIED` | `research/rk29-reference/RK29-CHIP-IDENTIFICATION.md` (header decode). |
| `E-073` | The factory loader blobs are **RC4-encrypted** (Rockchip constant key from `rkdeveloptool P_RC4`); 471 entry decrypts whole-blob, loader entries per-512-byte-sector. Decrypted `FlashBoot` yields NAND/FTL strings incl. `wav_addr = %x` and Hynix read-retry (`research/rk29-reference/NAND-STORAGE.md`). | `VERIFIED` | Decryption output validated by ARM prologues/strings; method in `research/eink/EPD-REVERSE-METHOD.md` Step 2. |
| `E-074` | The DDR-init blob is `Loader DDR Init Version 2.06` (SDK blob is 2.02), with DDR3/DDR2/LPDDR detection and bus-width/col/bank/row debug output. | `VERIFIED` | Decrypted code471 strings. |
| `E-075` | The EBC driver's userspace-visible **buffer model**: 4-bpp pool (`bpp=4`), 16-bit working copy, per-buffer phys offsets handed out via ioctl, `ebc_mmap` maps them. | `VERIFIED` | `rk29_ebc_probe` + `ebc_io_ctl` disassembly. |
| `E-076` | The public RK2918 tree has **no EBC/EPD driver in-tree** (constants only) — the vendor driver exists only inside the factory kernel. | `VERIFIED` | `research/rk29-reference/RK2918-PERIPHERAL-MAP.md` notes; `REFERENCE-MINING.md` §A. |
| `E-077` | The vendor LUT codec is **byte-level static Huffman** (256 symbols; MSB-first; decode root entry 510; weights from blob+0x6D0 XOR-seeded `0xAA55AA55`/`0x55AA55AA`; blob magic `"Einks"`/`"OED"` at +0x1C; trailing `crc_32`, poly `0x04C10DB7`). Recovered from the kernel and validated by emulating the real `zip_init`/`zip_decode` under Unicorn; Rust decoder tested against reference vectors. | `VERIFIED` (code) | `research/eink/VENDOR-LUT-CODEC.md`; `tools/kernel-recover/zip_ref.py`; `crates/platform-rk29/src/lutcodec.rs`. |
| `E-079` | AlReader (the teXet reader) drives the panel through the **Onyx EPD SDK** (`com.onyx.android.sdk.device.EpdController`, reflection to a framework class) with an explicit **`EINK_TEXET176`** device profile, choosing between `EPD_FULL`/`EPD_PART`/`EPD_A2`/`EPD_AUTO`; the native layer also exposes `setA2Region(Region)` / `setUpdateRegion(Region)`. Exact `EPDMode`→int ordinals and the final ioctl integers are `BLOCKED_HARDWARE` (framework not in the image; carrying ELFs have destroyed ELF headers). | `VERIFIED` (strings/symbols) / `BLOCKED_HARDWARE` (integers) | `research/eink/ALREADER-EINK-STACK.md`. |
| `E-078` | The EBC character device node is **`/dev/ebc`** (`device_create` name string `"ebc"`, pool `0xC0863454`). The boot animation is **userspace-fed** (frames arrive via a runtime buffer list; no animation data embedded in the kernel), and the waveform file is **not present anywhere in the factory update image** (magic scans across the full package: no `rkf:v`, no `Einks`; all `waveform`/`WAV` string hits are Android media-framework false positives). | `VERIFIED` | `rk29_ebc_init`/`boot_ani_next_frame` disassembly; full-image scans 2026-10-31/11-02. |

---

## 4c. Teardown evidence (2026-11-03)

Source: three photographs of the opened device, supplied by the owner and stored
(with all metadata stripped) in `research/device/teardown/`. Full write-up:
[`research/device/TEARDOWN-EVIDENCE.md`](../research/device/TEARDOWN-EVIDENCE.md);
markings re-derivable with `tools/teardown-markings/extract-markings.sh`.

| ID | Claim | Confidence | Source |
|---|---|---|---|
| `E-090` | The main PCB is **`IDIG P020` revision V1.1**, built **2013-09-16** (silkscreen `IDIG P020 -V1.1` / `BK6024L` / `20130916`), UL file `E353925`, flammability `94V-0`. | `VERIFIED` | `research/device/teardown/photo2-board-full.jpg`, silkscreen crop `research/device/teardown/markings/board-silkscreen.jpg` |
| `E-091` | The board carries **four gold test pads silkscreened `TX`, `RX`, `3.3V`, `GND`** — a 3.3 V serial console. The factory cmdline is `console=ttyS1,115200n8n` (`E-027`), so these pads are the boot console. **This is the preferred bring-up route**: it needs no ADB, no USB driver and no network service. | `VERIFIED` | `research/device/teardown/photo3-wifi-module.jpg` (board edge), cross-referenced with `PARMw` CMDLINE |
| `E-092` | The system DRAM is a **WINS `VP5TQ2G1635FFP-F9`** — 2 Gbit (256 MiB), 128M×16, **DDR3**, 96-ball FBGA — sitting next to the SoC in a square BGA. The identical device is listed in Rockchip's own DDR support list as **√ validated for the RK290x/RK2918 column** (reference circuit `RK2906_PMIC_REF_V20_0418`). | marking `VERIFIED`; part `CORROBORATED` | `research/device/teardown/photo1-soc-nand.jpg`, crop `research/device/teardown/markings/dram-marking.jpg`; Rockchip DDR Support List Ver2.24 (`rockchip-android/RKDocs`). Note: the first transcription `VP5T0291339NF-P-F9` was a **misread** (the `Q`/`G`/`6`/`F` glyphs need a stronger contrast stretch) — corrected 2026-11-03 |
| `E-093` | The device carries a **LiPo pouch cell** with red/black leads soldered to the board, plus a third grey wire; the main board and the RF board each have a **24.000 MHz** crystal. | `VERIFIED` | `research/device/teardown/photo2-board-full.jpg`, `research/device/teardown/photo3-wifi-module.jpg` |
| `E-094` | The **touch panel** is a capacitive flex marked `-01A-V2` with a chip-on-flex controller (marking not legible) and its own electrode network (`C2 C3 C4 C5 R1 R2 D1 L1`). The controller part stays `UNKNOWN`; the firmware's "Cypress CYTTSP" claim (`E-046`) is `CORROBORATED` but unconfirmed against the silicon. | flex `VERIFIED`; controller `UNKNOWN` | `research/device/teardown/photo2-board-full.jpg`, crop `research/device/teardown/markings/board-touch-fpc.jpg` |
| `E-095` | The **E-Ink controller is not on the main board** — it lives on the panel module, which was not opened. `Q-003` therefore stays open, and no photo in this set can settle it. | `VERIFIED` (absence on this board) | `research/device/teardown/photo2-board-full.jpg` |

### Software-side cross-checks (2026-11-03, `research/device/RK2906-SOFTWARE-RECON.md`)

Each row was verified against the primary source before being imported.

| ID | Claim | Confidence | Source |
|---|---|---|---|
| `E-096` | Rockchip's **official RK2906 OEM data packet** loads the E-Ink waveform at **`0x6be00000`** — the exact address in this device's factory parameter block (`WAV_ADDR`). The packet also carries `poweron.rkl` @ `0x6be25800`, `poweroff.rkl` @ `0x6be84800`, `lowpower.rkl` @ `0x6bee3800`. This is the strongest independent link between the RK2906 identity and this board's own configuration. | `CONFIRMED` | `github.com/jerry2012/rk2906_tools` → `OemDataPacket/config.ini` (fetched and read 2026-11-03) |
| `E-097` | The device's `/dev/ebc` ioctls and refresh-mode set match **Rockchip's public `ebc-dev` ABI byte for byte**: `EBC_GET_BUFFER (0x7000)`, `EBC_SEND_BUFFER (0x7001)`, `EBC_GET_BUFFER_INFO (0x7002)`, `EBC_SET_FULL_MODE_NUM (0x7003)`; modes `EPD_AUTO = 0` … `EPD_A2 = 12` (the device exposes exactly 0–12). | `CONFIRMED` | `friendlyarm/kernel-rockchip` → `drivers/gpu/drm/rockchip/ebc-dev/ebc_dev.h` (fetched and read 2026-11-03) |
| `E-098` | The RK29 SDK tree **does** contain an RK2906 board: `MACH_RK29_newton` ("ROCKCHIP Board Rk29 For project newton") with `RK29_NEWTON_CLOCK` (1.2 GHz CPU option) — "newton" is the Onyx Boox i63ML Newton, the best-documented shipping RK2906 e-reader (RK2906, Android 2.3.1, **Linux 2.6.32.27** — the same kernel version as this device's factory image). No public defconfig in the mirror enables it. | `CONFIRMED` (tree + public product data) | `arch/arm/mach-rk29/Kconfig:56,70`; `rk29_LB_defconfig` (all three defconfigs leave `MACH_RK29_newton` unset) |
| `E-099` | **No public RK2906 TRM/datasheet exists** — `rockchip.fr` hosts RK2908 and other RK29xx-era documents, but nothing for RK2906. Consequence: all peripheral addresses remain **RK29xx-family** values (RK2906 shares the merged "RK290x / RK2918" column of Rockchip's DDR support list), not TRM-verified RK2906 values. | `NOT FOUND` (negative result) | `research/device/RK2906-SOFTWARE-RECON.md` §1.8, §2.3 |

### 4d. Panel-side hardware and the SoC pin map (2026-11-04)

Recovered from the **factory kernel itself** — the `kernel` partition holds an
uncompressed RKAF payload whose string table carries the SoC's pin-mux function
names. Full write-up: `research/hardware/RK29-PIN-FUNCTIONS.md` and
`research/eink/EBC-PANEL-INTERFACE.md`.

| ID | Claim | Confidence | Source |
|---|---|---|---|
| `E-100` | The SoC pin-function table is recovered for **144 pins** (`gpio<bank><group><bit>_<function>_name`), including the full E-Ink block on GPIO0, all four UARTs, both SPIs, three I²Cs, both SDMMC/EMMC, flash chip-selects, MII/RMII and PWM. | `VERIFIED` | `research/hardware/RK29-PIN-FUNCTIONS.md` |
| `E-101` | The factory **console** (`ttyS1`) is on SoC pins **GPIO2a4 (uart1sin) / GPIO2a5 (uart1sout)**; UART0 is on GPIO1b6/b7. | `VERIFIED` (pin table) | same source; the console assignment comes from `PARMw` (`console=ttyS1,115200n8n`) |
| `E-102` | The EBC's **panel interface is an 8-bit parallel bus**, not SPI: `ebc_sddo0..7` (data out), `ebc_sdclk`, `ebc_sdle` (latch enable), `ebc_sdce0..5` (chip selects), plus `ebc_gdpwr0..2`, `ebc_vcom`, `ebc_border0/1`, `ebc_sdshr` and `ebc_gdoe/gdsp/gdr1/gdclk` — all on GPIO0. | `VERIFIED` | `research/eink/EBC-PANEL-INTERFACE.md` §2 |
| `E-103` | The factory kernel contains a **complete JPEG2000 decoder** (tetraphilia/OpenJPEG-derived, `DK_9_2_1/t3/source/thirdparty/jp2k/`) including an E-Ink-specific **`JP2KEbcotDecodingPasses`** path on 8- and 16-bit sign planes — the panel path speaks JP2K. | `VERIFIED` | `research/eink/EBC-PANEL-INTERFACE.md` §3 |
| `E-104` | The EBC driver is version **1.00** (`RK29_EBC_DRIVER_VERSION_1.00`) and takes its clock from **`hclk_lcdc`** (`failed to get ebc hclk_lcdc source`); it gates `ebc_clocks_enable/disable` itself. | `VERIFIED` | `research/eink/EBC-PANEL-INTERFACE.md` §1 |
| `E-105` | The E-Ink driver **owns the charging logo** (`rk29_ebc_charging_logo`) and the panel's power/VCOM sequencing (`ebc_vcom_power_on/off`, `ebc_vdd_power_timeout`, `ebc_set_auto_power_off`). The charging screen the owner reported ("Внимание") is most likely this driver feature, not an Android dialog. | `VERIFIED` (symbol) / `INFERRED` (that it is the screen in question) | `research/eink/EBC-PANEL-INTERFACE.md` §5 |
| `E-106` | The EBC registers a **cpufreq notifier** (`rk29_cpufreq_ebc_notifier_event`) — a panel refresh takes part in the CPU frequency/voltage policy. | `VERIFIED` | `research/eink/EBC-PANEL-INTERFACE.md` §6 |
| `E-114` | The **ACT8931 PMIC also is the charger** (`act8931_charge_init`, `act8931_charge_timer_callback`, `act8931_charge_io_init` beside the regulator API), and the board data declares the rails it drives: `ACT_LDO1..4` **and `ACT_DCDC1..3`**, each programmable **600 mV–3.9 V**. The kernel's driver table names only `act_ldo1..4`/`act_dcdc1..2` — the third buck is a board/driver discrepancy to settle on the device. | `VERIFIED` (symbols + board data) | `docs/hardware/POWER-TREE.md`; `research/hardware/BOARD-DATA-RESOURCES.md` |
| `E-113` | The factory kernel's **board-data blob is decoded**: the board's own resource table is 9 entries — `gpu_irq` 41, `lcdc irq` 45, `ebc irq` 47, `lcdc reg` `0x1010C000`+16 KiB, `ebc reg` `0x10114000`+16 KiB, `gpu_base` `0x10120000`+16 KiB, `ebc buf` `0x6BE00000`+1 MiB, **`win1 buf` `0x6BF00000`+9 MiB**, `gpu_mem` `0x70000000`. The EBC block and its waveform window are therefore **device-verified**, not merely tree-verified. The **9 MiB `win1 buf`** window immediately above the waveform buffer is the **panel's framebuffer window**: the kernel's `rk29-fb` driver requests `lcdc reg`, `lcdc irq`, `win1 buf` and `ebc buf` in that order and rejects an fb that does not fit ("win1 buf is not enough"), and `win0 buf` does not exist anywhere in the kernel — this board has one display, so window 1 *is* the E-Ink panel. | `VERIFIED` (device data) | `research/hardware/BOARD-DATA-RESOURCES.md`; `tools/kernel-recover/parse_board_data.py` |
| `E-112` | The vendor EBC driver's **complete function list is recovered from the kernel symbol table** (55 `ebc` symbols). It reveals: (a) the panel's rails are sequenced by a dedicated **TI TPS65185** PMIC (`tps65185_probe_after_ebc`); (b) the host→panel data path is a **buffer queue** with physical/virtual buffer bases and a *DSP buffer list*, not a straight copy; (c) the driver performs a **battery check through the SoC ADC** (`rk29_adc_ebc_battery_check`) as part of an E-Ink operation; (d) there is a **frame timeout** and a **boot-up timer**; (e) a **sysfs debug interface** (`ebc_dbg_write`/`read`) exposes driver state. | `VERIFIED` (symbol table) | `research/eink/EBC-PANEL-INTERFACE.md` §12; `tools/kernel-recover/recover_kernel.py` → `System.map` |
| `E-111` | The LUT checksum rule and the `rkf:v` byte-by-byte magic check live **only in `epd_lut_from_spi_init`** (`0xC05A110C`/`0xC05A1114` → `K = 0x14D0`; magic bytes 8..12 compared one by one). The shared `epd_lut_analying` checks the `Einks`/`OED` magic **byte by byte at `+0x1C`**, the LUT size limit **`0x40000` (256 KiB)** and inverts the 16-bit words — and the **NAND** initialiser (the path this board takes) has **no checksum constant at all**. The project's parser findings are thereby confirmed by independent disassembly, with the caveat that a checksum mismatch on a NAND-stored waveform does not prove corruption. | `VERIFIED` (disassembly) | `tools/kernel-recover/verify_lut_paths.py`; `research/eink/VENDOR-LUT-CODEC.md` §5a |
| `E-108` | The EBC driver initialises the LUT from **NAND** (`epd_lut_from_nand_init`) with an alternative SPI-flash path (`epd_lut_from_spi_init`) that this board does not use; the waveform is also CRC-checked in the driver (`waveform crc err readcrc = %x crccheck = %x`, the same CRC the project re-derived as `K = 0x14D0`). **The LUT medium is closed: NAND.** | `VERIFIED` | `research/eink/EBC-PANEL-INTERFACE.md` §9 |
| `E-109` | The driver names its board-data resources **`ebc reg`**, **`ebc irq`**, **`ebc buf`** and exposes a **sysfs debug attribute** (`dev_attr_ebc_dbg`, `ebc_dbg`, `gebc_dbg_lev`) plus an `ebc_info` struct with `frame_total`. Live-device handles for the EBC. | `VERIFIED` | `research/eink/EBC-PANEL-INTERFACE.md` §10 |
| `E-110` | The **e-Ink SDK libraries** (`xpath`, `empdf` — the SDK's text-layout and PDF engines) are linked into the factory **kernel image**, not only into `/system`. | `VERIFIED` | `research/eink/EBC-PANEL-INTERFACE.md` §11 |
| `E-107` | The RK29 **PL330 DMA** driver is present (`arch/arm/mach-rk29/rk29-pl330.c`, `Loaded driver for PL330 DMAC-%d`, one channel named `rk29-dma-sdio2`). Whether the **E-Ink** path uses it is `UNKNOWN` — the EBC has its own "dsp" buffer queue (`ebc_add_to_dsp_buf_list`). | `VERIFIED` (driver present) / `UNKNOWN` (E-Ink usage) | `research/eink/EBC-PANEL-INTERFACE.md` §4 |

### 4e. The waveform blob itself (2026-11-04)

The container was re-derived from the disassembly and then **checked against a real
vendor blob** — the RK2906 OEM data packet's `waveform.rkf`
(`github.com/jerry2012/rk2906_tools`, SHA-256
`310a80a4c57766d812757ecb16f590e47779321b71e2ab66f8e38bdc8dafa877`, 70 452 bytes).
The artefact itself is **not committed** (third-party licence); see
`research/eink/artifacts/README.md`.

| ID | Claim | Confidence | Source |
|---|---|---|---|
| `E-115` | The vendor's CRC-32 (`crc_32` @`0xC05A0648`) is **table-driven, MSB-first, polynomial `0x04C10DB7`, init `0`, no final XOR**. The polynomial literal at `0xC05A06DC` reads `b7 0d c1 04` — little-endian `0x04C10DB7`, *not* the MPEG-2 `0x04C11DB7`. The Python re-implementation was **measured bit-exactly against the kernel's own code** (emulated under Unicorn, 16 lengths from 0 to 64 KiB). | `VERIFIED` (measured) | `tools/kernel-recover/verify_crc_emulation.py`; `tools/kernel-recover/validate_lut_blob.py` |
| `E-116` | The container layout, confirmed against the real blob: size u32 at `+0` (≤ `0x40000`), `rkf:v` at `+8`, vendor tag **`Einks` at `+0x1C`** (the earlier reading of `0x18` was off by four), trailing CRC-32 at `+size`, the 256 XOR-obfuscated weights at `+0x6D0`, five 0x40-byte temperature-band tables at `0x90…0x1D0`, and the record-offset tables whose base is a **word index** (`temp_base − 0x1D`) whose **byte offset is four times that** (`ldr r2, [blob, (band + base) << 2]`). Our Rust parser had the last point wrong; it is fixed and now pinned by a test against the real blob. | `VERIFIED` (real blob + disassembly) | `tools/kernel-recover/decode_waveform.py`; `crates/platform-rk29/src/waveform.rs` |
| `E-117` | The RK2906 OEM packet's `waveform.rkf` **passes the kernel's own validation** (size field `0x11330`, `Einks`, trailing CRC-32 `0xC907F383`) and **all 70 records decode** with the recovered codec: 5 mode paths × 14 temperature bands (boundaries 3,6,9,…,43 °C). The **per-mode phase counts** — the ghosting model's missing input — are therefore known: path 1 runs 101…75 phases, path 2/3 119…51, path 4 49…18, the default path 22…10. The file's panel code is `V220_C105_60_WN5E21_ED060XC5_CTC`. Whether this is *this board's* file is still open: it is the RK2906 reference packet, not the device's own NAND. | `VERIFIED` (blob structure + decode) / `INFERRED` (that it matches this panel) | `tools/kernel-recover/decode_waveform.py` → `research/eink/artifacts/` |
| `E-118` | The kernel **does not read the waveform from NAND itself**: `rk29_ebc_probe` takes the board-data resource **`ebc buf`** (`0x6BE00000`, 1 MiB) with `platform_get_resource_byname`, `__arm_ioremap`s it, and hands it to `epd_lut_from_nand_init`. The NAND-vs-SPI choice is a **board stub**: `get_lut_position()` (`0xC05A5500`) returns **1** here, and a non-zero result selects the NAND path. The loader therefore *fills* that RAM window from NAND — the factory parameter block's `WAV_ADDR = 0x6be00000` is that address, and the OEM packet loads `waveform.rkf` to exactly it (`E-096`). | `VERIFIED` (disassembly) | `research/eink/EBC-PANEL-INTERFACE.md` §13; `research/eink/VENDOR-LUT-CODEC.md` §5c |
| `E-119` | The **final LUT expansion** is now reproduced in Rust (`waveform::expand_rst`, a port of `rst_format_change` @`0xC05A06E0`) and **verified byte-for-byte against the emulated kernel code** on a real record (mode 1 at 20 °C, 125 phases): both produce SHA-256 `847e72ad…`. The expansion broadcasts each grey level's 2-bit value into all sixteen 2-bit lanes of a word and lays the buffer out as `[group][level][phase]`, `phases × 64` bytes — exactly what the driver allocates. | `VERIFIED` (measured) | `tools/kernel-recover/verify_rst_emulation.py`; `crates/platform-rk29/src/waveform.rs` |
| `E-121` | The **EBC op table is recovered**: `rk29_ebc_probe` installs six function pointers at `ebc+0x134` — `ebc_panel_scan_set`, `ebc_win_dsp_set`, `ebc_border_set`, `ebc_power_set`, `ebc_dsp_ctl_set`, `ebc_image_addr_set` — and a **separate** pointer at `ebc+0x130` holding `epd_lut_data_get`, the waveform entry point. `ebc_register_update` then runs **DSP control → image address → waveform table**, and every op's register writes are decoded (e.g. `ebc_win_dsp_set` writes `0x20`, `0x2C`, `0x30`, `0x34`, `0x38` with the factory's packed encodings). The HAL now carries the window/DSP registers and their encodings. | `VERIFIED` (disassembly) | `research/eink/EBC-REFRESH-SEQUENCE.md`; `crates/platform-rk29/src/{ebc,regs}.rs` |
| `E-122` | The **framebuffer format the EBC consumes is 4 bpp grey packed four pixels to a 16-bit word**, not 8-bit grey: `full_win_mode_data_change` reads one `ldrsh` and splits it with `ubfx` at bits 0…3, 4…7, 8…11, 12…15 (`0xC05A1F40`–`0xC05A1F4C`). Each of the four greys indexes the **phase table's u32 for that level**, and the 2-bit drive code is taken from the u32's lane selected by the pixel's x position — so each (phase, level) u32 holds **sixteen 2-bit lane codes** and the panel is driven in 16-pixel groups. The software chain from the waveform blob to the panel bus is therefore closed. | `VERIFIED` (disassembly) | `research/eink/EBC-REFRESH-SEQUENCE.md` §3a; `crates/platform-rk29/src/ebc.rs` (`PixelWord`) |
| `E-123` | The **VPU's done-interrupt protocol is decoded** from the vendor's own unstripped blob (`vpu_service.o`, re-fetchable and hash-verified by `tools/media/fetch-vpu-blobs.py`): the VPU register block carries **two status registers, at `+0x04` and `+0xF0`; bit 8 (`0x100`) is the "job done" bit and bits 0/18 (mask `0x00040001`) are the busy bits** the handler waits on. The handler clears the done bit by writing back `status & ~0x100` (with `dsb sy`), then finishes the pending job (`global[0x5C]`/`global[0x60]`). `reg_from_run_to_done` re-arms the next job and copies the decoder output out of the VPU buffer (384/240/164 bytes per codec type) — so the "software register" mechanism is known even though the registers' bit meanings are not. | `VERIFIED` (disassembly of the vendor blob) | `research/media/RK29-VPU-REVERSE.md` §e; `tools/media/fetch-vpu-blobs.py` |
| `E-124` | The **software register file is the hardware register file**, and its registers are **named**: the TB-176FL's VPU is the same silicon as the RK3288's (same base addresses `0x10104000`/`0x10104200`, the same 60-word decoder register file, the same `'l'`-magic ioctl ABI), so Rockchip's published RK3288 VPU driver applies. The blob's `reg_copy_to_hw` copies swregs 0…13 → hardware words 0…13 and swregs 15…95 → words 15…95 (with `swreg 2 \| 0x10` into `VDPU_REG_CONFIG` and `swreg 7 & 6` into the reference-address bank), so a swreg index *is* the hardware word index: 1 = `VDPU_REG_INTERRUPT`, 2 = `VDPU_REG_CONFIG`, 3…9 and 11 = `VDPU_REG_DEC_CTRL0…7`, 12 = `VDPU_REG_ADDR_STR`, 13 = `VDPU_REG_ADDR_DST`, 14 = the reference-picture address bank. The header's bit names confirm the decoded protocol independently: `VDPU_REG_INTERRUPT_DEC_IRQ = BIT(8)` (the done bit), `..._IRQ_DIS = BIT(4)`, `VDPU_REG_CONFIG_DEC_CLK_GATE_E = BIT(10)`. | `VERIFIED` (published driver for the same silicon + the vendor blob) | `research/media/RK29-VPU-REVERSE.md` §f; `tools/media/fetch-vpu-regs.py` |
| `E-125` | The **clock-gate mapping is computed**: the factory kernel's `gate_mode` (`0xC043C930`) derives the gate register as `RK29_CRU_BASE + ((id >> 5) * 4 + 0x5C)` and the bit as `id & 0x1F`, with `RK29_CRU_BASE = RK29_ADDR_BASE1 = 0xFED00000` (the value the kernel's own clock functions use). Every clock id 96…127 therefore shares **one** gate register, `0xFED00068`: `ACLK_VEPU` bit 10, `ACLK_DDR_VEPU` 11, `ACLK_VDPU` 12, `ACLK_DDR_VDPU` 13, `HCLK_VEPU` 18, `HCLK_VDPU` 19, `HCLK_CPU_VCODEC` 20 — and the E-Ink's own `HCLK_EBOOK` bit 6, `ACLK_LCDC` bit 0, `HCLK_LCDC` bit 2. Ids in that range are additionally mirrored into a RAM shadow (`cru_clkgate3_con_mirror`) before the register write. | `VERIFIED` (the factory kernel's own code + the tree's `cru.h`) | `research/media/RK29-VPU-REVERSE.md` §g; `tools/media/derive-clock-gates.py` |
| `E-126` | The **VPU power-up sequence is decoded**, from the vendor blob and from *our own* kernel: the blob enables the clocks, waits `__const_udelay(0x10624C)`, calls `pmu_set_power_domain(4 /*PD_VCODEC*/, 1)`, waits again and disables one clock; the kernel's `pmu_set_power_domain` (`0xC043CB3C`) waits for the PMU status bit to clear (10 × udelay), disables the interrupts, performs the write through the PMU core, and waits again (10 × udelay). The registers are `PMU_PD_CON +0x10` and `PMU_PD_ST +0x1C` at `RK29_PMU_BASE = 0xFED04000`, with the domain bit `1 << PD_VCODEC` = bit 4 (status set = powered on, per the tree's `pmu.h`). Only the *polarity* of the control bit is unreadable — the write goes through the secure world. | `VERIFIED` (blob + factory kernel) / `UNKNOWN` (the control bit's polarity) | `research/media/RK29-VPU-REVERSE.md` §h |
| `E-127` | The **VPU's memory window on this board is `gpu_mem` = `0x70000000`**, from the board's own board-data table (VERIFIED), and the allocator's ABI is the `'p'`-magic ioctl set of the tree's `mach/vpu_mem.h` (`VPU_MEM_GET_PHYS`, `VPU_MEM_GET_TOTAL_SIZE`, `VPU_MEM_ALLOCATE`, `VPU_MEM_FREE`, `VPU_MEM_CACHE_FLUSH`, …). The *size* of the carveout stays `UNKNOWN` for this board: the SDK board reserves 64 MiB, but our board's board-data entry carries no length. | `VERIFIED` (base) / `UNKNOWN` (size) | `research/media/RK29-VPU-REVERSE.md` §i; `research/hardware/BOARD-DATA-RESOURCES.md` |
| `E-128` | The **capture path is regression-tested against a fake device** (`scripts/tests/fake-adb.py` + `scripts/tests/test-adb-snapshot.sh`, now a gate step). Building the fake immediately exposed two real bugs in `scripts/adb-snapshot.py`: the `/proc/mtd` parser matched only `mtd0:` while the kernel prints `dev: mtd0: …`, so the **NAND hunt was silently skipped**; and the hunt now also looks for the file name `waveform.rkf` and says plainly that it only samples partition heads (the full scan is the LOADER-mode route). | `VERIFIED` (test) | `scripts/tests/test-adb-snapshot.sh`; `scripts/adb-snapshot.py` |
| `E-129` | A frame is **started by the `0xA000_0000` bit in the image-address word**: `ebc_frame_start` (`0xC05A27BC`) writes `address \| 0xA000_0000` to `REG 0x24` and `0` to `REG 0x28`, then runs the driver's own geometry helper and the mode-specific pixel path. Writing the plain address only *points* the EBC at the frame — the flag is the "go" signal. The HAL now distinguishes the two (`program_image_addr` vs `program_frame_start`), and the panel driver starts frames the way the factory does. | `VERIFIED` (factory disassembly) | `research/eink/EBC-REFRESH-SEQUENCE.md` §3b; `crates/platform-rk29/src/ebc.rs`; `firmware/drivers/src/lib.rs` |
| `E-130` | The **host-side pixel transformation** is recovered and implemented: the factory driver runs `full_win_mode_data_change` (`0xC05A1EA8`) **on the host**, so a bare-metal backend must too. The source is 16-bit words carrying four 4-bit greys (A at bits 8…11, B 4…7, C 12…15, D 0…3); a parallel array of 16-bit words carries each pixel's lane index (A 8…11, B 4…7, C 0…3, D 12…15); the code is `(table[grey] >> (2·lane)) & 3`, taken from the phase table's u32 lane word; and the four 2-bit codes are packed into **one byte per source word** (A 0…1, B 2…3, C 4…5, D 6…7). Implemented as `texet_platform_rk29::waveform::apply_phase_lut` with a test. The host-side chain frame → 4 bpp → LUT → drive codes → DSP buffer is therefore complete. | `VERIFIED` (factory disassembly + independent re-computation of the test vector) | `research/eink/EBC-REFRESH-SEQUENCE.md` §3c; `crates/platform-rk29/src/waveform.rs` |
| `E-131` | The compositor now **plans against measured phase counts**: `Compositor::set_phase_counts` puts the vendor's numbers into the panel state, and `MechanismProfile.measured` says so in the plan. The simulator's `vendor_phase_counts(temp)` supplies them, and the host CLI uses it (`--temp`), so a partial refresh at 22 °C is planned as the **54** phases the panel really runs - not the structural guess of 2 that the ghosting model used. | `VERIFIED` (vendor table) | `crates/eink-compositor/src/lib.rs`; `crates/eink-simulator/src/lib.rs`; `apps/simulator-cli/src/main.rs` |
| `E-132` | The **vendor container is parsed in Rust**: `texet_platform_rk29::waveform::WaveformBlob::parse` performs the kernel's own checks (size field ≤ `0x40000`, `rkf:v` at +8, the vendor tag at +0x1C, and the trailing CRC-32 computed with `crc32_vendor` — polynomial `0x04C10DB7`, init 0, no final inversion, the algorithm measured against the kernel's code), then builds the Huffman tree, decodes **every** record of **every** mode and temperature band and expands each into its phase table. The driver's `WaveformSource` trait is implemented for it, so the chain container → phase table → driver → EBC is closed and tested against the real vendor file. | `VERIFIED` (real blob + the kernel's own checks) | `crates/platform-rk29/src/waveform.rs`; `firmware/drivers/src/lib.rs`; `research/eink/VENDOR-LUT-CODEC.md` §3d |
| `E-133` | The host-side pixel transformation takes **two** arrays, not one: the source window (framebuffer + 8) and a second per-slot array (+ 8) (`ebc_frame_start` @`0xC05A292C`). **VERIFIED**: the second array holds one 16-bit word per source word whose four 4-bit fields are assigned to the four pixels in a *permuted* order (grey@8…11 ↔ field@8…11, grey@4…7 ↔ field@4…7, grey@12…15 ↔ field@0…3, grey@0…3 ↔ field@12…15). **INFERRED**: that the fields are *lane indices* — the pixel's position in the panel's 16-pixel DSP group (it fits the `2 × field` shift and explains the permutation), but an equally consistent reading is per-slot *timing*; the kernel never names it. Either way the array is **panel data**, not derivable from the kernel — it has to come from the device's own storage or the panel's datasheet. | `VERIFIED` (structure) / `INFERRED` (meaning) | `research/eink/EBC-REFRESH-SEQUENCE.md` §3c |
| `E-120` | The **phase counts of the real waveform are measured**, per vendor waveform table and temperature band: the tables hold 101…145, 119…51, 119…51, 49…18 and 22…10 phases, and the count **changes with the panel temperature** (boundaries 3, 6, 9, …, 43 °C). Which mode reads which table is a fact of the **driver** (the mode id goes through a 13-entry jump table and then a six-entry slot table — both replayed under Unicorn), while what is *in* a table is a fact of the **waveform file**: the counts below are the RK2906 reference file's, and this reader's own file may differ. They ship as `texet_platform_rk29::waveform::VENDOR_PHASE_COUNTS` (per table) with the mode→table mapping pinned separately, and the compositor's panel state carries them (`texet_eink_core::PhaseCounts`) instead of the structural guess of 16/2/1. | `VERIFIED` (real blob + emulated dispatch) / `UNKNOWN` (this board's own file) | `crates/platform-rk29/src/waveform.rs`; `crates/eink-core/src/lib.rs`; `research/eink/VENDOR-LUT-CODEC.md` §11; `research/eink/EPD-ABI-AND-MODES.md` §7.2 |

### 4f. The bare-metal boot path (2026-11-04)

Three ARMv7-A boot-path requirements were missing from the kernel; each of them
alone makes a kernel hang silently. All three were **measured** (QEMU's
translation trace, the QEMU monitor, and QEMU's own source) and all three are
architectural, so they apply to the RK2906's Cortex-A9 as much as to the
emulator. Full write-up: `research/kernel/ARMV7-BOOT-PATH.md`.

| ID | Claim | Confidence | Source |
|---|---|---|---|
| `E-134` | The **ARMv7-A exception vector table holds branch instructions, not handler addresses**: the CPU computes `VBAR + offset` and *executes the instruction it finds there*. The kernel's table had `LONG(handler)` values, so an undefined instruction landed on the slot, executed the handler's address as an opcode, and faulted again — a loop inside the table, which is why the board restarted instead of reporting. The offsets are ARMv7-A's (reset `+0x00`, undefined `+0x04`, SWI `+0x08`, ...); there is **no initial-stack-pointer word** — that is the ARMv7-M layout. | `VERIFIED` (QEMU trace + QEMU source + ARMv7-A architecture) | `firmware/kernel/src/vectors.rs`; `research/kernel/ARMV7-BOOT-PATH.md` §2 |
| `E-135` | **`VBAR` (CP15 c12 c0 0) must be written**: it has no useful reset value, and until it is, every exception lands somewhere unrelated to the handlers. In A/R profile `SCTLR` bit 13 is **`V` (high vectors, base `0xFFFF0000`), not `EEVO`** — setting it sends the undefined-instruction vector to `0xFFFF0004` instead of `VBAR + 0x04`. The kernel writes `VBAR` at boot, reads it back, and leaves `SCTLR` alone. | `VERIFIED` (QEMU source: `arm_cpu_do_interrupt_aarch32`) | `firmware/kernel/src/main.rs`; `research/kernel/ARMV7-BOOT-PATH.md` §3 |
| `E-136` | **The A-profile FPU needs two registers, and the second one is the one that bites**: `CPACR` (`c1 c0 2`, bits 23:22 / 21:20) grants access to CP10/CP11, and **`FPEXC.EN` (`c15 c10 0`, bit 30) is the global enable for the FP system**. With CPACR correct and `FPEXC.EN` clear, the core **does not decode float instructions at all** — every one is an undefined instruction. QEMU models this exactly (AArch32 `VFPEN` <- `FPEXC` bit 30) and starts a system-mode AArch32 guest with the FP system off, so the guest must enable it, as on hardware. The kernel now sets both and reports `fpexc=0x40000000`. | `VERIFIED` (QEMU source: `hflags.c`, `translate-vfp.c`, `cpu32.c`; and the fault disappearing) | `firmware/kernel/src/main.rs` (`enable_fpu`); `research/kernel/ARMV7-BOOT-PATH.md` §4 |
| `E-137` | The **exception frame layout on ARMv7-A** is `{R0-R12, R14, PC, CPSR}` with `R0` at the *lowest* address (the frame is pushed downwards, so the stack pointer ends on the frame's base): the faulting PC is word 14 and the interrupted CPSR is word 15, the same in the basic and the extended frame. The handler reads them there and prints the faulting opcode as well. | `VERIFIED` (architecture; the handler's offsets) | `firmware/kernel/src/main.rs` (`exception_entry`) |
| `E-138` | **QEMU's A/R-profile AArch32 model does not push an exception frame** for an exception taken from EL1 (`take_aarch32_exception()` switches the mode and sets PC; the frame push lives in the M-profile and AArch64 paths), so under QEMU the handler's *PC/CPSR* fields read leftovers from the interrupted stack and are **not** the faulting values. The *slot* number is reliable in both the emulator and on hardware. This is a property of the emulator, not of the kernel — the same code reads the true faulting address on a real core. | `VERIFIED` (QEMU source + a memory scan of the whole stack region) | `research/kernel/ARMV7-BOOT-PATH.md` §5 |
| `E-139` | **The frame-start flag is _added_ to the image address, not OR-ed** — `ebc_frame_start` does `add r1, r1, #0xA0000000` (`0xE2812A00` at `0xC05A2820`), carry kept. The consequence is a **constraint on the address**: the two high bits are the "go" signal only if the address itself had them clear, and an address with bit 29 or 31 set carries out of bit 31 (`0x6BF00000 + 0xA0000000 = 0x0BF00000`, no flag at all). **The board's `win1 buf` window (`0x6BF00000`) therefore cannot be the EBC's image address**: the EBC reads from the driver's own **DSP buffer**, which has to live below `0x2000_0000`. The `win1 buf` window is the *source* the host-side pixel transformation reads from. The driver reproduced the addition (carry included) and the check is `ebc::image_address_is_usable()`. | `VERIFIED` (factory disassembly + board data + arithmetic) / `INFERRED` (that the EBC's buffer is the driver's DSP buffer) | `research/eink/EBC-REFRESH-SEQUENCE.md` §3b; `crates/platform-rk29/src/ebc.rs`; `firmware/drivers/tests/panel_refresh.rs` |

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
| `Q-001` | ~~Exact NAND size, geometry and partition layout on the real device.~~ **Size solved 2026-11-03: 4 GB** (Micron 32 Gbit x8 MLC, `E-008b`). Geometry (page/block size, OOB) and the partition layout still need the device. | Read the NAND id and the MTD partition table over UART. |
| `Q-002` | ~~RK2918 peripheral base addresses (UART, GPIO, I2C, SPI, ADC, PWM).~~ **Now answerable**: the board has `TX/RX/3.3V/GND` console pads (`E-091`), so `/proc/iomem` on the running device gives *this board's* map — and the RK2918-tree map (`E-048`) must be re-derived for RK2906 in any case. | `/proc/iomem` over the UART console; cross-check TRM. |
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
