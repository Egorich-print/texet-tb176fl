# `ebc_frame_start` residues around DSP RAM (`base + 0x1000`) and tail copies — Wave 2
# teXet TB-176FL

Status: **research-grade, evidence-backed**. No firmware source, device, or Rust
code was changed. Complements
`research/unknown-aspects/EBC-DSP-RAM-0x1000.md` (high-level summary) with
the exact factory residues and copy loops that the kernel executes.

Confidence labels follow `research/EVIDENCE-INDEX.md`:
- `VERIFIED`: byte-for-byte recovery from the factory kernel disassembly.
- `INFERRED`: structure is verified; the DSP's interpretation of the bytes
  is not.
- `UNKNOWN`: only machine/register capture can settle it.

Primary source: recovered factory kernel
`/tmp/texet-work/kernel_0.Image`, VA base `0xC0408000`,
`file_offset = VA - 0xC0408000`, disassembled with
`tools/kernel-recover/disasm.py`. Every offset below is a **kernel-file
offset** unless explicitly marked VA.

## 1. Factory symbols touched by this note

| symbol | VA | file offset | kallsyms kind | role in this note |
|---|---:|---:|---|---|
| `ebc_frame_start` | `0xC05A27BC` | `0x0019A7BC` | `t` | owner of both copy paths below |
| `ebc_register_update` | `0xC05A2130` | `0x0019A130` | `t` | caller: runs `op[0x10]`/`op[0x14]`, then the frame path |
| `full_win_mode_data_change` | `0xC05A1EA8` | `0x00199EA8` | `T` | host-side transform before a **full** frame copy |
| `direct_mode_data_change` | `0xC05A200C` | `0x0019A00C` | `T` | host-side transform before a **direct/partial** frame copy |
| `get_auto_image_sARM` | `0xC05A6030` | `0x0019E030` | `T` | compaction/packet generation into `r4+0x18` |
| `win_cpy` | `0xC05A23F4` | `0x0019A3F4` | `T` | generic window copy used by the host-side transforms, **not** the DSP aperture |
| `ebc_panel_scan_set` | `0xC05A1C24` | `0x00199C24` | `t` | scan registers `0x0C..0x1C` (not part of the aperture) |
| `ebc_win_dsp_set` | `0xC05A1D20` | `0x00199D20` | `t` | window registers `0x20..0x38` |
| `ebc_dsp_ctl_set` | `0xC05A1E24` | `0x00199E24` | `t` | DSP control word (`0x08`) |
| `ebc_image_addr_set` | `0xC05A1E68` | `0x00199E68` | `t` | host image address slot |
| `epd_lut_analying` | `0xC05A0E30` | `0x00198E30` | `t` | LUT/CRC gate that precedes DSP stream use |
| `epd_lut_from_nand_init` | `0xC05A0FD0` | `0x00198FD0` | `t` | NAND-side LUT population (arg `r0`, VA) |
| `epd_lut_from_spi_init` | `0xC05A1050` | `0x00199050` | `T` | SPI-side LUT population |
| `ebc_thread` | `0xC05A2C84` | `0x0019AC84` | `t` | the scheduling loop around `ebc_register_update` |
| `rk29_ebc_irq` | `0xC05A3918` | `0x0019B918` | `t` | single shared IRQ 47 |

Cross-references used as evidence keys: `E-129`, `E-133`, `E-139`, `E-143`,
`E-174`, and the open work item `C-3`.

## 2. The DSP window is a separate engine

Controller base is `ebc reg = 0x10114000`; the DSP aperture is the half-open
range `base + 0x1000 .. base + 0x2000` (4096 bytes). Two addresses in the
factory must not be conflated (`E-139`, §2.3 of the prior note):

- **Host scan image address** (registers `+0x24` / `+0x28`): comes from
  `ebc_info + 0x158`, with `0xA0000000` **added** (carry kept) at
  `0xC05A2820`. This is where the scan engine reads pixels.
- **DSP stream source** (copied byte-for-byte into `base + 0x1000`): computed as
  `[ebc_info + 0x13C] + ([ebc_info + 0x0C] << 12)`. It is a plain kernel RAM
  pointer and is used directly.

Sending the `[ebc_info + 0x13C]` pointer to `base + 0x24` would be wrong: it
belongs to the aperture, and the aperture never receives the framebuffer.
Conversely, `base + 0x24` is never the first word of `base + 0x1000`.

