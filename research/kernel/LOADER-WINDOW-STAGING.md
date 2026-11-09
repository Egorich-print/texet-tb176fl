# LOADER-WINDOW-STAGING — the loader's staging procedure for the EBC window

**Date:** 2026-11-09 · **Board:** teXet TB-176FL (Rockchip RK2906) ·
**Artefact:** `/tmp/loader-out/FlashBoot.dec.bin` (111 104 B, sha256
`02efef9d…`, the decrypted `FlashBoot` entry of the RKFW boot section —
`/tmp/loader-out/loader-facts.json`) ·
**Method:** static disassembly only (capstone 5.0.7, ARM mode, file offsets =
addresses); **nothing was executed, nothing was written, the device was not
touched.**

**Scope note.** The blob carries **no symbols** (a flat ARM image with no
absolute self-references), so the function names below are *descriptive names
introduced by this document*, each given with its file address. Every address
quoted here was read out of `/tmp/loader-out/FlashBoot.dec.bin` with the
helper `/tmp/texet-work/scripts/flashdis.py`.

---

## 0. The answer in five lines

1. The loader stages the waveform in **one** place: the `WAV_ADDR:` handler of
   the parameter-block parser, file **`0x161dc`–`0x1624c`**. It performs
   **two** reads, each **512 sectors = 256 KiB**, from the FTL block pair
   `0x7FE` / `0x7FF` into `wav_addr` and `wav_addr + 0x40000` — two
   **contiguous** 256 KiB chunks of the 1 MiB window. **[VERIFIED]**
2. **`E-194`'s "1 KiB" is a unit misreading and is `REJECTED` at the byte
   level**: the length operand `mov r3,#0x200` is a **sector count**
   (512 × 512 B = `0x40000` = 256 KiB), not a byte count. The loader's *own*
   byte→sector conversion (`>> 9`) and its *own* sector→byte conversion
   (`<< 9`) are both in the blob. **[VERIFIED]**
3. The two copies are **two different NAND blocks** (primary `0x7FE` and
   backup `0x7FF`), not one buffer copied twice; they are byte-identical
   because the *blocks* hold identical content. **[VERIFIED]**
4. `E-210`'s live measurement (the whole container at `+0` **and** at
   `+0x40000`) and this code analysis **agree**; `E-210`'s own wording — "the
   256 KiB read" — is the correct one. The two facts do not conflict: they
   were the same measurement read with two different unit conventions. **[VERIFIED]**
5. The "512 bytes" in `E-194`/`E-208`/`E-210` comes from a *different* thing
   entirely: the loader's USB verb **`m`** reads its own SDRAM **512 bytes at
   a time**, and that is the measurement granularity — not the staging size. **[VERIFIED]**

---

## 1. The loader's steps, one by one

| # | step | address / function (file offset) | what it does | evidence |
|---|---|---|---|---|
| 1 | parameter tag `WAV_ADDR:` | dispatcher arm `0x16048`–`0x16064`, in the parser that starts at `0x15f20` | finds the tag `WAV_ADDR:` in the parameter block and branches into the staging handler | `mov r2,#9 ; add r1,pc,#0x284` → `0x162dc` = `"WAV_ADDR:"`; `blx 0x195e4` (tag compare); `beq 0x161dc` |
| 2 | parse + guard | `0x161dc`–`0x16214` | `strtoul` → `r4` = the RAM address; prints `wav_addr = %x`; **rejects** anything outside SDRAM | `bl 0x16714` (strtoul); `add r0,pc,#0x10c` → `0x16318` = `"wav_addr = %x"`; `add r0,r4,#0xa0000000 ; cmp r0,#0x20000000 ; pophs {r2,r3,r4,pc}` |
| 3 | **read #1** | `0x16218`–`0x16228` → `0x58c0` | **512 sectors (256 KiB)** of FTL block `0x7FE` → `wav_addr` | `mov r3,#0x200` (length in sectors) ; `mov r0,r1` (index 0) ; `mov r2,r4` (dest) ; `bl 0x58c0` |
| 4 | **read #2** | `0x1622c`–`0x1623c` → `0x58c0` | **512 sectors (256 KiB)** of FTL block `0x7FF` → `wav_addr + 0x40000` | `mov r3,#0x200` ; `add r2,r4,#0x40000` ; `mov r0,#1` (index 1) ; `bl 0x58c0` |
| 5 | print the staged head | `0x16240`–`0x16248` | `wav = %x` = **first u32 of what was just staged** = the container's size field `0x9714` (38 676) | `ldr r1,[r4]` ; `add r0,pc,#0xdc` → `0x16328` = `"wav = %x"` ; `blx 0x19254` |
| 6 | find the source pair | table zeroed at `0x6b08`; filled by the OTP scan at `0x744c`–`0x7494` (routine `0x70dc`–`0x7618`) | fills the **two-entry block table** at `0x6009a464` with `0x7FE` / `0x7FF`; prints `OtpBlk = %x` | `ldr sl,[pc,#0x1c8]` → pool `0x761c` = `0x6009a464`; `strh r1,[r0]` (`0x7480`); `add r0,pc,#0x1d8` → `0x7664` = `"OtpBlk = %x"` |
| 7 | the reader | `0x58c0`–`0x5938` → `0xa178` → `0x9dc8` | source address = `block_id × unit`; the length operand is a **sector count**; prints `OtpBlk %x %x` on every call | `0x58f8` `add r4,r1,r4,lsl #1` ; `0x58fc` `ldrh r2,[r4]` ; `0x5930` `mla r0,r0,r1,r5` ; `0x5938` `bl 0xa178` ; `0x5910` → `0x5a50` = `"OtpBlk %x %x"` |
| 8 | **the unit proof** | `0x7374`–`0x7384`, `0x13bc8`–`0x13bec`, `0x1f18`–`0x1f4c` | the loader converts bytes↔sectors with `>> 9` / `<< 9` **in both directions** | see §3.2 |

