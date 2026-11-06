# BOOT, UART1 console and kernel memory map — Wave 2
# teXet TB-176FL (RK2906)

Status: **research-grade, evidence-backed**. No firmware source or hardware was
modified. This note consolidates, for the boot path, three previously scattered
facts:

- the kernel's **load base** (physical + virtual),
- the **initrd** block, and
- the **UART1 console** wiring and addresses,

together with the surrounding DRAM / EBC / VPU memory map. Confidence labels
follow `research/EVIDENCE-INDEX.md` (`VERIFIED`, `CORROBORATED`, `INFERRED`,
`PROVISIONAL`, `UNKNOWN`). Companions: `research/unknown-aspects/KERNEL-MEMORYMAP-DEEP.md`
(deep source), `research/kernel/BOARD-CONFIG.md`, `research/kernel/ARMV7-BOOT-PATH.md`,
`docs/hardware/MEMORY-MAP.md`, `research/rk29-reference/RK2918-MEMORY-MAP.md`.

> ⚠️ **SoC correction.** The SoC is a **Rockchip RK2906** (`VERIFIED`,
> top mark `Rockchip RK2906 APSB284 1347`), **not** an RK2918. Every address
> mined from the public RK2918 tree is *RK2918-flavoured* and unconfirmed on
> this board (ADR 0009). Where factory evidence and tree evidence disagree,
> factory evidence wins.

## 1. Quick reference

| Item | Value | Confidence | Source |
|---|---|---|---|
| DRAM physical base | `0x60000000` | VERIFIED | factory `BEGIN RAM` (E-029); tree `RK29_SDRAM_PHYS` |
| DRAM size | 256 MiB (`0x60000000..0x6FFFFFFF`) | VERIFIED | teardown WINS `VP5TQ2G1635FFP-F9` 2 Gbit DDR3 (E-029b/E-092) |
| ATAG block | `0x60000800` | VERIFIED | factory param `ATAG` (E-022); param block `PARMw` |
| **Kernel load base (physical)** | **`0x60408000`** | VERIFIED | factory param `KERNEL_IMG` (E-023); boot image `kernel_addr` |
| **Kernel virtual base** | **`0xC0408000`** | VERIFIED | System.map first symbol `_stext` |
| zreladdr | `0x60408000` | CORROBORATED | public tree `Makefile.boot` (RK29 family) |
| params_phys (tree value) | `0x60088000` | PROVISIONAL | public tree; factory ATAG is `0x60000800` |
| initrd_phys (tree macro) | `0x60800000` | PROVISIONAL | public tree; **not** this board's actual initrd (§3) |
| Kernel type | raw ARM Image (not zImage) | VERIFIED | E-070; contiguous VA range `0xC0408000..0xC08BE000` |
| **Initrd base** | **`0x62000000`** | VERIFIED | factory cmdline `initrd=0x62000000,0x800000` (E-028); boot image `ramdisk_addr` |
| **Initrd length** | **`0x00800000` (8 MiB)** | VERIFIED | same |
| Console device | `ttyS1` | VERIFIED | factory cmdline `console=ttyS1,115200n8n`, `androidboot.console=ttyS1` (E-027) |
| Console speed/format | 115200 8N1 | VERIFIED | E-027, E-101, E-152 |

VA↔PA conversion used throughout: `VA = PA - 0x60000000 + 0xC0000000` (CORROBORATED by `_stext`).

## 2. Load base (kernel)

- Physical load address: **`0x60408000`**. This is the single authoritative
  value: factory parameter block `KERNEL_IMG` (E-023) and the boot image header's
  `kernel_addr` agree. The SDK-template value `RKAF krnl_addr = 0x60008000`
  is a different load address used by the SDK template and is **not** this
  board's (E-029b).
- Virtual base after MMU setup: **`0xC0408000`**, confirmed by the recovered
  `System.map` first symbol `_stext`/`_sinittext` and by `linux_banner` at
  `0xC07A8D50`.
- Text/rodata end: `_etext = 0xC08BE000` (VERIFIED, symbol).
- Kernel image size on disk: 5,339,176 B raw ARM `Image` (E-070).
- File↔VA mapping: `VA = file_offset + 0xC0408000` for a carved image, or
  `VA = package_offset + 0xC03FA01C0` for the packaged form (verified by 64
  independent `__kstrtab_*` strings and the `__error` branch-to-self at
  `0xC0408160`).
- MMU entry: `__create_page_tables @ 0xC0408078` (symbol, System.map).
- Arch init: `setup_arch @ 0xC040A70C` (meminfo from ATAGs), `start_kernel @
  0xC04086BC`.
- params_phys: factory board uses ATAG at `0x60000800`; the public-tree value
  `0x60088000` conflicts and is **not** used here. zreladdr from the tree
  (`0x60408000`) agrees with the measured load base.