Dynamic state used by both copy paths:

| `ebc_info` field | role |
|---|---|
| `+0x04` | remaining **chunks** (a run-time byte count, loaded from `+0x138` at function entry, consumed 64 at a time in the full path) |
| `+0x0C` | DSP **page index** (incremented by the full path) |
| `+0x18` | saved pointer to the currently selected DSP page base |
| `+0x13C` | DSP stream table base in main memory |
| `+0x158` | host frame buffer base (becomes the image address) |
| `+0xD8` | controller base pointer (`0x10114000`) |

## 3. Dispatch into the copy paths

`ebc_frame_start` opens with parameter unpacking and a small mode dispatch.
The offsets that matter for DSP RAM are the tail of the function, but the
starting excerpt is included so that the residues can be read in context.

Entry and address pair (file `0x0019A7BC`):

```
c05a27bc  push     {r0, r1, r4, r5, r6, lr}
c05a27c0  ldr      r3, [r0, #-0xf0]
c05a27c4  mov      r5, r0
c05a27c8  sub      r4, r0, #0x264          ; ebc_info
...
c05a2810  ldr      r1, [r4, #0x158]     ; host frame buffer
c05a2818  ldr      r2, [r4, #0xd8]      ; controller base
c05a2820  add      r1, r1, #0xa0000000   ; frame-start "go" flag added (E-139)
c05a2824  str      r1, [r4, #0x100]
c05a282c  str      r1, [r2, #0x24]      ; base + 0x24 = host image address
c05a283c  str      r6, [r2, #0x28]      ; base + 0x28 = address + 4
c05a2840  ldr      r2, [r4, #0x13c]     ; DSP stream table base
...
c05a284c  str      r2, [r4, #0x18]      ; saved DSP page base
...
c05a2864  ldrsh    r1, [r4, #6]
c05a2868  cmp      r1, #1
c05a286c  strne    r6, [r5, #-0x264]
c05a2870  bne      #0xc05a2c6c          ; early return (no frame work)
```

A dispatch table at `0xC05A27DC` then selects one of three mode families:
- index 0 → `0xC05A2810` (single transform + one buffer),
- index 8 → `0xC05A28C8` (full-window: two `full_win_mode_data_change`
  passes),
- indices 10/11 → `0xC05A295C` (direct-window: two `direct_mode_data_change`
  passes).

All of those branches converge at `0xC05A29EC`, which writes the DSP bit
(`0x08`), the address pair, `0x00`, the line count and finally drops into
the DSP copy region at `0xC05A2AA8`.

Debug guard just before the copy region (file `0x0019AA6C`,
symbol string `"ebc_frame_start"` at `0xC07DE498`):

```
c05a2a6c  ldr      r3, [pc, #0x1fc]   ; pool[0xc05a2c70] = 0xC095F4BC (flag)
c05a2a70  ldr      r3, [r3]
c05a2a74  tst      r3, #0x10
c05a2a78  beq      #0xc05a2aa8
c05a2a7c  ldr      r3, [pc, #0x1f0]   ; pool[0xc05a2c74] = 0xC0903D18 (counter)
c05a2a80  ldr      r3, [r3]
c05a2a84  cmp      r3, #0
c05a2a88  ble      #0xc05a2aa8
c05a2a8c  ... printk("ebc ebc_frame_start(1098): enter lut mode ebc_info->frame_total = %d.")
```

In the observed factory state that flag is zero and the counter is 3, so the
printk is disabled.  Its presence is nonetheless a genuine residue: it marks
the function as a LUT/DSP entry point.

## 4. Full-page residue — DSP RAM receives one whole 4 KiB page

Guard: `count = [ebc_info + 0x04]`, compared with `0x40` (64 chunks).
When `count > 0x40` the factory takes the full-page path
(file `0x0019AABC` … `0x0019AB90`).

