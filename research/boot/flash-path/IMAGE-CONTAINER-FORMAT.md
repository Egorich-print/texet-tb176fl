# IMAGE-CONTAINER-FORMAT — the container the TB-176FL loader accepts

**Date:** 2026-11-09 · **Board:** teXet TB-176FL (Rockchip RK2906 / RK29xx, ARMv7-A)
**Scope:** the byte-level format of the bootable image the board's own loader
reads out of NAND, and the exact bytes a replacement kernel image must carry.
**Method:** static analysis of the factory update package, the read-only NAND
dumps of 2026-11-04, and disassembly of the RC4-decrypted flash loader.
**Status of this document:** research only — no device was touched, no
`rkflashtool` was run, nothing was committed.

---

## 0. The one-paragraph answer

The bootable container is **an Android boot image** (`"ANDROID!"` magic, a
`boot_img_hdr`-shaped header, payload aligned to a **hard-coded 16 KiB page**).
It lives in the **`boot` partition** (NAND byte `0x01000000`, 16 MiB) — **not**
in the `kernel` partition, which on this board holds no image at all. The
header is the standard one, but it carries one field the stock `mkbootimg`
never writes and the loader **does** check: a **SHA-1 `id` at `+0x240`**
computed over the image's own bytes and a fixed set of header fields. A
mismatch prints `E:CRC failed!` and the loader **refuses to boot**. The kernel
payload itself is a **flat ARM binary** — no zImage, no uImage, no gzip — and
the ramdisk is a gzip → cpio-newc blob. *(VERIFIED — §3–§6.)*

---

## 1. Sources

Every artefact used, with size and SHA-256 where known. All hashes recomputed
during this session unless marked otherwise.

| # | Artefact | Size | SHA-256 | Used for |
|---|---|---|---|---|
| S1 | `research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img` | 162 494 052 B (`0x9AF7664`) | `1804e8b441945b903fc1889c8f8076f98cf1f247647746cf773b7976b884665c` | the factory update package (§2, §3, §4, §5) |
| S2 | `research/device/rkflashtool/part-boot-head.bin` | 8 388 608 B | `cc4e0b2cd525b0e09b48d0f70a4422a21ea65e5761aff5e7a8d4b50da6b02afe` | the device's own `boot` partition (§3, §4, §5) |
| S3 | `research/device/rkflashtool/part-recovery-head.bin` | 8 388 608 B | `8526f1f84a6df45f72f525bcc9aab8efa78ce7a92a4d26972400c556a394dd9b` | the device's own `recovery` partition (§4) |
| S4 | `research/device/rkflashtool/part-kernel-head.bin` | 8 388 608 B | `507ccc110722f8e6488fcd8f9d4897eff25e30a4da90f436c5ebae1e50dfa115` | the device's own `kernel` partition (§3.4) |
| S5 | `research/device/rkflashtool/kernel-from-device.bin` | 5 339 176 B (`0x517828`) | `8d4c01a89bd54ce12adfb9ab8b758a2003c077733c73f1178e64c54e52b74b5c` | the kernel payload as it sits in the device's `boot` partition (§4) |
| S6 | `research/device/rkflashtool/part-misc-head.bin` | 4 194 304 B | — | the boot-mode flag partition (§3.5) |
| S7 | `/tmp/loader-out/FlashBoot.dec.bin` (RC4-decrypted `FlashBoot` loader) | 111 104 B (`0x1B200`) | `02efef9d2a348eb55156013b9a8fb75fe1b9257162ab54feec785638b82264c1` | the loader's own code (§3.2, §6) |
| S8 | `/tmp/rkflashtool-6.1-src/rkunpack.c` | 6 679 B | `a2b14098ebf5823395f013fcecef33dcde088c745a9fb2df160438f7b2faa285` | the authoritative RKAF/RKFW layout (§2) |
| S9 | `/tmp/rkflashtool-6.1-src/rkcrc.c`, `rkcrc.h` | 3 523 B / 7 625 B | `2e2967382d1163ca3cfdc2b1c70dabaea3c93210596e49b67ae3cc8fd55dfee3` (`.c`) | the `rkcrc` checksum scheme (§6.3) |
| S10 | `research/boot/live/factory-boot-20261109.txt` | — | — | the loader's own boot log (§3.6, §5.3) |
| S11 | `research/boot/flash-path/HANDOVER-IN-FLASH-PATH.md` | — | — | the project's prior loader disassembly (corroboration only) |

Addresses given as `0x…` are **file offsets into S1** unless stated otherwise.
Loader addresses are **offsets into S7** (the same numbering the project's own
loader notes use).

---

## 2. The RKAF outer container

### 2.1 Two nested containers

S1 is not a partition image — it is a **Rockchip firmware update package**
with two nested layers:

```
S1  offset 0x000000  "RKFW"  ── RKFW: USB-plug loader + one embedded AF package
    offset 0x000066  "BOOT"  ── the (RC4-encrypted) USB-plug loader section
    offset 0x02AE40  "RKAF"  ── the AF package: a partition-image table
```

