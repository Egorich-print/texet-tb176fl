# The loader, decrypted — and the NAND command set (2026-11-05)

**Question.** `Q-002`: the NAND controller's *command set* — the byte sequences
the driver writes and the register offsets it uses. The factory **kernel**
could not answer it: that layer is reached through the driver's
function-pointer table, its symbols are not exported, and no absolute NANDC
register constants appear in the kernel Image (`E-160`, `E-161`).

**Answer.** The **Rockchip USB loader** must initialise the NAND itself before
it can boot Linux, so the loader carries the flash driver. The loader lives in
the RKFW package's BOOT section, RC4-encrypted. This pass decrypts it, reads
the driver, and recovers the command set — the byte values the driver writes
into the controller and the access-time constant it pairs with each.

**Status: the command set is now read.** What remains open is the *naming* of
those bytes and the vendor-specific Micron read-retry sequence (see §6).

---

## 1. Why the loader, and how it is encrypted

The RKFW container's BOOT section (`0x66`, size `0x2ADDA`) holds four loader
payloads, contiguous:

| entry | BOOT-relative | image offset | size | what it is |
|---|---|---|---|---|
| `RK29XX_DDR_USB_V2.0` | `0x014A` | `0x000001B0` | 3 840 B | DDR initialiser |
| `rk29usbplug` | `0x104A` | `0x000010B0` | 56 204 B | **USB loader + flash chip driver** |
| `FlashData` | `0xEBD6` | `0x0000EC3C` | 4 096 B | DDR initialiser for the flash-boot path |
| `FlashBoot` | `0xFBD6` | `0x0000FC3C` | 111 104 B | bootloader + FTL |

The blobs are RC4-encrypted with Rockchip's constant key
(`rkdeveloptool`, `crc.cpp`, `P_RC4`):

```
{124, 78, 3, 4, 85, 5, 9, 7, 45, 44, 123, 56, 23, 13, 23, 17}
```

### 1.1 The variant is not the same for every entry — and how to tell

The key is the easy half; the *variant* is the trap. Two variants exist:

* **whole-blob** — one key schedule for the entire blob;
* **per-512-byte-sector** — the key schedule is re-run for every 512-byte
  sector.

`E-073` recorded "whole-blob for the 471 entry, per-512 for the loader
entries". **That is only half right**, and the reason it is easy to get wrong
is that the obvious quality check lies:

* a *whole-blob* decryption of a per-sector blob yields **no** recognisable
  strings at all — but the *printable byte ratio* looks healthy (≈ 0.38),
  because random bytes are ~37 % printable;
* a *per-sector* decryption of a whole-blob blob still decrypts the **first
  sector correctly** — so "the first 512 bytes look right" is not proof
  either.

The only reliable test is the **number of recognisable Rockchip SDK strings**
(anchors), which is what `tools/kernel-recover/recover_loader.py` uses, and it
refuses to continue if the anchors do not all appear.

Measured, per entry:

| entry | whole-blob | per-512 | verdict |
|---|---|---|---|
| `RK29XX_DDR_USB_V2.0` | **5/5 anchors**, 28 strings | 0/5 | whole-blob |
| `rk29usbplug` | **8/8 anchors**, 141 strings | 0/8 | **whole-blob** |
| `FlashData` | 0/1 | **1/1 anchors**, 29 strings | per-512 |
| `FlashBoot` | 0/11 | **11/11 anchors**, 255 strings | per-512 |

So **`rk29usbplug` is whole-blob**, not per-512 — the previous note was wrong
about it.

### 1.2 The decrypted artefacts

| blob | SHA-256 |
|---|---|
| `RK29XX_DDR_USB_V2.0.dec.bin` | `da2a4aa38eb909ed2d31d8d372d3528350dc9ebad1e662c35d388689d32b09af` |
| `rk29usbplug.dec.bin` | `4eb4e884ca4d9aceaa25fdf77a169e96d6887444d3c5793eff4d63cdc84884ce` |
| `FlashData.dec.bin` | `ecb0232ab6a5eacde69e2c12ecede0882f046245774574136207ade80f0d0c37` |
| `FlashBoot.dec.bin` | `02efef9d2a348eb55156013b9a8fb75fe1b9257162ab54feec785638b82264c1` |

The tool takes **0.24 s** over the 162 MB package and writes the blobs, a
string table per blob and `loader-facts.json`.

---

## 2. What `rk29usbplug` actually is

The USB loader is **Rockchip's flash chip driver** — the per-vendor layer that
the kernel's driver could not be shown to reach. Its own strings give it away:

```
Micron row=%lx,count %ld,status=%d
Samsung row=%lx,count %ld,status=%d
Toshiba row=%lx,count %ld,status=%d
Hynix row=0x%x offset = %d , try count = %d ,status=%x
HynixGetSlcPara:0x%02x 0x%02x 0x%02x 0x%02x 0x%02x
HynixEnhancedSlcPara:0x%02x 0x%02x 0x%02x 0x%02x 0x%02x
hynix Read retry parameter error
hynix Read OPT set = %d
randomizer = %x pSpec->pReadRetrial = %x eccbit=%d
FlashLsbPage:%d,%d,%d,%d,%d,%d,%d,%d,%d,%d
BlockRaw :   PageRaw :   SecPerPage :   SecPerBlock :
dualPlaneAddrMap:%d   phySecs[0]:0x%x   Die2PageAddr:0x%x
AccessTime = %d ns , CycleTiming = %d ns FMWAIT @0x%x
No.%d FLASH INFO:%x %x %x %x %x %x
RR error!!,row = %lx      Read error!,row = %lx
```

**Micron is the fitted part** (`E-096b`: the package reads `29F32G08CBACA`;
`E-146`: the loader reports the flash id `2c 68 04 4a a9`), so the *Micron*
branch is the one this board uses — and it is present here, in the loader that
must initialise the flash before any kernel exists.

`FlashBoot` is the bootloader itself plus the FTL
(`FlashReadPage error!!,row = %lx`, `FtlSetSysProtAddr`, `OtpBlk %x %x`,
`wav_addr = %x`, `WAV_ADDR:`). The **same driver code** appears in both
blobs — the USB loader's init at file `0x60B0` is byte-for-byte the same
sequence as `FlashBoot`'s at `0xAEC8`.

---

## 3. The controller window — an independent confirmation

The driver holds the controller's base in a structure field and the **base
constant is `0x10500000`** (one occurrence in the decrypted `rk29usbplug`, at
file offset `0x7884`):

```
0x785c  ldr  r0, [pc, #0x20]     ; pool@0x7884 = 0x10500000
0x7860  b    #0x60b0             ; -> the driver's init
```

This is the **same window the factory kernel's own resource list declares**
(`0x10500000`–`0x10503FFF`, `E-160`) — reached from a *different binary*, by a
*different route*, with no shared code. The window is now confirmed by the
kernel and by the loader independently.

The driver also reports the window's *size*: `NANDC_VER` is read at
base `+0x160` (`ldrne r0, [r0, #0x160]`), and the resource list says 16 KiB.

---

## 4. The command set

### 4.1 The registers the driver touches

A constant-propagation pass over the decrypted driver (a symbolic `BASE`
value, so a base that arrives as a parameter, is parked in RAM and reloaded
later is still tracked) finds exactly these controller registers:

| offset | used for |
|---|---|
| `+0x000` | a **multi-field control register**, not a command register: bits [7:0] carry a **one-hot chip select** (`1<<N`) or a generic control byte, bits [15:8] are a separate field (preserved across a low-byte write), bit 12 is a chip-type flag; bits 5, 9 and 13 are hardware status |
| `+0x004` | the **FMWAIT / timing** register (`"AccessTime = %d ns , CycleTiming = %d ns FMWAIT @0x%x"`) |
| `+0x008` | set to `1` when a command is issued (and, on another path, a multi-bit configuration word) |
| `+0x00C` | the **flags word the driver composes**: bit 0, bit 4 (set for `0x18`/`0x3C`, cleared for `0x10`/`0x28`), bit 13 (`0x2000`), bit 18 (`0x40000`) |
| `+0x010` | a mode-3 parameter register (bit 2 is cleared) |
| `+0x020` / `+0x0D0` | the **status registers the driver actually tests**: bit 0 = done, bit 4 = error, read as a pair |
| `+0x130` / `+0x150` | the **address latches** — the row/column address, packed into two 16-bit words |
| `+0x150` | written once during setup |
| `+0x160` | read back for the retry counter (bits 19:16) when bit 13 is set |

> **Correction (2026-11-05, later).** An earlier version of this section
> called `+0x000` "the command byte" and said the driver "writes one byte
> into `NANDC+0x00`". The disassembly quoted in §4.2 already showed the
> opposite — `strb r0, [r1, #0x12]` writes the command into the **driver's
> own structure**, not into the controller — and a second, independent pass
> over both blobs (a complete inventory of every access to the 16 KiB
> window) confirms it: **the command bytes never reach a controller
> register at all**. What reaches `+0x000` is a chip-select mask; what
> reaches `+0x00C` is a flags word the driver composes *from* the command
> byte. The prose was wrong; the bytes quoted under it were right.

The stores the pass finds, with the constants it can prove:

| store | value | file offset | what |
|---|---|---|---|
| `NANDC+0x000` | `0x00` | `0x6138` | init: clear the register |
| `NANDC+0x000` | **`0xFF`** | `0x6150` | **NAND RESET** |
| `NANDC+0x000` | `0x2000` | `0x6264` | capability probe (read back) |
| `NANDC+0x00C` | `0x0001` | `0x7048` | a flag |
| `NANDC+0x000` | (parameter) | `0x21DC` | the command writer |
| `NANDC+0x000` | (parameter) | `0x225C` | the chip-select writer |
| `NANDC+0x000` | (parameter) | `0x22D4` | the chip-select clearer |
| `NANDC+0x004` | (parameter) | `0x20BC` | the FMWAIT/timing register |
| `NANDC+0x008` | `0x0001` | `0x2114` | "issue" |
| `NANDC+0x00C` | (parameter) | `0x21B0` | the status word |

### 4.2 The commands

`nand_write_cmd()` (file `0x20F0` in `rk29usbplug`) does three things:

```
0x2114  str  r2, [r3, #8]      ; NANDC+0x08 = 1        ("issue")
0x2118  strb r0, [r1, #0x12]   ; chip->cmd = the command byte
0x2120  ldr  r3, [r2, #0xc]    ; read the status word
...
0x2148  cmp  r0, #0x10         ; PROGRAM
0x2150  biceq r0, r0, #0x10    ;   -> clear the phase bit
0x2158  cmp  r0, #0x18
0x2160  orreq r0, r0, #0x10    ;   -> set the phase bit
0x2168  cmp  r0, #0x28         ; ERASE
0x2170  biceq r0, r0, #0x10
0x2178  cmp  r0, #0x3c
0x2180  orreq r0, r0, #0x10
0x21b0  str  r0, [r2, #0xc]    ; write the status word back
```

**Bit 4 of `NANDC+0x0C` is the phase bit**: it is *set* for the commands
`0x18`/`0x3C` and *cleared* for `0x10`/`0x28`.

**The command byte never reaches the controller.** `strb r0, [r1, #0x12]`
stores it in the *driver's* structure (`chip->cmd`), where two other pieces
of code read it: the dispatch that picks the access time (§4.3) and the
timing builder at `0x30C0`. The controller only ever sees the **flags word**
at `+0x00C`, which the driver composes by setting and clearing bits
*according to* the command byte — bit 13 (`0x2000`) for the column command
`0x08`, bit 18 (`0x40000`) for `0x28`/`0x3C`, bit 4 for `0x18`/`0x3C`.

The driver also writes **`0xFF`** into `NANDC+0x00` during init (the tool
finds it by the constant-propagation pass, which reports it as the store at
file `0x6150`):

```
0x614c  mov  r1, #0xff
0x6150  str  r1, [r0]          ; NANDC+0x00 = 0xff
```

The same init also writes `0x0000` to `NANDC+0x00` (file `0x6138`) and
`0x2000` (file `0x6264`) — the latter is a **capability probe**: the driver
writes a test bit and reads it back (`tst r1, #0x2000`) to find out whether
the controller supports it.

**What `0xFF` is, is not settled.** It is *not* a NAND RESET command as far
as the bytes go: the init writes `0x00` to `+0x000`, reads it back and
expects `0` (`tst r1, #0xff`), then writes `0xFF` and reads it back
expecting `0xFF` — a **write-then-read-back handshake** on a register whose
low byte the driver also uses as a chip-select. What the controller does
with the byte is the hardware's business; the loader does not say.

### 4.3 The command → access-time table (derived, not assumed)

The driver pairs each command with an access-time constant in nanoseconds.
The pairing is read out of a **dispatch function** (file `0x273C`–`0x27C0`)
that loads the saved command byte out of the chip structure and selects the
constant:

```
0x2740  ldrb r1, [r2, #0x12]    ; the saved command byte
0x2744  cmp  r1, #0x18
0x2748  beq  0x27b0
0x274c  bge  0x276c
0x2750  cmp  r1, #8
0x2754  beq  0x27a8
0x2758  cmp  r1, #0xe
0x275c  beq  0x27b0
0x2760  cmp  r1, #0x10
0x2764  bne  0x2784
0x2768  b    0x27a8
0x276c  cmp  r1, #0x28
0x2770  movweq r1, #0x44a
0x2774  beq  0x2788
0x2778  cmp  r1, #0x3c
0x277c  movweq r1, #0x46d
0x2780  beq  0x2788
0x2784  movw  r1, #0x404         ; default
0x27a8  mov   r1, #0x420
0x27b0  ldr   r1, [r2]           ; chip->status
0x27b4  cmp   r1, #2
0x27b8  movweq r1, #0x434
0x27bc  movwne r1, #0x42e
```

