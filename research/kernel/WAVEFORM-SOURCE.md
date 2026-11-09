# WAVEFORM-SOURCE — where the loader gets the E-Ink waveform for `0x6BE00000`

**Date:** 2026-11-08 · **Corrected:** 2026-11-09 (`E-213` — the staging size;
the corrected passages are marked in place) · **Target:** teXet TB-176FL,
Rockchip RK2906 loader (`FlashBoot`, decrypted by
`tools/kernel-recover/recover_loader.py`) ·
**Method:** static disassembly only (capstone 5.0.7, ARM mode); nothing from
the firmware image was executed.

**Detailed write-up of the staging procedure and of the unit correction:
`research/kernel/LOADER-WINDOW-STAGING.md`.**

## Short answer

The loader **does not read a named partition for the waveform**. The
`WAV_ADDR` value in the parameter block (`0x6be00000`) is used as a
**destination RAM address**, and the loader then performs **two 512-byte reads
out of the NAND** into it — one at `0x6be00000`, one at `0x6be40000`
(`WAV_ADDR + 0x40000`). The two source blocks are the pair the loader calls
**`OtpBlk 0x7fe / 0x7ff`** (its one-time-programmable / system-data block
pair), and the source byte address is `block_id × unit`, where `unit` is a
runtime field of the NAND chip descriptor. So the loader seeds the 1 MiB
`ebc buf` window with **1 KiB** taken from two adjacent blocks of the NAND's
OTP/SysData area — **not** with a complete E-Ink LUT container (the kernel's
own limit for that container is `0x40000` bytes). The first of those 512-byte
reads is the container's **header**: the word the loader prints, `0x9714` =
**38 676** (the print is `%x`, so the digits are hex — corrected 2026-11-09
by `E-209`), is the container's **size field** (`u32` at +0), so only 512 of
the container's 38 676 bytes reach the window. The absolute NAND offset cannot be
fixed from the image: `unit` is a `.bss` value filled in by the NAND probe at
run time (§6).

> ⚠️ **Corrected 2026-11-09 (`E-213`):** the paragraph above is **REJECTED** at
> the byte level — it is a **unit misreading** of the loader's own length
> operand. `mov r3,#0x200` in the `WAV_ADDR:` handler is a **sector count**,
> not a byte count, so each read moves **512 sectors = 256 KiB**, not 512
> bytes. The loader therefore seeds the window with **two contiguous 256 KiB
> chunks** (`wav_addr` and `wav_addr + 0x40000`; `0x200 × 512 B = 0x40000` is
> the byte length of *one* read), taken from **two different NAND blocks** —
> `0x7FE` (primary) and `0x7FF` (backup) — whose content is identical. The
> container consequently **does** reach the window in full (measured, `E-210`),
> so the "only 512 of the container's 38 676 bytes reach the window" clause is
> wrong for the same reason. The "512 bytes" that `E-194` carries comes from
> the loader's USB verb `m` (512 bytes per command) — a **measurement**
> granularity, not the staging size. Derivation:
> `research/kernel/LOADER-WINDOW-STAGING.md` §0, §3.

## 1. Artefact

`/tmp/loader-out/FlashBoot.dec.bin`, 111 104 bytes, sha256
`02efef9d2a348eb55156013b9a8fb75fe1b9257162ab54feec785638b82264c1` — the
RKFW boot section's `FlashBoot` entry at image offset `0x0000fc3c`, RC4
per-512 variant (`loader-facts.json`). It is a flat ARM image with **no
absolute self-references**: every string is reached PC-relative
(`add rN, pc, #imm`), and every aligned absolute word is a RAM address of a
global (`0x6008xxxx`…`0x6035xxxx`), never a pointer into the file's own code
— so the runtime load base is not recoverable from the file. `printf` is the
routine at file `0x19254`; the parameter-tag compare is at `0x195e4`; the hex
parser is at `0x16714` (accepts the `0x` prefix and switches to base 16 —
`0x1673c`–`0x16770`).

## 2. `WAV_ADDR:` — what the loader reads (VERIFIED)

