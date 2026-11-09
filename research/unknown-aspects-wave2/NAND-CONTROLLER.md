# The NAND controller — base, command set and read path

**Question.** `Q-002`'s remaining half: the **real** base address of the RK2906
NAND controller, the **command set** the driver hands it, the **address
layout**, and whether the ECC step can be established. The method is the one
that settled the interrupt controller (`E-240`): read the factory kernel's own
iomap table, then read the driver's own code.

**Answer.**

* The controller's physical base is **`0x10500000`**, size **`0x4000`** (16 KiB),
  virtual base **`0xFEC00000`** — taken from **row 19 of the factory kernel's
  own iomap table** `rk29_io_desc`, with the row encoding confirmed by the
  known UART1 row (§1).
* The **command set is the controller's own**, not raw NAND opcodes: the driver
  keeps the command byte in *its own* structure and hands the controller a
  **flags word** at `NANDC+0x00C` composed *from* that byte (§3).
* The **read path** is: row command → row address → column command → column
  address → data burst, with the address packed into **two 16-bit latches**
  at `+0x130` / `+0x150` (§4).
* The **ECC step is not established** and this note does **not** pretend
  otherwise: the code that performs it is in a **loadable module**
  (`rk29xxnand_ko`) that is **not in the recovered kernel image** and not in
  any capture we hold (§6). The reader therefore exposes the **raw page**.

**Status.**

| fact | label |
|---|---|
| controller physical base `0x10500000`, size `0x4000` | `VERIFIED` (factory kernel's iomap row 19 + resource list) |
| controller virtual base `0xFEC00000` | `VERIFIED` (same row) |
| iomap row encoding `{virtual, physical>>12, size, flags}` | `VERIFIED` (UART1 row anchor) |
| controller register set and command dispatch | `VERIFIED` (Rockchip loader driver, re-verified byte-for-byte) |
| command bytes are controller codes, not NAND opcodes | `VERIFIED` (no translation table exists in any binary) |
| address layout: two 16-bit latches, column `<<1` into the flags base `0x000AED4` | `VERIFIED` (loader address writer) |
| the chip's status word selects the pair, the status register, the column latch and the flags branch | `VERIFIED` (loader dispatch) |
| what the chip's status word *means*, and this board's value | `UNKNOWN` (§5) |
| which command pair the fitted Micron part uses | `UNKNOWN` (§5) |
| raw NAND opcode behind each controller code | `UNKNOWN` (§5) |
| ECC scheme, strength and correction path | `UNKNOWN` (§6) |
| the low-level driver lives in a loadable module | `VERIFIED` (live boot log) |

**Companions.** `research/kernel/LOADER-NAND-RECOVERY.md`,
`research/unknown-aspects/MICRON-NAND-CONTROLLER.md`,
`research/unknown-aspects-wave2/NAND-TIMINGS-RETRY.md`,
`research/rk29-reference/NAND-STORAGE.md`, `research/EVIDENCE-INDEX.md`
(`E-160`, `E-163`…`E-176`, `E-240`).

**Sources.**

| source | how it was obtained |
|---|---|
| `kernel_0.Image` (SHA-256 `8d4c01a8…b74b5c`, VA base `0xC0408000`) | the factory kernel carved from the device's own flash by `tools/kernel-recover/recover_factory_kernel.py` |
| `System.map` (28 604 symbols) | same tool |
| `rk29usbplug.dec.bin`, `FlashBoot.dec.bin` | decrypted Rockchip USB loader / `FlashBoot`, `tools/kernel-recover/recover_loader.py` |
| live boot log | `research/boot/live/factory-boot-20261109.txt` |
| live `/proc/iomem` | `research/device/uart/live/root-shell-20261108-iomem.txt` |

Nothing is executed. Every file offset below is an offset into one of those
blobs, and every virtual address is `VA = file offset + 0xC0408000` for the
kernel and `VA = file offset + 0x60000000` for the loader (the loader's own
pool at file `0x4EDC` holds `0x60020D0C`, which anchors that base).

---

## 1. The base address, from the factory kernel's own iomap table

`E-240` settled the interrupt controller by decoding the factory kernel's
iomap table `rk29_io_desc` — 16-byte rows
`{virtual, physical >> 12, size, flags}`. The same table answers the NAND
question, and the answer is row 19.

`rk29_io_desc` is at VA `0xC0426908` (file `0x1E908`; `System.map` line
`c0426908 t rk29_io_desc`). The table is consumed by `iotable_init`
(file `0x4F48`, VA `0xC040CF48`), which walks it 16 bytes at a time
(`add r5, r5, #0x10` at `0xC040CA08`) and calls `create_mapping` per row.

### 1.1 The row encoding, confirmed by a row we already knew

`create_mapping` reads the row's second word and turns it into the physical
address by shifting it left by 12 — the `>>12` half of the encoding:

```
0xc040bfd0  lsl  r2, r2, #0xc      ; physical = word[1] << 12
0xc040bfcc  lsr  r3, r2, #0x14     ; (for the printk: page number)
```

The anchor is **row 7** (file `0x1E978`): `virtual 0xFED60000`,
`physical>>12 0x20060`, `size 0x1000`, `flags 0x1` ⇒ physical
**`0x20060000`** — which is the board's **UART1**, the console (`E-223`,
`E-181`). The encoding is therefore confirmed by a row that is already
independently known, exactly as `E-240` did for the GIC.

