# Initrd / ramdisk handling by the teXet TB-176FL FlashBoot loader

**Scope:** does the Rockchip FlashBoot loader load a ramdisk, where does it come
from, how does it hand it to the kernel, and what does that force a replacement
kernel to do?

**Status:** every code claim below is cited with a file offset in
`/tmp/loader-out/FlashBoot.dec.bin` (SHA-256 `02efef9d…64c1`, 111 104 bytes).
Every hardware claim is cited with the file it came from. Conclusions that the
available evidence does not settle are marked **UNKNOWN** rather than guessed.

---

## §1 Question & method

### Question

1. Does the loader parse `initrd=0x62000000,0x800000` out of the `CMDLINE`, or
   are those two numbers compiled into the loader?
2. If it loads an initrd: which NAND partition, how many bytes, to which
   address, and what is the source format (gzip / cpio / `boot.img` container)?
3. Does the loader verify the initrd, and does it zero or reserve the region?
4. What does the factory Android kernel do with the initrd?
5. Is `0x62000000..0x627FFFFF` (8 MiB) free for our own kernel if we do not
   want a ramdisk — or will the loader refuse to jump?
6. Does the ramdisk pointer reach the kernel in a register, or only through the
   ATAG list?

### Method

* **Disassembly.** `rizin -a arm -b 32` (`aaa`, `pdf`, `axt`) and an independent
  `capstone` linear sweep over `/tmp/loader-out/FlashBoot.dec.bin`. The binary
  is linked at base 0, so **file offset == link address**; PC-relative
  references (`add rX, pc, #imm`, `ldr rX, [pc, #imm]`) resolve to file
  offsets, while absolute RAM pointers live in the literal pool. (A first
  capstone sweep desynchronised on the interleaved string/code layout — rizin's
  analysis was used for the call graph.)
* **Cross-validation by recomputation.** The whole model was checked against
  the vendor firmware `research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img`:
  the boot-image header was decoded, the ramdisk payload was located, and the
  image's SHA-1 signature was **recomputed byte-for-byte and matched**.
* **Cross-validation against the board.** The live UART capture
  `research/boot/live/factory-boot-20261109.txt` shows the command line the
  kernel actually received and the size it actually freed.
* **No hardware writes.** No `rkflashtool` verb was executed at all in this
  pass; nothing was read from the device either.

---

## §2 Does the loader load a ramdisk? — **Yes, unconditionally**

### 2.1 The loader always loads a ramdisk

`fcn.00017df0` (`0x17df0`) is the "load kernel + ramdisk, then boot" function.
It contains two unconditional copies:

```
0x17e40  add   r0, sb, r6, lsl 9     ; kernel bytes  = r6 * 512
0x17e4c  add   r1, r8, 0x20          ; source        = Q + 0x20 sectors (16 KiB)
0x17e50  add   r2, sl, r0, asr 9     ; count         = sectors + 1
0x17e54  ldr   r0, [r4, 0xc]         ; destination   = S[0x0c]  (kernel_addr)
0x17e58  bl    fcn.00017a4c          ; copy

0x17e64  add   r0, sb, r7, lsl 9     ; ramdisk bytes = r7 * 512
0x17e74  add   r0, r8, r6            ; source        = Q + kernel_sectors
0x17e78  add   r1, r0, 0x20          ;                 = Q + kernel_sectors + 0x20
0x17e7c  ldr   r0, [r4, 0x14]        ; destination   = S[0x14]  (ramdisk_addr)
0x17e80  bl    fcn.00017a4c          ; copy
```

`fcn.00017a4c` (`0x17a4c`) is the flash→RAM copier: it calls the NAND/FTL
device callback `fcn.00001450` in chunks of ≤ `0x4000` sectors, advancing the
**source in 512-byte sectors** and the **destination in bytes**
(`0x17a94`/`0x17a98`). Its only failure path is a read error (`0x17a8c` →
return −2).

**There is no "no ramdisk" code path.** The ramdisk copy is not guarded by any
test of the ramdisk size, and the kernel jump that follows is not guarded by
the presence of a ramdisk. Even with `ramdisk_size = 0` the loader still copies
**one sector (512 bytes)** to `ramdisk_addr`, because the count is
`sectors + 1` (`0x17e50`, `0x182c8`).

### 2.2 Where do the numbers come from? — **both parsed and compiled, but not from where one would expect**

There are **two independent mechanisms** that read `initrd=`:

#### (a) `fcn.00015ae0` (`0x15ae0`) — parses `initrd=<addr>,<size>` out of the CMDLINE

This is the "real" parser. It is reached from the parameter-block tag parser:
`fcn.00015f20` (`0x15f20`) handles the `CMDLINE:` tag at `0x16070` and copies
the string into the parameter-block struct at `+0x30` (`0x16348`–`0x16350`),
then calls `fcn.00015bac` (`0x15bac`), which at `0x15c84` calls `fcn.00015ae0`.