The parameter-block tag dispatcher is the chain at `0x15f60`–`0x160a8`; every
tag is compared with a `strncmp`-like call (`r0` = tag string, `r1` = tag name,
`r2` = tag length). The `WAV_ADDR:` arm, then the handler it jumps to — the
**whole** of the loader's use of `WAV_ADDR`:

```
0x1604c: mov  r2,#9             ; length of "WAV_ADDR:"
0x16050: add  r1,pc,#0x284      ; -> 0x162dc  "WAV_ADDR:"
0x16054: blx  0x195e4           ; compare
0x1605c: ldreq r0,[sp,#4] ; addeq r0,r0,#9   ; r0 = the value text
0x16064: beq  0x161dc           ; -> the WAV_ADDR handler
0x161dc: str  r0,[sp,#4]        ; value text (after the tag)
0x161e0: ldrb r1,[r0] ; cmp r1,#0x20 ; addeq r0,r0,#1 ; beq 0x161dc   ; skip spaces
0x161f0: mov  r2,#0 ; add r1,sp,#4
0x161f8: bl   0x16714           ; strtoul(value, &end, 0)
0x161fc: mov  r4,r0             ; r4 = WAV_ADDR
0x16200: mov  r1,r0
0x16204: add  r0,pc,#0x10c      ; -> 0x16318  "wav_addr = %x"
0x16208: blx  0x19254           ; printf("wav_addr = %x\n", wav_addr)
0x1620c: add  r0,r4,#0xa0000000 ; cmp r0,#0x20000000
0x16214: pophs {r2,r3,r4,pc}    ; bail unless (wav_addr+0xA0000000) mod 2^32 < 0x20000000
0x16218: mov  r1,#0 ; mov r3,#0x200
0x16220: mov  r0,r1             ; index 0
0x16224: mov  r2,r4             ; destination = wav_addr
0x16228: bl   0x58c0            ; read #1
0x1622c: mov  r3,#0x200 ; add r2,r4,#0x40000   ; destination = wav_addr + 0x40000
0x16234: mov  r1,#0 ; mov r0,#1                ; index 1
0x1623c: bl   0x58c0            ; read #2
0x16240: ldr  r1,[r4]           ; r1 = *(u32 *)wav_addr
0x16244: add  r0,pc,#0xdc       ; -> 0x16328  "wav = %x"
0x16248: blx  0x19254           ; printf("wav = %x\n", *(u32 *)wav_addr)
0x1624c: pop  {r2,r3,r4,pc}
```

Consequences (**VERIFIED**):

* The `WAV_ADDR` value is a **RAM address**, not a size, count, flag or
  checksum. The guard at `0x1620c` accepts only the `0x60000000`–`0x7fffffff`
  SDRAM window.
* The loader places **exactly 2 × 512 bytes** into it: at `0x6be00000` and at
  `0x6be40000` (both inside the 1 MiB `ebc buf` `0x6be00000`–`0x6befffff`,
  `E-113`). ⚠️ **Corrected 2026-11-09 (`E-213`):** the "512 bytes" is a
  **unit slip** — the operand is a **sector count**, so what is placed is
  **2 × 256 KiB** (two contiguous 512-sector chunks), and the second
  destination `wav_addr + 0x40000` is exactly the byte length of one read. The
  two chunks come from **two different NAND blocks** (`0x7FE` primary, `0x7FF`
  backup) with identical content. See
  `research/kernel/LOADER-WINDOW-STAGING.md` §1–§3. **[VERIFIED]**
* The loader does **not** consult the `mtdparts=` list here. That list is
  parsed elsewhere — `"mtdparts="` at file `0x16a88` (referenced from
  `0x169f0`), the partition template `"0x%08X@0x%08X(%s),"` at `0x16c38`
  (from `0x16bcc`), `"Partition_%03d"` at `0x16a68`, and the `"CMDLINE:"` tag
  at `0x162e8` (from `0x16070`) — none of that code is on the `WAV_ADDR` path.

## 3. What `wav = %x` prints (VERIFIED)

