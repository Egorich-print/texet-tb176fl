# `rkflashtool` v6.1 — every verb, and what it puts on the wire

**Date:** 2026-11-09 · **Scope:** the *utility's* behaviour, read out of its own
source and, where marked, confirmed against this board's live captures ·
**Status:** reference document — **it authorises nothing.**

> **Hard rule.** This document describes what each verb *does*. It does not
> change `AGENTS.md`. `e`, `w`, `j`, `P`, `b` remain forbidden; `M` and `B`
> remain covered by the single, scripted, owner-authorised RAM-boot exception
> (`docs/flashing/RAM-BOOT-BRIEF.md` §9). Nothing here was executed against the
> physical device during this work — see §1.4.

---

## §1 Source map

### 1.1 Provenance

| item | value |
|---|---|
| upstream | SourceForge `rkflashtool` **6.1** tarball, SHA-256 `2bc0ec580caa790b0aee634388a9110a429baf4b93ff2c4fce3d9ab583f51339` (the tarball the Homebrew formula builds — `E-217`) |
| local copy read | `/tmp/rkflashtool-6.1-src/` (read-only; **not** modified — all builds were done in a separate `/tmp/rkft-build/`) |
| version | `version.h:4-5` → `RKFLASHTOOL_VERSION_MAJOR 6`, `RKFLASHTOOL_VERSION_MINOR 1` |
| licence | BSD 2-clause (`rkflashtool.c:1-26`) |

### 1.2 Files, with the SHA-256 of what was actually read

| file | sha256 | role |
|---|---|---|
| `rkflashtool.c` | `e4900ce1ecc44f8fd019114a30479c0581a9eafef8324b0469e9eb2797036d8a` | the CLI: argv parsing, USB framing, every verb |
| `rkflashtool.h` | `32989fbcb83d7b998f941647ec4ccf74432b6bc0af13f663ca005f865ca40191` | protocol constants, `SETBE16/32`, `PUT32LE`, `GET32LE` |
| `rkcrc.h` | `b061d76dd6d462830ffc50cfda2721faa70f6dc603f7f5317f2ee53f59cb0b30` | CRC-16 and CRC-32 (table form + `SLOW` form) |
| `rkcrc.c` | `2e2967382d1163ca3cfdc2b1c70dabaea3c93210596e49b67ae3cc8fd55dfee3` | the `rkcrc` file-signing utility |
| `version.h` | `314e714dba63f2267dd1354a61187e63312eb2e32579da88efe614ff832ba595` | version macros |
| `Makefile` | `8c8ab429eba6d33bb64a7d34cdfe2ddb63f4dc2298cd5d7de0c2f7b5bf8d8067` | build rules |
| `README` | `74b403ada536c09f4a6ff313a26db5d9e27c2bb3b725dc9ca9c42c5828cfa56e` | upstream usage text (and the sentence that fixes the address unit — §3.3) |

Sibling utilities in the same tarball (shell scripts, except `rkunpack`):

| utility | what it does |
|---|---|
| `rkcrc [-k\|-p] infile outfile` | appends a `KRNL`/`PARM` header and a CRC-32 footer — §5 |
| `rkparameters model fw_version partsfile` | generates the parameter *text* (`CHECK_MASK: 0x80`, `KERNEL_IMG`, `mtdparts=…`) |
| `rkparametersblock params outfile` | packs that text into a 4 MiB image with 5 copies at the first five 4 KiB pages — **host-side, and it does not agree with the `P` verb** (§3.5) |
| `rkpad size infile outfile` | zero-pads to `size` **512-byte blocks** |
| `rkmisc action outfile` | builds a 4 MiB "misc"-style partition |
| `rkunsign infile outfile` | strips the `KRNL`/`PARM` header and CRC footer |
| `rkunpack update.img` | unpacks `RKAF`/`RKFW` update images (not partition images) |

### 1.3 Build on this host — **verified**

`libusb-1.0` is present (`pkg-config --cflags --libs libusb-1.0` →
`/opt/homebrew/Cellar/libusb/1.0.30`). The whole utility builds:

```bash
mkdir -p /tmp/rkft-build && cd /tmp/rkft-build
cp /tmp/rkflashtool-6.1-src/{rkcrc.c,rkcrc.h,rkflashtool.c,rkflashtool.h,version.h} .
cc -O2 -W -Wall -Wextra -pedantic -std=c99 -D_XOPEN_SOURCE=600 \
   $(pkg-config --cflags libusb-1.0) rkflashtool.c -o rkflashtool $(pkg-config --libs libusb-1.0)   # → OK
cc -O2 -W -Wall -Wextra -pedantic -std=c99 -D_XOPEN_SOURCE=600 rkcrc.c -o rkcrc                   # → OK
```

`rkcrc.c` builds with two benign warnings
(`initializer-string for character array is too long, array size is 4` at
`rkcrc.c:45`): `static const char headers[2][4] = { "KRNL", "PARM" };` — the
`NUL` is dropped, which is exactly what is wanted (a 4-byte magic).

### 1.4 What was **not** done here

No `rkflashtool` command was run against the board while writing this
document; the binary built above was only used to print the usage text
(`rkflashtool.c:126-149`). Everything marked **[live]** below is taken from
captures the project already has on disk
(`research/device/rkflashtool/…`, `research/boot/live/…`), not from a new
device run.

---

## §2 Verb table

**Every** verb the utility implements is in this table. There is no `t`, `u`,
`s`, or working `f`/`g`: the fuse verbs are present only as commented-out
usage lines (`rkflashtool.c:142-143`) and `RKFT_CMD_READEFUSE` /
`RKFT_CMD_WRITEEFUSE` / `RKFT_CMD_TESTBADBLOCK` / `RKFT_CMD_ERASESECTORS` /
`RKFT_CMD_SETRESETFLASG` are defined but never used
(`rkflashtool.h:15,22,29,34,19`).

Common to every verb:

* the host finds the device by **VID `0x2207`** and one of 15 PIDs
  (`rkflashtool.c:48-68,335-343`); this board answers as **RK2918**
  (PID `0x290a`) **[live]**.
* the payload for almost every verb comes from **stdin** or goes to **stdout**;
  **no verb accepts a file-name argument** except by accident of the argument
  count check — `l`/`L` *reject* one (`rkflashtool.c:291-294`).
