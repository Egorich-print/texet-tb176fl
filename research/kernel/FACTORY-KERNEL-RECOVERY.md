# The factory kernel, recovered a second time — and what the second pass adds

**Date:** 2026-11-05 · **Scope:** static analysis only; nothing from the image
was executed.

## 1. Why a second pass

The kernel inside the teXet update package was already carved and
symbol-accurate (`E-070`, `E-071`), the device's own kernel was shown to be
byte-identical to it (`E-144`), and the vendor's waveform codec was recovered
from it (`E-077`). Two things were still missing:

* the **NAND controller** the board actually runs (`Q-002`) was described from
  the *public* RK29 SDK tree, not from this board's firmware, and
* the **NAND driver's own tables** — the list of flash parts it supports and
  the manufacturers it knows — had never been read.

The second pass therefore does two things: it re-derives the kernel by a
**different, self-validating method** (an independent confirmation of the
existing evidence), and it extracts the three artefacts nobody had read.

## 2. What the update package actually contains

| item | file offset | size | note |
|---|---|---|---|
| RKFW header + USB-plug loader | `0x00` | 128 KiB | `rk29usbplug`, `FlashData`, `FlashBoot` |
| parameter block | `0x57640` | 631 B | `KERNEL_IMG=0x60408000`, `WAV_ADDR=0x6be00000` |
| boot image #1 header | `0x63E40` | — | `ANDROID!`, page 16 KiB, `kernel_addr=0x60408000` |
| **kernel Image #1** | `0x67E40` | 5 339 176 B | SHA-256 `8d4c01a8…74b5c` |
| RAM-disk #1 (gzip → cpio) | `0x57FE40` | — | |
| boot image #2 header | `0x623E40` | — | `ANDROID!`, page 16 KiB |
| **kernel Image #2** | `0x627E40` | 5 339 176 B | **byte-identical** to #1 |

The kernel is a **raw ARM Image** — not a zImage — so it holds one contiguous
virtual-address range and a single constant maps addresses to file offsets:

```
file_offset = VA - 0xC03FA01C0        (VA = file_offset + 0xC03FA01C0)
```

That constant is what makes the kernel readable: with it, every symbol in the
28 604-entry kallsyms table points at bytes in the file.

## 3. The method (`tools/kernel-recover/recover_factory_kernel.py`)

Every step is anchored, and the tool refuses to emit anything it cannot
explain:

1. **The virtual base comes from the board, not from a guess.** The parameter
   block says the kernel is loaded at `0x60408000`; with the ARM identity
   offset (`PAGE_OFFSET 0xC0000000`, physical `0x60000000`) that is
   `VA 0xC0408000`.
2. **The kallsyms address array** is found by walking a long non-decreasing
   run of kernel virtual addresses that starts at that base; the **names** are
   parsed with the marker-anchored method (`recover_kernel.py`), because a
   naive linear parse desynchronises on one bad length byte.
3. **The file↔VA constant is fixed by the data itself.** A `__kstrtab_X`
   symbol's address *is* the address of the bytes `X\0`; 64 of those strings
   were located in the file and **all 64 agree** on the same constant.
4. **The text segment confirms the same constant from the other end.** ARM's
   `__error` trap must decode as a branch-to-self at its symbol's address
   (`mov r0,r0; b .` at `0xC0408160` in this kernel).
5. **The candidate is chosen by the banner.** The Linux banner's bytes must
   land exactly where the symbol table says `linux_banner` is
   (`0xC07A8D50`). A candidate whose constant does not explain the banner is
   discarded.
6. **The carve prefers the package's own declaration.** When the `ANDROID!`
   header is present, its kernel size is used, so the artefact is
   byte-identical to the kernel the device keeps in its own flash (`E-144`).

The tool runs in **0.6 s** over the 162 MB package and reproduces the
canonical kernel:

```
kernel_0.Image  file [0x67e40,0x57f668)  5 339 176 B
                sha256 8d4c01a89bd54ce12adfb9ab8b758a2003c077733c73f1178e64c54e52b74b5c
kernel_1.Image  file [0x627e40,0xb3f668)  identical
System.map      28 604 symbols
```

