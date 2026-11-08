# Kernel memory map — teXet TB-176FL (RK2906), deep

Consolidation of factory evidence + `System.map`. Confidence labels: `VERIFIED`, `CORROBORATED`, `INFERRED`, `PROVISIONAL`, `UNKNOWN`.

SoC: Rockchip RK2906 (`VERIFIED`, top mark `Rockchip RK2906 APSB284 1347`, E-002b/E-090). Public-tree addresses are family-level. No claim authorises writing a hardware register (ADR 0009).

Companions: `research/rk29-reference/RK2918-MEMORY-MAP.md`, `docs/hardware/MEMORY-MAP.md`, `research/factory-firmware/extracted/PARTITION-MAP.md`, `research/kernel/BOARD-CONFIG.md`, `research/device/RK2906-SOFTWARE-RECON.md`.

## 1. Load address

| Item | Value | Confidence | Source |
|---|---|---|---|
| Kernel physical load | `0x60408000` | VERIFIED | factory param `KERNEL_IMG` (E-023); boot image `ANDROID!` `kernel_addr` |
| Kernel virtual base | `0xC0408000` | VERIFIED | System.map first symbol `_stext` |
| Text/rodata end | `0xC08BE000` | VERIFIED | System.map `_etext` (A) |
| ATAG block | `0x60000800` | VERIFIED | factory param `ATAG` (E-022) |
| zreladdr | `0x60408000` | CORROBORATED | tree `Makefile.boot` |
| params_phys (tree) | `0x60088000` | PROVISIONAL | public RK29 tree; conflicts with board `ATAG=0x60000800`, factory wins |
| initrd_phys (tree macro) | `0x60800000` | PROVISIONAL | public tree; not board actual initrd (§3) |
| Kernel type | raw ARM Image, not zImage | VERIFIED | E-070; contiguous VA range |
| File↔VA mapping | `VA=file_offset+0xC03FA01C0` (package) / `carved_offset+0xC0408000` (image) | VERIFIED | 64 `__kstrtab_X` checks; `linux_banner` `0xC07A8D50`; `__error` branch-to-self `0xC0408160` |
| Page tables | `__create_page_tables` @ `0xC0408078` | VERIFIED (symbol) | System.map |
| VA conversion | `VA = PA - 0x60000000 + 0xC0000000` | CORROBORATED | matches `_stext` PA↔VA |

Conclusion: RAM anchored at physical `0x60000000`; kernel loaded 4 MiB in at `0x60408000`, running VA `0xC0408000`. System.map first symbol confirms this.

## 2. DRAM

| Item | Value | Confidence | Source |
|---|---|---|---|
| DRAM physical base | `0x60000000` | VERIFIED | factory `BEGIN RAM` (E-029); tree `RK29_SDRAM_PHYS` |
| DRAM size | 256 MiB (`0x60000000..0x6FFFFFFF`) | VERIFIED | teardown WINS `VP5TQ2G1635FFP-F9` 2 Gbit DDR3 (E-029b/E-092); `ebc buf` at `0x6BE00000` requires ≥192 MiB |
| ATAG block | `0x60000800` | VERIFIED | factory `ATAG` |
| Kernel load | `0x60408000` | VERIFIED | factory `KERNEL_IMG` |
| Waveform buffer | `0x6BE00000..0x6BEFFFFF` (1 MiB) | VERIFIED | factory `WAV_ADDR` (E-024); board resource `"ebc buf"` |
| Initrd window | `0x62000000..0x627FFFFF` | VERIFIED | factory cmdline |
| EBC panel framebuffer | `0x6BF00000..0x6C7FFFFF` (9 MiB, `win1 buf`) | VERIFIED | board-data (E-113); one display, `win0 buf` absent |
| VPU/GPU reserved base | `gpu_mem = 0x70000000` | VERIFIED name / UNKNOWN size | board-data (E-113) |
| RKAF size=128 / krnl_addr=0x60008000 | — | REJECTED | SDK template only (E-029b) |
| PocketBook A13 512 MiB | — | REJECTED | different SoC |

DRAM size closed by part number (256 MiB). No `/proc/iomem` on file but cannot change for this board.

## 3. Initrd