`0x16240` loads the **first 32-bit word of the 512 bytes just read into
`wav_addr`**. It is therefore *content*, not a parameter field: the live value
`wav = 9714` is `0x9714` (hex — 38 676 bytes), the first word of the data
the loader fetched. The
parameter block's own fields (`KERNEL_IMG=0x60408000`, `ATAG=0x60000800`,
`initrd=0x62000000`, `WAV_ADDR=0x6be00000`,
`research/factory-firmware/extracted/parameter.txt`) contain no
`9714`/`0x9714`, so the value cannot be a mis-parsed parameter.

⚠️ **Corrected 2026-11-09 (`E-213`):** the read is **512 sectors = 256 KiB**,
not 512 bytes — the operand is a sector count. The *word* is unaffected: it is
the first u32 of the staged head either way. See
`research/kernel/LOADER-WINDOW-STAGING.md` §0, §3. **[VERIFIED]**

**What the container's own layout says (CORROBORATED, kernel side).** The
vendor container the kernel's `epd_lut_analying` (`0xC05A0E30`) accepts has a
**`u32` size field at +0** (rejected if `> 0x40000`), the magic `rkf:v` at
**+8**, the vendor tag `Einks`/`OED` at **+0x1C**, the 256 weights at
**+0x6D0**, and the trailing CRC-32 at **+size**
(`crates/platform-rk29/src/waveform.rs`: `MAGIC_OFFSET = 8`,
`TAG_OFFSET = 0x1C`, `WEIGHTS_OFFSET = 0x6D0`, and `parse()` reads the size
from `blob[0..4]`; `tools/kernel-recover/verify_lut_paths.py`).

Read that way, `0x9714` = 38 676 ≤ `0x40000` is **exactly the container's size
field** — so the loader's first 512-byte read is the **header of the LUT
container**, and the loader's `wav = %x` is a dump of that size field. (The
loader itself never interprets the word; this reading comes from the kernel's
rule. If the read had failed, the word would be whatever was in that RAM — the
loader ignores the read's return value at `0x16228`/`0x1623c`.)

⚠️ **Corrected 2026-11-09 (`E-213`):** "first 512-byte read" is a **unit
slip** — the read is **512 sectors = 256 KiB**, so it carries the **whole
container** (38 676 bytes), not only its header; the container's body (weights
at `+0x6D0`, CRC-32 at `+size`) **is** in the window, at `+0` and again at
`+0x40000` (measured, `E-210`). The two chunks are read from **two different
NAND blocks** (`0x7FE` / `0x7FF`) with identical content. See
`research/kernel/LOADER-WINDOW-STAGING.md` §0, §3.

## 4. Where the bytes come from (VERIFIED)

The reader is the helper at `0x58c0`:

```
0x58c0: push {r3,r4,r5,r6,r7,r8,sb,lr}
0x58c4: mov  r4,r0              ; index (0 or 1)
0x58cc: mov  r5,r1              ; byte offset inside the unit (0)
0x58d0: mov  r8,r2              ; destination buffer
0x58d4: mov  r6,r3              ; length (0x200 sectors — see E-213)
0x58d8: mvn  r0,#0 ; bhs 0x593c ; index >= 2 -> return -1
0x58e0: ldr  r7,[pc,#0x154]     ; pool 0x5a3c = 0x602b3780  (NAND chip descriptor)
0x58e4: add  r2,r5,r6
0x58e8: ldrh r1,[r7,#0xa]       ; unit = descriptor[+0x0A]
0x58ec: cmp  r1,r2 ; blo 0x593c ; unit must be >= offset+length
0x58f4: ldr  r1,[pc,#0x150]    ; pool 0x5a4c = 0x6009a464  (2 x u16 block ids)
0x58f8: add  r4,r1,r4,lsl #1
0x58fc: ldrh r2,[r4]           ; block id = table[index]
0x5900: cmp  r2,#0 ; beq 0x593c
0x5908: ldrh r2,[r1,#2]        ; table[1]
0x590c: ldrh r1,[r1]           ; table[0]
0x5910: add  r0,pc,#0x138      ; -> 0x5a50  "OtpBlk %x %x"
0x5914: blx  0x19254            ; printf("OtpBlk %x %x\n", table[0], table[1])
0x5924: ldrh r0,[r4]           ; block id again
0x5928: ldrh r1,[r7,#0xa]      ; unit
0x592c: uxth r3,r6             ; length
0x5930: mla  r0,r0,r1,r5       ; source address = block_id * unit + offset
0x5934: mov  r1,r8             ; destination
0x5938: bl   0xa178            ; read
```