| command byte | access time | note |
|---|---|---|
| `0x00` | **1028 ns** | default branch |
| `0x08` | **1056 ns** | the "flash type 2" read-column command |
| `0x0E` | **1070 ns** (`1076` for flash type 2) | the "flash type 2" row-address command |
| `0x10` | **1056 ns** | the read-column command |
| `0x18` | **1070 ns** (`1076` for flash type 2) | the row-address command |
| `0x28` | **1098 ns** | erase |
| `0x3C` | **1133 ns** | the second erase-phase command |

The tool does **not** trust this table: it *runs* the dispatch (a small ARM
interpreter that refuses to guess) for every command byte and compares the
result with the table above. The two agree, and the tool fails loudly if they
ever disagree.

### 4.4 The read sequence

The page-read path issues the pair **row address → column address**:

```
0x43b8  cmp  r0, #2              ; chip->status
0x43bc  moveq r0, #0xe           ; type 2: row command 0x0e
0x43c0  beq  0x43c8
0x43c4  mov   r0, #0x18          ; type 3: row command 0x18
0x43c8  bl    nand_write_cmd
        ... write 4 bytes (row address) ...
0x4418  ldr   r0, [r6]           ; chip->status
0x441c  cmp   r0, #2
0x4420  moveq r0, #8             ; type 2: column command 0x08
0x4424  movne r0, #0x10          ; type 3: column command 0x10
0x4428  bl    nand_write_cmd
        ... write 4 bytes (column address) ...
```

So the driver's **command set** is: *a command byte, kept in the driver's
own structure*, which selects an access time and a set of bits in the flags
word the controller is handed.

**The address does not go out as four bytes either.** The row/column address
is packed into **two 16-bit latches**, `+0x130` and `+0x150` (the word is
`flags | ((column & 0xff) << 1)`), and there is no byte-granular address
write to any controller register in either blob. The complete copy of the
driver in `FlashBoot` has the full path (`0x8570`, `0x85B0`, `0x85B4`);
`rk29usbplug` carries a trimmed copy that only zeroes the two latches during
init (`0x6198`, `0x619C`).

---

## 5. What this does **not** say

* **The bytes are not raw NAND opcodes.** `0x00`, `0x10` and `0xFF` coincide
  with the standard NAND READ / PROGRAM / RESET, but `0x08`, `0x0E`, `0x18`,
  `0x28` and `0x3C` are not NAND opcodes. They are the **controller's own
  command codes**: the driver never speaks NAND directly, it speaks to the
  Rockchip NAND controller, which generates the NAND-level sequences. No
  translation table exists in either binary (searched: no byte table in the
  loader or the kernel contains `{0xFF, 0x0F, 0x10}`), so the translation is
  inside the controller.
* **`NANDC+0x00`'s two fields are not fully separated.** The command writer
  replaces bits 0-7 while preserving bits 8-15; a separate helper writes a
  **one-hot chip-select mask** into bits 0-7 (4 bits for flash type 2, 8 bits
  otherwise). Both touch the same byte, and the order in which they are used is
  not visible in the loader. **Unresolved.**
* **The flash-type switch** (`chip->status == 2` → `{0x08, 0x0E}`, otherwise
  `{0x10, 0x18}`) is a property of the *detected chip*, not of this board.
  The loader's live report (`E-146`) says the fitted part is a Micron
  x8 4 GB device; which of the two command pairs a Micron part uses is
  **not** established by the static read.
* **The Micron read-retry sequence** — the vendor-specific code that
  `"Micron row=%lx,count %ld,status=%d"` prints — is present and located
  (the string is referenced from file `0x599C`), but the command bytes it
  issues were not read out in this pass.

---

## 6. How to close the rest

1. **The live probe.** The driver prints the detected chip id, page size, OOB
   and block count, and the `"No.%d FLASH INFO:%x %x %x %x %x %x"` line gives
   the flash parameters it programmed. A UART console read (Q-002's hardware
   half) would say which command pair the fitted Micron part uses.
2. **The controller's command encoding.** Rockchip's RK29 NAND controller
   documentation would name the controller-level commands; nothing in the
   firmware can substitute for it.
3. **The Micron read-retry** is a further static pass over the region around
   file `0x599C` in the decrypted `rk29usbplug` — the same technique used here.

---

## 7. Reproducing this

```
python3 tools/kernel-recover/recover_loader.py \
    research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img \
    /tmp/loader-out
```

Outputs `rk29usbplug.dec.bin` (+ a string table per blob) and
`loader-facts.json` with the SHA-256 of every blob, the controller window, the
reset command and the derived command → access-time table. Set
`RECOVER_LOADER_TRACE=1` to have the ARM interpreter print every step it
takes while deriving that table.

Nothing extracted from the firmware is executed: the tool decrypts, decodes
and simulates a *hand-written* interpreter over the decoded instructions.