- `phys_initrd_start/size` are `0` in the image at rest and are filled from
  ATAGs at boot (`0xC0426818` / `0xC042681C`).

## 3. Initrd

- **Physical base: `0x62000000`.**
- **Length: `0x00800000` (8 MiB).**
- Source evidence: factory cmdline `initrd=0x62000000,0x800000` (E-028) and
  the boot image header `ramdisk_addr`. This 8 MiB block is loaded by the boot
  image loader from the `boot` NAND partition; it is *not* the public-tree
  macro `initrd_phys = 0x60800000`, which is an RK29-family default and does
  not describe this board.
- Typical kernel VA: `0xC2000000..0xC27FFFFF` (INFERRED from the PA↔VA rule;
  not independently mapped in a source recovered so far).
- Firmware symbols involved (from the recovered `System.map`):
  - `initrd_load` `0xC0408FDC`
  - `parse_tag_initrd` `0xC040B3C8`
  - `parse_tag_initrd2` `0xC040B31C`
  - `parse_tag_ramdisk` `0xC040A554`
  - `load_ramdisk` `0xC0408AC4` (`__setup_load_ramdisk` `0xC042446C`)
- Storage: gzip'd cpio in the `boot` (and `recovery`) MTD partition; unpacked
  by the kernel's normal initrd path. See `research/boot/FLASH-PARTITION-MAP.md`.
- Runtime state: `phys_initrd_start/size` zero at rest, filled from ATAGs.

## 4. UART1 console

- Console device: **`ttyS1`** (VERIFIED, E-027), selected by factory cmdline
  `console=ttyS1,115200n8n` and `androidboot.console=ttyS1`.