```
0x15af4  add   r1, r0, 0x30          ; the CMDLINE string (PB + 0x30)
0x15b08  blx   fcn.00019638          ; strcpy into a 64 KiB local
0x15b20  blx   fcn.00019598          ; strtok_r over " "  (delimiter at 0x15d70)
0x15b34  add   r1, pc, 0x238         ; 0x15d74 "initrd="
0x15b38  bl    fcn.000196c4          ; strncmp(token, "initrd=", 7)
0x15b58  add   r0, r0, r6            ; token + 7
0x15b60  bl    fcn.00016714          ; strtoul(token+7, &end, 0)
0x15b64  str   r0, [r4, 0x24]        ; PB[0x24] = initrd ADDRESS
0x15b68  mov   r0, 0x80000
0x15b6c  str   r0, [r4, 0x20]        ; PB[0x20] = 512 KiB default
0x15b78  cmp   r1, 0x2c              ; ',' ?
0x15ba0  bl    fcn.00016714          ; strtoul(after comma, NULL, 0)
0x15ba4  str   r0, [r4, 0x20]        ; PB[0x20] = initrd SIZE
```

`strtoul` is called with **base 0**, so the `0x` prefix in `0x62000000` is
honoured: the literal text `initrd=0x62000000,0x800000` **is parsed by the
loader** into `PB[0x24] = 0x62000000` and `PB[0x20] = 0x800000`.

#### (b) `fcn.00017b88` (`0x17b88`) — **rewrites** the size field of that same entry

```
0x17bac  add   r6, r5, r1            ; r6 = ramdisk_bytes + 0x3FFFF
0x17bb0  add   r1, pc, 0x204         ; 0x17dbc "initrd=0x"
0x17bb4  bfc   r6, #0, #0x10         ; clear bits 0..16 (mask 0x1FFFF, see §3.4)
0x17bb8  blx   fcn.0001926c          ; copy the literal "initrd=0x" into the scratch buffer
0x17bc0  add   r0, r4, 0x30          ; the CMDLINE
0x17bc4  blx   fcn.000195b8          ; strstr(cmdline, "initrd=0x")
0x17bd0  add   r4, r0, 0x12          ; → the SECOND comma-separated field
0x17bdc  blx   fcn.000195b8          ; strstr(field, " ")
0x17be0  sub   r5, r0, r4            ; token length
0x17be8  cmp   r0, 0x30              ; must start with '0'
0x17bf4  cmp   r0, 0x78              ; …and 'x'
0x17bfc  cmp   r5, 0xa               ; length 8..10
0x17c04  cmp   r5, 8
0x17c18  blx   fcn.0001926c          ; sprintf(sp, "%08X", r6)
0x17c30  bl    fcn.00016a94          ; memcpy(field+2, sp+(10-len), len-2)
```

`match + 0x12` is the *second* number of `initrd=0xADDR,SIZE`, i.e. the
**size**; the **address** field is never read or written by this function.

The rewritten value is verified against the board: the parameter block says
`initrd=0x62000000,0x800000`
(`research/factory-firmware/extracted/parameter.txt:15`), and the kernel
received `initrd=0x62000000,0x0E0000`
(`research/boot/live/factory-boot-20261109.txt:38`) — the loader changed
`0x800000` → `0x0E0000`.

#### (c) But the **load** uses the image header, not the cmdline

`fcn.00017df0` takes the ramdisk address and size from the **boot-image
header** `S` (the first 2 KiB of the selected partition, read at
`0x6037bf5c`):

| header offset | meaning (as used by the loader) | code |
|---|---|---|
| `S[0x08]` | kernel image size in bytes | `0x17df8`–`0x17e10` |
| `S[0x0c]` | kernel load address | `0x17e54` |
| `S[0x10]` | ramdisk size in bytes | `0x17e14`–`0x17e20` |
| `S[0x14]` | ramdisk load address | `0x17e7c` |

So: **`0x62000000` is not compiled into the loader** — it is a number in the
parameter block's CMDLINE *and* in the boot-image header; the loader uses the
header's copy to decide where to put the ramdisk, and rewrites the cmdline's
copy of the *size* to match what it actually loaded. The cmdline's address
field is never parsed by the loader; it is only meaningful to the **kernel**
(§4).

---

## §3 Source of the ramdisk

### 3.1 It is inside the `boot` partition, in a Rockchip "ANDROID!" boot-image container

The loader reads the container from the **start of the selected partition**
(`Q` = the partition's flash sector, passed down
`fcn.000186dc:0x18724` → `fcn.0001816c:0x18194` → `fcn.00001450` with
`r0 = Q`, `r1 = 0x6037bf5c`, `r2 = 4` sectors).

**Which partition?** `fcn.000187e0` (`0x187e0`) chooses between the
partitions the parameter block calls **`boot`**, **`recovery`** and
**`kernel`**:

```
0x18810  ldr   r0, [r7]          ; r7 = 0x6009a814 (a "tried boot" flag)
0x18818  beq   0x188b4           ; flag == 0 (the normal case) → "boot"

0x188b4  ldr   r2, [r4, 0x24]
0x188bc  ldr   r1, [r5, 0x3ec]   ; index of the "boot" partition
0x188c4  bl    fcn.000186dc      ; read the container from "boot"
0x188cc  beq   0x188ec          ; on failure → fall through to "kernel"

0x1889c  ldr   r1, [r5, 0x3f0]   ; index of the "recovery" partition
0x188a4  bl    fcn.000186dc      ; (tried when the flag is set)

0x188ec  ldr   r2, [r4, 0x10]
0x188f4  ldr   r1, [r5, 0x3e8]   ; index of the "kernel" partition
0x188fc  bl    fcn.000186dc      ; last resort
```

So in the normal case the container is read from **`boot`**, and `kernel` is
the last fallback. (The `boot` attempt, on failure, sets the flag at
`0x6009a814` and re-enters the `recovery` path — `0x188d0`–`0x188e8`.)

The indices come from the parameter block's partition table: `fcn.00015bac`
(`0x15bac`) looks each name up with `fcn.00015a94` (`0x15a94`, `strcmp` over a
44-byte-stride table) and stores them at `PB+0x3e4`…`PB+0x3fc`
(`misc`, `kernel`, `boot`, `recovery`, `system`, `backup`, `snapshot`).

That matches the project's own live dumps (`E-228`): the **`boot`** partition
(16 MiB) begins with `"ANDROID!"`, while the **`kernel`** partition (8 MiB)
holds no image at all. ⇒ **the container we must replace lives in the `boot`
partition.**

The tag at `S[0]` selects the container flavour:

```
0x181ac  cmp   r0, r1        ; 0x183e4 = 0x4c4e524b "KRNL"
0x181b0  beq   0x18348       ; old "KRNL" flavour
0x181b8  add   r1, pc, 0x228 ; 0x183e8 "ANDROID!"
0x181c0  blx   fcn.000195e4  ; memcmp(S, "ANDROID!", 8)
0x181c8  bne   0x182ec       ; → "E:Invaid tag(0x%08X)!"
```

The vendor `boot` partition starts with **`ANDROID!`** — the standard
AOSP-style boot-image header, in Rockchip's 16 KiB variant. Its layout, read
from `research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img`
at file offset `0x63E40`:

| offset | size | value | meaning |
|---|---|---|---|
| `0x00` | 8 | `ANDROID!` | magic |
| `0x08` | 4 | `0x00517828` | kernel size (5 339 176 B) |
| `0x0c` | 4 | `0x60408000` | kernel load address (= `KERNEL_IMG`) |
| `0x10` | 4 | `0x000A35C0` | ramdisk size (669 120 B) |
| `0x14` | 4 | `0x62000000` | ramdisk load address |
| `0x18` | 4 | `0` | `second_size` (`E-228`) |
| `0x1c` | 4 | `0x60F00000` | `second_addr` (`E-228`) |
| `0x20` | 4 | `0x60088000` | `tags_addr` (`E-228`) |
| `0x24` | 4 | `0x00004000` | `page_size` = 16 KiB (`E-228`) |
| `0x28` | 4 | `0` | `dt_size` |
| `0x2c` | 4 | `0` | `unused` |
| `0x30` | 16 | all zero | name |
| `0x40` | 512 | empty | cmdline (**not used** — see §4) |
| `0x240` | 20 | `1c58b3d5…8a68` | **SHA-1 signature** (§3.3) — the first 20 bytes of `E-228`'s 32-byte `id` field; the remaining 12 bytes are zero |

Container layout (all offsets confirmed against the vendor image):

```
file 0x63E40 +0x0000  16 KiB  boot-image header ("ANDROID!")
              +0x4000         kernel, 0x517828 bytes — **raw ARM code**, no
                              zImage/uImage/gzip wrapper (no 0x016f2818 magic
                              at +0x20; verified here and by `E-228`)
              +0x51C000       ramdisk, 0xA35C0 bytes — gzip
```

(The loader hard-codes the 16 KiB page: the kernel is always taken from
`Q + 0x20` sectors — `0x17e4c` — whatever the header's `page_size` field
says.)

The loader's arithmetic reproduces this exactly: the kernel is read from
`Q + 0x20` sectors (16 KiB) and the ramdisk from
`Q + 0x20 + ceil16K(kernel_size)/512` sectors (`0x17e4c`, `0x17e74`–`0x17e78`).

### 3.2 The format is **gzip** (a gzip-compressed cpio initramfs)

The ramdisk payload in the vendor image begins `1f 8b 08 00 …` — a gzip
stream. The factory kernel confirms the interpretation: it prints
`Unpacking initramfs....` and then `Freeing initrd memory: 896K.`
(`research/boot/live/factory-boot-20261109.txt`).

