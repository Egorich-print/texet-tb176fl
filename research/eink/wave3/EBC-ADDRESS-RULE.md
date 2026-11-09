# EBC-ADDRESS-RULE — the `+0xA000_0000` in `ebc_frame_start` is an address translation, not a start flag

**Date:** 2026-11-09 · **Artefact:** the factory kernel, carved from
`research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img`
(SHA-256 `1804e8b4…`) by `tools/kernel-recover/recover_kernel.py`.

**Offsets.** Every offset below is a **kernel-file offset** = `VA − 0xC0408000`;
add `0x67E40` for the offset in the 162 MB `.img`; a byte-identical
second kernel sits at `0x627E40`.

**Labels.** `VERIFIED` = read off the bytes or a repository file; `CORROBORATED`
= an independent route agrees; `INFERRED` = a deduction; `UNKNOWN` = not
established.

---

## 0. The one-paragraph answer

The `+0xA000_0000` is **not** a factory "start flag": it is the factory
kernel's **virtual→physical address translation**, so the word in the EBC's
image-address register is a **physical DDR address**. The factory *adds* the
constant (`add r1, r1, #0xa0000000`, word `0xE281120A`, `0x19A820`) to a
**kernel virtual** pointer from `__kmalloc` and stores the result in
`REG 0x24`; `REG 0x28` gets **zero**, not "address | flag". This kernel maps
RAM at physical `0x6000_0000` under `PAGE_OFFSET 0xC000_0000`, so
`VA = PA + 0x6000_0000` and the constants are exact complements
(`0x6000_0000 + 0xA000_0000 ≡ 0 mod 2³²`), hence `VA + 0xA000_0000 ≡ PA`.
`VERIFIED` (instructions) / `CORROBORATED` (two routes, §2). So the rule is
plain: **the buffer must lie in this board's RAM**; nothing needs to live
below `0x2000_0000`. `E-139` is `REJECTED`, `E-239` replaces it.

## 1. The factory's image-address computation

The instruction is an **addition**, not an OR, and the pair written is
**address + zero**. `ebc_frame_start` (`0x19A7BC`):

```
c05a2810  ldr r1, [r4, #0x158]      ; the code buffer, a kernel VA
c05a2814  mov r6, #0                ; r6 = 0
c05a2820  add r1, r1, #0xa0000000   ; word 0xE281120A — carry kept
c05a282c  str r1, [r2, #0x24]       ; REG 0x24 = the converted address
c05a2830  str r6, [r4, #0x104]      ; stash the zero
c05a283c  str r1, [r2, #0x28]       ; REG 0x28 = 0
```

`VERIFIED` — `0x19A810`/`0x19A820`/`0x19A82C`/`0x19A83C`. The same `add`
appears on the other two frame paths, `0x19A8D8` (full-window) and `0x19A96C`
(direct-window), each followed by the same `str … [r2, #0x24]` and
`str 0 … [r2, #0x28]`. `ebc_image_addr_set` (`0x199E68`) writes `0x24`/`0x28` from its arguments
and does **not** add the constant.

## 2. Where the address comes from

**It is not the descriptor.** The stated lead, `check_auto_image_sARM`
(`0x19D540`), reads a **16-bit** field at `+0x24` (`c05a5578  ldrh fp,
[sl, #0x24]`) and splits it into four nibbles it substitutes into a 32-bit
word (`c05a55ac`–`c05a55e4`) — a bit-mask, not an address. The descriptor's
address field is `+0x04` (written at `0x199B40`), read by
`ebc_register_update` (`0x19A1C4`) — the *window* path. `VERIFIED`.

**The operand is a kernel virtual pointer.** `ebc_info + 0x158` is written
exactly once in the whole E-Ink region: `c05a4298  bl __kmalloc` (`0x19C298`)
then `c05a42a0  str r0, [r4, #0x158]` (`0x19C2A0`). `__kmalloc` returns a slab
**virtual** address. `VERIFIED`.

**Two routes say the result is physical.**

1. *The kernel-wide constant pairing.* `add rX, rX, #0xa0000000` occurs 91
   times in the kernel, `add rX, rX, #0x60000000` 81 times; the immediates
   are exact complements. In `paging_init` the kernel converts
   physical→virtual with `c040c610  add r1, r0, #0x60000000` (`0x4610`) and
   virtual→PFN with `c040c848  add r3, r0, #0xa0000000` +
   `c040c85c  lsr r3, r3, #0xc` (`0x4848`/`0x485C`); `valid_phys_addr_range`
   bounds a RAM range with it too (`c04380a4`, `c04380bc`); and the driver
   itself compares `REG 0x24` against `VA + 0xA0000000`
   (`ebc_auto_tast_function`, `0x19B3AC`–`0x19B3BC`). `VERIFIED`.