---

## 2. The disassembly, step by step

### 2.1 The staging handler (`0x161dc`–`0x1624c`)

```
000161dc  str  r0, [sp, #4]              ; the value text behind the tag
000161e0  ldrb r1, [r0] ; cmp r1, #0x20 ; addeq r0, r0, #1 ; beq 0x161dc   ; skip blanks
000161f0  mov  r2, #0 ; add r1, sp, #4
000161f8  bl   0x16714                   ; strtoul(value, &end, 0)
000161fc  mov  r4, r0                    ; r4 = WAV_ADDR  (a RAM address)
00016200  mov  r1, r0
00016204  add  r0, pc, #0x10c            ; -> 0x16318  "wav_addr = %x"
00016208  blx  0x19254                   ; printf("wav_addr = %x\n", wav_addr)
0001620c  add  r0, r4, #0xa0000000       ; guard: SDRAM 0x60000000..0x7fffffff
00016210  cmp  r0, #0x20000000
00016214  pophs {r2, r3, r4, pc}         ; bail out otherwise
00016218  mov  r1, #0                    ; offset inside the block = 0
0001621c  mov  r3, #0x200                ; LENGTH = 0x200  (SECTORS, see §3)
00016220  mov  r0, r1                    ; index 0  -> block table[0] = 0x7FE
00016224  mov  r2, r4                    ; destination = wav_addr
00016228  bl   0x58c0                    ; read #1
0001622c  mov  r3, #0x200                ; LENGTH = 0x200  (SECTORS)
00016230  add  r2, r4, #0x40000          ; destination = wav_addr + 0x40000
00016234  mov  r1, #0                    ; offset = 0
00016238  mov  r0, #1                    ; index 1  -> block table[1] = 0x7FF
0001623c  bl   0x58c0                    ; read #2
00016240  ldr  r1, [r4]                  ; first u32 of the staged head
00016244  add  r0, pc, #0xdc             ; -> 0x16328  "wav = %x"
00016248  blx  0x19254                   ; printf("wav = %x\n", *(u32*)wav_addr)
0001624c  pop  {r2, r3, r4, pc}
```

Facts that follow directly:

* `r4` is a **RAM address**, never a size: the guard at `0x1620c` accepts only
  `0x60000000`–`0x7fffffff`. **[VERIFIED]** (already in `E-194`; re-checked
  here instruction by instruction.)
* The **return value of neither read is tested** — `r0` is overwritten at
  `0x16220` / `0x16238`. A failed read would leave the old RAM content in the
  window and the loader would not notice. **[VERIFIED]**
* `wav = %x` prints `*(u32*)wav_addr` — the **first word of the bytes just
  staged**, not a parameter field. On the live device it reads `9714` =
  `0x9714` = **38 676**, which `E-208`/`E-209` independently identify as the
  container's **size field** (`u32` at `+0`, tag `Einks` at `+0x1C`,
  `rkf:v` at `+8`). **[VERIFIED]**