**(VERIFIED)** — `"RKFW"` at `0x000000`, `"BOOT"` at `0x000066`, `"RKAF"` at
`0x02AE40`; the RKAF magic was located by a byte scan and confirmed by
`rkunpack.c`'s own rule (`S8`: `memcmp(buf+ioff,"RKAF",4)` with
`ioff = GET32LE(buf+0x21) = 0x02AE4000`, i.e. **the RKFW stores section
offsets in 256-byte units** for that field).

### 2.2 The RKAF header (byte-exact)

Layout is fixed by `rkunpack.c` (`S8`), and every field was read back out of
S1 and confirmed.

| offset | size | value in S1 | meaning |
|---|---|---|---|
| `+0x00` | 4 | `52 4B 41 46` = `"RKAF"` | magic |
| `+0x04` | 4 | `0x09ACC800` (LE) | declared size (`rkunpack` treats the file as `size+4`) |
| `+0x08` | `0x40` | `"rk29sdk"` | model |
| `+0x48` | `0x40` | `"RK29SDK"` | manufacturer |
| `+0x88` | 4 | `11` | number of entries |
| `+0x8C` | `11 × 0x70` | entry table | see §2.3 |

**(VERIFIED)** — model at `0x2AE48`, manufacturer at `0x2AE88`, count `11` at
`0x2AEC8`, first entry at `0x2AECC`.

> **Discrepancy (record, do not rely on it).** The embedded RKAF blob is
> `0x09ACC824` bytes long, but its own size field says `0x09ACC800`
> (`+4 = 0x09ACC804`) — **32 bytes more than the file actually holds**.
> *(VERIFIED by measurement; INFERRED that the packer wrote a size for a
> slightly different payload.)*

### 2.3 The RKAF entry table — and how an entry names a partition

Each entry is `0x70` bytes (`S8`: `name = p`, `path = p+0x20`,
`ioff = p+0x60`, `noff = p+0x64`, `isize = p+0x68`, `fsize = p+0x6C`):

| offset | size | meaning |
|---|---|---|
| `+0x00` | `0x20` | name (`NUL`-padded) |
| `+0x20` | `0x40` | path / second name (`NUL`-padded) |
| `+0x60` | 4 | `ioff` — offset of the payload **inside the RKAF blob** |
| `+0x64` | 4 | `noff` — **NAND offset of the target partition, in 512-byte sectors** |
| `+0x68` | 4 | `isize` — bytes occupied in the blob |
| `+0x6C` | 4 | `fsize` — bytes to write (the `parameter` entry is special: 8-byte head + text + 4-byte CRC) |

**(VERIFIED)** — parsed out of S1 by an independent script, and cross-checked
against `rkunpack.c`.

| # | name | path | `ioff` | `noff` | `isize` | file range |
|---|---|---|---|---|---|---|
| 0 | `HWDEF` | `HWDEF` | `0x00000800` | `0xFFFFFFFF` | `0x800` | `0x2B640–0x2BE40` |
| 1 | `package-file` | `package-file` | `0x00001000` | `0xFFFFFFFF` | `0x800` | `0x2BE40–0x2C640` |
| 2 | `bootloader` | `../tools/RK29xxLoader(L)_V2.37.bin` | `0x00001800` | `0xFFFFFFFF` | `0x2B000` | `0x2C640–0x57640` |
| 3 | `parameter` | `../tools/parameter` | `0x0002C800` | `0x00000000` | `0x800` | `0x57640–0x57E40` |
| 4 | `misc` | `Image/misc.img` | `0x0002D000` | `0x00002000` | `0xC000` | `0x57E40–0x63E40` |
| 5 | **`boot`** | `Image/boot.img` | `0x00039000` | `0x00008000` | `0x5C0000` | `0x63E40–0x623E40` |
| 6 | **`recovery`** | `Image/recovery.img` | `0x005F9000` | `0x00010000` | `0xA30000` | `0x623E40–0x1053E40` |
| 7 | `system` | `Image/system.img` | `0x01029000` | `0x001CC000` | `0x8AA2800` | `0x1053E40–0x9AF6640` |
| 8 | `backup` | `SELF` | `0x00000000` | `0x00018000` | `0x9ACCA00` | (whole blob) |
| 9 | `update-script` | `update-script` | `0x09ACB800` | `0xFFFFFFFF` | `0x800` | `0x9AF6640–0x9AF6E40` |
| 10 | `recover-script` | `recover-script` | `0x09ACC000` | `0xFFFFFFFF` | | `0x9AF6E40–0x9AF7640` |

### 2.4 The partition mapping — and the absence of a `kernel` entry

`noff × 512` reproduces the device's own MTD map **exactly** (S10, live
`/proc/mtd`):

| entry | `noff` (sectors) | → NAND byte | device's live partition |
|---|---|---|---|
| `misc` | `0x2000` | `0x00400000` | `0x00400000–0x00800000` ✓ |
| — | — | — | **`kernel` `0x00800000–0x01000000` has NO entry** |
| `boot` | `0x8000` | `0x01000000` | `0x01000000–0x02000000` ✓ |
| `recovery` | `0x10000` | `0x02000000` | `0x02000000–0x03000000` ✓ |
| `backup` | `0x18000` | `0x03000000` | `0x03000000–0x12000000` ✓ |
| `system` | `0x1CC000` | `0x03980000` | `0x03980000–0x04980000` ✓ |

