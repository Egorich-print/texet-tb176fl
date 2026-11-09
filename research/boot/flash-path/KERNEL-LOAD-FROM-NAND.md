# Flash-path kernel load: where the kernel comes from and how it is checked

**Object.** `FlashBoot.dec.bin` — the Rockchip RK29xx flash-bootloader stage carved
out of `teXet_TB-176FL_firmware_v1.0.img` (SHA-256 `02efef9d2a348eb55156013b9a8fb75fe1b9257162ab54feec785638b82264c1`,
per `research/boot/RAM-BOOT-PAYLOADS.md` / `/tmp/loader-out/loader-facts.json`).
111 104 bytes; every address in this document is a **file offset in that blob**
(the blob is a flat image, so file offset == load address in the loader's own
address space).

**Companion document.** `research/boot/flash-path/HANDOVER-IN-FLASH-PATH.md`
covers the register values at `bx ip` (`0x179d4`) and the ATAG list. This
document covers **what is read from NAND, in what order, how it is validated, and
where it is copied** — and it reaches a different entry address than the
companion document for one of the three start paths (§3.6).

**No hardware was touched.** All conclusions come from static analysis of the
decrypted blob plus the already-dumped read-only partition images in
`research/device/rkflashtool/` (dumped 2026-11-04). No `rkflashtool` verb was
issued during this work; in particular no writing verb was issued at any time.

---

## 1. Question and method

**Question.** On the loader's **flash path** (no USB, no RAM-boot): which
partition(s) does it open, what exactly does it read out of them, what does it
check before jumping, and where does it put the result?

### 1.1 Method

| step | tool | note |
|---|---|---|
| linear sweep | `capstone 5.0.7` (ARM, little-endian), `skipdata` on | data/pool regions are not code |
| cross-check | `rizin -a arm -b 32` | every quoted instruction was decoded by **two** independent decoders and agreed |
| literal pools | custom decoder: every `ldr rX,[pc,#imm]` resolved to its pool slot + value | the pool sits between code and data throughout the blob |
| call graph | custom `bl`/`b` census | identifies the three `start_linux` call sites and their callers |
| **live cross-check** | recompute the loader's own SHA-1 over the dumped `boot` partition | **the recomputed digest equals the image's stored `id[8]` byte-for-byte** — see §3.5, §4.2 |

Helpers used: `/tmp/exec-sdram/{armdis,ldrefs,calls,structrefs}.py` plus a new
`xref.py` (finds code references to a given string/data offset).

### 1.2 The answer in one paragraph

The loader does **not** take the kernel from the `kernel` partition in the
ordinary case. It opens the **`boot`** partition first, finds an **Android boot
image** there (`"ANDROID!"`), reads the kernel payload and the ramdisk out of
it into the addresses *the image itself names* (`kernel_addr` = `0x60408000`,
`ramdisk_addr` = `0x62000000`), verifies the image with a **SHA-1 over the
kernel bytes, the ramdisk bytes and eleven header words, compared against the
image's own `id[8]` field at header+0x240**, and jumps to `kernel_addr`. Only if
the `boot` partition fails does it fall back to **`recovery`**. The **`kernel`**
partition is opened *last* and is expected to hold the *same kind of image*; with
the page-index table that is currently on the device it fails the magic check and
aborts the boot (§3.7). The partition is found **by name**, out of the
`mtdparts=` string parsed from the parameter block's `CMDLINE:` — there is no
hard-coded partition offset anywhere in the loader.

---

## 2. Evidence table

Labels: **VERIFIED** = read directly out of the instruction bytes or reproduced
by computation; **CORROBORATED** = independently confirmed by a second source
(the live partition dump); **INFERRED** = follows from the bytes but needs one
unverified premise; **HYPOTHESIS** = plausible, not proven; **UNKNOWN** = the
bytes do not decide it.