**Note (`E-213`).** The length operand the reader takes (`r6`/`r3` = `0x200`) is
a **sector count**, not a byte count — the loader converts bytes→sectors with
`>> 9` (`0x13be0`/`0x13be4`) and sectors→bytes with `<< 9` (`0x737c`), so one
read is 512 × 512 B = **256 KiB**. The detailed derivation is in
`research/kernel/LOADER-WINDOW-STAGING.md` §3.2.

So the source address is **`block_id × unit`**, with `block_id` from the
two-entry table at `0x6009a464` and `unit` = `u16` at `+0x0a` of the NAND chip
descriptor at `0x602b3780`. The same descriptor and the same `+0x0a` field are
used by the FTL reader at `0x39dc` (`ldr r0,[pc,#0x934]` → pool `0x4320` =
`0x602b3780`; `ldrh sl,[r0,#0xa]` at `0x39fc`; `bl 0x1a6a4` is an unsigned
divide, i.e. `address ÷ unit`).

**The device is the NAND.** The descriptor pair used here — chip `0x602b3780`
and block-id table `0x6009a464` — is the head of the loader's own device
descriptor table at file `0x7618`: `0x7618: 80 37 2b 60` → `0x602b3780` (chip
descriptor), `0x761c: 64 a4 09 60` → `0x6009a464` (block-id table),
`0x7620: 4e 41 4e 44` → **"NAND"**, `0x7624: 80 c4 2b 60` → `0x602bc480`,
`0x7628: 34 a0 35 60` → `0x6035a034`, `0x762c: 50 a4 09 60` → `0x6009a450`.

The read lands in the loader's flash/FTL layer. The low-level chip driver that
drives the NAND controller window `0x10500000` is at `0x783c` — entered with
`r0 = 0x10500000` (pool `0xd1b8`) **indirectly**: `0x783c` is the target of no
`bl` in the blob, consistent with the repository's note that this layer is
reached through the driver's function-pointer table (`E-161`). `0x783c`
initialises the descriptor `0x6035a034` (`movw r2,#0xa034`) and calls the NAND
driver init at `0xaec8`.

## 5. `OtpBlk 7fe 7ff` (VERIFIED)

* The format string is **`"OtpBlk %x %x\n"`** at file `0x5a50`, referenced from
  `0x5910` (the reader of §4) and from `0x5978` (the sibling helper `0x5940`).
* Its two arguments are **always the same pair**: `u16` at `0x6009a464` and
  `u16` at `0x6009a466` — the two halves of one 32-bit value `0x00007fff`, used
  as two block indices `0x7fe` and `0x7ff`.
* **Two lines are expected**, one per read, and two are seen:
  `research/device/uart/live/console-watch-20261108-160627-clean.log` lines
  49–50 (and `…-clean-boot1.log` 10–11) both read `OtpBlk 7fe 7ff`. The
  earlier, lossy capture `boot-20261108-160448.log` merged them into one
  garbled line — that capture is what the project doc quotes.
* The same table is the **`"OtpBlk = %x"`** search list (`0x7664`, referenced
  from `0x7484`): `0x744c`–`0x7494` walks the two entries and, if one is
  zero, replaces it with a value found by a scan (array at `sp+0x28c`) and
  re-reads it. The sibling helper `0x5940` builds the request struct
  `sp[0]=0xfa00`, `sp[0x10]=table[0]`, `sp[0x20]=table[1]` and reads **4
  bytes** into `0x603497b4` — the Rockchip *system-data / id-block* read, next
  to the string `"SysDataBlkInfo.BlkAddr = %x"` (`0x7678`).