**It is not a separate NAND partition** (there is no `initrd`/`ramdisk`
partition in `mtdparts`), and **it is not inside the kernel image** — it is a
sibling of the kernel inside the `boot` partition's boot-image container.

### 3.3 The loader **does** verify the ramdisk — as part of the image SHA-1

`fcn.00017c3c` (`0x17c3c`) hashes, in this order:

| what | code |
|---|---|
| the kernel image **as it now sits in RAM** at `kernel_addr`, `kernel_size` bytes | `0x17c60`–`0x17c6c` |
| the header's `kernel_size` field (4 B) | `0x17c70`–`0x17c7c` |
| the **ramdisk as it now sits in RAM** at `ramdisk_addr`, `ramdisk_size` bytes | `0x17c80`–`0x17c8c` |
| the header's `ramdisk_size` field (4 B) | `0x17c90`–`0x17c9c` |
| `S[0x18]`, `S[0x20]`, `S[0x24]` (4 B each) | `0x17ca0`–`0x17cdc` |
| `S[0x28]` (8 B), `S[0x30]` (16 B), `S[0x40]` (512 B) | `0x17ce0`–`0x17d0c` |

then compares the digest against the 20-byte signature stored at `S[0x240]`
(`0x17d30`–`0x17d3c`). A mismatch → `0x17d40 movne r0, 0` → the caller
prints **`SHA ERROR!`** (`0x17ed0`) and returns −3 → **the boot is aborted**
(`0x17ec8`).

**This is not optional.** The vendor image's signature recomputes exactly
with the recipe above:

```
computed sha1 : 1c58b3d5fcecb4329b9b1a099be7e45721bf8a68
stored  @0x240: 1c58b3d5fcecb4329b9b1a099be7e45721bf8a68   MATCH
```

⇒ **Any replacement kernel image we build must carry a correct SHA-1 at header
offset `0x240`, or the loader will refuse to boot it.**

### 3.4 The size the loader writes into the cmdline

`fcn.00017b88` computes `r6 = arg + 0x3FFFF` and then clears the low bits
with a `BFC` (`0xe7cf601f`, `0x17bb4`). The argument is the ramdisk size
**rounded up to a whole 16 KiB page** (`r7 << 9`), and the mask is
**`0xFFFF`**, so the result is always a multiple of 64 KiB:

```
arg = round_up(ramdisk_size, 0x4000)
r6  = (arg + 0x3FFFF) & ~0xFFFF
```

Two measurements pin the formula down:

| container | `ramdisk_size` | `arg` | rewritten `initrd=` |
|---|---|---|---|
| factory | `0xA35C0` | `0xA4000` | `(0xA4000 + 0x3FFFF) & ~0xFFFF` = **`0x0E0000`** (896 KiB) |
| ours | `0` | `0` | `(0 + 0x3FFFF) & ~0xFFFF` = **`0x030000`** (192 KiB) |

The factory row is what the board's kernel received
(`initrd=0x62000000,0x0E0000`) and exactly what it reported freeing
(`Freeing initrd memory: 896K`). The second row is what **our own** boot
printed on 2026-11-09 (`initrd=0x62000000,0x030000` —
`research/boot/live/our-kernel-boot-20261109.txt`). The second row is what
settles the mask: `0xFFFF` produces both values, `0x1FFFF` produces
`0x020000` for the second, and `0x3FFFF` produces `0`.

> **RESOLVED (2026-11-09):** the mask is **`0xFFFF`** — the low 16 bits are
> cleared. Both rizin and capstone print the instruction as
> `bfc r6, #0, #0x10`, and two readings of that are possible: A32 spells the
> bitfield instruction **`BFC Rd, #lsb, #msb` with `msb` inclusive** (which
> would mean bits 0..16, mask `0x1FFFF`), or the printed second operand is
> a **width** (mask `0xFFFF`). The factory value alone cannot separate them
> — `0x0E0000` comes out of both. Our own container does separate them, and
> it comes out at `0x030000`, which is the `0xFFFF` reading. The earlier
> note in this file claimed `0x1FFFF` on the strength of the operand syntax
> alone; the measurement overrules it.
>
> The argument convention (the raw byte count against the page-rounded one)
> is immaterial: both give the same two numbers, because
> `round_up(0xA35C0, 0x4000)` and `0xA35C0` land in the same 64 KiB bucket
> after the `+ 0x3FFFF`.

The loader therefore **over-reports** the ramdisk size: the factory's
670 144 bytes are reported as 896 KiB, and our single sector is reported as
192 KiB. It is harmless — the gzip stream carries its own length, and a
kernel that honours `initrd=` frees the region it was told about.

### 3.5 The loader neither zeroes nor reserves the region

`fcn.00017a4c` only copies bytes. There is no `memset` of the destination and
no "reserve" mechanism — the reservation is implicit: the bytes at
`ramdisk_addr` are simply overwritten. The loader's own memory manager has no
notion of the region.