| # | claim | label | address / offset | source bytes / derivation |
|---|---|---|---|---|
| 1 | The loader parses `mtdparts=` out of the parameter block's `CMDLINE:` and builds a partition table from it | VERIFIED | `0x16b44` (parser), `0x15bac` (caller) | `0x16b7c add r1,pc,#0xa0` → `0x16c24` = `"%s=%s:"`; `0x16b74 add r2,pc,#0x9c` → `0x16c18` = `"mtdparts"`; `0x16b90 blx 0x195b8` (strstr) on `param+0x30` (CMDLINE) |
| 2 | Partitions are looked up **by name**, not by a compiled-in offset | VERIFIED | `0x15a94` | `0x15ac0 add r1,r0,#0x44` (entry name) → `0x15ac8 bl 0x19994` (strcmp) against the requested name; `0x15ad0 moveq r0,r4` returns the index |
| 3 | The name table is `"initrd="`, `"misc"`, `"kernel"`, `"boot"`, `"recovery"`, `"system"`, `"backup"`, `"snapshot"` | VERIFIED | `0x15d74 … 0x15db7` | bytes: `69 6e 69 74 72 64 3d 00` / `6d 69 73 63 00` / `6b 65 72 6e 65 6c 00` / `62 6f 6f 74 00` / `72 65 63 6f 76 65 72 79 00` / `73 79 73 74 65 6d 00` / `62 61 63 6b 75 70 00` / `73 6e 61 70 73 68 6f 74 00` |
| 4 | The loader resolves and stores the index of every partition it will ever need | VERIFIED | `0x15be4`…`0x15c50` | `0x15be4 add r1,pc,#0x190`→`"misc"`→`[r4,#0x3e4]`; `0x15bf4`→`"kernel"`→`[r4,#0x3e8]`; `0x15c04`→`"boot"`→`[r4,#0x3ec]`; `0x15c14`→`"recovery"`→`[r4,#0x3f0]`; `0x15c24`→`"system"`→`[r4,#0x3f4]`; `0x15c34`→`"backup"`→`[r4,#0x3f8]`; `0x15c44`→`"snapshot"`→`[r4,#0x3fc]` |
| 5 | A partition entry is 44 bytes: `name[0x20]`, `size` at +0x20, **offset** at +0x24; the table lives at `param+0x10030`, entries from `param+0x10074` | VERIFIED | `0x15ab4`–`0x15ac0`, `0x15ba0`–`0x15bc0`, `0x184ac` | entry stride `add r0,r0,r0,lsl #3` (=11) then `lsl #2` (=44); `0x184ac ldr r0,[r7,#0x24]` is used as the **flash read offset**; `0x15c70 ldrd r0,r1,[r0,#0x94]` reads +0x20/+0x24 and adds them (= end of the `backup` partition = 0x18000+0x78000 = 0x90000 = the start of `cache`) |
| 6 | mtdparts numbers are **512-byte sectors** | VERIFIED + CORROBORATED | `0x18538 add r0,r0,r2,lsr #9` | a byte count is converted to sectors by `>>9` before being added to a read offset; `kernel` = 0x4000 sectors = 8 MiB and offset 0x4000 sectors = 8 MiB, matching the device's `kernel` partition (8 388 608 B) |
| 7 | Flash reads go through a runtime-registered device table at RAM `0x6009a418`; `+0x18` = read, `+0x1c` = write | VERIFIED | `0x1450` (read), `0x149c` (write) | `0x1468 ldr r4,[r1,#0x18]`; `0x14b4 ldr r4,[r1,#0x1c]`; both then `bx ip` to the registered pointer with `(dev_type, arg0, arg1, count)` |
| 8 | The SDM layer below that works in **512-byte sectors (LBA)** and range-checks against the partition size | VERIFIED | `0xd784` (SDM_Read), `0xe7f0` (inner), `0xe848`–`0xe858` | `0xd7e0 add r1,r0,r6` (lba + device base); `0xe84c cmp r2,r5` / `0xe850 addhs r0,r7,r5` / `0xe858 bhs` → rejects a read that runs past `[entry+0x34]` |
| 9 | The chunked copy helper advances the **flash LBA by `chunk` sectors** and the **RAM buffer by `chunk*512` bytes** | VERIFIED | `0x17a4c` | `0x17a94 addeq r6,r6,r5` (LBA += chunk) and `0x17a98 addeq r7,r7,r5,lsl #9` (buffer += chunk×512); the chunk cap is `0x4000` (`0x17a68 cmp r4,#0x4000`) |
| 10 | The flash-boot function is `0x187e0`; it opens **`boot`**, then **`recovery`** on failure, then always **`kernel`** | VERIFIED | `0x187e0`, `0x188b4`, `0x18894`, `0x188ec` | `0x188bc ldr r1,[r5,#0x3ec]` (boot index) → `0x188c4 bl 0x186dc`; on failure `0x188cc bne` → `0x1889c ldr r1,[r5,#0x3f0]` (recovery index) → `0x188a4 bl 0x186dc`; then `0x188f4 ldr r1,[r5,#0x3e8]` (kernel index) → `0x188fc bl 0x186dc` |
| 11 | There is a fourth path: if the CMDLINE contains a runtime string at RAM `0x6009a814`, the loader **skips** `boot`/`recovery` and loads only `kernel` | VERIFIED (mechanism) / UNKNOWN (the string) | `0x187f4`–`0x18808` | `0x187f4 add r1,pc,#0x150` → pool `0x18954` = `0x6009a814`; `0x187fc blx 0x195b8` (strstr) on `param+0x30`; `0x18808 bne 0x188ec` |
| 12 | The image is recognised by a **magic** at the partition start: `"KRNL"`, `"ANDROID!"`, `"2908"` or `"2906"`; anything else is rejected with `2908E:Invaid tag(0x%08X)!` | VERIFIED | `0x181a0`–`0x181c0`, `0x1829c`, `0x182ec`–`0x1830c` | pool `0x183e4` = `0x4c4e524b` ("KRNL"); `0x181b8 add r1,pc,#0x228` → `0x183e8` = `"ANDROID!"` (`0x181c0 blx 0x195e4`, memcmp, len 8); pool `0x18400` = `0x38303932` ("2908") and `+0xfe000000` → `0x36303932` ("2906"); error string at `0x18404` |
| 13 | The recognised header is the **Android boot image** (magic, kernel_size/addr, ramdisk_size/addr, …, `id[8]` at +0x240) | VERIFIED + CORROBORATED | `0x18230`–`0x1825c` | `0x18238 ldr r2,[r4,#0x10]` (ramdisk_size), `0x18254 ldr r1,[r4,#0x14]` (ramdisk_addr), `0x17d70 add r1,r4,#0x10` (ramdisk_size field) — i.e. offsets 0x08/0x0c/0x10/0x14 are read as kernel_size/kernel_addr/ramdisk_size/ramdisk_addr; the live `boot` dump decodes exactly that way |
| 14 | The kernel payload starts **one boot page** (16 KiB) into the partition, and the ramdisk after the kernel's pages | VERIFIED + CORROBORATED | `0x17e78 add r1,r0,#0x20` (kernel LBA = part+0x20 sectors); `0x17e74 add r0,r8,r6` (ramdisk LBA = part + kernel_sectors) | 0x20 sectors = 16 384 B = the `page_size` 0x4000 in the live header; the live boot image's kernel starts at file 0x4000 and its ramdisk at 0x51c000 (= 0x4000 + 326 pages) |
| 15 | Sizes are rounded **up to 16 KiB** and expressed in 512-byte sectors | VERIFIED | `0x17e08`–`0x17e20`, `0x1823c`–`0x18250` | `add r1,r1,r0(0x3fff); lsr r1,r1,#0xe; lsl r6,r1,#5` → `ceil(size/0x4000)*32` sectors |
| 16 | Both load addresses are range-checked to lie in `[0x60000000, 0xa0000000]` | VERIFIED | `0x17d60` (called from `0x17e28` and `0x18264`) | `0x17d98 cmp r1,#0x60000000` / `0x17d8c cmp r1,#0xa0000000` on `hdr[0xc]` and `hdr[0x14]` |
| 17 | The image is authenticated with **SHA-1 over the loaded data**, compared against the image's own `id[8]` at header+0x240 | VERIFIED | `0x17c3c` (checker), `0x1297c`/`0x129b4`/`0x12a60` (SHA-1) | `0x12a78 mov r2,#0x14` (20-byte digest), `0x12b18`–`0x12b48` big-endian word→byte store; the checker compares **eight** u32 at `sp+0x60` against `entry+0x240` (`0x17d30`–`0x17d54`) |
| 18 | The SHA-1 recipe, as computed by the loader | VERIFIED (reproduced bit-exactly) | `0x17c60`–`0x17d0c` | see §4.2 — **recomputing it over the live `boot` dump reproduces `id[8]` exactly** |
| 19 | A failed SHA-1 prints `SHA ERROR!` and aborts with −3 | VERIFIED | `0x17ed0` (string `0x18140`), `0x17ed8 mvn r0,#3` | `0x17ea4 bl 0x17c3c`; `0x17ea8 cmp r0,#0; beq 0x17ed0` |
| 20 | A second, Rockchip-specific signature block may exist at header+0x400 (`"SIGN"`), whose payload at +0x408 must equal the one at +0x240 | VERIFIED | `0x181e0`–`0x1820c` | `ldr r1,[pc,#0x20c]` → pool `0x183f8` = `0x4e474953` ("SIGN"); `0x18204 bl 0x139e8` (memcmp) of `hdr+0x408` vs `hdr+0x240`, length from `hdr[0x404]`. **The live image has zeros there, so this block is absent on this device** |
| 21 | The legacy `"KRNL"`/`"2908"` image format is a *different* header: the loader copies 0x7f8 header bytes to the destination and verifies a **CRC-32** over the whole loaded blob, CRC in the last 4 bytes | VERIFIED | `0x18348`–`0x183a4`, `0x13824`, `0x137ec` | `0x18364 bl 0xd14c` (memcpy of 0x7f8 bytes); `0x1839c bl 0x13824`; `0x13844 ldrb r3,[r0,r2]` builds the trailing u32 big-endian and `0x137ec` is the standard reflected CRC-32 table loop |
| 22 | The kernel **entry address** on the Android path is the image's own `kernel_addr` (`hdr[0xc]`), *not* the parameter block | VERIFIED | `0x17ec0 ldr r0,[r4,#0xc]` → `0x17ec4 bl 0x178bc` | the copy target is the same field: `0x17e54 ldr r0,[r4,#0xc]` → `0x17e58 bl 0x17a4c` |
| 23 | The `kernel`-partition path instead uses the parameter block's **KERNEL_IMG** as destination/entry | VERIFIED | `0x188ec ldr r2,[r4,#0x10]`; `0x18918 ldr r0,[r4,#0x10]` → `0x1891c bl 0x178bc` | `KERNEL_IMG` is parsed from the `KERNEL_IMG:` line at `0x160f8`→`0x16108 str r0,[r4,#0x10]`; value on this board `0x60408000` |
| 24 | The `boot`/`recovery` partitions are loaded to the address parsed from the CMDLINE's `initrd=ADDR,SIZE` | VERIFIED | `0x15ae0` (`0x15b64 str r0,[r4,#0x24]` = address, `0x15b6c str r0,[r4,#0x20]` = size), used at `0x18894`/`0x188b4` `ldr r2,[r4,#0x24]` | `0x15b34 add r1,pc,#0x238` → `0x15d74` = `"initrd="`; `0x15b38 bl 0x196c4` (strncmp, 7); `0x15b60 bl 0x16714` (hex parse) |
| 25 | MACHINE (u16) and the ATAG base come from the parameter block, not from the image | VERIFIED | `0x18914 ldrh r1,[r4,#4]`, `0x1890c ldr r2,[r4,#8]` | see the companion document `HANDOVER-IN-FLASH-PATH.md` §2 |
| 26 | The ATAG list the loader writes is `{size_in_words, tag, data}` — size **first** | VERIFIED | `0x1793c str r0,[r4]` (5) then `0x17934 str r0,[r4,#4]` (0x54410001 = ATAG_CORE) | first entry is 5 words = 0x14 bytes and the next entry starts at +0x14 (`0x1794c str r1,[r5,#8]`) |
| 27 | The `kernel` partition's first 32-bit word on the live device is `0x00000000` → **no** accepted magic | VERIFIED (blob) + CORROBORATED (dump) | `0x181a0`–`0x181c0` | `research/device/rkflashtool/part-kernel-head.bin` bytes 0x00: `00 00 00 00 01 00 00 00 …` |
| 28 | The `kernel` partition holds **no** image the loader can use: four identical 2048-entry u32 tables (values 0…2047) at 0x0/0x200000/0x400000/0x600000, everything else `0xFF` | VERIFIED (dump) | live dump, not the blob | `part-kernel-head.bin`: non-`0xFF` regions are only (0,1020),(1021,1023),(2045,1023)… i.e. 8 KiB blocks at 0x0, 0x200000, 0x400000, 0x600000; the value sequence is `u32[i] = i` for i = 0…2047 |
| 29 | The `boot` and `recovery` partitions carry **the same Android boot image header**, differing only in `ramdisk_size` | VERIFIED (dump) | live dump | `part-boot-head.bin` `ramdisk_size=0x000a35c0`; `part-recovery-head.bin` `ramdisk_size=0x005132f2`; both `kernel_size=0x00517828`, `kernel_addr=0x60408000`, `ramdisk_addr=0x62000000`, `tags_addr=0x60088000`, `page_size=0x4000` |
| 30 | The `boot` image's kernel payload is **raw ARM code**, not a `"2908"`/`"2906"`-magic uImage | VERIFIED (dump) | live dump | `part-boot-head.bin` at 0x4000: `d3 f0 21 e3 10 9f 10 ee …` = `0xe321f0d3` (ARM `mov r2,#0x4c`), so the `"2908"` probe at `0x1829c` fails and the generic path is taken |
| 31 | The exact byte-level contract of the registered device read function (bytes vs sectors for the count; the role of the `arg0` pointer) | UNKNOWN | `0x1450` | the function pointer lives in RAM (`[0x6009a418]+0x18`) and is only known at run time. The **kernel path is unambiguous** (the 4-byte magic read at `0x18194` must fetch the whole 0x408-byte header for the `id[8]`/SIGN checks to work ⇒ the count is in **sectors**), but one call site (`0x18584`, the legacy "simple" path) does not fit that reading |