### 1.2 The NAND row

Row 19, file offset **`0x1EA38`**:

```
0xc08e6a38  virtual    0xfec00000
0xc08e6a3c  physical>>12  0x10500        => physical 0x10500000
0xc08e6a40  size       0x4000          (16 KiB)
0xc08e6a44  flags      0x1
```

⇒ **physical base `0x10500000`, size `0x4000`, virtual base `0xFEC00000`** —
`VERIFIED`.

The row is corroborated twice more, from independent evidence:

* the factory kernel's own `struct resource` list (file `0x4DF2B8`):
  `start 0x10500000`, `end 0x10503fff`, `flags 0x200` (`IORESOURCE_MEM`),
  unnamed — `E-160`;
* the **live** `/proc/iomem` read from the running board
  (`root-shell-20261108-iomem.txt`): `10500000-10503fff : rk29xxnand`.

> **A trap worth naming.** The literal `0x10500000` occurs **twice** in
> `kernel_0.Image`: at file `0xED6C` and at file `0x4DF2B8`. The first is
> **not** an address — it is the *EBC* char-device number in `rk29_ebc_init`
> (`str r5, [r4, #8]` before `register_chrdev_region`, `0xC0416C90`). Only
> the second is a physical address. A driver built from the wrong one would
> scribble over the NAND controller with a chrdev major. This is the same
> class of error ADR 0009 exists to prevent.

---

## 2. The register set, as the driver uses it

The command set is **not** in the factory kernel: the low-level NAND driver is
a **loadable module** (§6), so the only complete controller driver available
to us is Rockchip's in the **USB loader** (`rk29usbplug` / `FlashBoot`). Its
base literal is the same window, reached by a different route in a different
binary (file `0x7884` holds `0x10500000`; `0x785C` loads it and branches into
the initialiser at `0x60B0`) — `E-165`.

The register set below is read from that driver; **every offset was
re-verified byte-for-byte in this pass** against the decrypted blob.

| offset | role | evidence (loader file offsets) |
|---:|---|---|
| `+0x000` | **control word**: bits [7:0] a one-hot chip select (`1<<N`); bits [15:8] a separate field preserved across a low-byte write; bit 12 a chip-type flag; bits 5/9/13 hardware status | init writes `0x00` (`0x6138`), `0xFF` (`0x6150`), `0x2000` capability probe (`0x6264`) |
| `+0x004` | **FMWAIT / timing** (`"AccessTime = %d ns , CycleTiming = %d ns FMWAIT @0x%x"`) | `0x20BC` |
| `+0x008` | **issue** — set to `1` when a command is issued | `0x2114` (`str r2, [r3, #8]`) |
| `+0x00C` | **the flags word the driver composes** — bit 0 always set; bit 4 the *phase* bit; bit 13 (`0x2000`); bit 18 (`0x40000`) | read-modify-write at `0x2120` (`ldr r3, [r2, #0xc]`) → `0x21B0` (`str r0, [r2, #0xc]`) |
| `+0x010` | mode-3 parameter register (bit 2 cleared) | `0x30C0` region |
| `+0x020` / `+0x0D0` | **the status pair** — the driver reads `+0x0D0` when the chip type is 2 and `+0x020` otherwise; bit 0 = done, bit 4 = error | `0x36C4` (`ldreq r1, [r1, #0xd0]`) / `0x36C8` (`ldrne r1, [r1, #0x20]`) |
| `+0x130` / `+0x150` | **the address latches** — column and row, one 16-bit word each | `0x6198`/`0x619C` (init), `0x7058`/`0x705C` |
| `+0x160` | **version / retry-counter field** (bits 19:16 when bit 13 is set) | read at `0x6274` |