```
c05a2aa8  ldrb     r2, [r4, #4]         ; r2 = count
c05a2aac  ldr      r3, [r4, #0x13c]     ; r3 = DSP stream table base
c05a2ab0  cmp      r2, #0x40
c05a2ab4  ldr      r2, [r4, #0xc]       ; r2 = page index
c05a2ab8  bls      #0xc05a2b94          ; (tail path; see §5)
; --- full page ---
c05a2abc  add      r2, r3, r2, lsl #12   ; r2 = streamBase + page*0x1000
c05a2ac0  mov      r3, #0x1000          ; r3 = aperture offset
loop_full:
c05a2ac4  add      r0, r2, r3           ; src + aperture offset
c05a2ac8  ldr      r1, [r4, #0xd8]     ; controller base
c05a2acc  sub      r0, r0, #0x1000      ; src + (offset - 0x1000)
c05a2ad0  ldr      r0, [r0]             ; read source word
c05a2ad4  str      r0, [r1, r3]         ; aperture[base+offset] = source word   ** DSP RAM write
c05a2ad8  add      r3, r3, #4
c05a2adc  cmp      r3, #0x2000
c05a2ae0  bne      loop_full
```

Result of the loop (VERIFIED): exactly **1024 words / 4096 bytes** are copied,
source `[r4,#0x13C] + page*0x1000`, destination
`controllerBase + 0x1000 … controllerBase + 0x1FFC`, word by word,
little-endian, aperture offset advancing `0x1000, 0x1004, …, 0x1FFC`.
Nothing else is transformed on the way: no nibble permutation, no XOR, no
length header handling.

Immediately after the full-page copy the factory re-arms the register bank
(file `0x0019AAE4`):

```
c05a2ae4  ldr      r3, [r4, #0xd8]
c05a2ae8  movw     r2, #0x8028
c05a2aec  str      r2, [r4, #0x118]     ; shadow = 0x8028
c05a2af0  ldr      r2, [r4, #0x118]
c05a2af4  str      r2, [r3, #0x3c]     ; base + 0x3C = 0x8028
c05a2af8  ldr      r2, [r4, #0xe4]     ; shadow DSP control
c05a2afc  ldr      r3, [r4, #0xd8]
c05a2b00  bic      r2, r2, #0x08000000
c05a2b04  str      r2, [r4, #0xe4]
c05a2b08  ldr      r2, [r4, #0xe4]
c05a2b0c  orr      r2, r2, #0x08000000
c05a2b10  str      r2, [r4, #0xe4]     ; bit 27 toggled ON
c05a2b14  ldr      r2, [r4, #0xe4]
c05a2b18  str      r2, [r3, #8]        ; base + 0x08 = shadow (bit 27 on)
c05a2b1c  ldr      r2, [r4, #0xdc]     ; shadow DC/low control
c05a2b20  ldr      r3, [r4, #0xd8]
c05a2b24  bic      r2, r2, #0xfc
c05a2b28  str      r2, [r4, #0xdc]
c05a2b2c  ldr      r2, [r4, #0xdc]
c05a2b30  orr      r2, r2, #0xfc
c05a2b34  str      r2, [r4, #0xdc]     ; low 6 bits forced to 1
c05a2b38  ldr      r2, [r4, #0xdc]
c05a2b3c  str      r2, [r3]           ; base + 0x00 = dc_shadow | 0xFC  (0xfc)
c05a2b40  movw     r3, #0xffff
c05a2b44  str      r3, [r4, #0x12c]   ; line-count shadow
c05a2b48  ldr      r3, [r4, #0xd8]
c05a2b4c  ldr      r2, [r4, #0x12c]
c05a2b50  str      r2, [r3, #0x50]     ; base + 0x50 = 0xFFFF
... (bit 0 housekeeping: dc shadow bit 0 clear/set, then written to base)
c05a2b78  ldrb     r2, [r4, #4]       ; count -= 64
c05a2b7c  ldr      r3, [r4, #0xc]      ; page += 1
c05a2b80  sub      r2, r2, #0x40
c05a2b84  strb     r2, [r4, #4]
c05a2b88  add      r3, r3, #1
c05a2b8c  str      r3, [r4, #0xc]
c05a2b90  b        #0xc05a2c6c         ; return
```

So the full-page residue is a **complete 4 KiB page load**, followed by the
register "heartbeat": `0x3C = 0x8028`, `0x08` with bit 27 set, `0x00 = 0xfc`,
`0x50 = 0xffff`, plus `0xDC` bit 0 toggled, then consumption of 64 chunks
and page advance. The value `0xfc` is the *unconsumed-or-just-filled* marker
in the `0x00` register, and `0x8028` is the "page present" form of `0x3C`.

## 5. Tail/partial copy residue — DSP RAM receives a short leading piece