**Does it concern the waveform? Yes — it names the two source blocks of the
bytes the loader puts into the waveform window.** It is not a property of the
waveform; it is the source address. (Both the wav read and the id-block read
use the same block pair.)

## 6. The absolute NAND offset (UNKNOWN)

`unit` is a runtime value: the blob contains no `.data` (§1), so the NAND
descriptor at `0x602b3780` is filled in by the NAND probe at run time and its
`+0x0a` field cannot be read out of the image.

What *is* determined is the shape of the answer: `0x7fe = 2048−2` and
`0x7ff = 2048−1`, so `source(block) = 2048·unit − 2·unit` and
`source(block+1) = 2048·unit − unit` — the two blocks sit immediately
**before** the 2048-unit boundary. Against the device's own partition map
(`mtdparts=` in `research/device/rkflashtool/parameter-block.bin`, byte
offsets = sector×512):

| `unit` | source of block 0x7fe | lands in | source of 0x7ff |
|---|---|---|---|
| `0x200` (512 B) | `0x0ff000` | loader/parameter area | `0x0ff800` |
| `0x800` (2 KiB) | `0x3ff000` | last 4 KiB before **misc** (`0x400000`) | `0x3ff800` |
| `0x1000` (4 KiB) | `0x7fe000` | last 8 KiB before **kernel** (`0x800000`) | `0x7ff000` |
| `0x2000` (8 KiB) | `0xffe000` | last 16 KiB before **boot** (`0x1000000`) | `0xfff000` |
| `0x4000` (16 KiB) | `0x1ff8000` | last 32 KiB before **recovery** (`0x2000000`) | `0x1ffc000` |
| `0x10000` (64 KiB) | `0x7fe0000` | inside **backup** | `0x7ff0000` |
| `0x40000` (256 KiB) | `0x1ff80000` | inside **cache** | `0x1ffc000` |
| `0x200000` (2 MiB) | `0xffc00000` | last 4 MiB of the 4 GiB chip | `0xffe00000` |

**INFERRED, not verified:** if `unit` is the NAND page (2 KiB, Micron
MT29F32G08) or the driver's erase unit (16 KiB, per
`research/rk29-reference/NAND-STORAGE.md`), the source is the tail of the
loader/parameter area just before the **misc** or **recovery** partition.
Those regions hold the Rockchip *system-data / id-block* area, which is what
`OtpBlk` names — so the likelier reading is that this is the **SysData/OTP
area**, not a waveform.

**What would settle it:** a dump of the loader's memory at `0x602b3780` (`u16`
at `+0x0a`) while it runs (UART/ADR breakpoint), or an `rkflashtool r` of the
candidate regions (`0x3ff000`, `0x1ff8000`) checked against the container rule
(**size `u32` at +0** ≤ `0x40000`, `'rkf:v'` at +8, `'Einks'`/`'OED'` at
+0x1C — `tools/kernel-recover/verify_lut_paths.py`,
`crates/platform-rk29/src/waveform.rs`).

> **Correction to a repository script — fixed 2026-11-08.**
> `scripts/scan-flash-waveform.py` set `SIZE_OFFSET = 0x18` and read the size
> from there, although its own `start = index - 8` puts `header[0]` at the
> container's first byte — the size is at **+0**, not `+0x18`, and the kernel
> reads it there (`epd_lut_analying`, `0xC05A0E30`). The script now reads
> **+0**, matching `crates/platform-rk29/src/waveform.rs`. The negative result
> did **not** hinge on the bug: re-running the corrected rule over every dump
> on file (`part-{misc,kernel,boot,recovery,system,user}-head.bin`, both
> `waveform-*.bin` captures, the parameter block and the device kernel) finds
> **no `rkf:v` at all**. The `OED` hit that script reported in `boot`/`recovery`
> was in any case the ASCII string `COOKIE_ECHOED` (`E-149`; bytes at
> `part-boot-head.bin` `0x49760c`). A **full** re-scan with the device is
> still worth a run, now that the rule is the kernel's own.

## 7. The other log lines