> **`+0x000` is not the command register.** The command byte is stored in the
> *driver's* structure at `+0x12` (`strb r0, [r1, #0x12]`, `0x2118`), and what
> reaches `NANDC+0x00C` is a flags word the driver composes *from* that byte.
> `0xFF` at `+0x000` is one leg of a **write-then-read-back handshake**, not a
> NAND RESET (`0x6144` reads back expecting `0`, `0x6150` writes `0xFF`,
> `0x6160` reads back expecting `0xFF`) — `E-173`.

---

## 3. The command set

`nand_write_cmd()` (loader file `0x20F0`..`0x21B4`) is the whole dispatcher.
Re-verified in this pass:

```
0x2114  str  r2, [r3, #8]      ; NANDC+0x08 = 1          (issue)
0x2118  strb r0, [r1, #0x12]   ; chip->cmd = the command byte
0x2120  ldr  r3, [r2, #0xc]    ; read the flags word
0x212c  cmp  r1, #2            ; chip->status: flash type 2?
0x2130  beq  0x218c
0x2134  cmp  r1, #3            ; chip->status below 3?
0x2138  blo  0x21ac            ;   -> write the word back untouched
0x2140  bic  r1, r1, #0x40000  ; clear bit 18
0x2148  cmp  r0, #0x10         ; column read (default flash type)
0x2150  biceq r0, r0, #0x10    ;   -> clear the phase bit
0x2158  cmp  r0, #0x18         ; row address (default flash type)
0x2160  orreq r0, r0, #0x10    ;   -> set the phase bit
0x2168  cmp  r0, #0x28         ; erase phase 1
0x2170  biceq r0, r0, #0x10
0x2178  cmp  r0, #0x3c         ; erase phase 2
0x2180  orreq r0, r0, #0x10
0x218c  cmp  r0, #8             ; type-2 path
0x2194  biceq r0, r0, #0x2000  ;   -> clear bit 13
0x2198  orrne r0, r0, #0x2000  ;   -> set bit 13
0x21a4  orr  r0, r0, #1        ; bit 0 always set
0x21b0  str  r0, [r2, #0xc]    ; write the flags word back
0x21c0  orr  r0, r0, #0x40000  ; the erase path sets bit 18 again
```

**Bit 4 of `NANDC+0x00C` is the phase bit**: **set** for `0x18`/`0x3C`,
**cleared** for `0x10`/`0x28`. For `0x00`/`0x08`/`0x0E` it is *not modified*
and so inherits the register's previous value — `UNKNOWN`, and this reader
therefore never relies on it.

**The dispatch has three branches, not two.** The chip's status word picks
between them, and the third one is easy to miss:

| `chip->status` | branch | what happens to the flags word |
|---|---|---|
| `0`, `1` | `blo 0x21ac` | the word is written back **exactly as it was read** — bit 0 **not** set, nothing composed at all |
| `2` | `0x218c` | only **bit 13** is touched (`0x08` clears it, every other command sets it) |
| `>= 3` | `0x213c` | bit 18 is cleared, then the **phase** bit is set/cleared per command, and bit 0 is set |

The **controller command codes** are:

| code | role (as the driver uses it) | access time | phase bit |
|---:|---|---:|---|
| `0x00` | default dispatch entry; not issued as a NAND command | 1028 ns | inherits |
| `0x08` | column address, **flash type 2** | 1056 ns | inherits (sets/clears bit 13) |
| `0x0E` | row address, **flash type 2** | 1070 ns (1076 for type 2) | inherits |
| `0x10` | column address, default flash type | 1056 ns | **cleared** |
| `0x18` | row address, default flash type | 1070 ns (1076 for type 2) | **set** |
| `0x28` | erase phase 1 | 1098 ns | **cleared** |
| `0x3C` | erase phase 2 | 1133 ns | **set** |