| Item | Value | Confidence | Source |
|---|---|---|---|
| Initrd base | `0x62000000` | VERIFIED | factory cmdline `initrd=0x62000000,0x800000` (E-028); boot image `ramdisk_addr` |
| Initrd length | `0x00800000` (8 MiB) | VERIFIED | same |
| Typical VA | `0xC2000000..0xC27FFFFF` | INFERRED (PA↔VA) | not independently mapped |
| Symbols | `initrd_load` `0xC0408FDC`; `parse_tag_initrd` `0xC040B3C8`; `parse_tag_initrd2` `0xC040B31C`; `parse_tag_ramdisk` `0xC040A554` | VERIFIED (symbols) | System.map |
| `phys_initrd_start/size` | runtime-filled, `0` at rest | VERIFIED (bytes) | image `0xC0426818`/`0xC042681C` |
| Ramdisk storage | gzip→cpio in `boot` partition / boot image | VERIFIED | factory layout (E-070) |
| `load_ramdisk` | `0xC0408AC4` (`__setup_load_ramdisk` `0xC042446C`) | VERIFIED (symbol) | System.map |

Conclusion: real 8 MiB block at physical `0x62000000`, loaded by boot image loader; not tree macro `0x60800000`.

## 4. Kernel image (System.map anchors)

Factory kernel: 5,339,176 B raw ARM Image, 28,604 symbols recovered to `System.map` (artefact `/tmp/texet-work/recover/System.map` in this environment).

| Symbol | VA | Meaning |
|---|---|---|
| `_stext` / `_sinittext` | `0xC0408000` | image base / entry text (confirms load address) |
| `_text` | `0xC0430000` | main kernel text start |
| `__create_page_tables` | `0xC0408078` | MMU setup |
| `setup_arch` | `0xC040A70C` | arch init (meminfo from atags) |
| `start_kernel` | `0xC04086BC` | C entry |
| `_etext` | `0xC08BE000` | end text/rodata |
| `linux_banner` | `0xC07A8D50` | banner used to validate VA mapping |
| `serial_rk_init` | `0xC0417CF8` | RK serial driver init |
| `serial_rk_console_setup` | `0xC0417D34` | console setup path |
| `initrd_load` | `0xC0408FDC` | initrd loader entry |

`phys_initrd_start/size` zero at rest, filled from ATAGs.

## 5. EBC / display windows

Board-data / factory-kernel facts; independent of public-tree base guesses.

| Window | Range | Size | Confidence | Source |
|---|---|---|---|---|
| `lcdc reg` | `0x1010C000..0x1010FFFF` | 16 KiB | VERIFIED | board-data + iomem-resources.tsv (E-113) |
| `lcdc irq` | IRQ 45 | — | VERIFIED | same |
| `ebc reg` | `0x10114000..0x10117FFF` | 16 KiB | VERIFIED | board-data; agrees tree `RK29_EBC_PHYS`/SZ_16K (E-043) |
| `ebc irq` | IRQ 47 | — | VERIFIED | tree `IRQ_EBC=RK29XX_IRQ(15)`; board data |
| `ebc buf` (waveform/LUT) | `0x6BE00000..0x6BEFFFFF` | 1 MiB | VERIFIED addr; contents UNKNOWN | factory `WAV_ADDR`; board resource (E-024, E-113) |
| `win1 buf` (E-Ink panel framebuffer) | `0x6BF00000..0x6C7FFFFF` | 9 MiB | VERIFIED | board-data (E-113); one display, `win0 buf` absent |
| `gpu_base` (Galcore) | `0x10120000..0x10123FFF` | 16 KiB | VERIFIED base | board-data (E-113); `galcore.baseAddress` runtime |
| `gpu_mem` (VPU) | `0x70000000` | VERIFIED base; size UNKNOWN | board-data (E-113) |
| NAND controller window | `0x10500000..0x10503FFF` | 16 KiB | VERIFIED window (base assoc. PROVISIONAL) | board-data unnamed + tree `RK29_NANDC_PHYS` (§6) |
| E-Ink clock tree | `aclk_lcdc`, `hclk_lcdc`, `hclk_disp_matrix`, `aclk_ddr_lcdc`, `aclk_disp_matrix`, `hclk_cpu_display`, domain `pd_display` | VERIFIED names | `rk29_ebc_probe` clk_get |

SDRAM tail `0x6C800000..0x6FFFFFFF` unnamed in board data → free/general-purpose DRAM until device evidence.