The same bytes the existing `recover_kernel.py` produces from the boot-image
headers — reached by a different route, with the mapping proved rather than
assumed.

## 4. What the kernel says about the NAND (`Q-002`)

### 4.1 The board's own peripheral map

The kernel keeps a `struct resource` list for the board it runs on. Read out
of the Image, it is the board's peripheral map as the *firmware* states it
(`iomem-resources.tsv`, `iomem-irqs.tsv`):

| window | size | name | IRQ |
|---|---|---|---|
| `0x1010C000` | 16 KiB | `lcdc reg` | 45 (`lcdc irq`) |
| `0x10114000` | 16 KiB | **`ebc reg`** | **47 (`ebc irq`)** |
| `0x10120000` | 16 KiB | `gpu_base` | 41 (`gpu_irq`) |
| `0x10180000` | 256 KiB | — | 48, 49, 55, 58 |
| `0x101C0000` | 256 KiB | — | 67, 70–75 |
| `0x10214000` | 16 KiB | — | 32, 36 |
| **`0x10500000`** | **16 KiB** | — | — |

The E-Ink controller's base **and** its IRQ 47 are thus confirmed by the
board's own kernel (they were already known from the `ebc reg` / `ebc irq`
resource names, `E-149`, and from the register work, `E-043`).

The last row is the **NAND controller**: the public RK29 SDK's
`mach/rk29_iomap.h` puts `RK29_NANDC_PHYS` at `0x10500000` with the same
16 KiB window, and the board's own kernel reserves exactly that window
unnamed. The two sources agree; the earlier statement (public tree only) is
now the board's own statement too.

### 4.2 Which NAND driver this is

* The driver announces itself: **`rknand_base.c version: 4.40 20120824`**.
* The running command line names the same family: `mtdparts=rk29xxnand:…`.
* The MTD-level entry points are thin wrappers over a table of function
  pointers (`rknand_read`/`write`/`erase` at `0xC05EBCBC`/`0xC05EBD04`/
  `0xC05EBD60`); the byte offset becomes a page number with `>> 9`, i.e. the
  driver's unit is the **512-byte sector**.
* The chip is matched by **reading its id** and looking it up in a table.

### 4.2a How the NAND is wired (the kernel's own pin names)

The kernel names every pin it drives, and the NAND's names are unambiguous:

| pin | kernel name | meaning |
|---|---|---|
| `GPIO4B0`…`GPIO4B7` | `flashdata8`…`flashdata15` | the **8-bit data bus** |
| `GPIO0D2`…`GPIO0D7` | `flashcsn1`…`flashcsn6` | chip selects 1–6 |
| `GPIO1A0` | `flashcs7_mddrtq` | chip select 7 (shared with the SDRAM's DQS) |
| `GPIO0A5` | `flashdqs` | the data strobe |

Seven chip selects are named — the same number the public driver claims
(`FMCTL` chip-select bits 0–7) — and the data bus is eight bits wide, which is
what the fitted x8 part needs. This is the wiring a storage driver has to
agree with, and it comes from the board's own firmware rather than from a
header file.

### 4.3 The driver's own flash table (`nand-chip-table.tsv`)

Rockchip replaced the generic Linux `nand_ids.c` with a table of its own:
44 entries, each `{ char *label; u32 id; u32 page; u32 capacity_mib;
u32 erase; u32 flags; }`, labelled `NAND <size> <voltage> <bus>-bit`:

* **16 MiB … 2 GiB**, in **1.8 V** and **3.3 V**, **8-bit** and **16-bit**.
* The first 20 entries fix the geometry: **512-byte pages, 16 KiB erase
  blocks**. The remaining 24 leave the geometry to be **detected at runtime**
  (the fields are zero) — they are the large parts.
* The **flags word** carries the bus width in bit `0x2` — `0` for the 8-bit
  entries, `2` for the 16-bit ones, and `285`/`287` in the runtime-detected
  half (which sets the same bit). The **id bytes are the parts' own**: the
  Micron family contributes `0xDA`, `0xA2`, `0xA1`, `0xAA`, `0xAC`, `0xA3`,
  `0xA5` — the MT29F32/64/128/256/512G08 device ids in Micron's own
  part-numbering guide — so the id is a fact about the chip, not an encoding
  of voltage and width.

The manufacturer table (`nand-manuf-table.tsv`) is the standard one, and it
contains **`0x2C` = Micron**:

| id | vendor | id | vendor |
|---|---|---|---|
| `0x98` | Toshiba | `0x20` | ST Micro |
| `0xEC` | Samsung | `0xAD` | Hynix |
| `0x04` | Fujitsu | **`0x2C`** | **Micron** |
| `0x8F` | National | `0x01` | AMD |
| `0x07` | Renesas | `0x00` | Unknown |

The table also carries the device id **`0xDA`** — the id of the Micron part
family the teardown read off the package (`29F32G08CBACA`, `E-096b`) — in the
entry labelled `NAND 256MiB 3,3V 8-bit`, which is one of the
**runtime-detected** ones. The *fitted* chip's live geometry is already
settled by the loader's own report (4 KB pages, 1 MiB blocks, 24-bit ECC — *corrected 2026-11-08 to **18-bit** by the running kernel's own print, `E-187`*,
`E-146`), and the table agrees: a part in that group is detected, not assumed.