* `0x40000` is a plain immediate. **It is exactly the byte length of one
  read**: `0x200` sectors × 512 B = `0x40000`. The two chunks therefore tile
  the window **contiguously**: `[wav_addr, wav_addr+0x40000)` and
  `[wav_addr+0x40000, wav_addr+0x80000)` — 512 KiB of the 1 MiB `ebc buf`
  (`E-113`, `E-182`). The "second copy" is not a coincidence of offsets; it
  is the **second half of one contiguous staging**. **[VERIFIED]** for the
  arithmetic; the *design* reading (the loader intends to fill the window
  with the whole pair) is **[INFERRED]**.

### 2.2 The reader (`0x58c0`) — where the bytes come from

`0x58c0` is called from **exactly two places in the whole blob**: `0x16228`
and `0x1623c` (both in the handler above). There is no other caller, so
**this is the only code path that writes the window from the NAND.** **[VERIFIED]**

```
000058c0  push {r3,r4,r5,r6,r7,r8,sb,lr}
000058c4  mov  r4, r0                  ; index (0 or 1)
000058cc  mov  r5, r1                  ; byte offset inside the block
000058d0  mov  r8, r2                  ; destination
000058d4  mov  r6, r3                  ; LENGTH  (sector count)
000058d8  mvn  r0, #0 ; bhs 0x593c     ; index >= 2 -> return -1
000058e0  ldr  r7, [pc, #0x154]        ; pool 0x5a3c = 0x602b3780  (chip/FTL descriptor)
000058e4  add  r2, r5, r6              ; offset + length
000058e8  ldrh r1, [r7, #0xa]          ; unit = desc[0x0a]
000058ec  cmp  r1, r2 ; blo 0x593c     ; unit must cover offset+length
000058f4  ldr  r1, [pc, #0x150]        ; pool 0x5a4c = 0x6009a464  (block pair table)
000058f8  add  r4, r1, r4, lsl #1      ; &table[index]
000058fc  ldrh r2, [r4]                ; block id = table[index]
00005900  cmp  r2, #0 ; beq 0x593c
00005908  ldrh r2, [r1, #2]            ; table[1]
0000590c  ldrh r1, [r1]                ; table[0]
00005910  add  r0, pc, #0x138          ; -> 0x5a50  "OtpBlk %x %x"
00005914  blx  0x19254                 ; printf("OtpBlk %x %x\n", table[0], table[1])
00005924  ldrh r0, [r4]                ; block id again
00005928  ldrh r1, [r7, #0xa]          ; unit
0000592c  uxth r3, r6                  ; length (sectors)
00005930  mla  r0, r0, r1, r5          ; SOURCE = block_id * unit + offset
00005934  mov  r1, r8                  ; destination
00005938  bl   0xa178                  ; the flash read
```

* The source is `block_id × unit`, with `block_id` taken from the two-entry
  table at `0x6009a464` — the pair the loader prints as **`OtpBlk 7fe 7ff`**.
  **[VERIFIED]** (the print is inside the reader, so it appears **once per
  read** — exactly the two lines in the live log, `E-194`/`E-210`).
* `unit` = `desc[0x0a]` of the chip/FTL descriptor `0x602b3780`, written in
  one place only:

  ```
  000076c8  ldr  r4, [pc, #-0xb8]      ; pool 0x7618 = 0x602b3780 (the descriptor)
  000076d0  ldr  r0, [pc, #-0xb0]      ; pool 0x7628 = 0x6035a034 (the chip parameters)
  000076e0  ldrb r1, [r0, #0x15]
  000076e4  strh r1, [r4, #8]          ; desc[0x08] = chip[0x15]   (sector quantum)
  000076e8  ldr  r1, [r0, #0x18]
  000076ec  ldrb r2, [r0, #0x10]
  000076f0  mul  r1, r1, r2
  000076f4  strh r1, [r4, #0xa]        ; desc[0x0a] = unit = chip[0x18] * chip[0x10]
  000076f8  ldrh r1, [r0, #0xa0]
  000076fc  strh r1, [r4, #0xc]
  00007704  ldr  r0, [r0, #0x28]
  00007708  bl   0x1a6a4               ; chip[0x28] / unit
  00007710  strh r0, [r4, #0xe]        ; desc[0x0e] = block count
  ```

  `E-203` measured `chip[0x10] == 1` and derived **`unit` = 4096 sectors =
  2 MiB**; `0x7FE × 4096` sectors = sector `0x7FE000` = byte
  **`0xFFC00000`**, and `0x7FF` → **`0xFFE00000`** — the chip's last two FTL
  blocks, exactly where `E-208`/`E-209` recovered the container from
  (`i 8380416 96`). **[VERIFIED]**, consistent with `E-203`.