---

## §4 Address and register handover of the ramdisk

### 4.1 The kernel entry sequence

`fcn.000178bc` (`0x178bc`) is the jump. Its tail:

```
0x179b8  bl    fcn.000159ec     ; 0x1a758 clean D-cache + dsb/isb
                             ;  0x1a8b4 clear SCTLR[0]  (MMU off)
                             ;  0x1a840 clear SCTLR[2],[12] (C-/I-cache off)
0x179bc  msr   cpsr_c, 0xd3     ; SVC mode
0x179c0  ldr   r2, [r5, 0xc]    ; r2 = ATAG list base
0x179c4  mov   r1, sb           ; r1 = machine type
0x179c8  mov   ip, r6           ; ip = kernel address
0x179cc  mov   r0, 0            ; r0 = 0
0x179d0  pop   {r4, r5, r6, r7, r8, sb, sl, lr}
0x179d4  bx    ip               ; → kernel
```

with the arguments supplied by `fcn.000187e0` (`0x18908`–`0x1891c`):

```
r0 = PB[0x10]  = KERNEL_IMG   = 0x60408000   (kernel entry)
r1 = PB[0x04]  = MACHINE      = 2929         (machine type)
r2 = PB[0x08]  = ATAG         = 0x60000800   (ATAG list base)
r3 = PB + 0x30                              (the CMDLINE string)
```

(`fcn.00017df0:0x17eb4`–`0x17ec4` passes the same values, with the kernel
address taken from the image header `S[0x0c]`.)

### 4.2 The ATAG list contains **only two tags**

`fcn.000178bc` builds the ATAG list at `0x60000800`:

```
0x17924  ldr   r0, [0x17b74]    ; 0x54410001  = ATAG_CORE
0x17934  str   r0, [r4, 4]
0x17938  mov   r0, 5            ; size = 5 words
0x1793c  str   r0, [r4]
0x17940..0x17948               ; ATAG_CORE data = 0,0,0
...
0x17974  ldr   r0, [0x17b78]    ; 0x54410009  = ATAG_CMDLINE
0x17978  str   r0, [r1, 4]
0x17980  blx   fcn.00019688     ; strlen(cmdline)
0x17990  str   r1, [r0], 8      ; ATAG size, then the text
0x179b0  str   r7, [r0, 4]      ; tag = 0  → end of list
0x179b4  str   r7, [r0]         ; size = 0
```

A scan of **every** PC-relative literal load in the whole binary finds exactly
two ATAG tag constants — `0x54410001` (`0x17924`) and `0x54410009`
(`0x17974`). There is **no ATAG_MEM (`0x54410004`), no ATAG_INITRD
(`0x54410002`), no ATAG_BOOTPARAMS**.

### 4.3 ⇒ The ramdisk reaches the kernel **only as text in the command line**

There is **no register, no ATAG tag and no register-passed pointer** that
carries the ramdisk address or size. The *only* channel is the
`ATAG_CMDLINE` string, and the kernel must parse `initrd=<addr>,<size>` out
of it itself.

That is exactly what the factory kernel does: the Rockchip Linux 2.6.32.27
kernel takes `initrd=0x62000000,0x0E0000` from `/proc/cmdline`, unpacks the
gzip cpio at `0x62000000` (`Unpacking initramfs....`), and frees it
(`Freeing initrd memory: 896K`).

> **This is the key asymmetry for us.** A stock Linux kernel does **not**
> understand `initrd=addr,size` — it expects an `ATAG_INITRD` tag or a
> built-in initramfs. The factory kernel works only because Rockchip patched
> it. **Our replacement kernel will simply see an unknown `initrd=` parameter
> and ignore it** — which is exactly what we want, but it means the loader
> will still have copied a ramdisk into RAM at `0x62000000`.

---

## §5 Memory-region consequences for a replacement kernel

### 5.1 The loader's address-range check

`fcn.00017d60` (`0x17d60`) validates the two load addresses before anything
is copied. With `A = S[0x0c]` (kernel) and `B = S[0x14]` (ramdisk):

```
0x17d68  ldr   r3, [0x17dd4]    ; 0x1FFFFF
0x17d6c  sub   r4, r1, 0x60000001
0x17d74  sub   r4, r4, 0xe00000 ; r4 = A - 0x60E00001
0x17d78  cmp   r4, r3
0x17d7c  subhs r0, r2, 0x60000001
0x17d80  subhs r0, r0, 0xe00000 ; r0 = B - 0x60E00001
0x17d84  cmphs r0, r3
0x17d88  blo   0x17da8          ; → error
0x17d8c  cmp   r1, 0xa0000000   ; A ≤ 0xA0000000 ?
0x17d90  cmpls r2, 0xa0000000   ; B ≤ 0xA0000000 ?
0x17d94  bhi   0x17da8          ; → error
0x17d98  cmp   r1, 0x60000000   ; A ≥ 0x60000000 ?
0x17d9c  cmphs r2, 0x60000000   ; B ≥ 0x60000000 ?
0x17da0  movhs r0, 0            ; OK
0x17da4  pophs {r4, pc}         ; return 0
0x17da8  add   r0, pc, 0x28     ; "kernel=%x,ramdisk=%x"
0x17db0  mvn   r0, 0            ; return −1
```

