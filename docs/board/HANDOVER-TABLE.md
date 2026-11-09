# The TB-176FL handover table

**What this is.** The board's **handover contract** — its memory map, its MMIO
regions and its interrupt controller — expressed in **Vivanta's shape** and
carrying, for every entry, the **evidence ID** it was measured from and that
ID's confidence label.

It is phase 1 of ADR 0013 (*"The firmware starts from Vivanta's base"*, see
`docs/adr/0013-vivanta-as-the-base.md`):

> The board's **handover contract** is expressed in Vivanta's shape: the memory
> map, the MMIO regions and the interrupt controller of this board, each entry
> citing the evidence ID it was measured from. That table is the source of
> truth for both repositories: Vivanta's `platform-*` crates consume it, and
> this repository keeps the measurements behind it.

**Where the form comes from.** Vivanta, `vivanta-boot/boot-info/src/lib.rs`
(with `mmap.rs`, `mmio.rs`, `interrupts.rs` beside it), at revision
**`9fa670329793de30ca066f842c542971cbe232fe`** — *"feat(boot): the portable
base is a supported ARMv7-A build target (ADR-036)"*. The types are
`BootInfo`, `MemoryMap`, `MemoryRegion`, `MemoryRegionKind`, `MmioRegion`,
`MmioKind` and `InterruptControllerInfo`; every field name and every enum
variant below is Vivanta's own.

**Where the table lives in code.** `crates/platform-rk29/src/handover.rs` —
`MEMORY_REGIONS`, `MEMORY_MAP`, `MMIO_REGIONS`, `HANDOVER`. The tests are
`crates/platform-rk29/tests/handover.rs`.

**How to read the labels.** They are the labels of
`research/EVIDENCE-INDEX.md`:

| Label | Meaning |
|---|---|
| `VERIFIED` | measured on the device, or read out of the board's own binaries |
| `CORROBORATED` | two independent sources agree |
| `INFERRED` | follows from a measurement, but was not itself measured |
| `UNKNOWN` | not established; the table says so rather than guessing |
| `BLOCKED_HARDWARE` | can only be settled with the hardware in hand |

**Every address below is physical.** The RK29 SDK has no device tree
(`E-144`; the magic `0xD00DFEED` occurs zero times in the 162 MB package), so
the board's wiring is compiled into the factory kernel and the running
kernel's own `/proc/iomem` is the board's statement of where its windows are.
The SDK's *virtual* aliases (`0xFED08000` for the GRF, `0xFEA12E00` for the
GIC distributor) are **not** in this table — they are aliases, not addresses,
and they come from the RK2918 tree, which `E-002b` has already downgraded to
*"RK2918-flavoured evidence"* for a board that is really an RK2906.

---

## 1. The memory map

Eight regions, in ascending address order. The map **nests and overlaps**,
the way the board's own `/proc/iomem` does: the kernel's text and data sit
inside System RAM, and the image *file* spans both of them.

| # | Region | Start | End | Size | Kind | Evidence | Confidence |
|---|---|---|---|---|---|---|---|
| 1 | System RAM | `0x60000000` | `0x6BDFFFFF` | 190 MiB (`0x0BE00000`) | `Usable` | `E-181`, `E-182`, `E-029d`, `E-029e` | `VERIFIED` |
| 2 | kernel image | `0x60408000` | `0x6091F827` | 5 339 176 (`0x517828`) | `KernelImage` | `E-023`, `E-144`, `E-228` | `VERIFIED` |
| 3 | kernel text | `0x60430000` | `0x608BDFFF` | 4 775 936 (`0x48E000`) | `KernelImage` | `E-181` | `VERIFIED` |
| 4 | kernel data | `0x608E2000` | `0x611F7643` | 9 524 804 (`0x915644`) | `KernelImage` | `E-181` | `VERIFIED` |
| 5 | `ebc buf` | `0x6BE00000` | `0x6BEFFFFF` | 1 MiB (`0x100000`) | `Reserved` | `E-181`, `E-024`, `E-210`, `E-213` | `VERIFIED` |
| 6 | `win1 buf` | `0x6BF00000` | `0x6C7FFFFF` | 9 MiB (`0x900000`) | `Framebuffer` | `E-181`, `E-029d` | `VERIFIED` |
| 7 | *unclaimed* | `0x6C800000` | `0x6FFFFFFF` | 56 MiB (`0x3800000`) | `Reserved` | `E-029d`, `E-029e` | **`UNKNOWN`** |
| 8 | `gpu_mem` | `0x70000000` | — | **0** (zero-length resource) | `DeviceMemory` | `E-181` | `VERIFIED` |