---

## 3. The load path, step by step

### 3.1 Boot order

```
0x187e0  flash_boot(param)                       # param @ 0x6035ba60 (pool 0x18e10)
  │
  ├─ 0x187f4  strstr(CMDLINE, <string @ RAM 0x6009a814>)
  │     └─ if found ─────────────────────────────────────────────┐
  │                                                               │
  ├─ 0x188b4  load_partition("boot",     dest = param+0x24)     │   (param+0x24 is the
  │     │                                  = CMDLINE initrd addr  │    legacy-path dest;
  │     │                                                        │    the Android path
  │     │                                                        │    uses the image's
  │     │                                                        │    own addresses)
  │     ├─ success ───────────────────────────────────────────┐   │
  │     └─ failure → 0x188d0: set the "recover" flag, re-parse mtdparts (0x16b44) │
  │                    └─ 0x18894 load_partition("recovery", dest = param+0x24) │
  │                          ├─ success ─────────────────────────┤  │
  │                          └─ failure → return error (no jump) │  │
  │                                                              │  │
  └──────────────────────────────────────────────────────────────┴──┴──┐
                                                                        ▼
                                              0x188ec load_partition("kernel", dest = param+0x10 = KERNEL_IMG)
                                                     ├─ failure → return -1, **no kernel jump**
                                                     └─ success → 0x1891c start_linux(KERNEL_IMG, MACHINE, ATAG, CMDLINE)
```