When `count <= 0x40` (0…64 chunks), the factory does **not** copy a full
page. It copies **`count << 4` words** (`count*64` bytes) from the *same*
selected source page, then writes a *run-length* control word and a different
register sequence (file `0x0019AB94` … `0x0019AC6C`).

```
; entry: r3 = stream base, r2 = page index (from the skipped path)
c05a2b94  add      ip, r3, r2, lsl #12   ; ip = streamBase + page*0x1000
c05a2b98  mov      r2, #0x1000          ; aperture write cursor
c05a2b9c  mov      r3, #0              ; source word index
c05a2ba0  b        #0xc05a2bb4
loop_tail:
c05a2ba4  ldr      r0, [ip, r3, lsl #2]  ; src page [r3]
c05a2ba8  add      r3, r3, #1
c05a2bac  str      r0, [r1, r2]          ; aperture[base + cursor] = source word  ** DSP RAM write
c05a2bb0  add      r2, r2, #4
c05a2bb4  ldrb     r0, [r4, #4]          ; reload count every iteration
c05a2bb8  ldr      r1, [r4, #0xd8]      ; controller base
c05a2bbc  cmp      r3, r0, lsl #4        ; source index < count*16 ?
c05a2bc0  blt      loop_tail
```

Exact amount (VERIFIED):

- `count = 0`  → 0 words (no write; the loop predicate is false on the first
  test).
- `1 <= count <= 64` → `count << 4` words = `count * 64` bytes =
  `count * 16` 32-bit words.
- The destination is again `controllerBase + 0x1000 … + 0x1000 + (count<<6) - 4`.
  Words **beyond** that in the aperture are **not** cleared by this path: the
  tail is laid over the aperture's first `count*64` bytes and the remainder
  retains whatever the previous frame or full-page fill left there.

After the short copy the factory computes the "run length" form of the
register values:

```
c05a2bc4  lsl      r0, r0, #9           ; r0 = count << 9
c05a2bc8  orr      r0, r0, #0x28
c05a2bcc  str      r0, [r4, #0x118]     ; shadow = (count<<9) | 0x28
c05a2bd0  ldr      r3, [r4, #0x118]
c05a2bd4  str      r3, [r1, #0x3c]     ; base + 0x3C = (count<<9) | 0x28
```

This matches the factory-driver table (`E-174`, `C-4`): `0x3C` is
`0x28` for the short/empty case, `0x8028` for the full page, and
`(n << 9) | 0x28` for the tail.

Then the DSP control shadow is propagated **with bit 27 cleared**, not set
(file `0x0019ABD8`):

```
c05a2bd8  ldr      r2, [r4, #0xe4]
c05a2bdc  ldr      r3, [r4, #0xd8]
c05a2be0  bic      r2, r2, #0x08000000
c05a2be4  str      r2, [r4, #0xe4]
c05a2be8  ldr      r2, [r4, #0xe4]
c05a2bec  str      r2, [r4, #0xe4]     ; no OR with 0x08000000 here
c05a2bf0  ldr      r2, [r4, #0xe4]
c05a2bf4  str      r2, [r3, #8]        ; base + 0x08 = shadow, bit 27 clear
```

This is the *observed* asymmetry between the two paths: the full path sets
bit 27 in the shadow before storing to `base + 0x08`; the tail path clears it
and stores that. Treating them as interchangeable would reproduce a wrong
control word.

Again the `0x00` register receives a "how much is left" residue, but indices
are shifted by 2 bits (file `0x0019ABF8`):

```
c05a2bf8  ldrb     r2, [r4, #4]        ; r2 = count (still non-zero here)
c05a2bfc  ldr      r1, [r4, #0xdc]     ; shadow
c05a2c00  sub      r2, r2, #1          ; count - 1
c05a2c04  ldr      r3, [r4, #0xd8]
c05a2c08  bic      r1, r1, #0xfc       ; clear bits 2..7 of shadow
c05a2c0c  str      r1, [r4, #0xdc]
c05a2c10  lsl      r2, r2, #2          ; (count-1) << 2   (≤ 252, fits)
c05a2c14  ldr      r1, [r4, #0xdc]
c05a2c18  and      r2, r2, #0xff
c05a2c1c  orr      r2, r2, r1          ; shadow = (count-1)<<2 | preserved low bits
c05a2c20  str      r2, [r4, #0xdc]
c05a2c24  ldr      r2, [r4, #0xdc]
c05a2c28  str      r2, [r3]           ; base + 0x00 = residue
```