Notes:

* **The top of the kernel's RAM is the loader's `wav_addr`.**
  `0x60000000 + 190 MiB = 0x6BE00000` — the address the bootloader prints
  (`wav_addr = 6be00000`, `E-178`) and the address it stages the waveform
  container into (`E-213`: two 256 KiB reads, at `wav_addr` and
  `wav_addr + 0x40000`). The kernel's E-Ink driver then reads the container
  out of that very window (`E-210`, `E-211`).
* **190 MiB is what the kernel may use; 256 MiB is what the part carries.**
  The DDR part is a 2 Gbit DDR3 (`E-092`; the loader's own banner says
  `size=256MB`, `E-205`), so the chip spans `0x60000000..0x6FFFFFFF`.
* **The kernel image overlaps the text and the data.** The image *file* is
  `0x517828` bytes long; the running kernel's *data* region also covers the
  BSS the kernel zeroes at start-up, so it runs past the file's end. All
  three are reserved, so a consumer that subtracts every non-usable region
  from System RAM ends up with exactly two free ranges: `0x60000000..0x60408000`
  (below the handover address — the ATAG block at `0x60000800` and the
  factory kernel's own tags live there, `E-022`, `E-070`) and
  `0x611F7644..0x6BE00000`.
* **The image size is the factory kernel's.** Our own image is linked at the
  same handover address (`firmware/kernel/linker/board.ld`, `ORIGIN =
  0x60408000`) and has its own size — a build product, not a board fact.
* **`gpu_mem` is a zero-length resource** and the table says so, rather than
  rounding it up to a page.
* **The 56 MiB is the one entry that is not a measurement** — see §5.

---

## 2. The MMIO regions

Twenty windows, in ascending address order. The `IRQ` column is **not** part
of Vivanta's `MmioRegion` shape; it is the board's own interrupt number from
the live IRQ table (`E-181`), kept here because it is the other half of what
a driver needs.

| # | Window | Base | End | Size | Kind | IRQ | Evidence | Confidence |
|---|---|---|---|---|---|---|---|---|
| 1 | `hx280enc` | `0x10104000` | `0x1010417F` | 384 B (`0x180`) | `Device` | — | `E-181` | `VERIFIED` |
| 2 | `vdpu_io` | `0x10104200` | `0x10104393` | 404 B (`0x194`) | `Device` | — | `E-181` | `VERIFIED` |
| 3 | `lcdc reg` | `0x1010C000` | `0x1010FFFF` | 4 KiB (`0x1000`) | `Device` | 45 (`rk29-fb`) | `E-181` | `VERIFIED` |
| 4 | `ebc reg` | `0x10114000` | `0x10117FFF` | 16 KiB (`0x4000`) | `Device` | **47** | `E-181`, `E-174` | `VERIFIED` |
| 5 | `gpu_base` | `0x10120000` | `0x10123FFF` | 16 KiB (`0x4000`) | `Device` | — | `E-181`, `E-002b` | `VERIFIED` |
| 6 | `usb20_otg` | `0x10180000` | `0x101BFFFF` | 256 KiB (`0x40000`) | `Device` | 48 (`dwc_otg`) | `E-181` | `VERIFIED` |
| 7 | `usb20_host` | `0x101C0000` | `0x101FFFFF` | 256 KiB (`0x40000`) | `Device` | 49 (`host20_hcd`) | `E-181` | `VERIFIED` |
| 8 | `rk29_sdmmc.0` | `0x10214000` | `0x10217FFF` | 16 KiB (`0x4000`) | `Device` | — | `E-181` | `VERIFIED` |
| 9 | `rk29xxnand` | `0x10500000` | `0x10503FFF` | 16 KiB (`0x4000`) | `Device` | 59 (`nandc`), 60 (`flash`) | `E-181`, `E-173` | `VERIFIED` |
| 10 | **GRF** | `0x20008000` | `0x2000BFFF` | 16 KiB (`0x4000`) | `Device` | — | `E-223` (base); RK2918 tree (size) | `CORROBORATED` / size `INFERRED` |
| 11 | `rk29-pl330.0` | `0x20018000` | `0x2001BFFF` | 16 KiB (`0x4000`) | `Device` | 32–40 (both controllers) | `E-181` | `VERIFIED` |
| 12 | `rk29_i2c.0` | `0x2002C000` | `0x2002CFFF` | 4 KiB (`0x1000`) | `Device` | 72 | `E-181` | `VERIFIED` |
| 13 | `rk29_i2c.1` | `0x20054000` | `0x20054FFF` | 4 KiB (`0x1000`) | `Device` | 73 | `E-181` | `VERIFIED` |
| 14 | `rk29_i2c.2` | `0x20058000` | `0x20058FFF` | 4 KiB (`0x1000`) | `Device` | 74 | `E-181` | `VERIFIED` |
| 15 | `rk29_i2c.3` | `0x2005C000` | `0x2005CFFF` | 4 KiB (`0x1000`) | `Device` | 75 | `E-181` | `VERIFIED` |
| 16 | `rk29_serial.1` | `0x20060000` | `0x20060FFF` | 4 KiB (`0x1000`) | `Device` | **67** | `E-181`, `E-027`, `E-223` | `VERIFIED` |
| 17 | `rk29-adc` | `0x2006C000` | `0x2006FFFF` | 16 KiB (`0x4000`) | `Device` | 58 | `E-181` | `VERIFIED` |
| 18 | `rk29xx_spim.0` | `0x20070000` | `0x20073FFF` | 16 KiB (`0x4000`) | `Device` | — | `E-181` | `VERIFIED` |
| 19 | `rk29xx_spim.1` | `0x20074000` | `0x20077FFF` | 16 KiB (`0x4000`) | `Device` | — | `E-181` | `VERIFIED` |
| 20 | `rk29-pl330.1` | `0x20078000` | `0x2007BFFF` | 16 KiB (`0x4000`) | `Device` | 32–40 (both controllers) | `E-181` | `VERIFIED` |

Notes:

* **The whole table is the board's own statement.** Every window comes from
  the live `/proc/iomem` (`E-181`, raw capture
  `research/device/uart/live/root-shell-20261108-iomem.txt`), which is what
  closed `Q-002`: the peripheral bases are no longer inferences from an SDK
  tree.
* **The GRF is the one entry that is not from `/proc/iomem`.** The GRF is not
  a device resource on this board, so the live map does not list it. Its base
  is measured differently: the loader's own console writer computes the UART
  address as `GRF (0x20008000) + 0x58000` (`E-223`) — that is where the base
  comes from. Its **16 KiB extent** comes from the public RK2918 tree alone
  (`research/rk29-reference/RK2918-PERIPHERAL-MAP.md:116`,
  `RK29_GRF_PHYS / SIZE = 0x20008000 / SZ_16K`) and is therefore `INFERRED`.
  The crate's `board::GRF_BASE` (`0xFED08000`) is the SDK's **virtual** alias
  — the address the factory *kernel* uses — and is deliberately **not** in
  this table.
* **The EBC window is the one the factory driver programs**: the same
  16 KiB at `0x10114000` as `regs::EBC_BASE` / `regs::EBC_SIZE`, with
  interrupt 47 (`regs::EBC_IRQ`).
* **A note on the summary table in `research/device/LIVE-CONSOLE-FACTS.md` §2**:
  its *summary* rows give "LCDC / fb 16 KiB" and "USB OTG / host 128 KiB",
  while the **verbatim capture** the same section quotes gives
  `1010c000-1010ffff` (**4 KiB**) and `10180000-101bffff` (**256 KiB**). This
  table follows the verbatim capture.

---

## 3. The interrupt controller

**`HANDOVER.interrupt_controller` is `None`, and that is a fact, not a
gap.**

What *is* known:

* The board plainly **has** an interrupt controller. The live IRQ table
  names most peripherals' interrupts (`E-181`: the EBC on 47, the framebuffer
  on 45, the console UART on 67, the I²C controllers on 72–75, the NAND
  controller on 59, the ADC on 58, the GPIO interrupts on 100/102/103/170/230/299),
  and the boot log prints `NR_IRQS:388` (`E-178`). The windows it does not
  name are listed in §5.