The effective rule:

> **Both** the kernel address **and** the ramdisk address must lie in
> `0x60000000 … 0xA0000000` (the DRAM window) **and must not** lie in
> `0x60E00000 … 0x60FFFFFF` (a forbidden 2 MiB window).

A violation prints `kernel=%x,ramdisk=%x` and returns −1; the callers turn
that into `Load failed!` (`0x18928`) and **never jump**.

**Consequence:** `ramdisk_addr = 0` in our image header would make the
loader **refuse to boot** (0 is below `0x60000000`). We must always supply a
legal DRAM address for the ramdisk slot, even if we want no ramdisk.

### 5.2 Region table, `0x60000000 … 0x6C000000`

| Region | Size | Owner | Source / confidence |
|---|---|---|---|
| `0x60000000..0x600007FF` | 2 KiB | free (below the ATAG block) | `VERIFIED` (ATAG base from `parameter.txt:10`) |
| `0x60000800..0x60000A3F` | ~640 B | **ATAG list** — `ATAG_CORE` (20 B) + `ATAG_CMDLINE` (header + up to 512 B of text) | `VERIFIED` (`0x17924`, `0x17974`, `0x17990`) |
| `0x6009A430..0x6009ABxx` | ~2 KiB | FlashBoot's own USB state / command buffer / bulk staging — still live at hand-over | `VERIFIED` (`research/boot/EXEC-SDRAM-HANDOVER.md:96-98`) |
| `0x6035B960`, `0x6035B980`, `0x6035BA60` | — | FlashBoot globals (`RECOVERY_KEY`, `PWR_HLD`, `COMBINATION_KEY`, …) — corrected 2026-11-09: `0x6035B960` is the **RECOVERY_KEY** struct, `0x6035B980` is `PWR_HLD` (`E-250`) | `VERIFIED` (literal pool) |
| `0x6037BF5C..0x6037C75B` | 2 KiB | FlashBoot's boot-image header buffer (`S`) | `VERIFIED` (`0x183e0` literal pool) |
| `0x60408000..` | — | **the kernel image** — raw ARM code loaded here by the loader; also the jump target (`KERNEL_IMG`) | `VERIFIED` (`0x17e54`, `0x18918`) |
| `0x608E2000..0x611F7643` | — | the *factory* kernel's `.data`/`.bss` (live `/proc/iomem`) | `VERIFIED` (`research/boot/BOARD-RAM-EXTENT.md` §2c) |
| `0x60E00000..0x60FFFFFF` | 2 MiB | **forbidden to the loader** for kernel and ramdisk addresses | `VERIFIED` (`0x17d74`–`0x17d88`) — *purpose* **UNKNOWN** |
| `0x62000000..0x627FFFF` | 896 KiB used of 8 MiB | **the ramdisk** — gzip cpio initramfs, copied by the loader | `VERIFIED` (header `S[0x10]`, `0x17e7c`; `0x0E0000` on the board) |
| `0x62800000..0x6BDFFFFF` | ~149 MiB | free System RAM (subject to our own BSS) | `VERIFIED` (System RAM end from live `/proc/iomem`) |
| `0x6BE00000..0x6BEFFFFF` | 1 MiB | `ebc buf` — the E-Ink waveform buffer (`WAV_ADDR`) | `VERIFIED` (`parameter.txt:14`) |
| `0x6BF00000..0x6C7FFFFF` | 9 MiB | `win1 buf` | `VERIFIED` (live `/proc/iomem`) |
| `0x6C800000..0x6CFFFFFF` | 48 MiB | unclaimed remainder of the 256 MiB part | `UNKNOWN` (see `BOARD-RAM-EXTENT.md` §2c) |

### 5.3 Answer to the critical question

> **Is `0x62000000..0x627FFFFF` guaranteed free for our own kernel if we do
> not want a ramdisk? Would the loader refuse to jump?**

**No — it is not free, and the loader will not refuse to jump.**

* The loader **always** copies the ramdisk (or, with `ramdisk_size = 0`, one
  512-byte sector) to `ramdisk_addr` — §2.1. With the factory header
  (`ramdisk_addr = 0x62000000`) the whole 8 MiB window is a loader-written
  scratch area.
* The loader **will not** refuse to jump merely because there is no ramdisk.
  It *will* refuse if `ramdisk_addr` is not a legal DRAM address (§5.1), and
  it *will* refuse if the SHA-1 does not match (§3.3).