For the boundary values this yields:

| `count` | DSP RAM bytes copied | `base + 0x3C` | `base + 0x00` low bits (bits 2..7) |
|---:|---:|---:|---|
| 0 | 0 | `0x00000028` | `0xfc` (252 = 63 << 2) |
| 1 | 64 | `0x00000228` | `0x00` |
| 2 | 128 | `0x00000428` | `0x04` |
| 32 | 2048 | `0x00004028` | `0x7c` |
| 63 | 4032 | `0x00007e28` | `0xf8` |
| 64 | 4096 | `0x00008028` | `0xfc` |
| full path (any) | 4096 | `0x00008028` | `0xfc` |

⚠ **Two rows corrected on 2026-11-10.** The `base + 0x00` residue is
`((count - 1) << 2) & 0xFF` — the count **minus one** (the factory computes
`count - 1` at file `0x19AC00` and shifts it left by two, `0x19AC10`). The
rows for 63 and 64 carried the value of the count *below* them; recomputed
from the instruction sequence they are `0xf8` (63) and `0xfc` (64). The
count-0 row is `0xfc` for a different reason: `count - 1` underflows the byte
to `0xFF`, and `0xFF << 2 & 0xFF == 0xFC`.

The `0xfc`/`0xf8` proximity is not a coincidence: the full path's *post*-copy
marker (`0xfc`) is exactly the *count == 0* tail marker, and the *last real
tail* (`count = 64`, not entering the full branch because the comparison is
`bls`) differs by one chunk in both fields. That is why the bounds check
being inclusive at 64 matters.

The tail path then repeats the same line-count/heartbeat and clears the
chunk counter (file `0x0019AC2C` … `0x0019AC6C`):

```
c05a2c2c  movw     r3, #0xffff
c05a2c30  str      r3, [r4, #0x12c]
c05a2c34  ldr      r3, [r4, #0xd8]
c05a2c38  ldr      r2, [r4, #0x12c]
c05a2c3c  str      r2, [r3, #0x50]     ; base + 0x50 = 0xFFFF
... (bit 0 housekeeping: dc shadow bit 0 clear/set, written to base)
c05a2c64  mov      r3, #0
c05a2c68  strb     r3, [r4, #4]       ; count = 0  (consumed)
c05a2c6c  pop      {r2, r3, r4, r5, r6, pc}
```

Crucial difference from the full path: the tail path **does not** increment
the page index and **does not** decrement by 64. The page stays selected and
the counter goes to zero, so the next call with a fresh count (loaded from
`ebc_info + 0x138` at entry of the caller) restarts page 0 of the new stream.

## 6. Effect of the two paths on the aperture (summary)

| path | condition | bytes actually written to `base + 0x1000…` | source page advancement | register signature |
|---|---|---|---|---|
| Full | `count > 64` | 4096 bytes (whole aperture) | page `+1`, count `-64` | `0x3C = 0x8028`, `0x08` bit 27 **on**, `0x00 = 0xfc` |
| Tail | `0 <= count <= 64` | `count*64` bytes at the aperture head only | page unchanged, count cleared | `0x3C = (count<<9)\|0x28`, `0x08` bit 27 **off**, `0x00 = ((count-1)<<2)\|low` |
| Empty | `count = 0` | none | none | `0x3C = 0x28`, `0x00 = 0xfc`, count cleared |

The two paths are **not** interchangeable in either payload size or
register bits. Any Rust/Bare-Metal implementation of the DSP window must
branch on the same predicate, copy exactly the bytes above, and preserve the
register signatures, or it has not reproduced the factory behaviour.

## 7. What this does **not** settle (still `C-3` / `UNKNOWN`)

- The **content** of the DSP stream bytes. The factory copies them verbatim
  from `[ebc_info + 0x13C] + page*0x1000`; this note establishes only the
  transport. Whether the bytes are waveform coefficients, sub-frame
  commands, or a header are all `UNKNOWN`.
- How `[ebc_info + 0x13C]` is populated. `epd_lut_analying`
  (`0xC05A0E30`) and `epd_lut_from_{nand,spi}_init` (`0xC05A0FD0`,
  `0xC05A1050`) are the candidate gates, but their output link to
  `ebc_info + 0x13C` is `INFERRED`, not demonstrated here.