* `boot` is tried **first**; `recovery` only as a fallback (`0x188cc` /
  `0x188a8`); `kernel` is always last and its failure aborts the boot
  (`0x18900`/`0x18904`).
* The `boot`/`recovery` destination is `param+0x24` = the address parsed from
  the CMDLINE's `initrd=0x62000000,0x800000` (`0x15b64`). The `kernel`
  destination is `param+0x10` = `KERNEL_IMG` = `0x60408000` (`0x16108`).
* `load_partition` = `0x186dc`: if the destination is 0 it takes a legacy
  "simple" path (`0x185e8`); otherwise the Android path (`0x1816c`).

### 3.2 How the partition is located — by name, from the CMDLINE

1. `0x15bac` → `0x169b8` scans the parameter block's `CMDLINE:` string
   (`param+0x30`) for `"mtdparts="` (`0x169f0` → `0x16a88`).
2. `0x16b44` splits it into entries `"0x%08X@0x%08X(%s),"`
   (`0x16bcc` → `0x16c38`) and stores each as a 44-byte entry:
   `name[0x20]`, `size` at +0x20, `offset` at +0x24, in the table at
   `param+0x10074` (`0x16ba0`–`0x16bb8`). The count lives at
   `param+0x10070` (`0x15bc0 str r0,[r4,#0x70]`).
