# Memory Map — teXet TB-176FL (RK2906)

> ⚠️ **SoC correction (2026-11-03, teardown):** the SoC on this board is a **Rockchip
> RK2906** — `VERIFIED`, from the chip's top mark `Rockchip RK2906 APSB284 1347` —
> **not** an RK2918. RK2906 and RK2918 are different dies, so every address mined
> from the public RK2918 tree is *RK2918-flavoured* and unconfirmed for this board.
> The NAND is a **Micron 4 GB x8 MLC TSOP-48**, the DRAM is **256 MiB**, and the
> board carries `TX/RX/3.3V/GND` serial-console pads. Full evidence:
> `research/device/TEARDOWN-EVIDENCE.md`; index rows `E-002b`, `E-008b`, `E-029b`,
> `E-090`–`E-095`.

> **SoC identification (revised 2026-10-30).** The factory image identifies the
> **Rockchip RK29xx generation** and the board model `rk29sdk` — `VERIFIED`, from two
> independent configuration documents. The **physical part is most likely RK2918** —
> `INFERRED`, not verified: `MACHINE: 2929` is a machine id, and the package's own SDK
> template names `rk2818sdk` (RK2818 and RK2918 are the same silicon under two names).
> "RK2918" is used throughout this document as a working label. See
> `research/rk29-reference/P0-FACTORY-EVIDENCE.md` and
> `research/EVIDENCE-INDEX.md` (`E-002`, `E-002b`).


Consolidated from `research/hardware/MEMORY-MAP.md`, `research/factory-firmware/extracted/PARTITION-MAP.md`,
`research/EVIDENCE-INDEX.md` (E-022 … E-030).

> ⚠️ **Superseded 2026-10-31 (MISSION-002):** the 128 MiB figure is the RKAF *SDK template's* value, not this board's DRAM. The board's DRAM must cover `0x6BF00000` (≥ 192 MiB, likely a 256 MiB part), and `WAV_ADDR 0x6BE00000` is the EBC waveform buffer. See `research/rk29-reference/RK2918-MEMORY-MAP.md` and `research/EVIDENCE-INDEX.md` (`E-029b`, `E-024`).

## DDR

| Region | Address / size | Confidence | Source |
|---|---|---|---|
| RAM base | `0x60000000` | VERIFIED | `base_addr=0x60000800` flash param (image 0x2b6c0; E-029) |
| RAM size | **≥ 192 MiB** (likely a 256 MiB part; exact total `UNKNOWN`) | `INFERRED` (strong) | the kernel's `"ebc buf"` resource at `0x6BE00000..0x6BEFFFFF` requires DRAM ≥ `0x6BF00000` (E-029b) |
| ATAG block | `0x60000800` | VERIFIED | `PARMw` (E-022) |
| Kernel load | `0x60408000` | VERIFIED | `KERNEL_IMG` (E-023) |
| Initrd | `0x62000000`, length `0x00800000` (8 MiB) | VERIFIED | CMDLINE `initrd=0x62000000,0x800000` (E-028) |
| E-Ink waveform/LUT | `WAV_ADDR = 0x6be00000` | VERIFIED | `PARMw` (E-024); content unread |

RAM is at least 192 MiB (likely 256 MiB; exact total `UNKNOWN`). Do not transfer the 512 MiB figures from PocketBook A13 references — that is a different SoC.

## NAND partition map (`mtdparts=rk29xxnand`)

Units: factory values as emitted by the kernel command line. Sector unit believed to be 512 bytes (CORROBORATED). Raw mtdparts strings VERIFIED at SRC-IMG offsets `0x2b600`/`0x577d0`.

| # | Name | Size | Offset | Notes |
|---|---|---|---|---|
| 0 | `misc` | `0x2000` (8192) | `0x2000` | boot flag / misc |
| 1 | `kernel` | `0x4000` (16384) | `0x4000` | main kernel (Linux 2.6.32.27) |
| 2 | `boot` | `0x8000` (32768) | `0x8000` | ramdisk/init (`init=/init`) |
| 3 | `recovery` | `0x8000` (32768) | `0x10000` | recovery kernel + ramdisk |
| 4 | `backup` | `0x78000` (491520) | `0x18000` | large; possibly second kernel/boot pair (UNVERIFIED live) |
| 5 | `cache` | `0x3a000` (237568) | `0x90000` | cache |
| 6 | `userdata` | `0x100000` (1048576) | `0xca000` | user data |
| 7 | `kpanic` | `0x2000` (8192) | `0x1ca000` | kernel panic log |
| 8 | `system` | `0x80000` (524288) | `0x1cc000` | system image |
| 9 | `user` | rest of device | `0x24c000` | user storage (FAT volume label "TB-176FL") |

