# Where the EBC reads the frame from — the image buffer, the buffer queue, and the DSP aperture

**Date:** 2026-11-09 · **Source:** the factory kernel image
(`research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img`, SHA-256
`1804e8b4…`), re-carved with `tools/kernel-recover/recover_factory_kernel.py`
into `/tmp/ebc-image-buffer` (28 604 kallsyms, `VA = kernel-file offset + 0xC0408000`).
Every offset below is a **kernel-file offset**; every instruction is quoted from the
recovery. Confidence labels follow `research/EVIDENCE-INDEX.md`.

---

## 0. The one-paragraph answer

The EBC does **not** read the `win1 buf` framebuffer window, and it does **not** read
the 16 KiB aperture at `0x1011_5000` for pixel data. It reads a **kernel-heap buffer
in System RAM, by DMA**, through the image-address register pair **`0x24`/`0x28`**
(`IMAGE_ADDR`/`IMAGE_ADDR_2` in `crates/platform-rk29/src/regs.rs` — *not* `0x00`/`0x04`,
which are `TOP_CTRL` and `SCAN_CTRL`). The value written there is the **physical
address** of a 134 400-byte buffer that the host driver fills with the drive codes
(one byte per four pixels, one phase). The `add #0xA000_0000` that our notes read as a
"frame-start flag" is, on this kernel, the **virtual→physical conversion**: the factory
kernel maps RAM at physical `0x6000_0000` under `PAGE_OFFSET 0xC000_0000`, so
`VA − PA = 0x6000_0000` and `VA + 0xA000_0000 ≡ PA (mod 2³²)`. The *same* addition is
applied to the DSP buffer pool's base, and that base is then handed to
`remap_pfn_range` as a **page frame number** — which only means anything if it is
physical. `VERIFIED` (instructions) / `CORROBORATED` (the two independent routes to
"this is a physical address"). The 16 KiB aperture carries **only the waveform/phase
table**, 4 KiB per page — never the pixels.

## 1. The factory's writes

All three frame paths write the same pair — single-transform (`add` at `0x19A820`),
full-window (`0x19A8D8`) and direct-window (`0x19A96C`):

```
c05a2810  ldr      r1, [r4, #0x158]      ; the code buffer (kernel VA)
c05a2820  add      r1, r1, #0xa0000000   ; word 0xE281120A — VA -> PA on this kernel
c05a282c  str      r1, [r2, #0x24]       ; IMAGE_ADDR
c05a283c  str      r1, [r2, #0x28]       ; IMAGE_ADDR_2 = 0
```

`ebc_image_addr_set` (`0x199E68`) writes the same pair (`0x24`, `0x28`) and then
`0x50 = 0xFFFF`.

The code buffer itself is allocated in the probe, `rk29_ebc_probe`
(`0x19C180`–`0x19C2C0`):

```
c05a4154  ldr r3, [r4, #0xb4]     ; 600            (window B)
c05a415c  ldr r7, [r4, #0xb0]     ; 896            (window A)
c05a4160  mul r7, r7, r3
c05a4164  lsl r7, r7, #1          ; 1 075 200      -> the buffer pool
c05a416c  bl  __kmalloc           ; r8 = pool VA, mask 0xD0
c05a4180  add sl, r0, #0xa0000000 ; sl = pool "physical" base
...
c05a41c4  bl  ebc_buf_init        ; (phy=sl, virt=r8, total=1 075 200, chunk=268 800)
...
c05a4298  bl  __kmalloc           ; 134 400 bytes
c05a42a0  str r0, [r4, #0x158]    ; <-- THE IMAGE BUFFER
c05a42b8  bl  __kmalloc           ; 134 400 bytes
c05a42c0  str r0, [r4, #0x15c]    ; the next phase slice
```

`full_win_mode_data_change` (`0x199EA8`) writes the drive codes into `+0x158`
(`bl` at `0x19A92C`) and, one phase index further, into `+0x15C` (`0x19A954`): the
phase index is `count − ebc_info[0x08]` (`rsb r5,r5,r8`, `0x199EF8`) and
`ebc_info[0x08]` is decremented between the two calls (`0x19A948`). The size is
exactly `ebc_info[0x98] × ceil(ebc_info[0xB0]/4) = 600 × 224 = 134 400` bytes —
one byte per source word, four pixels per word (`strb` at `0x199FB0`).

## 2. The buffer queue and the DSP aperture