3. `0x15a94` resolves a name → index by `strcmp` over that table.
4. `0x15bac` then resolves and stores the indices of
   `misc`/`kernel`/`boot`/`recovery`/`system`/`backup`/`snapshot`
   (§2 row 4).

⇒ **No partition offset is compiled into the loader.** Renaming or reordering
the mtdparts changes what the loader opens; a partition that is not in the
mtdparts string is not reachable at all (the name lookup returns −1).

### 3.3 What is read

`0x1816c` (the Android path) reads **one 4-sector block = 2048 bytes** at the
partition's start LBA (`0x18194`) into a scratch buffer at RAM `0x6037bf5c`.
2048 bytes is exactly what is needed: the Android header is 0x660 bytes and the
optional Rockchip `"SIGN"` block lives at 0x400–0x428.

From that header the loader derives:

| quantity | from | conversion |
|---|---|---|
| kernel sectors | `hdr[0x08]` kernel_size | `ceil(size/0x4000)*32` sectors (`0x17e08`–`0x17e10`) |
| ramdisk sectors | `hdr[0x10]` ramdisk_size | same (`0x17e14`–`0x17e20`) |
| kernel LBA | partition LBA + 0x20 | one 16 KiB page (`0x17e78`) |
| ramdisk LBA | partition LBA + kernel_sectors + 0x20 | (`0x17e74`–`0x17e78`) |
| kernel RAM address | `hdr[0x0c]` kernel_addr | range-checked (`0x17d60`) |
| ramdisk RAM address | `hdr[0x14]` ramdisk_addr | range-checked (`0x17d60`) |

The actual transfers are the chunked copies `0x17a4c` (≤ 0x4000 sectors per
chunk), called at `0x17e58` (kernel) and `0x17e80` (ramdisk).

So the loader reads **exactly the kernel and the ramdisk as sized by the
image header** — not the whole partition, and not a fixed length.

### 3.4 Validation

Two independent checks exist, and they belong to *different* image formats.

**(a) Android boot image — SHA-1 over the loaded data.** `0x17c3c` computes a
SHA-1 (`0x1297c` init, `0x129b4` update, `0x12a60` final → 20 bytes) over the
kernel bytes *in RAM*, the ramdisk bytes *in RAM* and eleven header words, and
compares it with the image's own `id[8]` field at **header+0x240**
(`0x17d30`–`0x17d54` compare eight u32; the digest is 20 bytes, so the last
12 bytes of the compared range must be zero — and they are, in the live image).
On mismatch: `SHA ERROR!` and the boot is aborted with −3 (`0x17ed0`).

**(b) Legacy `"KRNL"`/`"2908"` image — CRC-32.** `0x18348`–`0x183a4`: the loader
copies 0x7f8 header bytes to the destination, then checks a CRC-32
(`0x13824` → table loop at `0x137ec`, standard reflected CRC-32) over the whole
loaded blob, with the CRC stored big-endian in the **last 4 bytes**. On
mismatch: `E:CRC failed!` (`0x1841c`).

**(c) Optional Rockchip signature block.** `0x181e0`–`0x1820c`: if the header
carries `"SIGN"` at +0x400 with a length at +0x404, the bytes at +0x408 must
equal those at +0x240. **Absent on this device** (those bytes are zero in the
live image) — so the loader's own `id[8]` SHA-1 is the only integrity check
that actually runs here.

### 3.5 The jump

* Android path: `0x17df0` → `0x17ec0 ldr r0,[r4,#0xc]` (the image's
  `kernel_addr`) → `0x17ec4 bl 0x178bc` (`start_linux`).
* Legacy path: `0x183c0 mov r0,sl` → `0x183c4 bl 0x178bc`, where `sl` is the
  destination passed in (KERNEL_IMG for the `kernel` partition).
* `kernel`-partition path: `0x18918 ldr r0,[r4,#0x10]` → `0x1891c bl 0x178bc`.

`start_linux` (`0x178bc`) then: prints ` %d Starting kernel...@0x%x`
(`0x17914` → `0x17b50`), writes the ATAG list **into the buffer it is given**
(`{size, ATAG_CORE=0x54410001}` then `{size, ATAG_CMDLINE=0x54410009, text}`
then a terminator), and transfers with `msr cpsr_c,#0xd3` and `bx ip` at
`0x179d4` with `r0=0`, `r1=MACHINE`, `r2=ATAG base`, `ip=kernel entry`
(see `HANDOVER-IN-FLASH-PATH.md` §2–§3).

### 3.6 Where the image's addresses win over the parameter block's