(the access times come from the dispatch at `0x273C`..`0x27C0`; `E-166`,
`E-176`)

**The two row commands share one chip-dependent constant.** The access-time
dispatch sends both `0x0E` and `0x18` to the same branch (`0x27B0`), which
reads the chip's status word and picks `0x434` (**1076 ns**) for a chip of
type 2 and `0x42E` (**1070 ns**) otherwise. Every other command has a fixed
constant: `0x404` (1028) for the default entry, `0x420` (1056) for both
column commands, `0x44A` (1098) and `0x46D` (1133) for the two erase
commands. The value the hardware finally sees is scaled by the detected
geometry (`0x2788`…`0x27A0`) — that scaling is `UNKNOWN` without a live
probe, so the reader models the *command's* constant only.

**These are the controller's codes, not raw NAND opcodes.** `0x00` and `0x10`
coincide with standard NAND READ/PROGRAM, but `0x08`, `0x0E`, `0x18`, `0x28`
and `0x3C` do not, and **no translation table exists in any binary we hold**
(`E-167`). The driver never speaks NAND directly; the Rockchip controller
generates the NAND-level sequence itself.

---

## 4. The read path and the address layout

### 4.1 The sequence

Page read, loader file `0x43A0`..`0x4444` — **row command first, then column
command**:

```
0x43b8  cmp  r0, #2            ; the selector this call was given
0x43bc  moveq r0, #0xe        ; type 2: row command 0x0E
0x43c4  mov  r0, #0x18        ; otherwise: row command 0x18
0x43c8  bl   nand_write_cmd
0x43d0  bl   0x348c           ; the address step
0x43e8  bl   0x3e10           ; the controller's cache / burst setup
0x4408  bl   0x3b68           ; the ready wait
0x4418  ldr  r0, [r6]         ; chip->status
0x441c  cmp  r0, #2
0x4420  moveq r0, #8          ; type 2: column command 0x08
0x4424  movne r0, #0x10       ; otherwise: column command 0x10
0x4428  bl   nand_write_cmd
0x4430  bl   0x348c           ; the address step, again
0x4444  bl   0x3e10           ; the cache / burst setup, again
```

Note the asymmetry, which the reader inherits: the **column** command is
chosen by the chip's status word read from the descriptor (`[r6]`), while the
**row** command at `0x43B8` is chosen by the value this function was called
with. The two agree in the loader's own call path, but they are two different
sources, and which of them decides the pair for a given chip is `UNKNOWN`.
The **data** comes out of the copy-out routine at `0x3C9C`, which moves the
controller's buffer into the caller's.

### 4.2 The address layout — two 16-bit latches

The address is **not** written byte-by-byte. It is packed into the two
16-bit latches at `+0x130` and `+0x150` (`E-173`). The address writer is
`FlashBoot` file `0x8540`..`0x85B8` (the complete copy of the driver):

```
0x8554  ldrh r5, [r2]         ; the ROW address, a 16-bit halfword
0x8570  str  r5, [r0, #0x150] ; the row latch
0x8588  ldr  r6, [pc, #0xd3c] ; the flags base: the literal 0x000AED4
0x85a0  and  r0, r5, #0xff    ; the COLUMN address, low 8 bits
0x85ac  orr  r0, r6, r0, lsl #1 ; word = flags base | (column & 0xff) << 1
0x85b0  streq r0, [r1, #0x130] ; column latch  (chip status == 3)
0x85b4  strne r0, [r1, #0x150] ; else the same latch as the row
```

**The "flags" the column is OR'd into is a literal, not a register read.**
`E-173` words it as `flags | ((col & 0xff) << 1)`; the instruction is
`orr r0, r6, r0, lsl #1` with `r6` loaded from the pool at `FlashBoot` file
`0x92CC`, whose value is **`0x000AED4`** — a fixed constant, not the live
flags register. It carries bit 13 (`0x2000`), the same bit the flags word
calls "column", so the constant and the flags word share a bit layout; but
the word the column latch finally holds is `0x000AED4 | (column << 1)`, and
that is what the reader writes.