- Speed / format: **115200 8N1** (E-027, E-101, E-152). Practical note (E-152):
  run at exactly 115200; do not sweep bauds. Earlier silence was an adapter-power
  issue (FT232R brown-out on the board's 3.3 V), not a baud mismatch.
- Driver: RK29 serial, `serial_rk_init @ 0xC0417CF8`,
  `serial_rk_console_setup @ 0xC0417D34` (symbols). tty index = platform device
  `.id`, so `rk29_device_uart1.id = 1`.
- SoC-side mux (from the board's own kernel GPIO mux table, E-172):
  - TX = **`GPIO2a5` = `uart1sout`**
  - RX = **`GPIO2a4` = `uart1sin`**
- Board-side pads: TX/RX/3.3 V/GND (teardown, E-090..E-095). Cross-connect:
  adapter RXD ← board TX (GPIO2a5); adapter TXD → board RX (GPIO2a4); common GND;
  adapter powered from the host (board VCCIO is 3.3 V, do not draw panel/USB
  power from it).
- MMIO base (PROVISIONAL, family-level, **not** to be written to): public RK29
  IO map gives `RK29_UART1_PHYS = 0x20060000`, 16 KiB APB (E-049; ADR 0009).
- IRQ (PROVISIONAL, family-level): `IRQ_UART1 = RK29XX_IRQ(35) = 67`.
- Clock/reset gates (PROVISIONAL, family-level): `CLK_GATE_UART1 = 64`,
  `SOFT_RST_UART1` (cru.h family values). Board clock names come from the same
  mux table; numeric UART clock rate is board-specific and not yet decoded.
- Console bring-up entries: `console_setup` (`0xC040ECB0` / `0xC040ED00`),
  early console `early_console_write` (`0xC0443158`); exception handler names the
  vector slot, faulting address, interrupted CPSR and faulting opcode (see
  `research/kernel/ARMV7-BOOT-PATH.md`).
- Physical pad ↔ GPIO2a4/2a5 mapping on the test pads is **not** decoded
  (board-side polarity must be confirmed by observing bytes; labels above are
  device-side names, not silkscreen).

## 5. DRAM and reserved windows

| Region | Range | Size | Confidence | Source |
|---|---|---|---|---|
| DRAM | `0x60000000..0x6FFFFFFF` | 256 MiB | VERIFIED | part number WINS `VP5TQ2G1635FFP-F9` (E-029b/E-092) |
| ATAG block | `0x60000800` | — | VERIFIED | E-022 |
| Kernel load | `0x60408000..0x608B...` (image 5,339,176 B) | — | VERIFIED | E-023, E-070 |
| Initrd | `0x62000000..0x627FFFFF` | 8 MiB | VERIFIED | E-028 |
| EBC waveform / LUT buffer (`ebc buf`) | `0x6BE00000..0x6BEFFFFF` | 1 MiB | VERIFIED addr, contents UNKNOWN | factory `WAV_ADDR` (E-024); board resource (E-113) |
| E-Ink panel framebuffer (`win1 buf`) | `0x6BF00000..0x6C7FFFFF` | 9 MiB | VERIFIED | board-data (E-113); single display, `win0 buf` absent |
| SDRAM tail (unnamed) | `0x6C800000..0x6FFFFFFF` | — | UNKNOWN | not named in board data (`free/general-purpose until evidence`) |
| VPU / GPU reserved base | `gpu_mem = 0x70000000` | VERIFIED base, size UNKNOWN | board-data (E-113); `vpu_mem` service allocates from it |
| Galcore base | `0x10120000..0x10123FFF` | 16 KiB | VERIFIED base | board-data (E-113) |
| LCDC registers | `0x1010C000..0x1010FFFF` | 16 KiB | VERIFIED | board-data (E-113); IRQ 45 |
| EBC registers | `0x10114000..0x10117FFF` | 16 KiB | VERIFIED | board-data (E-113); IRQ 47; agrees with tree `RK29_EBC_PHYS`/SZ_16K |
| NAND controller window | `0x10500000..0x10503FFF` | 16 KiB | VERIFIED window (base association PROVISIONAL) | board-data unnamed + tree `RK29_NANDC_PHYS`; confirmed by loader (E-165) |

## 6. Boot constants (architectural)

- zreladdr `0x60408000` (CORROBORATED, RK29 tree `Makefile.boot`).
- params_phys (tree) `0x60088000` (PROVISIONAL; conflicts with board `ATAG =
  0x60000800`, factory wins).
- initrd_phys (tree macro) `0x60800000` (PROVISIONAL; not this board's actual
  initrd — see §3).
- `RKAF size=128` / `krnl_addr=0x60008000` are SDK-template values and were
  rejected for this board (E-029b).
- ARMv7-A boot path on this target requires branch instructions (not addresses)
  in every vector slot, `VBAR` written to the table, and both `CPACR` full
  access and `FPEXC.EN` set before any float instruction. Source:
  `research/kernel/ARMV7-BOOT-PATH.md` (E-134..E-138).

## 7. NAND partitions (background for where initrd/kernel live)

Units are 512-byte sectors as emitted by the factory cmdline
(`mtdparts=rk29xxnand:...`). Raw cmdline VERIFIED at SRC-IMG `0x2b600`/`0x577d0`.

| # | Name | Sectors size | Sectors offset | Byte size | Byte offset |
|---|---|---|---|---|---|
| 0 | misc | 0x2000 | 0x2000 | 0x400000 | 0x400000 |
| 1 | kernel | 0x4000 | 0x4000 | 0x800000 | 0x800000 |
| 2 | boot | 0x8000 | 0x8000 | 0x1000000 | 0x1000000 |
| 3 | recovery | 0x8000 | 0x10000 | 0x1000000 | 0x2000000 |
| 4 | backup | 0x78000 | 0x18000 | 0xF000000 | 0x3000000 |
| 5 | cache | 0x3a000 | 0x90000 | 0x7400000 | 0x12000000 |
| 6 | userdata | 0x100000 | 0xca000 | 0x20000000 | 0x19400000 |
| 7 | kpanic | 0x2000 | 0x1ca000 | 0x400000 | 0x39400000 |
| 8 | system | 0x80000 | 0x1cc000 | 0x10000000 | 0x39800000 |
| 9 | user | rest | 0x24c000 | — | ~0x49800000 |

## 8. What is still unknown

- UART1 MMIO base / IRQ / clock on the actual RK2906 die (PROVISIONAL,
  family-level; ADR 0009 forbids writing `0x20060000` or assuming it).
- Total NAND capacity / `user` partition size (Q-001).
- `gpu_mem` / VPU reservation size and overlap at `0x70000000`.
- Unnamed SDRAM tail `0x6C800000..0x6FFFFFFF`.
- Physical pad ↔ GPIO2a4/GPIO2a5 mapping on the test pads (board-side
  polarity; verify by observing bytes, E-152).
- Whether `backup` duplicates a kernel (needs live `/proc/mtd` + UART).
- Bad-block / OOB handling beyond "24-bit ECC" (CORROBORATED only).

## 9. Cross references

- `research/unknown-aspects/KERNEL-MEMORYMAP-DEEP.md` — deep kernel map and
  UART1 sections that this note summarises.
- `research/rk29-reference/RK2918-MEMORY-MAP.md` — DRAM, boot constants,
  peripheral resources.
- `docs/hardware/MEMORY-MAP.md` — consolidated EBC / VPU / reserved windows.
- `research/kernel/BOARD-CONFIG.md` — mux names, UART1 TX/RX certainty,
  peripheral table.
- `research/kernel/ARMV7-BOOT-PATH.md` — arch boot requirements.
- `research/EVIDENCE-INDEX.md` — E-022..E-030, E-049, E-070, E-090..E-095,
  E-101, E-113, E-134..E-138, E-152, E-172.
- `docs/hardware/SOC-REGISTER-MAP.md` — provisional register values.
- ADR 0009 — prohibition on fabricating RK2918 MMIO addresses.