| field | source on the Android path | source on the `kernel`-partition path |
|---|---|---|
| kernel load address & entry | **`hdr[0x0c]`** (the image's own `kernel_addr`) | `param+0x10` = `KERNEL_IMG` — *unless* the partition also holds an Android image, in which case the image's `kernel_addr` wins again |
| ramdisk address | **`hdr[0x14]`** | same |
| ATAG base | `param+0x08` (0x60000800) | same |
| MACHINE | `param+0x04` (2929) | same |
| CMDLINE | `param+0x30` | same |

On this board `hdr[0x0c] == KERNEL_IMG == 0x60408000` and
`hdr[0x14] == initrd address == 0x62000000`, so the two sources agree — but
the code path proves the **image's** addresses are the ones obeyed.

### 3.7 What this means for the device as it stands today

* `boot` holds a valid Android boot image → the loader would copy the kernel to
  `0x60408000` and the ramdisk to `0x62000000`, verify the SHA-1, and jump.
* `recovery` holds the same kind of image (different ramdisk) → the fallback
  works.
* `kernel` holds **no image**: its first word is `0x00000000`, which matches
  none of the four accepted magics → `0x18304` prints
  `2908E:Invaid tag(0x00000000)!` and the load returns −1 → `0x18904` returns
  before `start_linux` → **the loader never jumps to a kernel**.
  The `boot` image it had already staged at `0x60408000` is simply abandoned.

> **Correction, verified independently (2026-11-09, parent's own
> disassembly).** The last sentence above reads as if the board could never
> boot — it can, and does. The `kernel` route at `0x188ec` is a **separate
> legacy path**, not the continuation of the Android one: the Android loader
> **jumps from inside itself** and never returns. At the tail of that path:
>
> ```text
> 0x17eb0: bl   #0x10e8            ; pre-jump preparation
> 0x17eb4: ldr  r2, [r5, #8]       ; ATAG base
> 0x17eb8: add  r3, r5, #0x30      ; CMDLINE
> 0x17ebc: ldrh r1, [r5, #4]       ; MACHINE
> 0x17ec0: ldr  r0, [r4, #0xc]     ; hdr[0x0c] — the IMAGE's own kernel_addr
> 0x17ec4: bl   #0x178bc           ; start_linux — never returns
> 0x17ec8: mvn  r0, #4             ; (unreachable) return −4
> 0x17ed0: add  r0, pc, #0x268     ; the error message ("SHA ERROR!")
> 0x17ed4: blx  #0x19254
> 0x17ed8: mvn  r0, #3             ; return −3  ← the SHA mismatch exits here
> ```
>
> So the live order is: `boot` is loaded, its kernel is copied to
> **its own** `kernel_addr`, the SHA-1 is checked, and `start_linux` is called
> **from inside the Android path** — the `kernel` partition at `0x188ec` is
> never reached. The live boot log agrees: it contains **no** `2908E:Invaid
> tag`, no `Can't find part`, no `SHA ERROR` and no `Load failed` — the
> loader goes straight from `wav = 9714` to
> `837315 Starting kernel...@0x60408000` (`E-225`).
>
> **⇒ the practical consequence for us:** our image in `boot` is enough for
> the board to run our kernel, and if our image is *rejected* the loader
> returns −3, the caller at `0x188c8` sees the failure, sets the recover flag
> and tries the **`recovery`** partition — which holds the factory image.
> A bad write therefore degrades to "the book boots Android from recovery",
> not to a brick.
* The `kernel` partition's four 2048-entry u32 tables (`u32[i] = i`) are a
  **sparse/block map for some other consumer**; this loader has **no code path
  that interprets them** (it only ever reads the partition's first sector and
  expects an image magic there).

⇒ Either the board is normally booted by a *different* stage (the real
Rockchip second-stage bootloader, which is what the `kernel` partition's sparse
map is for), or the `kernel` partition on this unit was written by an OTA tool
in a format this loader does not consume. **Which of the two is true is
UNKNOWN** (§6).

---

## 4. Image format

### 4.1 The header the loader recognises

The "ANDROID!" magic at offset 0 identifies the classic Android boot image
header, with Rockchip's page size of 16 KiB:

| offset | size | field | used by the loader at |
|---|---|---|---|
| 0x000 | 8 | `magic` = `"ANDROID!"` | `0x181b8` (memcmp, 8 bytes) |
| 0x008 | 4 | `kernel_size` | `0x18230`, `0x17e00` |
| 0x00c | 4 | `kernel_addr` (RAM) | `0x17e54`, `0x17ec0` (entry point) |
| 0x010 | 4 | `ramdisk_size` | `0x18238`, `0x17e14` |
| 0x014 | 4 | `ramdisk_addr` (RAM) | `0x18254`, `0x17e7c` |
| 0x018 | 4 | `second_size` | `0x17ca0` (hashed as a length) |
| 0x01c | 4 | `second_addr` | — |
| 0x020 | 4 | `tags_addr` | `0x17cc4` (hashed) |
| 0x024 | 4 | `page_size` (0x4000) | `0x17cd4` (hashed) |
| 0x028 | 4 | `dt_size` | `0x17ce4` (hashed, 8 bytes with 0x02c) |
| 0x02c | 4 | `unused` | `0x17ce4` (hashed) |
| 0x030 | 16 | `name` | `0x17cf4` (hashed) |
| 0x040 | 512 | `cmdline` | `0x17d04` (hashed) |
| **0x240** | **32** | **`id[8]` — SHA-1 (20 B) + 12 zero bytes** | `0x17d38` (compared) |
| 0x260 | 1024 | `extra_cmdline` (stock Android) | **not hashed** |
| 0x400 | 4 | optional Rockchip `"SIGN"` | `0x181e4` (checked) |
| 0x404 | 4 | signature length | `0x181f8` |
| 0x408 | … | signature bytes (must equal +0x240) | `0x18204` |

Payload layout in the partition: the header occupies **page 0** (16 KiB);
the **kernel** starts at byte 0x4000 and occupies
`ceil(kernel_size/0x4000)` pages; the **ramdisk** starts at the next page and
occupies `ceil(ramdisk_size/0x4000)` pages.

### 4.2 The SHA-1 recipe — as the loader computes it, reproduced bit-exactly

`0x17c60`–`0x17d0c` feeds SHA-1 in this order:

```
SHA1( kernel_bytes[kernel_size]              # the loaded image, at hdr[0x0c]
   || u32le(kernel_size)                      # hdr[0x08..0x0c]
   || ramdisk_bytes[ramdisk_size]             # the loaded image, at hdr[0x14]
   || u32le(ramdisk_size)                     # hdr[0x10..0x14]
   || u32le(second_size)                      # hdr[0x18..0x1c]  (length may be 0)
   || u32le(tags_addr)                        # hdr[0x20..0x24]
   || u32le(page_size)                        # hdr[0x24..0x28]
   || hdr[0x28..0x30]                         # dt_size + unused
   || hdr[0x30..0x40]                         # name[16]
   || hdr[0x40..0x240]                        # cmdline[512]
) == hdr[0x240..0x254]                        # id[0..4]
```

**Reproduced on the live `boot` image** (2026-11-04 dump, read-only):

```
kernel_size 0x517828, kernel at file 0x4000, 326 pages
ramdisk_size 0xa35c0, ramdisk at file 0x51c000
stored  id[0:20] = 1c58b3d5fcecb4329b9b1a099be7e45721bf8a68
recomputed digest = 1c58b3d5fcecb4329b9b1a099be7e45721bf8a68   ← MATCH
```

The stock-Android recipe (hash the *size/address words* instead of the data)
does **not** match (`d79c3e86…`) — this loader hashes the **image bytes**.
The recipe is also order-sensitive: dropping the `cmdline` block changes the
digest (`ddc9cf85…`).

### 4.3 The legacy `"KRNL"`/`"2908"` format (for completeness)

`0x18348`–`0x183a4`: a 0x800-byte header whose first word is the magic, whose
word at +0x04 is the total length, whose bytes +0x08…+0x800 are copied
verbatim to the destination, followed by the payload; the whole blob is then
CRC-32-checked with the CRC in its last four bytes. **This format is not what
is on the device** (the live partitions are Android images).

---

## 5. What this implies for replacing the kernel with our own

1. **You do not touch the `kernel` partition.** The loader expects an *image*
   there (magic at offset 0) and today rejects what is there. Replacing the
   `kernel` partition with our own image would work only if we produce a
   correct image — but the partition the system actually boots from is
   **`boot`**.
2. **The unit that must match is the `boot` partition, formatted as an Android
   boot image** with the Rockchip layout:
   * `magic[8] = "ANDROID!"` at 0;
   * `kernel_size`/`kernel_addr` = **0x60408000** (must stay in
     `[0x60000000,0xa0000000]`, `0x17d98`);
   * `ramdisk_size`/`ramdisk_addr` = **0x62000000** (same range check);
   * `tags_addr` = 0x60088000 (hashed, but not otherwise used by the loader);
   * `page_size` = **0x4000** (16 KiB) — the loader rounds the payload sizes up
     to 16 KiB and starts the payload at byte 0x4000; a different page size
     would desynchronise the ramdisk offset;
   * `second_size = 0` (the loader hashes `second_size` bytes at address 0 when
     it is non-zero — leave it 0);
   * `name[16]`, `cmdline[512]` — hashed, so they must match what we sign.
3. **The SHA-1 in `id[8]` must be recomputed with the Rockchip recipe of §4.2**,
   over the *data we actually ship* (kernel bytes, then ramdisk bytes) — not
   with `mkbootimg`'s stock recipe, and not over the header's size/address
   words. `extra_cmdline` (0x260–0x660) is **not** hashed, so it can be
   changed freely; everything from 0x08 to 0x240 is hashed except
   `second_addr`/`dt_size` semantics as listed.
4. **The 12 bytes after the digest** (`id[5..7]`, header 0x254–0x260) must be
   zero: the loader compares **eight** u32 (32 bytes) against the computed
   20-byte digest.
5. **The kernel payload is copied byte-for-byte to `hdr[0x0c]` and the loader
   jumps to that same address** (`0x17e58` copies; `0x17ec0`/`0x17ec4` jump).
   There is no ELF/uImage unpacking on this path: the bytes at
   `kernel_addr` must *be* the entry code. The live image ships raw ARM code
   there (`0xe321f0d3` = `mov r2,#0x4c` at file 0x4000), not a zImage with an
   `HdrS` header — a zImage would need its decompressor offset honoured by
   whatever jumps, and this loader does not. The loader only probes the first
   four payload bytes for `"2908"`/`"2906"` (`0x1829c`) to choose between two
   sub-paths; the live payload matches neither, so the generic path runs.
6. **The ramdisk must be present and its size exact**, because its bytes are
   hashed from RAM (`hdr[0x14]`) after being copied there.
7. **The parameter block's `KERNEL_IMG` should stay 0x60408000** even though
   the Android path takes the entry address from the image: the `kernel`
   partition path (and the legacy path) uses `param+0x10`, and the two must not
   drift apart.
8. **The CMDLINE's `initrd=0x62000000,0x800000` must keep matching the image's
   `ramdisk_addr`** — the loader passes the CMDLINE's address to the partition
   loader, while the Android path obeys the image's `ramdisk_addr`; if they
   disagree the two halves of the loader disagree about where the ramdisk is.
9. **Do not rename partitions.** The loader finds `boot`, `recovery` and
   `kernel` by name out of the mtdparts string; a renamed partition is simply
   not found (and `0x18478` would print `Can't find part(%s)`).
10. **If we also want the `kernel` partition to be usable by this loader**, it
    must begin with a recognised magic and carry a valid image; the current
    sparse page map must stay where it is for whatever other consumer needs it.

---

## 6. Open questions

| # | question | what would settle it |
|---|---|---|
| 1 | Does the board actually boot through this loader, or is the real second-stage bootloader elsewhere (e.g. inside `boot`/`system`/`misc`) and the `kernel` partition's sparse map meant for it? | a UART boot log from a cold boot showing which stage prints ` %d Starting kernel...@0x%x` (`0x17b50`) — that string is unique to this loader. Read-only (console log), no flashing. |
| 2 | What is the runtime string at RAM `0x6009a814` that makes the loader skip `boot`/`recovery` and load only `kernel` (`0x187f4`)? | a breakpoint/watch on `0x6009a814` in a RAM-boot of the loader, or the string's source in the loader's init code. |
| 3 | Exact contract of the registered device read function (count in bytes or sectors; the role of `arg0`), given that `0x18584` does not fit the sector reading used by the kernel path | a RAM-boot with a watchpoint on `[0x6009a418]+0x18`; or tracing one `0x1450` call in a debugger. |
| 4 | Is the `kernel` partition's 2048-entry u32 map a Rockchip sparse-image chunk table, and who consumes it? | the consumer's source (the Rockchip second-stage bootloader) or a search of the factory image for the matching magic/consumer |
| 5 | Does the `recovery` image also pass the loader's SHA-1 check? | the full 16 MiB `recovery` partition (the 8 MiB head dump stops inside its ramdisk at 0xa2c2f2, so the digest cannot be recomputed from it) |
| 6 | Why does the loader probe the kernel payload for `"2908"`/`"2906"` (`0x1829c`)? | a Rockchip image with that payload; the string suggests an RK2906/RK2908-flavoured uImage wrapper |
| 7 | Is the 8 MiB `kernel` partition (2048 pages × 4 KiB) the whole logical size, or is the partition table's size field (0x4000 sectors = 8 MiB) the truth? | the live `loader-partition-table.md` in `research/device/rkflashtool/` (already dumped) — compare with the mtdparts entry |

---

## 7. Proposed evidence IDs (for `research/EVIDENCE-INDEX.md` — not added here)

* **E-230** — *Flash-path kernel source.* The loader's flash boot opens the
  **`boot`** partition first, falls back to **`recovery`**, then always opens
  **`kernel`**; partitions are resolved **by name** out of the `mtdparts=`
  string parsed from the parameter block's `CMDLINE:` (no compiled-in offsets).
  The `boot`/`recovery` images are **Android boot images**; their `kernel_addr`
  (0x60408000) and `ramdisk_addr` (0x62000000) are the load addresses and the
  kernel entry point. `VERIFIED` (blob) + `CORROBORATED` (live partition dumps).
  → `research/boot/flash-path/KERNEL-LOAD-FROM-NAND.md`.
* **E-231** — *Rockchip SHA-1 over image data.* The loader authenticates an
  Android boot image with SHA-1 over **the loaded kernel bytes and ramdisk
  bytes** plus eleven header words, compared against the image's own `id[8]` at
  header+0x240 — **not** the stock Android recipe. Recomputing it over the
  live `boot` dump reproduces `id[8]` byte-for-byte. `VERIFIED`.
  → `research/boot/flash-path/KERNEL-LOAD-FROM-NAND.md`.
* **E-232** — *The `kernel` partition carries no loadable image.* It holds four
  identical 2048-entry u32 tables (values 0…2047) at 0x0/0x200000/0x400000/
  0x600000 and `0xFF` elsewhere; its first word is `0x00000000`, which matches
  none of the loader's four accepted magics, so the loader aborts the flash
  boot with `2908E:Invaid tag(0x00000000)!` before jumping to a kernel. The
  page map has no interpretation anywhere in this loader. `VERIFIED` (dump) +
  `VERIFIED` (blob). → `research/boot/flash-path/KERNEL-LOAD-FROM-NAND.md`.

---

*Companion:* `research/boot/flash-path/HANDOVER-IN-FLASH-PATH.md` (register
values at `bx ip`, ATAG list). *Live dumps used here:*
`research/device/rkflashtool/part-{boot,recovery,kernel}-head.bin` (read-only,
2026-11-04).