* The tree says it is a **GIC** — the RK2918 tree has a GIC CPU interface at
  `0x1012C000` and a **distributor** at `0x1012E000` (8 KiB), with the
  virtual alias `0xFEA12E00`
  (`research/rk29-reference/RK2918-PERIPHERAL-MAP.md:83-84`).

What is **not** known, and must not be filled in:

* **No measurement on this board ever produced the GIC's distributor base.**
  There is no evidence ID for it.
* ADR 0009 (*"refuse to fabricate RK2918 MMIO addresses"*) forbids writing an
  MMIO register whose base is not confirmed against the physical device, and
  the tree's `0x1012E000` is RK2918-flavoured evidence for a board that is
  really an RK2906 (`E-002b`).

So the field stays `None`, and `InterruptControllerInfo` is carried in the
type only because the contract has the field. **What would settle it:** read
the distributor's registers on the board — the GIC's own identification
register answers with the implementer and version — and then measure the
window that answers. Until then: `UNKNOWN` / `BLOCKED_HARDWARE`.

---

## 4. The CPU count and the device tree

| Field | Value | Evidence | Confidence |
|---|---|---|---|
| `cpu_count` | **1** | `E-183` (the live `/proc/cpuinfo`), corroborated by `research/device/RK2906-SOFTWARE-RECON.md` §1.2 | `VERIFIED` |
| `dtb` | **`None`** | `E-144`; the RK29 SDK has no device tree — the magic `0xD00DFEED` occurs zero times in the 162 MB package (`research/EVIDENCE-INDEX.md` §4f, `research/kernel/BOARD-CONFIG.md`) | `VERIFIED` |

