# NAND storage — TB-176FL

**Date:** 2026-10-31 (MISSION-002 P0.3), extended **2026-11-05** by the
factory-kernel second pass (`E-159`…`E-162`).

## Controller (VERIFIED)

The storage is behind Rockchip's **NAND controller block (NANDC)** of the
RK29xx generation:

* Base `0x10500000`, 16 KiB. **The board's own kernel reserves exactly this
  window** — `0x10500000`–`0x10503FFF`, `IORESOURCE_MEM`, in the kernel's own
  `struct resource` list (`E-160`) — so the address is no longer only a
  public-tree value: the firmware this book runs states it itself. The public
  SDK's `RK29_NANDC_PHYS` (`arch/arm/mach-rk29/include/mach/rk29_iomap.h`,
  see `RK2918-PERIPHERAL-MAP.md` §1) agrees.
* Driver `drivers/mtd/nand/rk29_nand.c` (in-tree, GPL — study only, never
  copy): FMCTL/FMWAIT/FLCTL/BCHCTL/BCHST register set, per-CS command/address/
  data ports, 2 KiB page + spare SRAM, **BCH hardware ECC** (1024 B data /
  28 B ECC, OOB bytes 4–31) or SW ECC 256/3, FMCTL chip-select bits 0–7,
  `NANDC_VER` id register at `+0x160`. **This layer is still `INFERRED`** —
  its code is reached through the driver's function-pointer table and its
  symbols are not in the kernel's table, so it has not been read from *this*
  firmware (see "What is still open").
* Both config documents in the factory image name the **driver family**, not
  a part: `mtdparts=rk29xxnand` (running cmdline) vs `mtd_id=rk28xxnand`
  (RKAF SDK template).

## Which driver this board runs (VERIFIED, 2026-11-05)

Read out of the factory kernel itself (`E-161`):

* The driver announces its own version: **`rknand_base.c version: 4.40
  20120824`**.
* The MTD-level entry points (`rknand_read` `0xC05EBCBC`, `rknand_write`
  `0xC05EBD04`, `rknand_erase` `0xC05EBD60`) are thin wrappers over a table
  of function pointers; a byte offset becomes a page number with `>> 9`, i.e.
  the driver's unit is the **512-byte sector**.
* The chip is matched by **reading its id** and looking it up in Rockchip's
  own table.

### The driver's flash table (`E-161`)

Rockchip replaced the generic Linux `nand_ids.c` with a table of its own:
**44 entries**, each `{char *label; u32 id; u32 page; u32 capacity_mib;
u32 erase; u32 flags;}`, labelled `NAND <size> <voltage> <bus>-bit`:

* capacities **16 MiB … 2 GiB**, in **1.8 V** and **3.3 V**, **8-bit** and
  **16-bit**;
* the first **20** entries *fix* the geometry — **512-byte pages, 16 KiB erase
  blocks**; the remaining **24** leave it to be **detected at runtime** (the
  fields are zero): they are the large parts;
* the **flags word** carries the bus width in bit `0x2`: it is `0` for the
  8-bit entries and `2` for the 16-bit ones (and `285`/`287` in the
  runtime-detected half, which sets the same bit).