## E-Ink / VPU / other reserved regions

| Region | Value | Confidence | Source |
|---|---|---|---|
| E-Ink waveform/LUT | `0x6be00000` (`WAV_ADDR`), 1 MiB (`0x6BE00000..0x6BEFFFFF`) | VERIFIED addr, contents UNKNOWN | parameter block (E-024) + the board's own `"ebc buf"` resource (E-113) |
| **`win1 buf`** | **`0x6BF00000..0x6C7FFFFF` (9 MiB)** — the **E-Ink panel's framebuffer window** | `VERIFIED` | board-data (E-113): the `rk29-fb` driver requests `lcdc reg`, `lcdc irq`, `win1 buf`, `ebc buf`; `win0 buf` does not exist, and this board has one display |
| VPU memory region | `gpu_mem` = `0x70000000` | VERIFIED | the board's own board-data resource table (E-113); `vpu_mem` service allocates from it |
| Galcore base address | `0x10120000` (`gpu_base`), configurable at runtime | VERIFIED base | board-data (E-113); `galcore.baseAddress` runtime override (HARDWARE-INVENTORY) |
| LCDC register block | `0x1010C000..0x1010FFFF` (16 KiB), IRQ 45 | VERIFIED | board-data (E-113) |
| EBC register block | `0x10114000..0x10117FFF` (16 KiB), IRQ 47 | VERIFIED | board-data (E-113) — **device-side**, not tree-derived |

## Still unknown (require the device)

- Total NAND size and hence `user` partition size (E-051, `Q-001`).
- Bad-block / OOB handling and exact physical units (CORROBORATED only).
- Whether `backup` holds a duplicate kernel (needs live `/proc/mtd` + UART) (research/boot/FLASH-PARTITION-MAP.md).
- ~~E-Ink panel LUT medium (NAND vs SPI)~~ **resolved for this device**: the waveform/LUT is loaded from **NAND** into the 1 MiB window at `0x6BE00000` (the loader's `wav_addr = %x`, E-024). The driver's SPI-flash path (`epd_spi_flash_register`) is a generic capability that this board does not use — the panel itself is on the EBC's 8-bit parallel bus (E-102).

Cross-ref: `docs/hardware/HARDWARE-UNKNOWNS.md`, `docs/research/FIRMWARE-ANALYSIS.md`.

## Corrections from the P0 re-check (2026-10-30)

| Item | Before | After |
|---|---|---|
| DRAM base | `0x60000000`, `CORROBORATED` | `0x60000000`, **`VERIFIED`** (`RKAF` `BEGIN RAM` `base_addr=0x60000000`) |
| DRAM size | 128 MiB, `CORROBORATED` | **≥ 192 MiB** (likely a 256 MiB part; exact total `UNKNOWN`) — the `RKAF` `size=128` is the SDK *template's* value, not this board's; the kernel's `"ebc buf"` resource at `0x6BE00000..0x6BEFFFFF` requires DRAM ≥ `0x6BF00000` |
| `WAV_ADDR` | `0x6be00000`, listed as a plain fact | **RESOLVED** — it is the **EBC waveform buffer** base (the kernel's `"ebc buf"` resource, `0x6BE00000..0x6BEFFFFF`, 1 MiB), a genuine device address. The old "62 MiB past the end of a 128 MiB part" reading was an artefact of the SDK template's `size=128`. |
| Kernel address | `KERNEL_IMG = 0x60408000` | Conflicting: `PARMw` `KERNEL_IMG=0x60408000` vs `RKAF` `krnl_addr=0x60008000`. The ATAG address (`0x60000800`) agrees in both. |
| Storage | "NAND flash, `VERIFIED`" | NAND-style MTD storage `VERIFIED`; the **physical part is `UNKNOWN`** — the image carries both `mtd_id=rk28xxnand` and `mtdparts=rk29xxnand`, which are driver-family names. |
| Partition table | one table | **Two**: the device's (`PARMw` cmdline) and the SDK template's (`RKAF`, `rk2818sdk`). |

Evidence: `research/rk29-reference/P0-FACTORY-EVIDENCE.md`;
`research/factory-firmware/extracted/RKAF.json`.