* **The CPU count is the device's own.** The live `/proc/cpuinfo` carries a
  **single** `Processor` block
  (`research/device/uart/live/root-shell-20261108-batch2.txt:38-45`), and the
  SoC is a single-core Cortex-A8 r3p2 (`E-183`, `E-002b`).
* **There is no device tree, so there is no DTB address.** The RK29 SDK has
  none at all — every I²C client, every GPIO and every power rail is a static
  structure compiled into the factory kernel, which is what
  `crates/platform-rk29/src/board.rs` reads out.

---

## 5. Facts that are **not** tied to an evidence ID

Listed on purpose. Each is a place where the table says "unknown" instead of
inventing a number.

| # | What is not established | Where it shows up | Label |
|---|---|---|---|
| 1 | **What reserves the 56 MiB** at `0x6C800000..0x6FFFFFFF`. The live kernel names no resource there; nothing in the tree says what holds it. The *arithmetic* is tied to `E-029d`/`E-029e`, but the *cause* has no ID. | memory map, row 7 | `UNKNOWN` |
| 2 | **The GIC's distributor base, size and `compatible` string.** No measurement on this board; the tree's `0x1012E000` is RK2918-flavoured and unusable. | `interrupt_controller: None` | `UNKNOWN` / `BLOCKED_HARDWARE` |
| 3 | **The GIC's redistributor addresses** — the same gap; the RK29 GIC of the tree has no redistributor, but the board's own was never read. | `interrupt_controller: None` | `UNKNOWN` |
| 4 | **The GRF window's 16 KiB extent.** The base is measured (`E-223`); the size comes from the public RK2918 tree alone and has **no evidence ID**. | MMIO row 10 | `INFERRED` |
| 5 | **The interrupt numbers of the windows the live IRQ table does not name** — `hx280enc`, `vdpu_io`, `gpu_base`, `rk29_sdmmc.0`, the two SPI masters, the GRF. The IRQ column is empty for them rather than guessed. | MMIO table, `IRQ` column | `UNKNOWN` |
| 6 | **What `gpu_mem`'s zero length means.** The zero-length resource is measured (`E-181`), but whether it is a truncated declaration or a deliberate zero is not documented anywhere. | memory map, row 8 | `UNKNOWN` |
| 7 | **The `MemoryRegionKind` assignments themselves** (`Framebuffer` for `win1 buf`, `Reserved` for `ebc buf`, `Reserved` for the 56 MiB). The *windows* are measured; mapping them onto Vivanta's enum is this table's own judgement, and it is deliberately conservative: only the region that is measured as free RAM is `Usable`. | §1 | judgement, not a measurement |
| 8 | **The single-core claim in the tree.** It has no evidence ID of its own — `research/device/RK2906-SOFTWARE-RECON.md` §1.2 cites the Rockchip product list. The *count* does not depend on it: the live `/proc/cpuinfo` settles it (`E-183`). | §4 | `CORROBORATED` |