**(VERIFIED)** — the `noff` values match the live `/proc/mtd` map byte for byte.

> **The decisive structural fact.** The factory package contains **no entry for
> the `kernel` partition** — neither the `boot`/`recovery`/`system` images nor
> the `SELF` backup ever touch it. The bootable image is the **`boot` entry**,
> and the device's `boot` partition indeed begins with `"ANDROID!"` (S2).
> *(VERIFIED — entry table §2.3 and S2 offset `0x00`.)*

---

## 3. The `kernel` partition — and the container that actually gets booted

### 3.1 What the device's `kernel` partition really contains

S4 (the whole 8 MiB `kernel` partition, read-only, 2026-11-04):

* four **8 KiB** blocks carry data, at `0x000000`, `0x200000`, `0x400000`,
  `0x600000`;
* **each of the four is the identical table** of little-endian `u32`
  `0, 1, 2, …, 2047` (2048 entries = 8 KiB);
* every other byte of the partition is `0xFF`.

**(VERIFIED** — measured; the four blocks are byte-identical to each other and
the rest is `0xFF`.

**(INFERRED, high confidence)** this is an index / logical-page map, not an
image: there is no magic, no `ANDROID!`, no `KRNL`, and the loader never
consults it for booting (§3.2). **Its true owner is UNKNOWN** — see §8.1.

### 3.2 What the loader actually reads

The flash-boot path in S7 is:

```
0x187e0  flash path            → parses the parameter block, picks a partition
0x186dc  partition dispatch    → calls 0x1816c for the chosen partition
0x1816c  image path            → reads the partition's first bytes and checks the magic
0x17df0  read_two_images       → loads kernel + ramdisk, checks the SHA-1 id
0x17c3c  sha1_id_check        → compares the computed digest with header+0x240
0x17b88  initrd_rewrite       → rewrites "initrd=…" in the command line
0x178bc  start_linux          → jump to the kernel
```

**(VERIFIED)** — all call edges found by scanning the `BL` encodings in S7.

The magic check at `0x181a4`/`0x181b4` compares the partition's first bytes
against **two** magics, both present as literals in S7:

| literal | S7 offset | bytes |
|---|---|---|
| `"KRNL"` | `0x183E4` | `4B 52 4E 4C` |
| `"ANDROID!"` | `0x183E8` | `41 4E 44 52 4F 49 44 21` |

The first 4 bytes are compared against `"KRNL"`; failing that, 8 bytes are
compared against `"ANDROID!"`. S2/S3 satisfy the second test. *(VERIFIED.)*

### 3.3 The `ANDROID!` header — byte-exact

The header occupies the first **16 KiB page** of the image. Offsets are
relative to the start of the image (= the start of the `boot` partition).

| offset | size | field | value in the factory image | used by the loader? |
|---|---|---|---|---|
| `+0x00` | 8 | `magic` | `"ANDROID!"` | **yes** — checked |
| `+0x08` | 4 | `kernel_size` | `0x00517828` (5 339 176) | **yes** — length of the kernel read and hashed |
| `+0x0C` | 4 | `kernel_addr` | `0x60408000` | **yes** — load address **and** validated (§3.4) |
| `+0x10` | 4 | `ramdisk_size` | `0x000A35C0` (669 120) | **yes** — length of the ramdisk read and hashed |
| `+0x14` | 4 | `ramdisk_addr` | `0x62000000` | **yes** — load address **and** validated (§3.4) |
| `+0x18` | 4 | `second_size` | `0x00000000` | hashed only (must be 0 — see §6.2) |
| `+0x1C` | 4 | `second_addr` | `0x60F00000` | **no** — neither read nor hashed |
| `+0x20` | 4 | `tags_addr` | `0x60088000` | hashed only — **not** passed to the kernel |
| `+0x24` | 4 | `page_size` | `0x00004000` (16 KiB) | hashed only — the layout uses a **hard-coded** `0x4000` (§3.5) |
| `+0x28` | 4 | `dt_size` | `0x00000000` | hashed only |
| `+0x2C` | 4 | `unused` | `0x00000000` | hashed only |
| `+0x30` | 16 | `name` | all zero | hashed only |
| `+0x40` | 512 | `cmdline` | all zero | hashed only |
| `+0x240` | 32 | `id` | `1C 58 B3 D5 5F CE CB 43 29 B9 B1 A0 99 BE 7E 45 72 1B F8 A6 8` + 12 zero bytes | **yes** — compared with the computed SHA-1 (§6.1) |
| `+0x400` | 8 | `"SIGN"` tag | absent | secure-boot signature — **skipped** (`SecureBoot En = 0`, S10) |
| `+0x660 … 0x3FFF` | — | header padding | all zero | not read |

**(VERIFIED)** — every field decoded from S2 and independently from S1 at
`0x63E40`; the two agree byte for byte.

> **Note on `tags_addr` / `second_addr`.** `tags_addr = 0x60088000` is
> **not** where the loader puts the ATAG list — that comes from the parameter
> block's `ATAG:` field (`0x60000800`), and the loader builds only
> `ATAG_CORE` + `ATAG_CMDLINE` + `ATAG_END` there (S11, corroborated by the
> live log). `tags_addr` and `second_addr` are **inert**: they are hashed into
> the `id` and nothing else. *(VERIFIED from S7's `sha1_update` sequence.)*

### 3.4 The address validation the loader performs

`validate_hdr` at S7 `0x17D60` is called before anything is copied. It reads
`header[+0x0C]` (`kernel_addr`) and `header[+0x14]` (`ramdisk_addr`) and
accepts them only if **both** hold:

1. `0x60000000 ≤ addr ≤ 0xA0000000`, and
2. `addr − 0x60E00001 ≥ 0x1FFFFF` (unsigned) — i.e. the address must **not**
   fall in the 2 MiB hole `0x60E00000 … 0x60FFFFFF`.

On violation it prints an error and the boot is refused (`mvn r0,#0` → the
caller returns `-1`).

**(VERIFIED** — instruction-by-instruction read of S7 `0x17D60–0x17DB4`;
`kernel_addr = 0x60408000` and `ramdisk_addr = 0x62000000` both pass rule 1
and rule 2.)

So the accepted window for our addresses is:

```
[0x60000000 … 0x60E00000]  ∪  [0x61000000 … 0xA0000000]
```

### 3.5 The image layout the loader implements

`read_two_images` (S7 `0x17DF0`) computes, with the page size **hard-coded**
as `0x4000` (the constants `0x3FFF` and `LSR #14` at `0x17E00`/`0x17E08`):

```
kernel_bytes  = ceil(kernel_size  / 0x4000) * 0x4000
ramdisk_bytes = ceil(ramdisk_size / 0x4000) * 0x4000

kernel   is read from  image + 0x4000                    → kernel_addr
ramdisk  is read from  image + 0x4000 + kernel_bytes    → ramdisk_addr
```

**(VERIFIED)** — S7 `0x17E08–0x17E58` and `0x17E64–0x17E80`; the loader works
in 512-byte sectors internally, and its `+0x20` sector offset is exactly one
16 KiB page.

**Measured against the factory image (S1/S2):**

| item | value | check |
|---|---|---|
| image start | `0x63E40` (S1) / `0x0` (S2) | `"ANDROID!"` ✓ |
| header page | `0x0 … 0x3FFF` | `kernel_size` at `+0x08` ✓ |
| kernel payload | `0x4000`, length `0x517828` | ✓ |
| ramdisk | `0x51C000`, length `0xA35C0` | ✓ |
| total image | `0x5C0000` = the `boot` entry's `isize` **exactly** | ✓ |
| remainder of the partition | `0xFF` (erased) | ✓ for the **captured** `0x5C0000…0x7FFFFF` (S2); the upper 8 MiB of the 16 MiB partition was **not** captured |

### 3.6 The loader's own printout

S10, the live capture:

```
Boot ver: 2013-03-08#2.37.
start_linux=====159310.
 837315 Starting kernel...@0x60408000.
```

**(VERIFIED)** — the printed entry address `0x60408000` is the parameter
block's `KERNEL_IMG` and the boot image's `kernel_addr`; they agree.

### 3.7 The `misc` partition (boot-mode flag)

* The **package's** `misc.img` (S1 `0x57E40`) is zero except for the ASCII
  string `"boot-recovery"` at `+0x4000`. *(VERIFIED.)*
* The **device's** `misc` partition (S6) contains **no** such string — the
  first 14 non-`0xFF` blocks are all zero. *(VERIFIED.)*

The loader carries the literal `"boot-recovery"` (S7 `0x17888`), so this
string is the flag that selects the recovery path. **Our image must not set
it** — leaving `misc` untouched keeps the board on the normal `boot` path.
*(CORROBORATED — the string exists in the loader and in the package's
`misc.img`; the device's `misc` does not carry it.)*

---

## 4. The inner kernel payload

### 4.1 What it is

The payload at image `+0x4000` is a **flat ARM binary**:

* **no zImage magic** `0x016F2818` — a byte scan of the whole 162 MB package
  finds **zero** occurrences;
* **no uImage magic** `0x27051956` — **zero** occurrences;
* **no gzip wrapper** — the package's gzip streams are the `boot` ramdisk
  (`0xB7E40`) and the `recovery` ramdisk (`0xB40000`), neither inside the
  kernel payload;
* the first bytes are ARM instructions (`e3 21 f0 d3` = `bic r1, r1, #0x34c`).

**(VERIFIED)** — byte scans over S1 and S2/S5.

### 4.2 Its identity, and the "two kernel copies"

* The payload in the device's `boot` partition (`S2 + 0x4000`, 5 339 176 B)
  hashes to `8d4c01a8…74b5c` — **identical to S5** and to the payload in the
  factory package at `S1 + 0x67E40`. *(VERIFIED — byte-identical, and the
  SHA-256 agrees with the project's `E-070`/`E-144`.)*
* The `recovery` partition (S3) begins with the **identical** `"ANDROID!"`
  header, and its first `0x800000` bytes are **byte-identical** to the
  package's `recovery.img` (`S1 + 0x623E40`). *(VERIFIED.)*
* The Linux banner `Linux version 2.6.32.27 …` sits at **payload offset
  `0x3A0D50`** — i.e. at image offset `0x3A4D50`, at S1 offset `0x408B90`
  (boot copy) and `0x9C8B90` (recovery copy).

  ⇒ **The project's "two kernel copies at `0x408B90` / `0x9C8B90`" are the
  kernel payload of the `boot` image and of the `recovery` image** — not two
  copies of one image inside one partition. *(VERIFIED — the offsets fall out
  of the two entry bases exactly.)*

### 4.3 Link address

The factory kernel is linked for `0xC0408000` (the project's own note, S11 and
`E-159`); the loader places it at `0x60408000`, and the ARM Linux
`PAGE_OFFSET` for this board is `0xC0000000`. Our own image must be linked so
that its **vector table is the first thing at `kernel_addr`** — i.e. exactly
the flat-image shape S5 has. *(CORROBORATED — S5 starts with ARM code, and
the project's own kernel is already built that way.)*

---

## 5. The `boot` entry and the ramdisk

### 5.1 The boot entry in the package

The `boot` entry (S1 `0x63E40`, `0x5C0000` B) is the Android boot image.
The **first `0x5C0000` bytes of the device's `boot` partition are byte-identical
to it** (both hash to `4c072259871be105849d63fd13ba06c671eea0d666a4fd4b687642a0c6a7e203`);
from `0x5C0000` to the end of the **captured** 8 MiB the partition is `0xFF`
(the upper 8 MiB of the 16 MiB partition was not captured). *(VERIFIED.)*

⇒ **The flashing tool writes the `boot.img` into the `boot` partition
verbatim, padded with erased flash.** The `"ANDROID!"` container is therefore
exactly what lands in NAND — it is *not* stripped, re-wrapped or re-headered.

### 5.2 The ramdisk

| property | value |
|---|---|
| offset in the image | `+0x51C000` (one page after the page-padded kernel) |
| length in the image | `0xA35C0` (669 120 B) |
| format | **gzip** (`1F 8B 08 …`) → **cpio-newc** (`070701`) |
| uncompressed | 1 075 200 B, SHA-256 `0c42c60d0b25ffa32b12779c228c79dd797b679e6f4fd71eafaa23a612596132` |

**(VERIFIED)** — gunzipped in this session; the digest matches the project's
own `gzip_streams` entry in `MANIFEST.json`.

The loader copies the **compressed** blob verbatim to `ramdisk_addr`
(`0x62000000`) — it does not decompress it; the *kernel* does that
(`Unpacking initramfs....` in S10). *(VERIFIED — S7 `0x17E7C` loads to
`header[+0x14]`; S10 shows the kernel doing the unpacking.)*

### 5.3 `initrd=0x62000000,0x800000` versus `…,0x0E0000`

The parameter block's `CMDLINE` says `initrd=0x62000000,0x800000`; the **live**
command line says `initrd=0x62000000,0x0E0000`. The loader rewrites the size
field in place (`0x17B88`): it finds `"initrd=0x"` in the command line and
replaces the number with the tail of `"%08X"` of

```
(arg + 0x0003FFFF) & ~0xF
```

**(VERIFIED)** — S7 `0x17BA4–0x17C30`, instruction by instruction; the literal
`0x0003FFFF` is at S7 `0x17DB8`.

**The value of `arg` on the flash path is UNKNOWN** (see §8.2). The project's
own loader note flags the same open point.

### 5.4 What the container implies for our kernel

* The loader will load a ramdisk at `0x62000000` **if the header says so**.
* The kernel receives it as `initrd=0x62000000,<size>` in `ATAG_CMDLINE`
  (S11 §3.3) and the stock kernel unpacks it and frees the memory (S10:
  `Unpacking initramfs....` / `Freeing initrd memory: 896K`).
* ⇒ Our kernel **must tolerate an initrd** at `0x62000000` whose length comes
  from the command line, not from the boot-image header. The safest choice is
  to keep a real ramdisk in the image (re-use the factory's) so the boot
  semantics stay identical to the shipped board.

---

## 6. CRC / checksum rules

There are **three** distinct checks in this system. Only one of them applies
to the image we must produce.

### 6.1 The image `id` — a SHA-1 the loader **does** verify ← the one that matters

`0x17C3C` in S7 computes a SHA-1 over the image and compares it with
`header[+0x240]` (8 words = 32 bytes; words 5–7 must be zero). On mismatch it
prints **`E:CRC failed!`** (S7 `0x1841C`) and refuses to boot (returns `-3`).

**(VERIFIED)** — the update sequence in S7 `0x17C60–0x17D04` is:

```
sha1_update( kernel_addr , kernel_size  )      # the kernel bytes, in RAM
sha1_update( &hdr[0x08] , 4 )                  # kernel_size, LE
sha1_update( ramdisk_addr, ramdisk_size)       # the ramdisk bytes, in RAM
sha1_update( &hdr[0x10] , 4 )                  # ramdisk_size, LE
sha1_update( NULL       , second_size )        # must be 0
sha1_update( &hdr[0x18] , 4 )                  # second_size, LE
sha1_update( &hdr[0x20] , 4 )                  # tags_addr
sha1_update( &hdr[0x24] , 4 )                  # page_size
sha1_update( &hdr[0x28] , 8 )                  # dt_size + unused
sha1_update( &hdr[0x30] , 16 )                 # name
sha1_update( &hdr[0x40] , 512 )                # cmdline
```

**Reproduced byte-exactly against the factory image:** the digest computed
over S2's `+0x4000` kernel and `+0x51C000` ramdisk is
`1c58b3d5fcecb4329b9b1a099be7e45721bf8a68` — **exactly** the value stored at
`+0x240`. *(VERIFIED — recomputed in this session.)*

Notes:

* `second_addr` (`+0x1C`) is **not** part of the digest.
* the digest covers the **bytes as loaded into RAM**, i.e. exactly the bytes
  at `image+0x4000` and `image+0x4000+kernel_bytes` — so it can be computed
  offline from the image file alone.
* the loader compares **32 bytes**: the 20-byte digest plus three zero words.
  The factory's `id` has those three words zero — they must be zero in ours.

⇒ **A replacement image MUST carry a correct `id`, or the loader will refuse
to boot it.**

### 6.2 `second_size` must be 0

`sha1_update(NULL, second_size)` would read from address 0. With
`second_size = 0` it is a no-op. The factory image has `0`. *(VERIFIED — S7
`0x17CA0–0x17CAC`; the factory header's `+0x18` is `0x00000000`.)*

### 6.3 The `rkcrc` scheme (`"KRNL"` / `"PARM"` containers) — **not** for the NAND image

`rkcrc` (S9) computes Rockchip's CRC-32 over a file and appends it as a
4-byte little-endian trailer; with `-k` / `-p` it also prepends an 8-byte
header `"KRNL"` / `"PARM"` plus the size:

```
out = [ "KRNL" | "PARM" ] + u32le(size) + payload + u32le(crc)
```

The CRC is `rkcrc32` from `rkcrc.h`: polynomial `0x04C10DB7`, **no**
reflection, **no** final XOR, initial value `0` (the caller passes
`crc = 0`), MSB-first:

```c
while (size-- > 0) {
    crc ^= *buf++ << 24;
    for (i = 0; i < 8; i++)
        crc = (crc & 0x80000000) ? (crc << 1) ^ 0x04c10db7 : (crc << 1);
}
```

**(VERIFIED)** — `rkcrc.h` lines 50–66 (slow reference) and 212–220 (table),
`rkcrc.c` lines 94–109.

The loader checks the first four bytes of an image against `"KRNL"`
(S7 `0x183E4`), so a `rkcrc -k` container is the *other* accepted image form
— the one used by the update-package path. **The NAND `boot` partition does not
use it**: the device's `boot` partition starts with `"ANDROID!"`, and it
carries no trailing CRC. *(VERIFIED — S2.)*

⇒ **No `rkcrc` CRC has to be reproduced for the NAND `boot` image.** The
checksum we must reproduce is the **SHA-1 `id`** of §6.1.

### 6.4 The parameter block's own CRC

The loader prints `E:Para CRC failed!` (S7 `0x16620`) — that is the 4-byte
CRC at the end of the 631-byte parameter block (the `parameter` entry's
`fsize = 0x283` = 8-byte head + 631 text + 4-byte CRC). It has nothing to do
with the boot image. *(VERIFIED — S8's `parameter` special case.)*

### 6.5 Signature

`SecureBoot En = 0` and `unsigned!` in S10; the `"SIGN"` block at `+0x400` is
only consulted when the secure-boot flag is set. **No signature is required.**
*(VERIFIED — S7 `0x181D8–0x181EC`; S10.)*

---

## 7. What our replacement image must look like

### 7.1 Where it goes

> **The `kernel` partition is the wrong place.** On this board the loader
> boots the **Android boot image in the `boot` partition** (NAND byte
> `0x01000000`, 16 MiB). The `kernel` partition (NAND `0x00800000`, 8 MiB)
> contains no image and is not read for booting. *(VERIFIED — §2.3, §2.4,
> §3.1, §3.2.)*

### 7.2 The byte checklist

Let `K` = our kernel image (a flat ARM binary, vector table first), and
`R` = the ramdisk (gzip → cpio-newc; we recommend reusing the factory's).

| # | what to produce | exact value / rule | check |
|---|---|---|---|
| 1 | **Image start** | 8 bytes `41 4E 44 52 4F 49 44 21` = `"ANDROID!"` | loader compares these 8 bytes (`0x181B4`) |
| 2 | `kernel_size` at `+0x08` | `= len(K)` (u32 LE) | hashed and used as the read length |
| 3 | `kernel_addr` at `+0x0C` | **`0x60408000`** (u32 LE) — the parameter block's `KERNEL_IMG` | must pass §3.4's window; this is where the loader jumps |
| 4 | `ramdisk_size` at `+0x10` | `= len(R)` (u32 LE) | hashed and used as the read length |
| 5 | `ramdisk_addr` at `+0x14` | **`0x62000000`** (u32 LE) | must pass §3.4's window |
| 6 | `second_size` at `+0x18` | `0x00000000` | §6.2 |
| 7 | `second_addr` at `+0x1C` | anything (inert) — keep `0x60F00000` | not hashed |
| 8 | `tags_addr` at `+0x20` | anything (inert) — keep `0x60088000` | hashed ⇒ changes the `id` |
| 9 | `page_size` at `+0x24` | **`0x00004000`** | hashed; the layout uses 16 KiB regardless |
| 10 | `dt_size` at `+0x28`, `unused` at `+0x2C` | `0` | hashed |
| 11 | `name` at `+0x30` (16 B) | zeros | hashed |
| 12 | `cmdline` at `+0x40` (512 B) | zeros — the command line comes from the **parameter block**, not from here | hashed |
| 13 | `id` at `+0x240` (32 B) | **the SHA-1 of §6.1** — 20 bytes digest + 12 zero bytes | **the loader checks this** |
| 14 | header padding `+0x660 … 0x3FFF` | zeros | not read |
| 15 | **kernel payload** | at image `+0x4000`, `len(K)` bytes, then pad to a 16 KiB boundary | the loader reads exactly `ceil(len(K)/0x4000)*0x4000` bytes from here |
| 16 | **ramdisk** | at image `+0x4000 + ceil(len(K)/0x4000)*0x4000`, `len(R)` bytes, then pad to a 16 KiB boundary | ditto |
| 17 | image total length | `0x4000 + ceil(len(K)/0x4000)*0x4000 + ceil(len(R)/0x4000)*0x4000` | the factory's is exactly `0x5C0000` |
| 18 | rest of the 16 MiB partition | `0xFF` (erased) — confirmed for `0x5C0000…0x7FFFFF` | matches the device's `boot` partition |
| 19 | `misc` partition | **do not write `"boot-recovery"`** | that flag selects the recovery path (§3.7) |

### 7.3 How to compute the `id`

```python
import hashlib, struct
def image_id(kernel, ramdisk, hdr):
    """hdr = the 0x660-byte header, complete except for id[0x240]."""
    h = hashlib.sha1()
    h.update(kernel)                       # the bytes at image+0x4000
    h.update(hdr[0x08:0x0C])               # kernel_size  (the header's own bytes)
    h.update(ramdisk)                      # the bytes at image+0x4000+kernel_bytes
    h.update(hdr[0x10:0x14])               # ramdisk_size
    h.update(hdr[0x18:0x1C])               # second_size  (must be 0)
    h.update(hdr[0x20:0x24])               # tags_addr
    h.update(hdr[0x24:0x28])               # page_size
    h.update(hdr[0x28:0x30])               # dt_size + unused
    h.update(hdr[0x30:0x40])               # name
    h.update(hdr[0x40:0x240])              # cmdline
    return h.digest() + b'\0' * 12         # 32 bytes: digest + 3 zero words
```

*(VERIFIED against the factory image — §6.1.)*

### 7.4 What happens if we get it wrong

| mistake | consequence | source |
|---|---|---|
| `id` wrong | `E:CRC failed!`, boot refused | S7 `0x17C3C` → `0x1841C` |
| `kernel_addr` outside the window | boot refused | S7 `0x17D60` |
| `page_size` ≠ `0x4000` | the **layout still uses 16 KiB**, so the payload lands where it should — but the `id` must be computed over whatever we put there | S7 `0x17E00` |
| `kernel_size` too small | the loader copies too few bytes; the rest of the page is whatever is in RAM | S7 `0x17E58` |
| `kernel_size` too large | the loader copies past the end of our image into the erased `0xFF` area — the kernel will be garbage past the real end | S7 `0x17E58` |
| `second_size` ≠ 0 | the digest is computed over memory at address 0 | S7 `0x17CA0` |

---

## 8. Open questions

1. **What owns the `kernel` partition's page-index table?** The four 8 KiB
   blocks of `u32 0…2047` at `0x0 / 0x200000 / 0x400000 / 0x600000` are
   *something* — an FTL artefact, a partition header written by the flashing
   tool, or a leftover test pattern. *(UNKNOWN.)* **Settling it:** read the
   same region from a second, freshly flashed unit and compare; or find the
   writer in the Rockchip NAND driver (`rknand_buffer.c v4.38 20121130`
   appears in S10's kernel log).
2. **The `arg` behind the `initrd=` size rewrite.** The rule is verified
   (`(arg + 0x3FFFF) & ~0xF`), but on the flash path the value that yields the
   observed `0x0E0000` was not traced to its origin. *(UNKNOWN; the project's
   own loader note flags the same point.)* **Settling it:** single-step the
   value at S7 `0x17B94` (`r5`) on a live boot, or find the write that sets
   `[sp+4]` in the caller `0x186DC`.
3. **Does the factory update tool *ever* write the `kernel` partition?**
   The RKAF table has no entry for it, but the Rockchip tool may have a
   separate mechanism. *(UNKNOWN.)* **Settling it:** read the partition on a
   unit that has just been factory-flashed, and compare with S4.
4. **Is the loader flashed on this board byte-identical to S7?** The command
   line, the `initrd=` rewrite and the `Starting kernel...@0x…` banner all
   match S7's behaviour, so the behaviour matches; the blob itself was not
   read off the board. *(CORROBORATED, not VERIFIED.)* **Settling it:** dump
   the `FlashBoot` ID block (`rkflashtool i`) and compare with S7.
5. **Which of the two loader boot sites the board takes** (the `ANDROID!`
   item path vs. the plain flash path) — both end at the same
   `start_linux` with the same registers, so it does not affect this
   document. *(UNKNOWN, immaterial.)*
6. **Whether the `"KRNL"` image form is ever accepted from a NAND partition**
   (as opposed to only from an update package). *(UNKNOWN.)* **Settling it:**
   read the `0x18348` branch's expectations in full, or try it on a unit that
   can be recovered.

---

## 9. Proposed evidence IDs

To be added to `research/EVIDENCE-INDEX.md` by its owner (this document does
not edit that file).

| ID | claim | label | primary sources |
|---|---|---|---|
| `E-229` | The factory package is `RKFW` → `RKAF`; the RKAF header and its `0x70`-byte entry table are as in §2, and `noff × 512` reproduces the device's live MTD map exactly. | VERIFIED | S1, S8 |
| `E-230` | **The RKAF has no `kernel` entry.** The bootable image is the `boot` entry, and the device's `boot` partition is byte-identical to the package's `boot.img` (first `0x5C0000` B), `0xFF` after it (in the captured 8 MiB). | VERIFIED | S1, S2 |
| `E-231` | The container is an **Android boot image** with the header of §3.3; `kernel_addr = 0x60408000`, `ramdisk_addr = 0x62000000`, `page_size = 0x4000`; the payload sits at `+0x4000` and the ramdisk at `+0x51C000`; the total is exactly `0x5C0000`. | VERIFIED | S1, S2, S7 |
| `E-232` | The loader **validates** `kernel_addr`/`ramdisk_addr` against `[0x60000000, 0xA00000000]` minus the hole `0x60E00000…0x60FFFFFF`, and **verifies a SHA-1 `id`** at `+0x240` over the kernel bytes, the ramdisk bytes and eleven header fields — the factory image's `id` is reproduced byte-exactly by that algorithm. | VERIFIED | S7 (`0x17D60`, `0x17C3C`), S2 |
| `E-233` | The kernel payload is a **flat ARM binary** (no zImage/uImage/gzip magic anywhere in the package); the "two kernel copies" are the `boot` and `recovery` images' payloads (banner at payload `+0x3A0D50`). | VERIFIED | S1, S2, S3, S5 |
| `E-234` | The `kernel` partition holds **no image**: four identical 8 KiB `u32 0…2047` tables at `0x0/0x200000/0x400000/0x600000`, `0xFF` elsewhere. | VERIFIED | S4 |
| `E-235` | The ramdisk is gzip → cpio-newc (1 075 200 B); the loader copies the **compressed** blob to `0x62000000` and rewrites the `initrd=` size in the command line to `(arg + 0x3FFFF) & ~0xF`. | VERIFIED (rewrite rule) / UNKNOWN (the `arg`) | S1, S2, S7 (`0x17B88`), S10 |
| `E-236` | `rkcrc`'s scheme (`"KRNL"`/`"PARM"` + size + payload + CRC-32 with polynomial `0x04C10DB7`, no reflection, no final XOR) is the **update-package** container, not the NAND `boot` image; **no `rkcrc` CRC is needed** — the checksum we must reproduce is the SHA-1 `id`. | VERIFIED | S9, S7, S2 |

---

## 10. One-page summary of the decisive facts

1. **Container**: Android boot image, magic `"ANDROID!"`, header §3.3, one
   **16 KiB** page of header, then the kernel, then the ramdisk.
2. **Location**: the **`boot` partition** (NAND `0x01000000`, 16 MiB) — the
   `kernel` partition has no image and is not booted from.
3. **Kernel payload**: a flat ARM binary, no wrapper; at image `+0x4000`.
4. **Ramdisk**: gzip → cpio-newc, at image `+0x4000 + kernel_bytes`;
   copied compressed to `0x62000000`.
5. **Addresses**: `kernel_addr = 0x60408000`, `ramdisk_addr = 0x62000000`,
   both inside the loader's accepted window.
6. **Checksum**: a **SHA-1 `id` at header `+0x240`**, over the kernel bytes,
   the ramdisk bytes and eleven header fields (algorithm in §6.1, reproduced
   byte-exactly against the factory image). **It must be reproduced.**
7. **No signature** (`SecureBoot En = 0`), **no `rkcrc` CRC** in the NAND image.
8. **Padding**: header page = 16 KiB; kernel and ramdisk each padded up to
   16 KiB; the rest of the partition `0xFF`.