2. *The page-frame route.* The pool's base is converted with
   `c05a4180  add sl, r0, #0xa0000000` (`0x19C180`) and the pair is handed to
   `ebc_buf_init` (`0x19C1C4`), which stores it as `c05a7c50  str r6, [r7,
   #4]` (**physical**) and `c05a7c44  str r8, [r7, #8]` (**virtual**).
   `ebc_phy_buf_base_get` (`0x19F9E0`) returns the `+0xA0000000` value;
   `ebc_mmap` (`0x19CBE0`) shifts it `asr r5, r0, #0xc` (`0x19CC10`) and calls
   `remap_pfn_range` (`0x19CC64`). A page frame number only means anything if
   the input is physical. `CORROBORATED`.

**So the address is** a `__kmalloc` slab buffer of 134 400 bytes (one byte per
four pixels) in the `0xC0xx_xxxx` slab range, whose **physical** image lies
in DDR at `0x60xx_xxxx`. The runtime number is `UNKNOWN`.

## 3. What memory below `0x2000_0000` this board has

**No usable RAM.** The factory kernel's own board-data resource table
(re-derived with `tools/kernel-recover/parse_board_data.py`) lists six memory
windows — the lowest at `0x1010_0000`, the rest at `0x6BE0_0000` and above —
but **no RAM resource anywhere below `0x2000_0000`**. `VERIFIED`.

Below `0x2000_0000` the board has the **on-chip SRAM**, physical base **0**,
16 KiB, virtual `0xFEF00000–0xFEF03FFF` (`rk29_iomap.h:34`, `memory.h:59-64`,
RK2918 SDK tree) — `INFERRED` for an RK2906, far too small and reserved for
the boot stub. The DDR part is 256 MiB at `0x60000000..0x6FFFFFFF` (loader banner `DDR3 …
size=256MB`); the kernel is given System RAM `0x60000000–0x6BDFFFFF` (190 MiB,
`research/boot/BOARD-RAM-EXTENT.md`). The RK29 tree decodes DDR **only** at
`0x60000000` (`RK29_SDRAM_PHYS`, `rk29_iomap.h:40`), so there is **no low
alias**. `VERIFIED`.

The loader's own guard uses the same constant as an address transform:
`FlashBoot.dec.bin` `0x1620c  add r0, r4, #0xa0000000 ; 0x16210  cmp r0,
#0x20000000 ; 0x16214  pophs {r2,r3,r4,pc}`
(`research/kernel/LOADER-WINDOW-STAGING.md` §2.1). The arithmetic accepts
exactly `0x60000000–0x7FFFFFFF`, the DDR window. (`BOARD-RAM-EXTENT.md:135`
and `board.ld:86-88` give a wider range for the same three instructions.) A
flag constant has no business in an "is this a RAM address?" test. `VERIFIED`
(the bytes), `CORROBORATED` (the reading).

## 4. What it means for our kernel

The old rule is **refuted, not narrowed**: `image_address_is_usable()`'s
demand that bits 29 and 31 be clear rejects the factory's *own* addresses
(`0x60xx_xxxx` has bit 29 set) — which is why our board printed `img =BAD`
(`research/boot/live/our-kernel-boot-20261109.txt:90`).
`crates/platform-rk29/src/ebc.rs` now carries `VA_TO_PHYSICAL_OFFSET`
(documented as a translation, `ebc.rs:220`), a System-RAM range check
(`ebc.rs:235`), and `program_frame_start()` writing the address **unchanged**
and `0` to `REG 0x28` (`ebc.rs:606-613`) — commit `10141ac`. `VERIFIED`.

This kernel runs with **the MMU off**, is linked at the **physical** address
`0x60408000` (`firmware/kernel/linker/board.ld`) and has a 16 MiB heap at
`0x6044F330`. So a kernel must implement:

1. a **contiguous, physical** buffer of drive codes — one phase slice,
   `width × height / 4` bytes (120 000 for our 600×800 Gray4 frame), in
   System RAM, clear of the ramdisk at `0x6200_0000`;
2. write **that physical address** into `REG 0x24` and `0` into `REG 0x28` —
   **no** addition, **no** bit-29/31 constraint;
3. feed the **phase table** to the 16 KiB aperture at `0x10115000`, 4 KiB per
   page — it carries the waveform, never the pixels
   (`research/eink/wave3/EBC-IMAGE-BUFFER.md` §2);
4. trigger the frame by the register sequence around the address pair
   (`0x3C`/`0x08`/`0x00`), not the address word — `INFERRED`.

**On the two readings.** Reading (A) — "the address carries a start flag, so
the image must live below `0x2000_0000`, and the frame must then be fed in
chunks through the 16 KiB DSP RAM" — is **not supported**: its premise was
reading the translation as a flag; the aperture's payload is the phase table,
not pixels. Reading (B) — the image address is a
physical DDR address the EBC DMA-reads from System RAM — is supported by §1
and §2. **No chunking of the image is required.**

## 5. Open questions

* The factory's **runtime** physical image-buffer address: `UNKNOWN` (a
  `__kmalloc` result); only its *kind* — a DDR slab buffer — is known.
* The meaning of `REG 0x28 = 0`: `UNKNOWN`.
* What triggers the frame besides the address pair: `INFERRED` from the
  register sequence; `UNKNOWN` from the kernel alone.
* Whether several phases must be resident at once: `UNKNOWN`; and whether the
  aperture carries anything but the phase table: `UNKNOWN`.