| line | format string (file offset) | printed at | fields |
|---|---|---|---|
| `F:32 1061 2 1 24` | `"F:%d %x %x %x %d"` at `0xaa4c` | `0xa7b4`, in the routine at `0xa77c` | `r1` = `u8` at `[0x6035a034+0x13]` (=32); `r2` = `u32` at `[[0x6035a034+4]+4]` (=1061=0x425); `r3` = `u8` at `[0x6035a034+0x50]` (=2); `r4`/`r5` are inherited from the caller (=1, =24). `0x6035a034` is the descriptor the NAND chip init at `0x783c` initialises, i.e. the **flash/NAND info** record — the "F" of the line. The per-field meaning of 32 / 1061 / 2 / 1 / 24 is **UNKNOWN**. |
| `GetRemapTbl flag = 0` | `"GetRemapTbl flag = %d\n"` at `0x6424` | `0x6104`, inside the FTL/remap-table setup | `r1` = `u32` at `sp+0x270` — a flag of the FTL remap-table initialisation; the same routine clears the remap area in `0x1000`/`0x2000`/`0x20`/`0x40`-byte pieces (`0x6114`–`0x617c`). The *semantics* of the flag are **UNKNOWN**; the live value is 0. |
| `En = 0` | the tail of **`"SecureBootEn = %X\n"`** at `0x13abc` (referenced from `0x13970`) | secure-boot check | the capture lost the leading `SecureBoot`; the earlier, intact capture `boot-20261108-160448.log:8` reads `SecureBootEn = 0`. There is **no separate** `"En = %X"` string in the blob. |

## 8. Does the loader deliver the waveform? (Q5)

**Not the whole waveform — and not the container's body.** Within the
loader's code the whole use of `WAV_ADDR` is the handler of §2: parse → print
→ **two 512-byte reads** into the window → print the first word of the first
read. That is **1 KiB** in a 1 MiB window whose LUT container may be up to
`0x40000` bytes, and the container's own rules (size `u32` at **+0**, magic
`'rkf:v'` at +8, vendor tag `'Einks'`/`'OED'` at +0x1C) are **not** checked by
the loader anywhere in this path. On the reading of §3, what the loader puts
at `wav_addr` is the container's **header** — the word it prints is the size
field (`0x9714` = 38 676). The body (weights at +0x6D0, CRC-32 at +size) is
not in the window.

⚠️ **Corrected 2026-11-09 (`E-213`):** the answer to Q5 is now **yes — the
loader delivers the complete container**. The paragraph above is a **unit
misreading**: the two reads are **512 sectors = 256 KiB** each (not 512
bytes), so the window receives **two contiguous 256 KiB chunks** — `wav_addr`
and `wav_addr + 0x40000` — read from **two different NAND blocks** (`0x7FE`
primary, `0x7FF` backup) with identical content. The container (38 676 bytes)
therefore fits inside the first chunk *in full*, weights and CRC-32 included,
and it is measured there at run time (`E-210`). What the loader does **not**
do is *check* the container's rules — that part of the paragraph stands. See
`research/kernel/LOADER-WINDOW-STAGING.md` §0, §3.

**Kernel side (CORROBORATED — established independently of this report;
`E-190`, `research/device/LIVE-CONSOLE-FACTS.md` §6.3).** The factory
kernel's `rk29_ebc_probe` ioremaps the **`ebc buf`** resource
(`0x6BE00000`), asks `get_lut_position()` — a four-instruction stub at
`0xC05A5500` that **returns 1** — and therefore calls
**`epd_lut_from_nand_init(ebc->ebc_buf)`**, never `epd_lut_from_spi_init`
(dead on this board). `epd_lut_from_nand_init` only *analyses* the buffer
(`epd_lut_analying`, `0xC05A0E30`); it does not read the flash itself.

**The two sides agree, and what is left open is on the loader side.** The
loader seeds the window with 1 KiB taken from the two `OtpBlk` units; the
kernel's own NAND path is the only candidate for the container that is really
read, and the SPI-flash hypothesis is dead (`E-190`). This report adds, on the
loader side, *where those 1 KiB come from* and that `WAV_ADDR` is a
destination address rather than a size. **Still UNKNOWN:** the absolute NAND
offset of the two source blocks (§6), and with it whether the two `OtpBlk`
units hold the container's first 512 bytes or only its size field.