* Therefore, to use `0x62000000..0x627FFFFF` for our own kernel we must
  **change the boot-image header we ship**, not the loader:
  * set `ramdisk_addr` (`S[0x14]`) to some other legal DRAM address outside
    `0x60E00000..0x60FFFFFF` (e.g. `0x62800000`, which is otherwise free), and
  * set `ramdisk_size` (`S[0x10]`) to `0` — one sector will still be copied
    there, which is harmless;
  * recompute the SHA-1 at header offset `0x240` over the recipe of §3.3.
* **The command line** then needs care:
  * the loader rewrites the size of the `initrd=` entry
    (`0x17b88`) — with `ramdisk_size = 0` that becomes
    `initrd=0x62000000,0x000000`, which a Rockchip-patched kernel would try
    to unpack (0 bytes ⇒ harmless), and a stock kernel ignores anyway;
  * the cleanest is to **remove `initrd=…` from the parameter block's
    CMDLINE entirely**. Our kernel then never sees it.
    * Caveat: `fcn.00015ae0` writes the initrd address into `PB[0x24]`, and
      `fcn.000187e0` later re-uses `PB[0x24]` as the **recovery** partition's
      load base (`0x18894`/`0x188a4`). For the "ANDROID!" container flavour
      the load address comes from the image header anyway, so this overload
      is harmless for us — but it is a genuine aliasing bug in the loader.
* The **kernel load address** must stay `0x60408000`:
  * the image header's `S[0x0c]` is where the loader copies the kernel
    (`0x17e54`) and, in the `fcn.00017df0` path, where it jumps;
  * the parameter block's `KERNEL_IMG` (`PB[0x10] = 0x60408000`) is where the
    `fcn.000187e0` path jumps (`0x18918`).
  * The two must agree. Changing the load address means changing **both** the
    image header and the parameter block.
* Also note the loader's **2 MiB forbidden window** `0x60E00000..0x60FFFFFF`
  overlaps the factory kernel's `.data`/`.bss`; our kernel should avoid it
  too.

---

## §6 Open questions

1. **Purpose of the forbidden window** `0x60E00000..0x60FFFFFF`. It overlaps
   the factory kernel's `.data`/`.bss` (`0x608E2000..0x611F7643`), so it may
   be there to protect the running kernel's data — but that is inference, not
   evidence. **UNKNOWN.**
2. **The `BFC` width at `0x17bb4`** (§3.4): empirically the low 15 bits are
   cleared; the ARM encoding of `0xe7cf601f` as printed by rizin/capstone
   says 16. **UNKNOWN** (immaterial — the empirical value is confirmed by the
   board).
3. **Semantics of boot-image header fields `0x1c` (`0x60F00000`), `0x20`
   (`0x60088000`), `0x24` (`0x00004000`)** — *resolved by `E-228`*: they are
   `second_addr`, `tags_addr` and `page_size` (16 KiB). They are hashed into
   the signature but not used by the loader's copy logic, and `0x1c` is
   explicitly *skipped* by the hash. The **meaning** of `second_addr` and
   `tags_addr` is still **UNKNOWN**.
4. **The vendor image holds two "ANDROID!" containers** (file offsets
   `0x63E40` and `0x623E40`) with the same kernel but different ramdisks
   (`ramdisk_size 0xA35C0` vs `0x5132F2`). Per `E-228` the live device's
   `boot` and `recovery` partitions both start with this header; which of the
   two vendor-image copies is which is **UNKNOWN** (the RKFW container's layout
   does not map 1:1 onto the NAND `mtdparts`). The one analysed in detail
   here is the one with `ramdisk_size = 0xA35C0`, which is the value `E-228`
   reports for the live `boot` partition.
   *Note:* the live device's `boot` partition has not been re-read in this
   pass, so its `ramdisk_size` may differ from the vendor image's. The
   mechanism is identical either way.
5. **The old "KRNL" container flavour** (`0x18348`–`0x183d0`, 2040-byte
   header, payload at `Q+4` sectors, no separate ramdisk copy) is not
   exercised by this board's vendor image. Whether the loader would still
   take that path for a hand-built image is **UNKNOWN**.
6. **The loader's own code placement in RAM at hand-over.** Its *data* is
   known (see the table), but the address its code runs from is not derivable
   from this binary (it is linked at base 0 and position-independent by
   construction). **UNKNOWN** — irrelevant for the kernel, since the loader
   never returns.
7. **How the factory kernel learns its RAM window** (`0x60000000..0x6BDFFFFF`)
   when there is no `ATAG_MEM` and no `mem=` in the command line. The
   Rockchip kernel's own board data is the likely source
   (`research/boot/BOARD-RAM-EXTENT.md` §2c). **UNKNOWN** — and it matters
   for our kernel, which will have to learn its RAM window some other way.

---

## §7 Proposed evidence-IDs

For `research/EVIDENCE-INDEX.md` (the index currently runs to `E-229`).
**Not added to the index by this pass**, as instructed.