* The address domain of the whole chain is **512-byte sectors**: the reader
  computes `block_id × unit` and the flash layer divides that address by
  "sectors per page" (`0xa1cc`–`0xa1d8`). The byte size of a read is the
  sector count `<< 9`. **[VERIFIED]** (see §3.2).

### 2.3 Where `0x7FE` / `0x7FF` come from

The two-entry table at `0x6009a464` is **zeroed** when the loader starts and is
then **filled by the OTP scan** (the routine that spans `0x70dc`–`0x7618`) —
those are the only references to the table's address in the whole blob: the
value `0x6009a464` occurs in exactly two literal-pool slots (`0x5a4c`,
`0x761c`), which are loaded by six `LDR`s (`0x06afc`, `0x7274`, `0x744c`,
`0x58f4`, `0x5974`, `0x59d8`); no `movw`/`movt` pair rebuilds the address.
**[VERIFIED]**

```
00006afc  ldr  r1, [pc, #0xb18]        ; pool 0x761c = 0x6009a464  (the table)
00006b00  mov  r0, #0
00006b04  mov  r2, #8
00006b08  strh r0, [r1]                ; table[0] = 0   (empty)
00006b0c  strh r0, [r1, #2]            ; table[1] = 0   (empty)
```

```
0000744c  ldr  sl, [pc, #0x1c8]        ; pool 0x761c = 0x6009a464  (the table)
00007450  add  r6, sp, #0x28c          ; the candidates found by the scan
00007454  ldrh fp, [sl]                ; the original table[0]
00007458  add  r0, sl, r5, lsl #1
0000745c  ldrh r1, [r0]
00007460  cmp  r1, #0
00007464  bne  0x748c                  ; entry already set -> keep it
00007468  cmp  r7, #0                  ; no candidate found -> give up
0000746c  beq  0x748c
00007470  sub  r1, r7, #1
00007478  add  r1, r6, r7, lsl #1
0000747c  ldrh r1, [r1]
00007480  strh r1, [r0]                ; <- table[index] = the found block id
00007484  add  r0, pc, #0x1d8          ; -> 0x7664  "OtpBlk = %x"
00007488  blx  0x19254
```

The scan itself is the OTP/ID-block scan characterised in `E-203` (it probes
the tail of the chip's FTL block list — `desc[0x0e]-1` downwards — looking for
the Rockchip "system area" marker, which is why the pair sits at the very end
of the chip; `E-203` route R1). The scan reads its candidates with the flash
layer, one **quantum** at a time (**[VERIFIED]** for the code below; the
walk's geometry is `E-203`'s):

```
0000735c  ldrh r3, [r4, #8]            ; quantum = desc[0x08]  (sectors)
00007364  mla  r0, sl, r3, fp          ; address = sl * quantum + base
00007368  bl   0xa178                  ; read quantum SECTORS
00007374  ldrh r0, [r4, #8]            ; quantum
0000737c  lsl  r2, r0, #9              ; byte size = quantum << 9   <-- the proof
00007384  bl   0xd18c                  ; memcpy
```

**This is the sentence that settles the unit question** (§3.2).

---

## 3. "1 KiB" versus "256 KiB"

### 3.1 The two numbers side by side