Panel-bus fact (E-172): panel on SoC asynchronous memory (SMC) interface, 16-bit data, 7 address lines, through EBC regs — not SPI.

## 6. NAND / MTD offsets

Factory cmdline: `mtdparts=rk29xxnand:0x00002000@0x00002000(misc),0x00004000@0x00004000(kernel),...`. Units = 512-byte sectors. Raw cmdline `VERIFIED` at SRC-IMG `0x2b600`/`0x577d0`.

| # | Name | Size (sectors) | Offset (sectors) | Bytes size | Bytes offset | Notes |
|---|---|---|---|---|---|---|
| 0 | misc | 0x2000 (8192) | 0x2000 | 0x400000 | 0x400000 | boot flag |
| 1 | kernel | 0x4000 (16384) | 0x4000 | 0x800000 | 0x800000 | Linux 2.6.32.27; recovery identical (E-144) |
| 2 | boot | 0x8000 (32768) | 0x8000 | 0x1000000 | 0x1000000 | ramdisk/init |
| 3 | recovery | 0x8000 (32768) | 0x10000 | 0x1000000 | 0x2000000 | recovery kernel+ramdisk |
| 4 | backup | 0x78000 (491520) | 0x18000 | 0xF000000 | 0x3000000 | possibly 2nd kernel/boot (UNVERIFIED live) |
| 5 | cache | 0x3a000 (237568) | 0x90000 | 0x7400000 | 0x12000000 | cache |
| 6 | userdata | 0x100000 (1048576) | 0xca000 | 0x20000000 | 0x19400000 | user data |
| 7 | kpanic | 0x2000 (8192) | 0x1ca000 | 0x400000 | 0x39400000 | kernel panic log |
| 8 | system | 0x80000 (524288) | 0x1cc000 | 0x10000000 | 0x39800000 | system image |
| 9 | user | rest of device | 0x24c000 | — | ~0x49800000 | FAT volume label TB-176FL |

NAND controller facts (Q-002, E-146/E-148):
- Driver: `rknand_base.c version: 4.40 20120824`; family `rk29xxnand`; unit 512-byte sector (`rknand_read/write/erase` near `0xC05EBCBC` etc, `>>9`).
- MMIO window `0x10500000`, 16 KiB, confirmed by board's iomem list (was tree-only).
- Pin map from kernel strings: data `GPIO4B0..B7` (`flashdata8..15`); CS `GPIO0D2..D7` (`flashcsn1..6`) + `GPIO1A0` (`flashcs7_mddrtq`); `GPIO0A5` (`flashdqs`).
- Fitted part: Micron 4 GB x8 MLC (`29F32G08CBACA`, E-096b), 4 KiB pages, 1 MiB blocks, 24-bit ECC (E-146; *corrected 2026-11-08 to **18-bit** by the live kernel, `E-187`*); `nand-chip-table.tsv` entry `0xDA` ("NAND 256 MiB 3.3 V 8-bit", runtime-detected). Total usable capacity / bad-block handling UNKNOWN (Q-001).
- Manufacturer id `0x2C` = Micron in `nand-manuf-table.tsv`.

Open items: command-level sequences not exported (INFERRED public tree only); `backup` duplication needs live `/proc/mtd`+UART.

## 7. UART1 path

| Item | Value | Confidence | Source |
|---|---|---|---|
| Console device | `ttyS1` | VERIFIED | factory cmdline `console=ttyS1,115200n8n`, `androidboot.console=ttyS1` (E-027) |
| Speed/format | 115200 8N1 | VERIFIED | same; E-101, E-152 |
| SoC function | UART1 (tty index = platform-device `.id`) | VERIFIED (family) | `rk_serial.c:1746` → `up->port.line=pdev->id`; `rk29_device_uart1.id=1` (devices.c:405-412) |
| SoC-side MUX TX | `GPIO2a5` = `uart1sout` | VERIFIED (name) | mux table `gpio2a5_uart1sout_name` (E-172); `research/kernel/BOARD-CONFIG.md` §5 |
| SoC-side MUX RX | `GPIO2a4` = `uart1sin` | VERIFIED (name) | `gpio2a4_uart1sin_name` (E-172) |
| Driver init | `serial_rk_init` `0xC0417CF8`, `serial_rk_console_setup` `0xC0417D34` | VERIFIED (symbols) | System.map |
| MMIO base | `0x20060000` (16 KiB APB) | PROVISIONAL (family) | public RK29 IO map `RK29_UART1_PHYS` (E-049); ADR 0009 |
| IRQ | 67 | PROVISIONAL (family) | `IRQ_UART1=RK29XX_IRQ(35)` |
| CRU gates | `CLK_GATE_UART1`=64 + `SOFT_RST_UART1` | PROVISIONAL (family) | `cru.h:87-89/197-199` |
| Board pads | physical TX/RX/3.3V/GND pads | VERIFIED (teardown) | E-090..E-095 |
| Adapter power | host USB (VCCIO 3.3 V); only GND/TX/RX to board | VERIFIED symptom / INFERRED cause | E-152 (FT232R brown-out on board 3.3 V) |