The row latch is written from a 16-bit load (`ldrh r5, [r2]` at `0x8554`),
optionally OR'd with `0xC0000000` (`0x8568`) when the geometry check at
`0x84F8` passes — a condition the reader does not model.

**⇒ the layout the factory uses is:** the **column** address is the low byte
of the column value **shifted left by one** and OR'd into the flags base; the
**row** address is a **16-bit** value in its own latch. This is *not* the
standard NAND row/column split (where the column is a byte count and the row
is a page number) — the controller re-encodes the address itself, which is
why the raw NAND layout stays `UNKNOWN`.

**Which latch carries what depends on the chip.** For a chip whose status
word is `3` the column goes to `+0x130` and the row to `+0x150`; otherwise
both go to `+0x150`. The init path shows the same dichotomy (`0x6198`/`0x619C`).

> **Where the address layout comes from.** The latches are programmed in
> **`FlashBoot` only**. A complete scan of `rk29usbplug` finds exactly **two**
> stores to them — at `0x6198` and `0x619C` — and both are the *init* that
> zeroes them. `rk29usbplug` is the binary that carries the command dispatch
> and the status-register select; `FlashBoot` is the one that carries the
> address writer. They are the same driver code (the init at `rk29usbplug`
> file `0x60B0` is the same sequence as `FlashBoot`'s at `0xAEC8`), so the
> two facts combine — but each comes from its own binary, and this note says
> which.

### 4.3 Bus width

The board's NAND is a **Micron 4 GB x8 MLC TSOP-48** (`29F32G08CBACA`,
`research/device/TEARDOWN-EVIDENCE.md` §2.2, `VERIFIED`), and the kernel's own
pin names say the data bus is **eight pins** (`flashdata8`…`flashdata15`,
`E-161`). The loader's `+0x000` control word carries a chip-type flag at
bit 12 and the reference tree's `FMCTL` has `FMC_WIDTH_16` at bit 12 — so
bit 12 clear is the 8-bit case, which is the one this board is in.

---

## 5. What is `UNKNOWN`

* **Which command pair the fitted part uses.** The choice is
  `chip->status == 2` (⇒ `0x0E`/`0x08`) versus anything else (⇒ `0x18`/`0x10`),
  and `chip->status` is a *runtime-detected* property of the chip. Nothing
  static in any blob we hold fixes it for the fitted Micron part — `E-168`.
* **What the chip's status word *means*.** It is branched on in three
  different places — `== 2` (type-2 command pair and status register),
  `< 3` (the flags word is left alone) and `== 3` (the column latch) — and
  `FlashBoot`'s copy of the descriptor branches on the same word against
  `3`, `4` and `6` as well. The *rules* are `VERIFIED`; the *taxonomy* the
  word belongs to is not, so the reader models the word as a number and
  derives the behaviour from it rather than naming the classes.
* **Which latch the column reaches on this board.** That follows from the
  status word being `3` or not — `UNKNOWN` for the same reason as above.
* **The raw NAND opcode behind each controller code.** No translation table
  exists in the kernel, the loader or `FlashBoot` — `E-167`.
* **The block/page/column shift the driver uses for *this* chip.** The
  geometry is detected at run time (`chip->status`, and the `0x84F8` helper
  that compares against `pages_per_block * blocks_per_chip`), so the shift
  constants are `UNKNOWN` without a live probe — `E-146`/`E-187` give the
  *result* (4 KB pages, 1 MiB blocks) but not the driver's own encoding.
* **The timing word the driver writes to `+0x004`.** The access-time
  constants are `VERIFIED` (§3), but the value the hardware finally sees is
  scaled by the detected geometry (`0x2788`…`0x27A0`) and is built by the
  timing builder at `0x30C0`; this reader does not write that register.
* **Whether the page data is fetched through the controller's SRAM
  (`buf`/`spare`, per the public tree) or through a per-CS data port.** The
  loader's read path copies out of the controller's buffer (`0x3C9C`), but the
  offsets it uses are the *driver's* buffer layout, not a register map we can
  quote as the controller's.