`ebc_buf_init` (`0x19FB0C`) carves the 1 075 200-byte pool into **four** descriptors of
268 800 bytes each (loop `0x19FC58`–`0x19FD3C`, stopped by the list count reaching 4),
each holding `+0x04` = physical address, `+0x08` = virtual address, `+0x10` = size,
`+0x00` = state. Two 100-entry arrays live in the control block at `0xC095F498`:
the **empty** list at `+0x0C` and the **DSP** list at `+0x14` (`buf_list_init` at
`0x19FBB0`/`0x19FBFC`; `buf_list_get`/`_add`/`_remove` at `0x19F344`/`0x19F3F0`/`0x19F378`).
The queue is userspace-facing: `ebc_mmap` (`0x19CBE0`) takes `ebc_phy_buf_base_get()`
and passes `base >> 12` to `remap_pfn_range` (`0x19CC10`, `0x19CC64`), and ioctl
`0x7000` hands the user a free buffer's **physical** address plus its offset
(`0x19CCF8`–`0x19CD10`); ioctl `0x7001` looks the buffer up by physical address
(`ebc_find_buf_by_phy_addr`, `0x19CE5C`) and pushes it onto the DSP list
(`0x19CEB4`). `ebc_thread` pops it (`ebc_dsp_buf_get`, `0x19AD34`), copies the frame
into `ebc_info+0x14C` (`memcpy`, `0x19AE14`) and starts the frame (`0x19AE4C`).

The aperture at `base+0x1000` (`0x1011_5000`) receives **4 KiB per page** of the
phase table, copied verbatim from `[ebc_info+0x13C] + page*0x1000` (`0x19AAD4`,
`0x19ABAC`). The same pointer is the **phase table** the host transform indexes
(`ldr r8,[r3,#0x13c] ; add r5,r8,r5,lsl #6`, `0x199F00`/`0x199F08`) — so the aperture
carries the *waveform*, not the image. The factory never writes past `base+0x1FFC`:
inside the 16 KiB EBC register block (`0x1011_4000–0x1011_7FFF`) the only *data*
window is the 4 KiB at `0x1011_5000–0x1011_5FFF`; the lower 4 KiB holds the
registers and the `0x1011_6000–0x1011_7FFF` tail is never touched at all.

## 3. What it means for our kernel

1. **Write the buffer's physical address into `0x24`; there is no flag to add.** Our
   bare-metal runtime has no MMU, so the address we compute *is* physical. The
   project's `image_address_is_usable()` (`crates/platform-rk29/src/ebc.rs:228`) must
   change: every DDR address in `0x6000_0000–0x6FFF_FFFF` has **bit 29 set**
   (`0x6000_0000 = 3 × 0x2000_0000`), so the current rule rejects the entire RAM
   window. The only real constraint is **bit 31 clear** — the address must be in the
   DDR, not the `0x8000_0000` mirror. `0x6044f330` (the heap base, `E-234`) satisfies
   that. *The frame start is presumably the `0x00`/`0x3C`/`0x08` register sequence the
   factory writes around the address pair, not the address word — `INFERRED` from the
   register map in `crates/platform-rk29/src/regs.rs`, not provable from the kernel.*
2. **No alias below `0x2000_0000` is needed, and none exists.** The RK29 decodes DDR
   only at `0x6000_0000` (`RK29_SDRAM_PHYS`, `rk29_iomap.h:40`); the loader's own
   guard accepts `0x6000_0000–0x7FFF_FFFF` and nothing else
   (`research/kernel/LOADER-WINDOW-STAGING.md` §2.1).
3. **The buffer must be contiguous DDR and hold one phase slice of the drive codes:**
   one byte per four pixels, i.e. `width × height / 4`. Our 600×800 Gray4 frame is
   `120 000` bytes per phase. (The factory sizes its own slot for `600 × 896`, i.e.
   its `ebc_info[0xB0]` window length rather than the 800-line panel height —
   `134 400` bytes.) The 16 MiB heap budget (`E-234`) must hold it, and it must not
   grow into the loader's ramdisk window at `0x6200_0000`.
4. **The aperture must be fed the phase table** (4 KiB per page) — the transport is
   known, the payload still is not (`C-3` stays open).

## 4. Open questions

* **How the EBC walks the phases over the image buffer** — stride, and whether the two
  slots `+0x158`/`+0x15C` alternate — is inside the EBC. The host prepares two phase
  slices per frame start; the remaining-phase count goes out in `0x3C`/`0x00`.
  `UNKNOWN`.
* **Whether several phases must be resident at once** (the factory allocates one slice
  per slot, and the phase count is a 16-bit chunk count in `ebc_info+0x138`).
  `UNKNOWN`.
* **The meaning of `ebc_info[0xB0] = 896`** (the row length the transform uses; the
  panel height is 800). `INFERRED` — a vendor window quirk.
* **The `__GFP_DMA` bit of the `0xD0` allocation mask** was not decoded, so whether
  the buffers sit in the ARM DMA zone (first 16 MiB) is `UNKNOWN`; it does not change
  the conclusion, since the register takes a physical address either way.
* **Whether `+0x13C` is the LUT context's table pointer or a copy** — it is only ever
  *read* in the EBC driver, so it is set through the `epd_lut_*` path.
  `INFERRED`.