Data flow: SoC UART1 → `ttyS1` (RK29 serial driver) → board pads; console prints via `console_setup` (`0xC040ECB0`/`0xC040ED00`), early console `early_console_write` `0xC0443158`.

## 8. UART TX/RX certainty

Certain (board-side):
- Factory console is UART1, `ttyS1`, 115200 8N1, wired to TX/RX/3.3V/GND pads. Three independent sources: cmdline (E-027), kernel mux names (E-172), teardown pads (E-090..E-095).
- SoC polarity fixed by names: TX = `GPIO2a5` (`uart1sout`), RX = `GPIO2a4` (`uart1sin`).
- Adapter cross-connection: adapter RXD ← board TX pad (GPIO2a5); adapter TXD → board RX pad (GPIO2a4); GND common; power from Mac side.

Not certain:
- Physical silkscreen polarity: teardown attests pads but recovered notes do not map which physical pad is GPIO2a5 vs 2a4. Treat labels as device-side names; verify by observing bytes. Silence to date was adapter power (E-152), not misidentified TX/RX.
- GPIO number ↔ physical pin / pinmux register offset not decoded (BOARD-CONFIG §11). Mux names are facts; numeric resolution is not.
- UART1 MMIO base/IRQ/clock on actual RK2906 die remain PROVISIONAL (family-level). Nothing written to `0x20060000` (ADR 0009); `rk2918` feature stays off.

Practical: run at exactly 115200 (no sweep, E-152), cross-connect TX↔RX, power adapter from host, do not treat a missing character as wrong pin until power rail confirmed.

## 9. Still unknown

- Total NAND capacity / `user` size (Q-001).
- Bad-block / OOB handling; ECC beyond "24-bit" (CORROBORATED only).
- Whether `backup` duplicates a kernel (needs live `/proc/mtd` + UART).
- `gpu_mem` / VPU reservation size; overlap at `0x70000000`.
- Free DRAM `0x6C800000..0x6FFFFFFF` unnamed.
- UART1 MMIO base/IRQ/clock on RK2906 (PROVISIONAL).
- Physical pad ↔ GPIO2a4/2a5 mapping on test pads.
- Battery ADC channel (runtime).
- Touch part number (family only).
- VPU registers beyond service name.

## Source index

- `research/rk29-reference/RK2918-MEMORY-MAP.md` — DRAM, ATAG, boot constants
- `docs/hardware/MEMORY-MAP.md` — EBC/VPU/reserved windows, corrections
- `research/factory-firmware/extracted/PARTITION-MAP.md` — parameter block
- `research/EVIDENCE-INDEX.md` — E-002b, E-022–E-030, E-043, E-049, E-090–E-095, E-101, E-112, E-113, E-144, E-146, E-148, E-152, E-172
- `research/kernel/BOARD-CONFIG.md` — mux names, UART1 TX/RX certainty
- `research/kernel/FACTORY-KERNEL-RECOVERY.md` — NAND window, driver version
- `research/device/RK2906-SOFTWARE-RECON.md` — UART1 base family mapping
- `docs/hardware/SOC-REGISTER-MAP.md` — provisional UART register values
- `/tmp/texet-work/recover/System.map` (28,604 symbols), `iomem-resources.tsv`, `iomem-irqs.tsv`, `nand-chip-table.tsv`, `nand-manuf-table.tsv`
- ADR 0009 — prohibition on fabricating RK2918 MMIO addresses