---

## 6. The ECC step — and the module that owns it

The **ECC step is not established**, and this note does not close it.

The running kernel's own boot log prints:

```
[    4.284240] rk29xxnand_ko: module license '' taints kernel..
[    4.299623] gp_rknand_info = : 0xcba276c0.
[    4.312662] No.1 FLASH INFO:2c 68 4 4a a9.
[    4.317294] ATime: 32 ns AHB: 140 timming: 1061.
[    4.326769] randomizer = 2 , EccBits = 18 pSpec->pReadRetrial = 0.
[    6.139530] FTL INFO:Version = 438,Date = 20130225.
[    6.152640] rknand_buffer.c version: 4.38 20121130!.
```

(`research/boot/live/factory-boot-20261109.txt`)

Two facts follow, and they matter:

1. **The low-level NAND driver is a loadable module** (`rk29xxnand_ko`), not
   part of the kernel image. `kernel_0.Image` contains **none** of
   `EccBits`, `ATime`, `FTL INFO`, `gp_rknand_info` or `rknand_buffer.c` —
   all five are absent from it, and the module banner is absent too. The
   kernel image's own NAND contribution is only the **MTD shim**
   (`rknand_read`/`rknand_write`/`rknand_erase` at `0xC05EBCBC`..,
   `rknand_probe` at `0xC05EBF94`, the 44-entry flash table, and the
   manufacturer table) — thin wrappers over a function-pointer table at
   `device + 0x2C`. That is why the factory kernel could not be used to
   read the command set: **the command set is not in the factory kernel.**
2. The module's own name — `rknand_buffer.c version: 4.38 20121130` — and
   the FTL banner show the driver carries a **flash translation layer** and
   an **ECC** stage of its own.

We searched for that module and **did not find it**: not in the OEM update
image (`teXet_TB-176FL_firmware_v1.0.img`, 162 MB — `rk29xxnand_ko`,
`EccBits`, `gp_rknand_info`, `ATime:`, `FTL INFO` all absent), not in the
device's `misc`/`boot`/`system`/`user` partition dumps, and not in the
recovered kernel image. It is presumably inside the initrd or the `system`
partition's module directory, neither of which we hold in readable form.

**What the ECC numbers say.** The live kernel prints **`EccBits = 18`**
(`E-187`); the Rockchip USB loader's own table says **`ECC Bits: 24`** for
the same part (`research/device/rkflashtool/nand-info.txt`, `E-146`). The
kernel is the code that actually programs the chip, so **18 bits** is the
board's operating point and the loader's 24 is a second driver's opinion.
The *access time* disagrees the same way: kernel **32 ns** vs loader **30 ns**.

**So:** the ECC scheme, its strength (18 vs 24) as a *controller setting*, the
OOB layout, and where the corrected data comes from are all `UNKNOWN` from
the binaries we hold. The public RK29 tree's `rk29_nand.c` describes a
**BCH hardware ECC** (1024 B data / 28 B ECC, OOB bytes 4–31) with a
software fallback (256/3) — but that is the **public tree's** driver, a
*different* driver from the one this board runs (`rk29_nand.c` vs
`rknand_base.c`/`rknand_buffer.c`), on a *different* die. It is `INFERRED`
at best and is **not** what this reader implements.

---

## 7. What this note licenses

* The **base** and the **virtual window** are `VERIFIED` and safe to use as
  the address of the controller — §1.
* The **register offsets, the command codes, the flags-word composition and
  the two-latch address layout** are `VERIFIED` *for the loader's driver*,
  which drives the same controller in the same window from a different binary
  (`E-165`). They are the best available model of this controller and are
  what `crates/platform-rk29/src/nand_read.rs` encodes.
* The **ECC step is explicitly not implemented**: the reader returns the
  **raw page** and says so. Closing it needs the module — §6 — or a live
  probe of the running kernel.
* Per ADR 0009, **no write to an unverified MMIO address happens here**. The
  reader in `nand_read.rs` performs *reads* and the controller's documented
  writes only; the erase and program command codes are **modelled, not
  executed** — the step that issues a command is private to `read_page`, so
  the erase codes are unreachable from outside the module, and no code path
  in this repository issues them.