| | `E-194` ("1 KiB") | this document ("256 KiB") | how it is settled |
|---|---|---|---|
| what was read | "two 512-byte reads" | two reads of **512 sectors = 256 KiB** | the length operand is a **sector count** (§3.2) |
| the length operand | `mov r3, #0x200` read as **512 bytes** | `mov r3, #0x200` = **512 sectors × 512 B = 0x40000 bytes** | `0x737c`: `lsl r2, r0, #9` (sectors→bytes) and `0x13be0`/`0x13be4`: `lsr … #9` (bytes→sectors) |
| destinations | `wav_addr` and `wav_addr + 0x40000` | **the same two** — confirmed | `0x16224` (`mov r2,r4`) and `0x16230` (`add r2,r4,#0x40000`) |
| source blocks | the `OtpBlk 7fe 7ff` pair | **the same two** — confirmed | `0x16220` (index 0) / `0x16238` (index 1) → table `0x6009a464` |
| content at `+0` | "the container's **header**" (512 B) | **the whole container** (38 680 B) + the IDB metadata behind it, then the erased tail of the 256 KiB chunk | `E-210` measured `+0x200`, `+0x400`, `+0x2000`, `+0x8000`, `+0x9000`, `+0x9600`, `+0x9800` all equal to the container, and `+0xA000…+0x3FFFF` = `0xFF` (the block's own erased tail) |
| content at `+0x40000` | "a second 512-byte copy" | **a second, byte-identical 256 KiB copy** of the same pair | `E-210`: the two FTL blocks `0x7FE`/`0x7FF` hold identical data, and every sampled block of `+0x40000` has the same SHA-256 as its `+0` counterpart |
| the `0x40000` offset | "nothing in the loader explains the fixed `+0x40000`" (`WAVEFORM-SOURCE.md`, Q3) | **it is the byte length of one read** — the two chunks are contiguous | `0x200 × 512 = 0x40000` |

### 3.2 Why `0x200` is 512 **sectors** and not 512 bytes

Three independent places inside the loader itself use the length parameter in
sectors, and one place converts it back to bytes:

1. **Bytes → sectors, on the way in** (`0x13bc8`, `0x13bf0` — the loader's
   own ID-block read wrappers):

   ```
   00013bc8  push {r4, r5}
   00013bcc  mov  r4, r1                 ; dest
   00013bd0  movw r1, #0x1ff
   00013bd4  add  r1, r1, r2             ; 511 + byte_length
   00013bd8  mov  r2, r4
   00013bdc  pop  {r4, r5}
   00013be0  lsr  r3, r1, #9             ; length  = (511 + bytes) >> 9   -> SECTORS
   00013be4  lsr  r1, r0, #9             ; offset  = byte_offset >> 9       -> SECTORS
   00013be8  mov  r0, #0                 ; index 0
   00013bec  b    0x58c0                 ; the SAME reader the WAV_ADDR handler uses
   ```

   And the caller passes a **byte** length — 64 KiB chunks:

   ```
   00001f18  cmp  r0, #0x10000           ; 64 KiB
   00001f24  movhi sb, #0x10000
   00001f28  subls sb, r0, r1           ; ... or the remainder
   00001f48  mov  r2, sb                ; byte length
   00001f4c  bl   0x13bc8
   ```

   The same 64 KiB chunking feeds the two-blocks variant at `0x21ec` →
   `0x13bf0` (`0x219c` `cmp r0,#0x10000`, `0x21b0` `movhi r0,#0x10000`).
   ⇒ **`0x58c0`'s `r1`/`r3` are sector counts.** **[VERIFIED]**

2. **Sectors → bytes, on the way out** (`0x7374`–`0x7384`, quoted above):
   the flash read is issued with `r3 = quantum` **sectors**, and the
   corresponding **byte** size is computed as `quantum << 9`. ⇒ the flash
   layer's length is also in 512-byte sectors. **[VERIFIED]**

3. **The sibling reader `0x5940`** advances the *source address* by
   `desc[0x08]` while advancing the *destination pointer* by
   `desc[0x08] << 9` bytes:

   ```
   00005a14  add  r4, r4, r5             ; address  += quantum
   00005a20  addne r6, r6, r5, lsl #9    ; dest     += quantum * 512 bytes
   ```

   ⇒ one "quantum" of address is 512 bytes of data. **[VERIFIED]**

4. **The flash layer** (`0xa178`) divides the address by "sectors per page"
   and compares the remaining length with "sectors left in this page"
   (`0xa1cc`–`0xa1e8`), then hands the sector count to the page reader
   (`0xa1f4` `mov r3, r7` → `bl 0x9dc8`). The divider at `0x1a6a4` is a
   **udivmod** (quotient in `r0`, remainder in `r1` — see the tail at
   `0x19ae0`–`0x19af8`), which is what makes the "sectors left in page"
   arithmetic possible. **[VERIFIED]**

⇒ `mov r3,#0x200` in the staging handler means **512 sectors = 262 144 bytes
= 256 KiB**, and the second destination `wav_addr + 0x40000` is exactly one
such read. **[VERIFIED]**

### 3.3 Where the "512 bytes" of `E-194`/`E-208`/`E-210` really comes from

The loader's USB verb **`m`** ("read memory") returns **512 bytes per
command** — that is the tool's granularity, and `E-208` found that 1024 and
2048 hang the loader. Every window measurement in `E-208`/`E-210` is a
sequence of 512-byte `m` reads. **[VERIFIED]** (`E-208`, `E-210`;
`scripts/loader-window-verify.py` uses `rkflashtool m <addr> 512`).

So the "512" that both `E-194` and `E-210` carry comes from two *different*
places: `E-194` took it from the **code** (`mov r3,#0x200`) and misread the
unit; `E-210` took it from the **tool** (512 bytes per `m` read) and applied
it correctly, as a measurement granularity. **[INFERRED]** as to how the
`E-194` slip happened; the two facts themselves are **[VERIFIED]**.

### 3.4 How the two copies are formed

* **Not** one buffer copied twice, and **not** two stages of the boot:
  it is **two independent reads of two different NAND blocks** into two
  different destinations, in one handler, one after the other.
  **[VERIFIED]**
* They are byte-identical because the *blocks* are identical: `E-210` compared
  49 152 bytes of FTL blocks `0x7FE` and `0x7FF` and found them equal — the
  Rockchip OTP/SysData pair is a **primary + backup** copy. **[VERIFIED]**
  (`E-210` (c))
* The `0x40000` gap is therefore *not* a hole: it is the length of the first
  chunk. The loader fills `[wav_addr, wav_addr+0x80000)` contiguously with
  the pair. **[VERIFIED]** for the arithmetic, **[INFERRED]** for the intent.

---

## 4. What remains unknown

* **[UNKNOWN] Where the loader's *resource* writer is.** The window also holds
  `+0x84800` (E-096's `poweroff.rkl`) and `+0xE3800` (`lowpower.rkl`), while
  `+0x25800` (`poweron.rkl`) is erased on this board (`E-210` (d)). Those bytes
  are **not** from the ID block (the block's data ends at `0xA000` and is
  `0xFF` beyond), so a *second* writer exists. **The four recovered loader
  blobs (`FlashBoot`, `rk29usbplug`, `FlashData`, `RK29XX_DDR_USB_V2.0`)
  contain no `RKFW` / `logo` / `resource` / `.rkl` string at all** — checked
  byte-wise — so the code that consumes the RKFW resource file is **not in
  the artefacts on hand**. The resource file itself (with the absolute
  addresses `0x6BE25800`, `0x6BE84800`, `0x6BEE3800`) lives in the RKFW
  container's resource entry, which was not extracted.
  *What I tried:* `grep` for `RKFW`/`rkf`/`logo`/`resource`/`rkl`/`poweron`/
  `poweroff`/`lowpower` in all four blobs — no hits; a word search for
  `0x6BE00000`, `0x6BE40000`, `0x6BE84800`, `0x6BEE3800`, `0x6BE25800` in
  `FlashBoot.dec.bin` — no hits (the window base is **not** hardcoded in the
  loader's code; it comes from the parameter block).
* **[UNKNOWN] The runtime value of `desc[0x08]`** (`chip[0x15]`, the "sector
  quantum"). It is a **runtime** field of the chip descriptor `0x6035a034`,
  filled by the NAND probe; the image contains no `.data` for it. **[HYPOTHESIS]**
  (worth one live read): `desc[0x08] == 0x200` sectors — i.e. the staging
  length is exactly **one quantum**, which would make `0x40000` the quantum's
  byte size rather than a coincidence. If it is not `0x200`, the staging
  length is simply an independent constant.
* **[UNKNOWN] The runtime value of `unit`** as a *number* — the code proves
  it is `chip[0x18] × chip[0x10]` in the 512-byte sector domain; the value
  4096 comes from `E-203`'s three independent routes, not from the image.
* **[UNKNOWN] Why the ID block's useful data ends at `0xA000`.** The loader
  stages 256 KiB but only ~40 KiB of it is non-erased; the boundary is a
  property of the *block's* content, not of the code.
* **[UNKNOWN] Whether the two 256 KiB chunks are also the *only* thing the
  loader puts in the window.** The two calls to `0x58c0` are the only NAND
  writes into it, but the resource writer of the previous item writes there
  too — and it was not found.
* **[UNKNOWN] The `wav = %x` print's *purpose*.** It prints the size field
  (`0x9714`), but the loader never interprets it; whether the print is a
  debug leftover or a deliberate self-check is not decidable from the code.
* **[UNKNOWN] The loader's `m` verb implementation** (where the 512-byte
  granularity is coded). The observation itself is `E-208`'s / `E-210`'s (the
  tool takes 512 bytes and hangs on 1024/2048); the code that enforces it was
  **not located** in the four recovered blobs — their USB-related strings
  (`"USBS"`, `"USBC"` at `0x2e4f` / `0x2e73`, `" %d UsbConnected"` at
  `0x23b2`) are status prints, not a verb table. **[UNKNOWN]**

---

## 5. How to check this live (read-only)

**Preconditions.** The book must be **in the loader**. The owner reboots it
by hand (`reboot bootloader` from the running system's root shell is the
command route — `E-205`); nothing here writes to the device, and the device
was **not** touched while preparing this document.

**Only two verbs are read-only: `v` (version) and `m` (read the loader's own
SDRAM).** `m` accepts **512 bytes per read** (`E-208`); 1024 and 2048 hang
the loader, so never ask for more.

```sh
# 0) the loader answers, and the window base is what the parameter block says
rkflashtool v
#    expected: chip version: 290X-2010.10.01-V100

# 1) the head of the FIRST chunk — must be the container header
rkflashtool m 0x6be00000 512
#    expected:  14 97 00 00 | xx xx 00 00 | 72 6b 66 3a 76 ("rkf:v") | ...
#                +0x00 size = 0x9714 (38 676)     +0x08 magic "rkf:v"
#                +0x1C tag "Einks"                (E-208, E-209)

# 2) the head of the SECOND chunk — must be byte-identical to (1)
rkflashtool m 0x6be40000 512
#    (E-210: every sampled block at +0x40000 has the same sha256 as its +0 twin)

# 3) deep inside the FIRST chunk — proves it is longer than 512 bytes
rkflashtool m 0x6be09718 512     # the bytes right after the container's CRC-32
rkflashtool m 0x6be0a000 512     # must be all 0xFF: the block's erased tail

# 4) the boundary itself
rkflashtool m 0x6be0ffe0 512     # still 0xFF (inside the first 256 KiB chunk)
rkflashtool m 0x6be3fe0 512     # ... 0xFF right up to the chunk boundary
rkflashtool m 0x6be40000 512     # the container header again  <-- the chunk boundary

# 5) the RKFW resource slots (must NOT be 0xFF; must differ from the ID block)
rkflashtool m 0x6be84800 512     # E-096: poweroff.rkl
rkflashtool m 0x6bee3800 512     # E-096: lowpower.rkl
rkflashtool m 0x6be25800 512     # E-096: poweron.rkl slot — erased on this board
```

The ready-made checker does the byte-for-byte comparison against the
container recovered from the NAND (`E-209`) and writes a JSON report:

```sh
python3 scripts/loader-window-verify.py \
    --idb research/device/rkflashtool/live-20261109/idb-datastream.bin \
    --offsets 0,0x200,0x400,0x2000,0x8000,0x9000,0x9600,0x9800,0xa000,\
0x40000,0x40200,0x48000,0x49600,0x49800 \
    --out research/device/rkflashtool/live-YYYYMMDD
```

**What would falsify this document.** If step (1) and step (2) returned the
container header but steps (3)–(4) showed **non-container bytes** inside the
first 256 KiB, the staging length would not be `0x200` sectors and §3 would be
wrong. The opposite outcome — container bytes at `+0x200`, `+0x8000`,
`+0x9000` … and a repeat at `+0x40000` — is exactly what `E-210` measured,
and is what the code in §2 predicts.

**A note on the existing documents (not changed by me).**
`research/kernel/EBC-WINDOW-SOURCE.md` §3 and
`research/kernel/EBC-WINDOW-RUNTIME.md` §1 repeat the "two 512-byte reads" /
"1 KiB" wording from `E-194`. Their *measurements* are right; only that one
number is a unit slip. Correcting them (and `E-194`'s row in
`research/EVIDENCE-INDEX.md`) is a separate, one-line edit that this task did
not authorise — this document therefore touches nothing but itself.
**[VERIFIED]** (the quoted wording is in those files as of 2026-11-09)