* the tool **never checks the device's status**. `recv_res()` reads 13 bytes
  into `res` (`rkflashtool.c:196-198`); `res` is **never read again** — the
  only two hits for the symbol are its declaration (`:92`) and the write
  (`:197`). Every `libusb_bulk_transfer` return value is discarded
  (`:162,175,189,193,197,201,577`), and the transferred-length variable `tmp`
  is never examined. **A failed operation still prints `… Done!` and exits 0.**

| verb | argv syntax (address unit: §3) | USB command code | wire payload | payload source | device status checked? | writes flash? | notes |
|---|---|---|---|---|---|---|---|
| `v` | `v` | `RKFT_CMD_READCHIPINFO` `0x8000061b` | cmd frame; then reads **16 bytes** IN | device | **no** | no | prints `chip version: 290X-2010.10.01-V100` **[live]** |
| `n` | `n` | `READFLASHID` `0x80000601`, then `READFLASHINFO` `0x8000061a` | cmd frame; reads **5 bytes**, then **512 bytes** IN | device | **no** | no | 512-byte `nand_info` struct, §3.4 |
| `p` | `p` | `READLBA` `0x80000a14` @ sector 0 | cmd frame; reads **16 KiB** IN | device | **no** (but it *does* verify the block's own CRC — §5.2) | no | writes the **payload only** (no header, no CRC) to stdout |
| `P` | `P` | `WRITELBA` `0x00000a15` ×8 | cmd frame + **16 KiB** OUT per copy | **stdin** | **no** | **YES — destructive** | builds `PARM`+len+payload+CRC itself; writes 8 copies |
| `r` | `r <partname>` **or** `r <offset> <nsectors>` | `READLBA` `0x80000a14` | cmd frame + **16 KiB** IN per step | device | **no** | no | payload → stdout |
| `w` | `w <partname>` **or** `w <offset> <nsectors>` | `WRITELBA` `0x00000a15` | cmd frame + **16 KiB** OUT per step | **stdin** | **no** | **YES — destructive** | see §6.3 for the short-read hazard |
| `e` | `e <partname>` **or** `e <offset> <nsectors>` | `WRITELBA` `0x00000a15` | cmd frame + **16 KiB** OUT of `0xff` per step | generated | **no** | **YES — destructive** | "erase" = *write 0xff*; **no NAND erase command is ever sent** |
| `m` | `m <offset> <nbytes>` | `READSDRAM` `0x80000a17` | cmd frame; reads `<nbytes>` IN | device | **no** | no | address is **absolute RAM**; length is in **bytes** |
| `M` | `M <offset> <nbytes>` | `WRITESDRAM` `0x00000a18` | cmd frame + data OUT | **stdin** | **no** | no (RAM only) | address absolute; the authorised RAM-boot verb |
| `B` | `B <krnl_addr> <parm_addr>` | `RKFT_CMD_EXECUTESDRAM` `0x00000a19` | cmd frame only (31 bytes) | – | **no** | no | both addresses absolute; **the device ignores the second** (`E-220`) |
| `i` | `i <offset> <nsectors>` | `READSECTOR` `0x80000a04` | cmd frame; reads `0x210 × n` IN | device | **no** | no | ID-block sectors: 512 data + 16 OOB |
| `j` | `j <offset> <nsectors>` | `WRITESECTOR` `0x00000a05` | cmd frame + **0x210 B** OUT per sector | **stdin** (512 B per sector) | **no** | **YES — destructive** | the "Erase IDB" of the vendor updater |
| `b` | `b [reset_flag]` | `RESETDEVICE` `0x000006ff` | cmd frame; `cmd[16] = flag` | – | **no** | no | reboots the device |
| `l` | `l` (**no argument accepted**) | vendor control `12/1137` | 4096-byte control transfers | **stdin** | **no** | no (mask ROM only) | appends its own **CRC-16** (§5.1) |
| `L` | `L` (**no argument accepted**) | vendor control `12/1138` | 4096-byte control transfers | **stdin** | **no** | no (mask ROM only) | appends its own **CRC-16** (§5.1) |

### 2.1 Per-verb detail

**`v` — read chip version** (`rkflashtool.c:598-608`). `send_cmd(READCHIPINFO,0,0)`
→ `recv_buf(16)` → prints the 16 bytes as four little-endian 32-bit groups
reversed into ASCII. **[live]** `research/device/rkflashtool/chip-version.txt`:
`chip version: 290X-2010.10.01-V100`.

**`n` — read NAND info** (`:609-650`). Two commands: `READFLASHID` → 5 bytes
printed as `Flash ID: 2c 68 04 4a a9`; `READFLASHINFO` → 512 bytes read as the
`nand_info` struct (`:70-78`). **[live]** `nand-info.txt`: Micron, 4096 MB,
1024 KB blocks, 4 KB pages, 24 ECC bits.

**`p` — fetch parameters** (`:447-473`). `send_cmd(READLBA, 0, 32)` → reads the
16 KiB block at **sector 0**. `size = *(uint32_t*)(buf+4)` (the length field,
read through a `uint32_t*` — native endianness, LE on every host this project
uses), range-checked against `MAX_PARAM_LENGTH` = `128*512-12` = 65524
(`rkflashtool.h:8`). It then compares the u32 at `buf+8+size` with
`rkcrc32(0, buf+8, size)` and **`fatal()`s on a mismatch** (`:464-468`) — this
is the *only* integrity check anywhere in the tool. On success it writes
`buf+8 … buf+8+size` to stdout. **[live]** `parameter-block.err`:
`size:  0x00000277` (631 bytes) and **no** `bad CRC!` → the device's stored
CRC matches this algorithm.

**`P` — write parameters** (`:474-507`). Reads the whole payload from stdin
(`read(0, buf+8, RKFT_BLOCKSIZE-8)`, i.e. up to 16376 bytes), writes the
magic `PARM` at 0, the length at 4, the CRC at `8+sizeRead`
(`PUT32LE`, `rkflashtool.h:57-63`), and then writes the **whole 16 KiB block
eight times** at sectors `0, 0x400, 0x800, 0xC00, 0x1000, 0x1400, 0x1800,
0x1C00` (`:499-504`) — byte offsets `0, 0x20000, 0x40000, …, 0xE0000`.
**Destructive**: it overwrites the device's parameter area, which is where the
bootloader gets its partition map from.

**`r` — read flash** (`:412-427`). Loop: `send_cmd(READLBA, offset, 32)` →
`recv_buf(16384)` → `recv_res()` → write 16 KiB to stdout. `offset += 32`,
`size -= 32` per iteration (`:423-424`) — i.e. **`size` counts 512-byte
sectors and the tool always moves 32 of them (16 KiB) per step.** `size` is
signed `int` (`:96`), so a size of 0 means "do nothing".

**`w` — write flash** (`:428-446`). Loop: `read(0, buf, 16384)`; if the read
returns **≤ 0** the tool stops ("premature end-of-file reached"); otherwise it
sends `WRITELBA` + the 16 KiB block and continues. **A short read (1…16383
bytes) is not detected** — the tail of the buffer keeps the previous block's
bytes and is written to flash (§6.3). The loop bound is `size` (sectors), so
for `w kernel` it stops after `0x4000/32` = 512 blocks = 8 MiB, whichever comes
first.

**`e` — erase flash** (`:584-597`). Identical to `w`, except the buffer is
filled with `0xff` (`:585`) — **it is a write of `0xff`, not a NAND erase**.
The loader decides whether an erase-before-write happens.

**`m` / `M` — read/write SDRAM** (`:508-524`, `:525-542`). The address
argument is **absolute RAM**; the tool subtracts `SDRAM_BASE_ADDRESS`
(`0x60000000`, `rkflashtool.h:9`) before putting it on the wire
(`:513`, `:534`). The length field of `WRITESDRAM` is a **byte count** (the
loader treats it as bytes, `E-220`), unlike `READLBA`, whose length is a
**sector count**. `M` accepts a partial final block (the live run shows
`size 31c0` as the last chunk) **[live `research/boot/live/ram-boot-run-20261109.txt`]**.

**`B` — exec SDRAM** (`:543-547`). `send_exec(offset - SDRAM_BASE_ADDRESS,
size - SDRAM_BASE_ADDRESS)`; the frame is 31 bytes with the two addresses at
`cmd+17` and `cmd+22` (`:158-159`). The **device** ignores the second address
and takes it from a fixed RAM word (`E-220`) — so the second argument is
decorative on this board.

**`i` / `j` — ID blocks** (`:548-564`, `:565-583`). An IDB "sector" is
`0x210` = 528 bytes = 512 data + 16 OOB (`rkflashtool.h:3-5`). `i` reads
`0x210 × n` bytes per command; `j` writes one 528-byte block per command,
taking 512 fresh bytes from stdin each time. **`j`'s `memset` is wrong**:
`memset(ibuf, RKFT_IDB_BLOCKSIZE, 0xff)` (`:569`) passes the *value* `0x210`
(which truncates to `0x10`) and the *count* `0xff` (255) — so the buffer is
prefilled with `0x10` for 255 bytes, and the 16 OOB bytes at `+0x200` are
**never initialised at all** (they keep whatever the static buffer held). The
intent was clearly "fill with `0xff`". `j` is the "Erase IDB" step of the
vendor updater and destroys the factory identity of the board.

**`b` — reboot** (`:407-411`). `send_reset(flag)`: `RESETDEVICE`
(`0x000006ff`) with `cmd[16] = flag` (the optional argument, `strtoul`-parsed,
`:289`). Used to hand over from the running kernel to the loader.

**`l` / `L` — mask-ROM payloads** (`:364-377`, `:378-391`). These are the only
verbs that use **vendor control transfers** instead of bulk transfers:
`libusb_control_transfer(h, LIBUSB_REQUEST_TYPE_VENDOR, 12, 0, 1137|1138, buf,
nr, 0)` — request type `0x40`, request `12`, value `0`, index `1137` (DDR init)
or `1138` (USB loader). The payload is read from **stdin** in 4096-byte
chunks and the tool appends its own **CRC-16, big-endian**, to the last chunk
(`:373-374`, `:387-388`). The argument parser **rejects** any extra argument
(`:291-294`), so the usage line `rkflashtool l <file` is misleading: passing a
file name prints the usage and exits. **[live]** `E-217`. `l`/`L` are *not*
used on this board: `rk29usbplug` implements none of the SDRAM verbs
(`E-220`), so they would install a loader that cannot serve `M`/`B`.

---

## §3 Address / partition resolution

### 3.1 Two forms of every flash verb

`rkflashtool.c:295-305`:

```c
case 'e':
case 'r':
case 'w':
    if (argc < 1 || argc > 2) usage();
    if (argc == 1) {
        partname = argv[0];
    } else {
        offset = strtoul(argv[0], NULL, 0);
        size   = strtoul(argv[1], NULL, 0);
    }
```

So `r`/`w`/`e` take **either** a partition **name** (one argument) **or** an
**offset and a count** (two arguments). There is no partition *index* and no
byte/LBA switch: `strtoul(…, NULL, 0)` accepts decimal, `0x…` and octal.
`offset` and `size` are `int` (`:96`).

### 3.2 Name → (offset, size): the device's own parameter block

`parse_partition_name()` (`:206-265`) is called **before** the verb's own work
(`:401-402`), and it does this:

1. `send_cmd(RKFT_CMD_READLBA, 0, RKFT_OFF_INCR)` + `recv_buf(16384)` +
   `recv_res()` — **reads the parameter block at sector 0** (`:213-215`).
2. `size = GET32LE(buf+4)` — the block's length field (`:217`); range-checked
   against `MAX_PARAM_LENGTH` (`:218-219`).
3. `strstr((const char*)buf+8, "mtdparts=")` — **finds the `mtdparts=` line in
   the device's own parameter text** (`:222-223`). On this board the text is
   the 631 bytes in `research/device/rkflashtool/parameter-block.bin`
   (`CMDLINE: … mtdparts=rk29xxnand:0x00002000@0x00002000(misc),…`).
4. `snprintf(partexp, …, "(%s)", partname)` and `strstr(mtdparts, partexp)` —
   the partition is matched as a **parenthesised name** (`:225-227`); the
   string is cut at that point (`:228`).
5. `strrchr(mtdparts, '@')` → `offset = strtoul(found+1, NULL, 0)` — the
   **offset after the `@`** (`:230-233`).
6. Size, in this order (`:238-259`):
   * `strrchr(mtdparts, '-')` → the partition runs to the end of NAND; the
     size is taken as `nand->flash_size - offset`, and the NAND geometry is
     fetched with `READFLASHINFO` (`:240-248`);
   * else `strrchr(mtdparts, ',')` → the size is the hex field after the last
     `,` (`:251-254`);
   * else `strrchr(mtdparts, ':')` → the hex field after the `:` (`:256-259`).

For this board's text, the `(kernel)` match cuts the string to
`…0x00004000@0x00004000`, the last `@` yields **`offset = 0x4000`**, and the
last `,` yields **`size = 0x4000`**.

**[live]** `research/device/rkflashtool/part-kernel.err` shows exactly this:

```
rkflashtool: info: working with partition: kernel
rkflashtool: info: size of parameter block: 631
rkflashtool: info: found offset: 0x00004000
rkflashtool: info: found size: 0x00004000
rkflashtool: info: reading flash memory at offset 0x00004000 … 0x00007fe0... Done!
```

and the offsets step by `0x20` = 32 sectors per 16 KiB block, ending at
`0x7fe0` → the read covered sectors `0x4000…0x7fff` = `0x4000` sectors.
`part-kernel-head.bin` is 8 388 608 bytes = **8 MiB** ✔.
The same for `misc`: `found offset: 0x00002000`, `found size: 0x00002000`
→ 4 MiB, and `part-misc-head.bin` is 4 194 304 bytes ✔.

### 3.3 The unit is **512-byte sectors**

* upstream `README`: *"offset and size are in units (blocks) of 512 bytes (!)"*;
* the code: `RKFT_OFF_INCR = (RKFT_BLOCKSIZE >> 9)` = `0x4000 >> 9` = **32**
  (`rkflashtool.h:2,7`) — the loop advances the offset by 32 and transfers
  32 × 512 = 16 KiB per step;
* the live output above (`0x4000 → 0x4020 → … → 0x7fe0`).

Therefore, for this board:

| partition | mtdparts text | tool's offset (sectors) | byte offset | size (sectors) | size |
|---|---|---|---|---|---|
| `misc` | `0x00002000@0x00002000` | `0x2000` | `0x400000` | `0x2000` | 4 MiB |
| **`kernel`** | `0x00004000@0x00004000` | **`0x4000`** | **`0x800000`** | **`0x4000`** | **8 MiB** |
| `boot` | `0x00008000@0x00008000` | `0x8000` | `0x1000000` | `0x8000` | 16 MiB |
| `recovery` | `0x00008000@0x00010000` | `0x10000` | `0x2000000` | `0x8000` | 16 MiB |
| `system` | `0x00080000@0x001cc000` | `0x1cc000` | `0x39800000` | `0x80000` | 256 MiB |
| `user` | `-@0x0024c000` | `0x24c000` | `0x49800000` | to end of NAND | — |

This is the same table the project already has as the loader's own numbers
(`research/device/rkflashtool/loader-partition-table.md`), and it agrees with
the factory parameter block (`research/factory-firmware/extracted/parameter.txt`,
`research/boot/FLASH-PARTITION-MAP.md`). **The `kernel` partition is 8 MiB at
byte offset `0x800000`** — the two independent sources (the tool's own output
and the mtdparts line) agree.

### 3.4 `nand_info` units (`rkflashtool.c:70-78`, `:622-649`)

All fields are in **512-byte sectors**, and the printed values are derived:

| field | printed as | divisor | this board |
|---|---|---|---|
| `flash_size` | `%dMB` | `>> 11` (2048 sectors = 1 MiB) | 4096 MB → 8 388 608 sectors |
| `block_size` | `%dKB` | `>> 1` (2 sectors = 1 KiB) | 1024 KB → 2048 sectors |
| `page_size` | `%dKB` | `>> 1` | 4 KB → 8 sectors |

`size = nand->flash_size - offset` for a `-` partition is therefore in sectors,
consistent with everything else.

### 3.5 Two traps worth writing down

* **The host-side `rkparametersblock` script and the `P` verb disagree.**
  The script copies the signed block to *byte* offsets `0, 0x4000, 0x8000,
  0xC000, 0x10000` (five copies in the first 64 KiB); the `P` verb writes
  *sector* offsets `0, 0x400, 0x800, …, 0x1C00` (eight copies, 128 KiB
  apart). Do not use the script's layout to reason about what `P` does.
* **The parameter block is at sector 0, before the first partition.** `misc`
  starts at sector `0x2000` (byte `0x400000`), so `P` — which writes eight
  16 KiB copies from sector 0 to sector `0x1C00` — stays inside the parameter
  area, but it is the area the bootloader itself depends on.

---

## §4 The `send_exec` protocol

### 4.1 The 31-byte command frame

`send_cmd()` (`:178-190`), `send_exec()` (`:151-163`) and `send_reset()`
(`:165-176`) all build the same 31-byte buffer:

| bytes | field | written by |
|---|---|---|
| `0..3` | `"USBC"` (ASCII) | `memcpy(cmd, "USBC", 4)` |
| `4..7` | a random u32 (`rand()`), **big-endian** | `SETBE32(cmd+4, r)` |
| `8..11` | zero | — |
| `12..15` | command code, **big-endian** | `SETBE32(cmd+12, command)` |
| `16` | reset flag (only `b`) | `cmd[16] = flag` |
| `17..20` | offset / address, **big-endian** | `SETBE32(cmd+17, offset)` |
| `21` | zero | — |
| `22..23` | count, **big-endian 16-bit** (`send_cmd`) | `SETBE16(cmd+22, nsectors)` |
| `22..25` | second address, **big-endian 32-bit** (`send_exec` only) | `SETBE32(cmd+22, parm_addr)` |
| `24..30` | zero | — |

Every `if (x)` guard (`:157-159`, `:184-187`) means "if the value is zero, leave
the field zero" — identical on the wire, but it shows the author expected
non-zero values.

### 4.2 `SETBE16` / `SETBE32` and their LE cousins

`rkflashtool.h:45-63`:

```c
#define SETBE16(a, v) do { ((uint8_t*)a)[1] =  v      & 0xff; \
                           ((uint8_t*)a)[0] = (v>>8 ) & 0xff; } while(0)
#define SETBE32(a, v) do { ((uint8_t*)a)[3] =  v      & 0xff; \
                           ((uint8_t*)a)[2] = (v>>8 ) & 0xff; \
                           ((uint8_t*)a)[1] = (v>>16) & 0xff; \
                           ((uint8_t*)a)[0] = (v>>24) & 0xff; } while(0)
```

* `SETBE*` = **store big-endian**: the *first* byte of the buffer gets the
  **most significant** byte of the value. `SETBE32(cmd+12, 0x80000a14)` puts
  `80 00 0a 14` at `cmd+12`.
* `PUT32LE(x, y)` (`:57-63`) = **store little-endian** — used for the
  parameter block's length and CRC.
* `GET32LE(p)` (`:65`) = **load little-endian** — used for the parameter
  block's length in `parse_partition_name` (`:217`).
* Note the asymmetry: the `p` verb's CRC comparison reads the stored u32 with
  a plain `*(uint32_t*)` (`:464`) — **native endianness**. On the LE hosts
  this project uses that is little-endian, so it works; on a big-endian host
  it would not.

### 4.3 Endpoints, timing, retries — there are none

* **OUT**: bulk endpoint **2** (`2|LIBUSB_ENDPOINT_OUT` = `0x02`) —
  `send_cmd` `:189`, `send_exec` `:162`, `send_reset` `:175`, `send_buf`
  `:193`, IDB write `:577`.
* **IN**: bulk endpoint **1** (`1|LIBUSB_ENDPOINT_IN` = `0x81`) — `recv_res`
  `:197` (13 bytes), `recv_buf` `:201` (payload).
* **Timeout: `0` on every transfer** — libusb's "no timeout", i.e. the tool
  blocks until the transfer completes or the device stalls.
* **Retry: none.** There is no retry loop, no error branch, and no check of
  the `libusb_bulk_transfer` return value anywhere. A transfer that fails
  leaves `buf` holding the previous contents (or the caller's leftovers) and
  the tool carries on.
* **Response: 13 bytes, never inspected.** `res[13]` (`:92`) is filled by
  `recv_res()` and never read (§2, "device status checked?"). The tool
  therefore **cannot** tell success from failure — it prints `… Done!` either
  way. This is exactly what hid the stubbed exec-SDRAM arm in the 2026-11-09
  run (`E-222`, `docs/flashing/RAM-BOOT-BRIEF.md` §9.3).
* **Pre-flight**: every verb except `l`/`L` first sends
  `RKFT_CMD_TESTUNITREADY` (`0x80000600`) and sleeps **20 ms**
  (`:396-399`) before the real work starts.
* **`l`/`L` are different**: they use vendor control transfers
  (request type `0x40`, request `12`, index `1137`/`1138`) in 4096-byte
  chunks, and the last chunk carries a **big-endian CRC-16** appended by the
  tool (`:373-375`, `:387-389`).

### 4.4 `send_exec` specifically

```c
static void send_exec(uint32_t krnl_addr, uint32_t parm_addr) {   /* :151 */
    long int r = rand();
    memset(cmd, 0 , 31);
    memcpy(cmd, "USBC", 4);
    if (r)          SETBE32(cmd+4, r);
    if (krnl_addr)  SETBE32(cmd+17, krnl_addr);
    if (parm_addr)  SETBE32(cmd+22, parm_addr);
                    SETBE32(cmd+12, RKFT_CMD_EXECUTESDRAM);
    libusb_bulk_transfer(h, 2|LIBUSB_ENDPOINT_OUT, cmd, sizeof(cmd), &tmp, 0);
}
```

* The frame is **exactly 31 bytes**, one bulk OUT transfer, no data phase, no
  response parsing (the caller does `recv_res()` — `rkflashtool.c:546`).
* `krnl_addr` and `parm_addr` are already **relative** to
  `SDRAM_BASE_ADDRESS` by the caller (`:545`:
  `send_exec(offset - SDRAM_BASE_ADDRESS, size - SDRAM_BASE_ADDRESS)`).
* The **device** reads the kernel address from `cmd+17` and the second address
  from a *fixed RAM word* (`0x6009ab96`, big-endian) — **not** from
  `cmd+22..25` (`E-220`). So on this board the second argument of `B` is
  decorative, and the real second address must be staged into RAM by a prior
  `M`.

---

## §5 The CRC utility (`rkcrc`)

### 5.1 The algorithms (`rkcrc.h`)

`rkcrc.h` provides two routines, each in two interchangeable implementations
(the table form, and a bit-by-bit form selected with `-DSLOW`):

```c
/* table form, rkcrc.h:202-220 */
static inline uint16_t rkcrc16(uint16_t crc, uint8_t *buf, uint64_t size)
{ while (size-- > 0) crc = (crc << 8) ^ crc16table[(crc >> 8) ^ *buf++]; return crc; }

static inline uint32_t rkcrc32(uint32_t crc, uint8_t *buf, uint64_t size)
{ while (size-- > 0) crc = (crc << 8) ^ crc32table[(crc >> 24) ^ *buf++]; return crc; }

/* SLOW form, rkcrc.h:32-66 */
crc ^= *buf++ << 24;                       /* byte into the TOP 8 bits   */
for (i = 0; i < 8; i++)
    crc = (crc & 0x80000000) ? (crc << 1) ^ 0x04c10db7 : (crc << 1);
```

Both forms were built and run here and **agree bit-for-bit**.

**CRC-32 (`rkcrc32`)** — the Rockchip/vendor CRC-32:

| property | value |
|---|---|
| polynomial | `0x04C10DB7` (`rkcrc.h:59,135-200`; the table's first row is `0x00000000, 0x04C10DB7, 0x09821B6E, …`) |
| bit order | **MSB-first**; the byte is XORed into the **top** 8 bits, then 8 shift steps |
| reflected? | **no** — neither the input nor the output is reflected |
| seed / init | **the caller's value**; the parameter block uses **0** |
| final XOR | **none** |
| result byte order | the value is a plain `uint32_t`; the parameter block stores it **little-endian** (`PUT32LE`, `rkflashtool.h:57`) |

This is the *same* function as the factory kernel's own `crc_32`
(`E-115`: "table-driven, MSB-first, polynomial `0x04C10DB7`, init `0`, no final
XOR") and as this repository's own Rust `crc32_vendor`
(`crates/platform-rk29/src/waveform.rs:243-270`) — re-checked here, §5.5.

> ⚠️ **Do not substitute `zlib.crc32`.** That is the *reflected* CRC-32
> (init `0xFFFFFFFF`, final XOR `0xFFFFFFFF`); for `"123456789"` it returns
> `0xCBF43926`, whereas `rkcrc32` returns `0x889A9615`. bzip2's CRC-32
> (`0xFC891918` for the same string, measured from a bzip2 stream header) is
> a third value. The byte is injected *before* the shift steps here, and that
> detail is what makes the difference.

**CRC-16 (`rkcrc16`)** — used only by `l`/`L`:

| property | value |
|---|---|
| polynomial | `0x1021` (CCITT) |
| bit order | MSB-first, not reflected |
| seed | **`0xffff`** (`rkflashtool.c:366,380`) |
| final XOR | none |
| check values | `"123456789"` → `0x29B1` (seed `0xffff`, = CRC-16/IBM-3740 "CCITT-FALSE"), `0x31C3` (seed `0x0000`, = CRC-16/XMODEM) |
| on the wire | appended **big-endian** by the tool: `buf[nr++] = crc16 >> 8; buf[nr++] = crc16 & 0xff;` (`rkflashtool.c:373-374, 387-388`) |

### 5.2 Use (a): the parameter-block CRC at `offset 8 + length`

The parameter block on the device is laid out as:

```
+0x000  "PARM"                      (4 bytes, magic)
+0x004  u32 LE  length              (0x277 = 631 on this board)
+0x008  parameter text              (length bytes)
+0x27F  u32 LE  CRC-32 of the text  (rkcrc32(0, text))
```

* **read** — `rkflashtool.c:464-468`:

  ```c
  uint32_t crc_buf = *(uint32_t *)(buf + 8 + size), crc = 0;
  crc = rkcrc32(crc, buf + 8, size);
  if (crc_buf != crc) fatal("bad CRC! (%#x, should be %#x)\n", crc_buf, crc);
  ```

  So: **CRC-32 over the text bytes `[8, 8+length)`, seed 0, no final XOR**,
  stored as a u32 **little-endian** at `8+length`.
* **write** — `rkflashtool.c:487-492` builds exactly that: `PUT32LE(buf+4,
  sizeRead)`, `crc = rkcrc32(0, buf+8, sizeRead)`, `PUT32LE(buf+8+sizeRead, crc)`.

**Measured on this board:** the parameter text is 631 bytes
(`research/device/rkflashtool/parameter-block.bin`, byte-identical to the
factory block in `research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img`
at offset `0x57640`), and

```
rkcrc32(0, text) = 0x156A3AB8   →  little-endian bytes: b8 3a 6a 15
```

The factory image stores exactly those four bytes at `0x57640 + 8 + 0x277 =
0x578BF` — **byte-for-byte identical to the computed value**. The live device
agrees too: `rkflashtool p` on the board printed `size: 0x00000277` and **no**
`bad CRC!`, i.e. the device's stored CRC is this value.

> **Note on the `0x80`.** `CHECK_MASK: 0x80` is **not** the CRC's offset — it
> is a *field inside the parameter text* (`parameter-block.bin` offset `0x8C`),
> an RK29-SDK constant that the vendor's own `rkparameters` emits for its
> default board (`E-053`). `rkflashtool` v6.1 never reads it. The CRC lives at
> `8 + length` = `0x27F`.

### 5.3 Use (b): the CRC attached to an image (`KRNL` / `PARM` header)

`rkcrc` (`rkcrc.c:61-114`) signs a file:

```bash
rkcrc -k infile outfile     # "KRNL" header
rkcrc -p infile outfile     # "PARM" header
rkcrc    infile outfile     # no header
```

The output is:

```
+0  "KRNL" or "PARM"   (4 bytes, rkcrc.c:45,94-95)
+4  u32 LE  size of the input file   (rkcrc.c:96 — st.st_size)
+8  the input file's bytes, verbatim (rkcrc.c:101-105)
+end  u32 LE  CRC-32 of the input file's bytes   (rkcrc.c:107-109)
```

The CRC is computed over the **payload only** — the 8-byte header is *not*
included (`rkcrc.c:102`: `crc = rkcrc32(crc, buf, nr)` inside the copy loop).

`rkunsign` strips exactly this: 8-byte header and 4-byte footer.

> **Is a `KRNL` header used for the kernel partition on this board? No.**
> The board's own kernel partition content starts **directly with ARM
> instructions** (`d3 f0 21 e3 …`, `research/device/rkflashtool/kernel-from-device.bin`,
> 5 339 176 bytes) — there is no `KRNL` magic anywhere in the factory image
> (a scan for `b"KRNL"` over the whole 162 MB image returns **no** hit).
> So the factory kernel is a **bare image**, and the `KRNL`+CRC wrapper is
> *not* what the loader expects here. Whether the loader checks a CRC over the
> kernel partition some other way is still open — §7.

### 5.4 Building and running it (verified on this host)

```bash
mkdir -p /tmp/rkft-build && cd /tmp/rkft-build
cp /tmp/rkflashtool-6.1-src/{rkcrc.c,rkcrc.h,rkflashtool.h,version.h} .
cc -O2 -W -Wall -Wextra -pedantic -std=c99 -D_XOPEN_SOURCE=600 rkcrc.c -o rkcrc   # OK

# sign a file the way the parameter block is signed:
printf 'hello' > /tmp/rkft-build/t.txt
./rkcrc -p /tmp/rkft-build/t.txt /tmp/rkft-build/t.parm
xxd /tmp/rkft-build/t.parm
```

(`rkparametersblock` additionally needs `rkcrc` on `PATH`; it then copies the
signed block to five offsets — see the §3.5 caveat.)

### 5.5 Worked example — a small known buffer

`crcprobe.c` (a 30-line program that `#include "rkcrc.h"`) built twice, once
with the table implementation and once with `-DSLOW`:

```c
const char *vec = "123456789";
printf("crc16    : 0x%04x  (seed 0xffff)\n", rkcrc16(0xffff, v, 9));
printf("crc32    : 0x%08x  (seed 0)\n",     rkcrc32(0,     v, 9));
```

Measured output (identical for the table build and the `-DSLOW` build):

```
vector   : "123456789" (9 bytes)
crc16    : 0x29b1  (seed 0xffff)
crc16_0  : 0x31c3  (seed 0x0000)
crc32    : 0x889a9615  (seed 0)
crc32_ff : 0x4cf8e577  (seed 0xffffffff)
file     : …/research/device/rkflashtool/parameter-block.bin (631 bytes)
file_crc : 0x156a3ab8  (seed 0)
file_le  : b8 3a 6a 15  (little-endian on flash)
```

**Four independent implementations agree on every value:**

| implementation | `"123456789"`, seed 0 | 631-byte parameter text, seed 0 |
|---|---|---|
| `rkcrc.h` table form (C) | `0x889a9615` | `0x156a3ab8` |
| `rkcrc.h` `SLOW` form (C, `-DSLOW`) | `0x889a9615` | `0x156a3ab8` |
| independent Python re-implementation | `0x889a9615` | `0x156a3ab8` |
| this repo's Rust `crc32_vendor` (`crates/platform-rk29/src/waveform.rs:251`) | `0x889a9615` | `0x156a3ab8` |
| **the device's own stored bytes** (factory image @ `0x578BF`) | — | **`b8 3a 6a 15` = `0x156a3ab8`** ✔ |

---

## §6 Implications for a future kernel-partition write

### 6.1 Preconditions

* The tool talks to the **bootloader**, not to the running OS. The board must
  be in **LOADER mode** — the running kernel hands over with
  `reboot bootloader` (`E-205`), which installs nothing and writes nothing.
* The device must be in a state where the loader answers `TESTUNITREADY`
  (the tool sends it before every verb, `rkflashtool.c:396`).
* `w`/`e`/`j`/`P` remain **forbidden** without a fresh, explicit owner
  approval (`AGENTS.md`).

### 6.2 The sequence a write would have to follow

```bash
# 0. put the book in LOADER mode: `reboot bootloader` on the board's console

# 1. read the parameter block — the tool verifies its CRC and fails loudly if it is bad
rkflashtool p > /tmp/parm.bin                # 631 bytes; stderr shows "size: 0x00000277"

# 2. BACK UP the partition, by name (the tool resolves the geometry from the device itself)
rkflashtool r kernel > /tmp/kernel-backup.bin
shasum -a 256 /tmp/kernel-backup.bin         # compare with research/device/rkflashtool/kernel-from-device.bin
                                               #   sha256 8d4c01a89bd54ce12adfb9ab8b758a2003c077733c73f1178e64c54e52b74b5c

# 3. check the geometry the tool resolved (stderr of step 2):
#      working with partition: kernel
#      size of parameter block: 631
#      found offset: 0x00004000      <- sectors  -> byte 0x800000
#      found size:   0x00004000      <- sectors  -> 8 MiB

# 4. WRITE (payload on stdin — there is no file-name argument):
rkflashtool w kernel < /tmp/our-kernel.bin

# 5. READ BACK and compare — the tool never verifies anything itself
rkflashtool r kernel > /tmp/kernel-verify.bin
shasum -a 256 /tmp/kernel-verify.bin
cmp /tmp/kernel-verify.bin /tmp/kernel-backup.bin   # only for a restore drill
```

**What must be checked, in order:**

1. the parameter block's CRC (`p` does it, and fails loudly);
2. the resolved geometry — offset `0x4000` sectors (byte `0x800000`), size
   `0x4000` sectors (8 MiB) — read from the tool's own stderr, **not**
   assumed;
3. the backup's hash, before anything is written;
4. that the image to write is **≤ 8 MiB** and **a multiple of 16 KiB**
   (§6.3);
5. the read-back hash after the write — the tool's `… Done!` means nothing;
6. a power cycle and the console, before anything else is tried.

### 6.3 Hazards in the `w` path (all read out of the source)

| hazard | where | consequence |
|---|---|---|
| **short read is not detected** | `rkflashtool.c:432` — `if (read(0, buf, RKFT_BLOCKSIZE) <= 0)` | a final partial block is written with the **previous block's tail bytes** instead of padding. The factory image is 5 339 176 B = `0x517FF8` — **not** a multiple of 16 KiB — so writing it back verbatim would corrupt **8 bytes**. Pad the image to a 16 KiB multiple (with `0xff`) before writing. |
| **no status check** | `res` never read (§4.3) | a failed write prints `… Done!` and exits **0**. Only the read-back hash can catch it. |
| **no erase is sent** | `e` is a write of `0xff` (`:584-597`); `RKFT_CMD_ERASESECTORS` is never used | the loader decides whether an erase-before-write happens. Writing over an existing partition may leave stale pages if it does not. **UNKNOWN** (§7). |
| **size bound** | `:442-443` | the write stops after `size/32` blocks (512 blocks = 8 MiB for `kernel`) **or** at stdin EOF, whichever comes first. A larger image is silently truncated. |
| **`w` never erases the rest of the partition** | – | only the blocks fed on stdin are touched; the tail of the partition keeps its old bytes. |
| **the parameter block is at sector 0** | §3.5 | `P` (not `w`) would overwrite it — `P` is forbidden, and `w kernel` starts at sector `0x4000`, far away from it. |
| **the ID block is separate** | `j` | `j` is the vendor updater's "Erase IDB" — it destroys the board's identity and is forbidden outright. |
| **long reads can stall** | `scripts/loader-tail-read.py:14-20` | a partition read of `user` stalled after 1 848 819 712 bytes and cannot be resumed — the loader is the bottleneck, not the tool. Read in bounded chunks (`r <sector> <count>`) rather than whole partitions. |

### 6.4 Which verbs are destructive

| verb | destructive? | what it destroys |
|---|---|---|
| `v`, `n`, `p`, `r`, `m` | **no** | — (read-only) |
| `M`, `B` | no | device RAM only; authorised exception for a single scripted RAM boot |
| `l`, `L` | no flash, but **installs a loader** into the mask ROM's RAM | would install `rk29usbplug`, which cannot serve `M`/`B` (`E-220`) — not used |
| `b` | no flash | reboots the device (hands over to the loader) |
| **`w`** | **YES** | the addressed flash range — **the kernel partition** in the plan above |
| **`e`** | **YES** | the addressed flash range, filled with `0xff` |
| **`j`** | **YES** | the ID block (the board's factory identity) |
| **`P`** | **YES** | the parameter block — the bootloader's partition map and load addresses |

---

## §7 Open questions

1. **Does the loader verify the kernel image before jumping?** The board's
   kernel partition holds a bare ARM image with no `KRNL` wrapper, and
   `CHECK_MASK: 0x80` is never read by v6.1 — but whether the *loader* checks
   a CRC over the kernel partition (or a signature) is **UNKNOWN**. If it
   does, the plan in §6.2 needs the image to be signed the way the factory
   image is.
2. **Does `WRITELBA` erase before writing?** No erase command is ever sent
   by the tool, so the loader must do it (or not). **UNKNOWN** — and it
   decides whether a partial write leaves stale pages.
3. **What does the loader do with a block whose length is not a multiple of
   32 sectors?** The tool always sends 32 sectors; the device's behaviour for
   a short final block is **UNKNOWN**.
4. **Why does the factory kernel image end mid-block (5 339 176 B)?** Is the
   remainder of the partition `0xff`, other data, or a second image? The
   backup in §6.2 step 2 answers this — it has not been done yet.
5. **Is the `user` partition readable to the end?** Measured stall at
   1 848 819 712 bytes (`scripts/loader-tail-read.py`).
6. **What is `CHECK_MASK` (`0x80`) semantically?** An RK29-SDK constant
   (`E-053`); nothing in v6.1 reads it, and the loader's use of it is
   **UNKNOWN**.
7. **Does the mask ROM validate the CRC-16 that `l`/`L` append?** The tool
   appends it (`rkflashtool.c:373-374`), but the ROM's check is **UNKNOWN** —
   and moot on this board, since `l`/`L` are not used.
8. **`RKFT_CMD_ERASESECTORS`, `TESTBADBLOCK`, `READ/WRITESPARE`,
   `READ/WRITEEFUSE`, `SETRESETFLASG` are defined but never used** — the
   tool has no code path for them. Whether the device supports them (and
   what they would do) is **UNKNOWN**.

---

## §8 Proposed evidence-IDs

Not yet added to `research/EVIDENCE-INDEX.md` — this file does not touch it.

| proposed | claim | confidence | source |
|---|---|---|---|
| `E-225` | `rkflashtool` v6.1 implements **14 verbs** (`v n p P r w e m M B i j b l L`); there is no `t`/`u`/`s`, and `f`/`g` exist only as commented-out usage lines. Every verb's argv syntax, USB command code, payload layout and payload source are tabulated. | `VERIFIED` (source) | `rkflashtool.c:126-325,363-653`; `rkflashtool.h:11-41` |
| `E-226` | **`rkflashtool` never checks the device's status**: the 13-byte response is read into `res` and never read again, and every `libusb_bulk_transfer` return value is discarded. A failed operation still prints `… Done!` and exits 0. | `VERIFIED` (source) + `VERIFIED` (live, `E-222`) | `rkflashtool.c:92,162-201,577` |
| `E-227` | **All flash addresses and sizes are in 512-byte sectors**, and a partition name is resolved from the **device's own parameter block** (`mtdparts=` line) — on this board `kernel` = offset `0x4000` sectors (byte `0x800000`), size `0x4000` sectors (8 MiB), confirmed by the tool's live stderr and by the resulting 8 388 608-byte read. | `VERIFIED` (source + live) | `rkflashtool.c:206-265`; upstream `README`; `research/device/rkflashtool/part-kernel.err` |
| `E-228` | The **parameter-block CRC** is `rkcrc32(0, text)` — CRC-32, polynomial `0x04C10DB7`, MSB-first, **not reflected**, seed 0, no final XOR — over the text at `+8`, stored **little-endian** at `8+length`. On this board: 631 bytes of text, CRC `0x156A3AB8` (`b8 3a 6a 15`) at offset `0x27F`. | `VERIFIED` (device bytes) | `rkflashtool.c:464-468,487-492`; factory image `0x578BF`; `rkcrc.h:212-220` |
| `E-229` | The Rockchip CRC-32 is **not** zlib/POSIX CRC-32 and **not** bzip2's: the byte is XORed into the top 8 bits **before** the 8 shift steps. Measured: `"123456789"` → `0x889A9615` (seed 0), `0x4CF8E577` (seed `0xFFFFFFFF`); zlib gives `0xCBF43926`, bzip2 `0xFC891918`. The vendor kernel's own CRC (`E-115`) and this repo's `crc32_vendor` are the **same function**. | `VERIFIED` (measured, 4 implementations + device bytes) | `rkcrc.h:32-66,135-220`; `crates/platform-rk29/src/waveform.rs:243-270` |
| `E-230` | The utility **builds on this host** (Apple clang 21.0.0, `libusb-1.0` 1.0.30) — both `rkflashtool` and `rkcrc` — with the upstream `Makefile` flags; `rkcrc.c` produces two benign 4-byte-array warnings. | `VERIFIED` (built) | §1.3 |
| `E-231` | **`w` cannot write a file whose size is not a multiple of 16 KiB byte-exactly**: a short read is not detected (only `≤ 0` is), so the tail of the last block keeps the previous block's bytes. The factory kernel image (5 339 176 B) is such a case (8 bytes affected). | `VERIFIED` (source + arithmetic) | `rkflashtool.c:428-446`; `research/device/rkflashtool/kernel-from-device.bin` |
| `E-232` | The board's **kernel partition holds a bare ARM image** (no `KRNL` wrapper — a scan of the whole 162 MB factory image finds no `KRNL` magic), so the `rkcrc -k` signature is **not** what this loader expects. | `VERIFIED` (bytes) | `research/device/rkflashtool/kernel-from-device.bin`; factory image scan |
| `E-233` | `j`'s `memset(ibuf, RKFT_IDB_BLOCKSIZE, 0xff)` fills **255 bytes with `0x10`** (arguments swapped) and leaves the 16 OOB bytes **uninitialised** — the intent was `0xff`. | `VERIFIED` (source) | `rkflashtool.c:569` |