---

## 6. What this table deliberately does **not** contain

* **Any virtual address.** Only physical ones (see the header).
* **Any GIC address** (§3).
* **Any MMIO window the board does not name.** The tree knows many more
  (`CRU`, `PMU`, `RTC`, `EFUSE`, `TZPC`, `GPIO0`, `SDMAC0`, `DMAC0`, …), but
  none of them was measured on this board, and ADR 0009 forbids taking an
  RK2918 address for an RK2906.
* **Anything the factory kernel reserves in the SoC's internal SRAM** at
  `0xFEF03000` (`E-178`) — it is not in the board's `/proc/iomem` map.

---

## 7. Provenance of the table itself

| What | Where |
|---|---|
| The board's own peripheral map, IRQ table, RAM windows | `research/EVIDENCE-INDEX.md` — `E-181`, `E-182`; raw capture `research/device/uart/live/root-shell-20261108-iomem.txt`; written up in `research/device/LIVE-CONSOLE-FACTS.md` §2 |
| The RAM extent and the 56 MiB | `research/boot/BOARD-RAM-EXTENT.md`; `E-029d`, `E-029e` |
| The handover address and the image size | `E-023` (the parameter block's `KERNEL_IMG`), `E-144`, `E-228` (the `ANDROID!` header) |
| The EBC window, its IRQ and its size | `E-174`, `crates/platform-rk29/src/regs.rs` |
| The console UART | `E-027`, `E-181`, `E-223` |
| The CPU | `E-183`; `research/device/RK2906-SOFTWARE-RECON.md` §1.2 |
| The GRF | `E-223`; `research/rk29-reference/RK2918-PERIPHERAL-MAP.md:116` |
| The form | Vivanta `vivanta-boot/boot-info/` @ `9fa670329793de30ca066f842c542971cbe232fe` |
| The decision | `docs/adr/0013-vivanta-as-the-base.md` (phase 1) |