- The unit count: `count` is described in **64-byte chunks** (because
  `count << 6` bytes and `count << 4` words both follow from the
  disassembly). Its relationship to frame count / mode is `INFERRED`.
- Endianness and partial-page padding policy for the last page.
- That bit 27 of `base + 0x08` is functionally "page valid" (a plausible
  name, not proven by the kernel).
- **What the drive codes mean** (`E-280`, 2026-11-10). The host-side
  transformation produces one 2-bit code per pixel per phase
  (`code = (table[grey] >> (2 × lane)) & 3`), and this board's own tables
  were measured: the `0xD1` GC16 row drives **all sixteen** grey levels
  with a code per lane, and the `0x111` default row is a **two-level**
  table whose black and white codes sit in two different lanes. **Which**
  of the two codes darkens, and what the *lane* index selects, are still
  `UNKNOWN` — the DSP's meaning of the bytes. The **lane** is the
  sharper question now: the driver fills the array with zeros because the
  factory derives it (`E-143`), and the derived array cannot change the
  codes for the RST row (a broadcast, `E-141`) but **can** for the rows
  the compositor drives. Two ways to settle it: read the factory's own
  descriptor field in a live boot (the 16-bit word at `ebc_info + 0x24`,
  which `E-143` says the factory sets to `0x0000` or `0x0001`), or decode
  **the code that fills the lane array** — `ebc_frame_start` passes
  `*(arg0 + 8)` to `full_win_mode_data_change` as the lane array
  (`0xC05A2924`–`0xC05A292C`), so the producer is whoever fills that
  struct; `check_auto_image_sARM` (`0xC05A5540`) is the candidate, and
  `E-143`'s reading of it (that it substitutes the descriptor's nibbles
  into the *source* rather than into the lane word) is exactly what has to
  be re-read. The **code extraction** itself is not in doubt — it is the
  factory's common `full_win_mode_data_change`
  (`code = (table[grey] >> (2 × lane)) & 3`), and the six *slots* only
  decide how the table is decoded.
- **What the lane selects — answered by the tables themselves** (`E-281`,
  `E-282`, 2026-11-10, evening). The tables' own content answers the
  question the disassembly was being asked: the two-level row drives a
  **black** target only out of **white** and a **white** target only out of
  **black**, and the fourteen grey targets never — a table that flips black
  against white and nothing else is a table whose second index is *the tone
  the pixel is in now*. The lanes are the sixteen possible **current tones**,
  not sixteen arbitrary codes, and the imbalance of the two polarities
  settles where the drive cancels out: **on the diagonal of the GC16 row**
  (a pixel already at its target is not moved) and **everywhere but the two
  binary flips** in the two-level row. **⇒ the array the driver builds per
  pixel is the page's previous tone** — and the eighth image has to build
  it that way, carrying the **opposite extreme** for a full refresh, or a
  full refresh can never move (and so never clean) a pixel that did not
  change. What stays open is the **factory's** own rule for the array
  (`E-143`'s descriptor nibbles, `ebc_info + 0x24`) — not the table's
  meaning.

## 8. Required hardware step to close `C-3`

Repeat `research/unknown-aspects/EBC-DSP-RAM-0x1000.md` §6 unchanged:

1. Trigger one repeatable refresh in one known mode and capture
   `controllerBase + 0x1000 … + 0x100F` and `… + 0x1FF0 … + 0x1FFF`.
2. Capture `[ebc_info + 0x04]`, `[ebc_info + 0x0C]` and
   `[ebc_info + 0x13C]` at the same instruction (`ebc_frame_start` entry).
3. Correlate aperture words with `r4 + 0x13C + r4[0x0C] * 0x1000`.

No other observation is needed; the register side of the residue is now
fully decoded, and only the byte payload remains.

## 9. Safety / change policy

- No flashing, no device access, and no code changes were performed for this
  note.
- The values above are what the **factory writes**; they are residues, not
  permissions to drive rails or reprogram the controller. Per
  `docs/flashing/IRREVERSIBLE-FAILURES.md` (failure mode P1) and
  `research/eink/EBC-FACTORY-DRIVER.md` §7, hardware reuse still needs board
  wiring and panel limits confirmed on a meter.
- `C-3` (the DSP RAM payload) remains the one open E-Ink item after this
  note; everything about the *transport* of those bytes is now
  `VERIFIED`.