| ID | Claim | Confidence | Source / location |
|---|---|---|---|
| `E-230` | The FlashBoot loader **always** loads a ramdisk: `fcn.00017df0` copies `ceil16K(ramdisk_size)/512 + 1` sectors to `ramdisk_addr` unconditionally (`0x17e64`–`0x17e80`); with `ramdisk_size = 0` one 512-byte sector is still copied. | `VERIFIED` | `FlashBoot.dec.bin` `0x17df0`, `0x17e40`–`0x17e80`; copier `0x17a4c` |
| `E-231` | The loader **parses** `initrd=<addr>,<size>` out of the parameter-block CMDLINE (`strtoul` base 0 → `PB[0x24]` = address, `PB[0x20]` = size) **and** rewrites the size field of that same entry with a loader-computed value. The **load** address/size come from the boot-image header, not from the cmdline. | `VERIFIED` | `0x15ae0` (`0x15b34`–`0x15ba4`), `0x17b88` (`0x17bb0`–`0x17c30`), `0x17df0` (`0x17e54`, `0x17e7c`) |
| `E-232` | The ramdisk is **not** a NAND partition: it is a gzip stream inside the `kernel` partition's Rockchip "ANDROID!" boot-image container, immediately after the zImage (container: 16 KiB header, kernel at `+0x4000`, ramdisk at `+0x51C000` in the vendor image). | `VERIFIED` | `teXet_TB-176FL_firmware_v1.0.img` `0x63E40` (header), `0x57FE40` (ramdisk, magic `1f 8b 08 00`); loader `0x17e4c`, `0x17e74`–`0x17e78` |
| `E-233` | The loader **verifies** the ramdisk: the boot-image SHA-1 (compared at header offset `0x240`, `0x17d30`–`0x17d3c`) covers the ramdisk bytes **in RAM** plus the kernel bytes and the header fields; a mismatch aborts the boot with `SHA ERROR!` (`0x17ed0`). The vendor image's signature recomputes exactly. | `VERIFIED` | `0x17c3c`–`0x17d44`; recomputation over `SRC-IMG` reproduces `1c58b3d5…8a68` |
| `E-234` | The kernel receives the ramdisk **only as text**: the ATAG list built at `0x60000800` contains exactly `ATAG_CORE` (`0x54410001`) and `ATAG_CMDLINE` (`0x54410009`) — no `ATAG_MEM`, no `ATAG_INITRD`. The kernel entry is `r0 = 0`, `r1 = MACHINE (2929)`, `r2 = 0x60000800`, after D-cache clean, MMU off, I-/C-cache off. | `VERIFIED` | `0x178bc` (`0x17924`, `0x17974`, `0x179b8`–`0x179d4`); literal-pool scan finds no other ATAG constant |
| `E-235` | The loader refuses to boot unless **both** the kernel and the ramdisk load address are in `0x60000000..0xA0000000` **and** outside `0x60E00000..0x60FFFFFF`; otherwise it prints `kernel=%x,ramdisk=%x` and returns −1 (`Load failed!`). A `ramdisk_addr` of 0 is therefore fatal. | `VERIFIED` | `0x17d60`–`0x17db4`, `0x18264`/`0x17e28`, `0x18928` |
| `E-236` | The loader rewrites the cmdline's initrd size to `0x0E0000` (896 KiB) on the live board, against the parameter block's `0x800000`; the kernel reports `Freeing initrd memory: 896K`. | `VERIFIED` | `research/boot/live/factory-boot-20261109.txt:38` and the `Freeing initrd memory` line; `research/factory-firmware/extracted/parameter.txt:15` |
| `E-237` | The factory kernel is a Rockchip-patched Linux 2.6.32.27 that parses `initrd=addr,size` out of `/proc/cmdline` itself, unpacks the gzip cpio and frees the region. A stock kernel would ignore the parameter. | `VERIFIED` (mechanism) / `INFERRED` (that the patch is Rockchip's) | live boot log (`Unpacking initramfs....`, `Freeing initrd memory: 896K`) |

### Cross-references (no new IDs needed)

* **`E-228`** already establishes the container's field layout, that the
  container lives in the **`boot`** partition, that the kernel payload is raw
  ARM code and the ramdisk is gzip → cpio-newc, and that the `kernel`
  partition holds no image. This pass adds: *which partition the loader
  selects* (`fcn.000187e0` tries `boot` first, `kernel` second), *the SHA-1
  at header offset `0x240`* (the first 20 bytes of `E-228`'s 32-byte `id`
  field) and its exact coverage.
* **`E-224`** already read the ATAG writer at `0x178bc`–`0x179d4`; this pass
  confirms independently that the list holds **only** `ATAG_CORE` and
  `ATAG_CMDLINE`, and adds the pre-jump cache/MMU sequence
  (`0x1a758`/`0x1a8b4`/`0x1a840`).
* **`E-225`** (the live boot log) supplies the kernel-visible command line
  and the `Freeing initrd memory: 896K` line that pin the patched size.