### 4.4 What is still open about the NAND

The controller's **command set** — the byte sequences and the register
offsets the driver writes — lives in the part of the driver whose symbols are
not in the kernel's table (the low-level chip driver is reached through the
function-pointer table, and its own symbols are not exported). The *public*
RK29 SDK tree describes that layer (`FMCTL`/`FMWAIT`/`FLCTL`/`BCHCTL`/`BCHST`,
per-chip-select command/address/data ports, BCH ECC), and the window it
operates on is now confirmed for this board, but the *code* of that layer is
still `INFERRED`, not read from this firmware.

## 5. What the kernel says about the waveform (`Q-003`)

The E-Ink driver has two LUT sources — `epd_lut_from_nand_init` and
`epd_lut_from_spi_init` — and the container format is already recovered
(`E-077`, `E-116`, `E-132`): a size field at `+0` (≤ `0x40000`), the
`rkf:v` header at `+8`, the vendor tag `Einks`/`OED` at `+0x1C`, the 256
XOR-obfuscated weights at `+0x6D0` (seed `0xAA55AA55`/`0x55AA55AA`) and the
trailing CRC-32 (polynomial `0x04C10DB7`).

This pass re-derived that container *independently* from the disassembly —
the same magic offsets, the same XOR seeds, the same CRC routine at
`0xC05A0648` — and confirmed it against the Rust parser that already exists
(`crates/platform-rk29/src/waveform.rs`). The **absence** of the container
in the factory package was also re-checked with the kernel's own rule: the
string `Einks` occurs **nowhere** in the 162 MB image, and every `OED` hit is
an unrelated word (`CLOSED`, `COOKIE_ECHOED`, …). So `E-150`'s negative
result stands.

## 6. Artefacts this pass produced

| file | what it is |
|---|---|
| `tools/kernel-recover/recover_factory_kernel.py` | the anchored, signature-driven recovery tool |
| `crates/platform-rk29/src/nand.rs` | the verified NAND facts **as code**: the controller's window, the pin map, and the 44-entry flash table with the manufacturer list (7 tests) |
| `tools/kernel-recover/disasm.py` | (fixed) the literal-pool annotation never matched capstone's hex immediates, so every pool constant printed as a bare number |
| `research/kernel/FACTORY-KERNEL-RECOVERY.md` | this report |

The tool also writes, into its output directory: `kernel_0.Image`,
`kernel_1.Image` (+ SHA-256 sidecars), `System.map`, `kallsyms_facts.json`,
`nand-chip-table.tsv`, `nand-manuf-table.tsv`, `iomem-resources.tsv`,
`iomem-irqs.tsv`. Those tables are *derived from a proprietary blob*, so they
are reproducible artefacts rather than committed blobs; the numbers they
contain are quoted in `research/EVIDENCE-INDEX.md` and
`research/rk29-reference/NAND-STORAGE.md`.