* the **id bytes are the parts' own** — the Micron family contributes `0xDA`,
  `0xA2`, `0xA1`, `0xAA`, `0xAC`, `0xA3` and `0xA5` (the MT29F32/64/128/256/512G08
  device ids, per Micron's part-numbering guide), so the id is a fact about
  the chip rather than an encoding of voltage and width.

The **manufacturer table** is the standard one and contains **`0x2C` =
Micron**: Toshiba `0x98`, Samsung `0xEC`, Fujitsu `0x04`, National `0x8F`,
Renesas `0x07`, ST Micro `0x20`, Hynix `0xAD`, Micron `0x2C`, AMD `0x01`,
Unknown `0x00`.

The device id **`0xDA`** — the id of the Micron family the teardown read off
the package (`29F32G08CBACA`, `MT29F32G08ABADBWPR`) — appears in a
*runtime-detected* entry, which agrees with the loader's live report of the
fitted chip (4 KB pages, 1 MiB blocks, 24-bit ECC — *corrected 2026-11-08: the running kernel's own print says `EccBits = 18`, `E-187`*).

The tables are reproduced by
`tools/kernel-recover/recover_factory_kernel.py` (it writes
`nand-chip-table.tsv` and `nand-manuf-table.tsv`).

### The pins (VERIFIED, 2026-11-05)

The kernel's own pin names say how the NAND is wired, which the public tree
only approximates:

| pin | kernel name | meaning |
|---|---|---|
| `GPIO4B0`…`GPIO4B7` | `flashdata8`…`flashdata15` | the **8-bit data bus** |
| `GPIO0D2`…`GPIO0D7` | `flashcsn1`…`flashcsn6` | chip selects 1–6 |
| `GPIO1A0` | `flashcs7_mddrtq` | chip select 7 (shared with the SDRAM's DQS) |
| `GPIO0A5` | `flashdqs` | the data strobe |

Seven chip selects are named — the same number the public driver claims
(`FMCTL` chip-select bits 0–7) — and the data bus is eight bits wide, which
is what the fitted x8 part needs.

## Physical part

* **Micron 32 Gbit (4 GB) x8 MLC NAND in 48-pin TSOP-I — `VERIFIED` (2026-11-03).**
  The teardown photo of the package top reads `29F32G08CBACA` (package code `WP`
  printed separately). Decoded against Micron's own part-numbering guide this is
  the `32G` / `08` / `C`(MLC) family, i.e. the published part line
  `MT29F32G08CBADBWPR` — *"32 Gb, x8, MLC, 48-pin TSOP"*. Source and method:
  `research/device/TEARDOWN-EVIDENCE.md` §2.2.
* ~~**Hynix-family evidence (strong, INFERRED)**~~ — **RETRACTED 2026-11-03.**
  The decrypted factory bootloader (`FlashBoot`, RC4-off) does contain
  Hynix-specific read-retry strings (`Hynix row=0x%x offset = %d , try count =
  %d ,status=%x`), and the public tree's `rk29_nand.c` has no vendor retry tables
  (grep-verified absence), so the earlier reading was "a factory addition matched
  to the fitted flash". The teardown shows the fitted flash is **Micron**, so those
  strings are **generic Rockchip SDK loader code** shipped for all vendors — they
  are evidence about the *loader*, not about the *board*.
* **Live geometry — `VERIFIED` (2026-11-04), not `UNKNOWN`.** The loader's own
  report (`rkflashtool n`) gives: Flash ID `2c 68 04 4a a9` (Micron),
  **4096 MB**, **page size 4 KB, block size 1024 KB, 24-bit ECC** (*corrected 2026-11-08 to **18-bit** by the running kernel, `E-187`*), access time
  30 (`E-146`). The partition layout in force is `E-147`.

## The command set (VERIFIED at the controller level, 2026-11-05)

The controller's code is not reachable from the factory *kernel* — that layer
sits behind the driver's function-pointer table and its symbols are not
exported. It **is** reachable from the **Rockchip USB loader**, which must
initialise the NAND itself before it can boot Linux. The loader lives in the
RKFW package's BOOT section, RC4-encrypted; `tools/kernel-recover/recover_loader.py`
decrypts it, validates the result and reads the driver
(`E-163`, `E-164`, `research/kernel/LOADER-NAND-RECOVERY.md`).

The driver holds the controller base as the literal **`0x10500000`** — the
same window the kernel's own resource list declares (`E-165`), now confirmed
by two independent binaries.

### The registers the driver uses

| offset | meaning |
|---|---|
| `+0x000` | the **command byte** (bits 0-7); bits 8-15 are flags |
| `+0x004` | the **FMWAIT / timing** register (`AccessTime = %d ns , CycleTiming = %d ns FMWAIT @0x%x`) |
| `+0x008` | set to `1` to issue the command |
| `+0x00C` | the **status/flags** word: bit 0, **bit 4 = the phase bit**, `0x2000`, `0x40000` |
| `+0x150` | written once during setup |

### The commands

| byte | access time | what the driver does with it |
|---|---|---|
| `0x00` | 1028 ns | the default branch of the dispatch |
| `0x08` | 1056 ns | column-address command (flash type 2) |
| `0x0E` | 1070 ns (1076 for type 2) | row-address command (flash type 2) |
| `0x10` | 1056 ns | column-address command |
| `0x18` | 1070 ns (1076 for type 2) | row-address command |
| `0x28` | 1098 ns | erase |
| `0x3C` | 1133 ns | the second erase-phase command |

Bit 4 of `NANDC+0x0C` is **set** for `0x18`/`0x3C` and **cleared** for
`0x10`/`0x28`: it is the phase bit that tells the controller which way the
transaction runs. The page-read path issues the pair **row command → column
command**.

**Correction (2026-11-05, later).** The command bytes are kept in the
**driver's own structure** (`strb r0, [r1, #0x12]`), and they **never reach a
controller register**: what the controller is handed is the *flags word* at
`+0x00C`, which the driver composes *from* the command byte. The address is
not four bytes either — it is packed into two 16-bit latches at `+0x130` and
`+0x150`. The `0xFF` written during init is one leg of a **write-then-read-back
handshake**, not a RESET command. See `E-173` and
`research/kernel/LOADER-NAND-RECOVERY.md` §4.

The table is *derived*, not assumed: the tool runs the dispatch function (a
small ARM interpreter that refuses to guess) for every command byte and
compares the result with the table above (`E-166`).

### What this does **not** say

* These are the **controller's** codes, **not raw NAND opcodes**. `0x00`,
  `0x10` and `0xFF` coincide with the standard NAND READ / PROGRAM / RESET;
  `0x08`, `0x0E`, `0x18`, `0x28` and `0x3C` do not. The driver talks to the
  Rockchip NAND controller, which generates the NAND-level sequences itself, and
  no translation table exists in either binary (`E-167`). The **raw** NAND
  command set therefore stays `INFERRED`.
* The **field split** of `NANDC+0x00` is now settled (`E-173`): bits [7:0] are
  a one-hot **chip-select** mask (`1<<N`), bits [15:8] a separate field, bit 12
  a chip-type flag, bits 5/9/13 hardware status. What the hardware *does*
  with each field is still the hardware's business.
* `chip->status == 2` selects the `{0x08, 0x0E}` pair and anything else the
  `{0x10, 0x18}` pair. That is a property of the *detected chip*, so which pair
  the fitted Micron part uses is **not** established statically (`E-168`).
* The **Micron read-retry** path is now read (`E-176`). The vendor branch is
  chosen by the **manufacturer id** against a 9-byte table at file `0xD948`
  (`EC 98 AD C1 2C 07 20 89 45`) — index 4 is `0x2C`, Micron. The Micron
  routine (file `0x5868`) writes into the driver's **command mailbox**: opcode
  **`0xEF`** and column **`0x89`** — *structure* offsets +8 and +4, not the
  controller — then reads the page, up to **8 attempts**. The retry table
  itself is **generated at run time** (128 bytes built at `0x53AC`–`0x53E8`
  into `gNandInfo-0x80`: `00 01 02 03 04 05 08 09 0C 0D 10 11 …`), so there
  is no file-backed Micron table; the only file-backed ones are Hynix
  (`0xDA64`) and Samsung (`0xDA80`).
* **Whether this board takes the Micron-specific path at all** is an
  inference, not a fact: the loader's Micron parameter builder additionally
  gates on **device id ∈ {0x64, 0x84, 0x88}**, and the device id the loader's
  live probe reported here is **`0x68`** — which is in no static table
  (`E-176`).

## What is still open

* The **raw** NAND command set (the bytes that actually reach the NAND chip)
  — `INFERRED`; only the controller-level codes are read (`E-167`).
* Which of the two command pairs the **fitted Micron part** uses, and the
  vendor-specific read-retry sequence (`E-168`).
* The **live** probe output (the driver's own printk of the detected chip id,
  page size, OOB and block count) still needs the running device.

## How to close it (hardware day)

1. Attach a 3.3 V USB-TTL adapter to the board's `TX`/`RX`/`GND` test pads
   (`E-091`) and read `/proc/mtd` + `dmesg` — the driver prints the detected chip
   id, page size, OOB and block count at probe.
2. Or read `NANDC_VER` at `0x10500160` from a bare-metal probe.

3. The loader's own report of the flash parameters it programmed —
   `No.%d FLASH INFO:%x %x %x %x %x %x` — names them and would settle which
   command pair the fitted Micron part uses.

Until then every layout statement beyond the ten `PARMw` partitions and the
loader-reported geometry stays `UNKNOWN`; the *controller-level* command set is
known (`E-166`), the raw NAND opcodes are not (`E-167`).