⚠️ **Corrected 2026-11-09 (`E-213`):** "1 KiB" is **REJECTED** — a unit
misreading; the loader seeds the window with **two contiguous 256 KiB chunks**
(512 sectors each) from the two `OtpBlk` blocks, and the container's *whole*
body is in the window (measured, `E-210`). The absolute NAND offset of the two
source blocks was settled separately (`E-203`: `0xFFC00000` / `0xFFE00000`)
and the container was read out of exactly there (`E-209`); the second
**UNKNOWN** of the paragraph — whether the blocks hold the container's first
512 bytes or only its size field — is also **closed**: they hold the whole
container. See `research/kernel/LOADER-WINDOW-STAGING.md` §0, §3.

## Open questions

1. **What is `unit`?** (`u16` at `0x602b3780+0x0a`.) Until it is known, the
   absolute NAND offset of the two reads — and hence the partition — is
   **UNKNOWN**. Settled by: a loader memory dump, or `rkflashtool r` of
   `0x3ff000` / `0x1ff8000` / `0xffc00000` checked against the container rule.
2. **What is `0x9714` (`wav = 9714`)?** The loader never interprets the word;
   the kernel's rule does: a container carries its **size as a `u32` at +0**,
   and 38 676 ≤ `0x40000` is consistent with exactly that. So the loader's
   first read is the container's **header** — but only **512 of the 38 676
   bytes** reach the window, so the body (weights at +0x6D0, CRC-32 at
   +size) is still missing. Whether the source block holds the whole
   container and the loader copies only its head, or the block holds only the
   header, is **UNKNOWN** and follows from Q1.
   ⚠️ **Corrected 2026-11-09 (`E-213`):** "only **512 of the 38 676 bytes**
   reach the window" is a **unit slip** — the read is **512 sectors = 256 KiB**,
   so the **whole container** reaches the window, body included, at `+0` and
   again at `+0x40000` (`E-210`); the question is therefore **closed**, and the
   source blocks do hold the whole container. See
   `research/kernel/LOADER-WINDOW-STAGING.md` §0, §3.
3. **Is `0x6be40000` the second read's destination by design?** The two
   source units are adjacent but land 256 KiB apart; nothing in the loader
   explains the fixed `+0x40000`.
   ⚠️ **Corrected 2026-11-09 (`E-213`):** the fixed `+0x40000` **is** explained
   — it is exactly the byte length of one read (`0x200` sectors × 512 B), so the
   two chunks are **contiguous** and tile the window from its base. The
   *design intent* behind that layout is still **UNKNOWN**. See
   `research/kernel/LOADER-WINDOW-STAGING.md` §2.1, §3.4.
4. **Why does the OTP/SysData read use the waveform window as its buffer?**
   Either `WAV_ADDR` is the loader's scratch area by convention, or the
   loader intends a structure to be assembled there.
5. **Is anything else in the loader writing into `0x6be00000`?** `WAV_ADDR`
   is the only source of that address and the handler of §2 its only reader,
   so — within the loader — no. Not re-checked for the *USB plug*
   (`rk29usbplug.dec.bin`), a different binary that does not contain the
   `WAV_ADDR` tag.
   ⚠️ **Corrected 2026-11-09 (`E-213`):** the "no" holds only for the **NAND**
   writes: the two calls to the reader `0x58c0` are the *only* code that
   writes the window out of NAND. A **second writer** is still **UNKNOWN** —
   the window also holds the RKFW resource slots (`+0x84800`, `+0xE3800`),
   and no `RKFW`/`.rkl`/logo string occurs in the four recovered loader blobs.
   See `research/kernel/LOADER-WINDOW-STAGING.md` §4.
6. **The `mtdparts` path is untouched by this.** If the waveform really lives
   in a named partition, the loader does not fetch it there, and the
   `epd_lut_from_nand_init` path in the kernel becomes the only candidate.
