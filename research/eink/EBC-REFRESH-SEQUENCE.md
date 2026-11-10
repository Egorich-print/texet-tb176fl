# The EBC refresh sequence, as the factory driver programs it

**Status:** 2026-11-04 · recovered by disassembly of the factory kernel
(`kernel_0.Image`, kallsyms-recovered `System.map`) · every claim cites a
function address or an instruction offset.

This is the *second end* of the waveform chain: `research/eink/VENDOR-LUT-CODEC.md`
§11 ends with "the driver expands the record into a `phases × 64` byte table".
This document continues from there and answers: **what happens to that table,
and what else the EBC is programmed with, in what order.**

---

## 1. The op table — six functions, one per register group

`rk29_ebc_probe` installs a table of six function pointers at `ebc + 0x134`
(`str r3, [r4, #0x134]` @`0xC05A3D5C`; the pointer is loaded from the pool
at `0xC05A4930`). The table itself lives at `0xC0903C94`:

| slot | function | address |
|---|---|---|
| `op[0x00]` | `ebc_panel_scan_set` | `0xC05A1C24` |
| `op[0x04]` | `ebc_win_dsp_set` | `0xC05A1D20` |
| `op[0x08]` | `ebc_border_set` | `0xC05A1DD4` |
| `op[0x0C]` | `ebc_power_set` | `0xC05A518C` |
| `op[0x10]` | `ebc_dsp_ctl_set` | `0xC05A1E24` |
| `op[0x14]` | `ebc_image_addr_set` | `0xC05A1E68` |

A second, *separate* pointer table lives at `ebc + 0x130` and is filled by
`epd_lut_op_register` (`add r0, r4, #0x130` @`0xC05A4108` →
`epd_lut_op_register` @`0xC05A07FC`), which stores **`epd_lut_data_get`**
(`0xC05A0840`) at its offset 0. That is the waveform entry point.

## 2. `ebc_register_update` — the dispatch

`ebc_register_update(ebc)` @`0xC05A2130`:

```
mode = ebc->panel_info[0x0C]                       ; the current mode id
if mode > 12 → the default path

bit = 1 << mode
if   bit & 0x522   → op[0x10](ebc, 0,        0x1000_0000, 0x0800_0000)
elif bit & 0x1A01  → op[0x10](ebc, 0,        0,         0x0800_0000)
elif bit & 0xCC    → op[0x10](ebc, 0x2000_0000, 0x1000_0000, 0x0800_0000)
else               → op[0x10](ebc, 0,        0x1000_0000, 0x0800_0000)

op[0x14](ebc, ebc[0x170][4], ebc->panel_info[4], op_table)

switch (mode) → 13-entry jump table at 0xC05A21E4
  each block sets (r1, r2, r3) and calls the *waveform* op:
      epd_lut_data_get(ebc + 0x138, r1, r2, r3)
```

The masks and the per-mode `(r1, r2, r3)` tuples are already in
`crates/platform-rk29/src/mode.rs` (`in_mask_op10_a`, `in_mask_op14`,
`in_mask_op10_b`, `jump_table_args`) — the *slot* `r1` is the LUT slot, and
which waveform table it selects is `research/eink/EPD-ABI-AND-MODES.md` §7.2.

**So the order is: DSP control → image address → waveform table.**

## 3. What each op writes

| op | registers | value | evidence |
|---|---|---|---|
| `ebc_dsp_ctl_set` | `0x08`, `0x50` | `arg \| 0xC000_0000 \| 0x3_0000 \| r2 \| r3`; then `0x50 = 0xFFFF` | `0xC05A1E24`–`0xC05A1E64` |
| `ebc_image_addr_set` | `0x24`, `0x28`, `0x50` | the two address words; then `0x50 = 0xFFFF` | `0xC05A1E68`–`0xC05A1EA4` |
| `ebc_border_set` | `0x40`, `0x44`, `0x48`, `0x4C` | all cleared to 0 | `0xC05A1DD4`–`0xC05A1E24` |
| `ebc_win_dsp_set` | `0x20`, `0x2C`, `0x30`, `0x34`, `0x38` | `control \| 0x10400 \| 0x3C0`; `f_b0 \| (f_b4 << 16)`; `f_94 \| (f_98 << 16)`; the same pair again; `(f_9C + f_A0 + 1) \| ((f_A4 + 4) << 16)` | `0xC05A1D20`–`0xC05A1DC0` |
| `ebc_panel_scan_set` | `0x0C` … `0x38` | the panel-scan parameter block, packed `field \| (field << 16)` | `0xC05A1C24`–`0xC05A1D20` |
| `ebc_power_set` | `0x04` | `((A + 3) >> 2) + B` in the high half, `0x6400 \| 3` in the low half | `crates/platform-rk29/src/ebc.rs` (`ScanCtrl`) |

`0x50` (`LINE_COUNT`) is written `0xFFFF` — "all lines" — by both the DSP
control and the image-address op, and again when an update completes.

The `ebc_info` fields the window op reads (`0x94`, `0x98`, `0x9C`, `0xA0`,
`0xA4`, `0xB0`, `0xB4`) are the driver's own copy of the panel geometry:
`ebc_panel_scan_set` compares `ebc_info[0x94]` against `0x640` and `0x4B0` to
pick a timing set, so it is the **panel width**; on this board
`set_epd_info` (@`0xC05A5470`) fills the panel info with `0x320` (800) and
`0x258` (600) — the `VERIFIED` panel geometry — plus a timing constant
`0x14` at `ebc_info[0x9C]`.

## 3a. The pixel path — how a phase is applied to the pixels

`full_win_mode_data_change` (@`0xC05A1EA8`) is the consumer of the phase
table. It reads a **16-bit source word** and splits it into **four 4-bit
greys**:

```
ldrsh  r6, [r2]              ; one 16-bit source word
ubfx   r7, r6, #8,  #4       ; grey A  — bits  8..11
ubfx   sl, r6, #4,  #4       ; grey B  — bits  4..7
ubfx   r1, r6, #0xc, #4      ; grey C  — bits 12..15
and    r6, r6, #0xf          ; grey D  — bits  0..3
```

⇒ **the framebuffer the EBC consumes is 4 bpp grey packed four pixels to a
16-bit word** (`0x0F`, `0xF0` per byte), *not* the 8-bit packing our
compositor produces. That is a hardware fact the compositor must satisfy
when it hands over a frame.

Each of the four greys then indexes the **phase table**:

```
ldr r7, [r5, r7, lsl #2]     ; the u32 of grey A, out of the phase's table
ldr sb, [r5, sl, lsl #2]     ; grey B
ldr r6, [r5, r6, lsl #2]     ; grey C
ldr r1, [r5, r1, lsl #2]     ; grey D
```

with `r5 = ebc[0x13C] + phase * 64` — the **phase table** that
`epd_lut_data_get` produced (`phases × 16 levels × 4 bytes`). This confirms
the container's structure from the consumer's side: one u32 per
(phase, grey level).

Finally the *lane* is selected out of that u32 and the result is packed:

```
asr   r8, r2, #7
and   r8, r8, #0x1e          ; lane index = (coord >> 8) & 0xF, in 2-bit units
asr   r7, r7, r8             ; shift the level's u32 right by 2·lane
and   r7, r7, #3             ; take the 2-bit drive code
```

⇒ the u32 of a (phase, level) holds **sixteen 2-bit lane codes**, and the
panel is driven in **16-pixel groups**: the x position selects the lane,
the grey level selects the word, and the extracted 2-bit code is the drive
value for that pixel.

**The chain is therefore closed on the software side:**

```
waveform blob → record → zip_decode → rst_format_change
              → phase table (phases × 16 levels × u32 of 16 two-bit lanes)
              → per pixel: grey → level's u32 → lane by x → 2-bit drive code
              → EBC → 8-bit parallel panel bus → glass
```

What is left is the bus-level detail: the clock/latch protocol of the
8-bit parallel bus and the EBC's own timing registers — hardware-only.

## 3b. Starting a frame — the last host-side step

`ebc_frame_start` (@`0xC05A27BC`) is what actually kicks a refresh off, and
it is short:

```
r1 = frame->address + 0xA000_0000
reg[0x24] = r1                 ; IMAGE_ADDR, with the start flag
reg[0x28] = 0                  ; IMAGE_ADDR_2
get_auto_image_sARM(...)       ; the driver's own geometry helper
<mode-specific> full_win_mode_data_change(...)   ; the pixel path of §3a
```

⇒ **the frame is started by the `0xA000_0000` bit in the image-address
word.** Writing the plain address (what `program_image_addr` does) only
*points* the EBC at the frame; the flag is the "go" signal. The second
address word is zero.

**The flag is _added_, not OR-ed — and that is a constraint, not a detail.**
The instruction is literally `add r1, r1, #0xA0000000` (`0xE281120A` at
`0xC05A2820`), with the carry kept:

```
c05a2820  0a1281e2   add      r1, r1, #0xa0000000
c05a282c  241082e5   str      r1, [r2, #0x24]      ; IMAGE_ADDR
```

So the two high bits of the word are the "go" signal **only if the address
itself had them clear**. An address with bit 29 or bit 31 set *carries* into
the flag and loses its own value in the 32-bit result:

| address | `address + 0xA0000000` | flag set? |
|---|---|---|
| `0x1000_0000` | `0xB000_0000` | yes ✓ |
| `0x6BF0_0000` (`win1 buf`!) | `0x0BF0_0000` | **no** ✗ |

⇒ **the EBC's image address cannot be the `win1 buf` framebuffer window**
(`0x6BF00000`, `E-113`): the factory's own addition would carry out of bit
31 and the EBC would be pointed at the wrong place with no start flag at all.

⇒ The EBC reads from **the driver's own DSP buffer** — the buffer queue of
the factory driver (`E-112`, `research/eink/EBC-PANEL-INTERFACE.md` §12) —
and that buffer must have **bits 29 and 31 clear**: an address with bit 29
set loses the flag's bit 29 (`0x2000_0000 + 0xA0000000 = 0xC0000000` — no
carry), and one with bit 31 set carries out of the 32-bit result entirely.
That is stricter than "below `0x2000_0000`" but not the same rule:
`0x4000_0000` is usable (`+ 0xA0000000 = 0xE0000000`, both flag bits set,
no carry). The `win1 buf` window is the *source* the host-side pixel
transformation (§3c) reads from; the transformed drive codes go into the
separate DSP buffer, and *that* is what the image address points at.

The driver models this with `EbcDriver::program_frame_start` (which
reproduces the addition, carry included) and
`ebc::image_address_is_usable()` (the check on the address).

The HAL therefore has two distinct operations now:
`program_image_addr` (point at a frame) and `program_frame_start` (point
*and* start), and the panel driver uses the second.

## 3c. The host-side pixel transformation — the last piece of the data path

`full_win_mode_data_change` (@`0xC05A1EA8`) is the function that turns the
framebuffer into what the EBC's DSP drives the panel with, and **the factory
driver runs it on the host**. A bare-metal backend therefore has to run it
too — it is not something the EBC does for us.

Per source word:

```
source  : one 16-bit word, four 4-bit greys
          A at bits 8..11, B at 4..7, C at 12..15, D at 0..3
          -> read from the low nibble up: D, B, A, C
lanes   : one 16-bit word per source word, the lane index of each pixel,
          at the SAME nibble positions (A at 8..11, B at 4..7, C at 12..15,
          D at 0..3) - there is no permutation between the two arrays
table   : the phase's table - sixteen u32 words, one per grey level
output  : ONE BYTE per source word, four 2-bit drive codes, in the
          source's own pixel order:
          D in bits 0..1, B in 2..3, A in 4..5, C in 6..7
```

The code of a pixel is the 2-bit lane of its level's word at the lane the
coordinate selects:

```
code = (table[grey] >> (2 * lane)) & 3
```

**The instruction sequence** (`full_win_mode_data_change`, `0xC05A1EA8`):

```
c05a1f38  ldrsh  r6, [r2]      ; the image's word
c05a1f3c  ldrsh  r2, [r1]      ; the lane array's word
c05a1f40  ubfx   r7, r6, #8, #4 ; grey A   -> picks the table word
c05a1f44  ubfx   sl, r6, #4, #4 ; grey B
c05a1f48  ubfx   r1, r6, #0xc, #4 ; grey C
c05a1f4c  and    r6, r6, #0xf   ; grey D
c05a1f50  ldr    r7, [r5, r7, lsl #2] ; the level's word for A
c05a1f54  asr    r8, r2, #7     ; the lane of A: (word >> 7) & 0x1e
c05a1f58  ldr    sb, [r5, sl, lsl #2] ; the level's word for B
c05a1f5c  and    r8, r8, #0x1e  ; the lane of A, two bits at a time
c05a1f60  asr    sl, r2, #3     ; the lane of B: (word >> 3) & 0x1e
c05a1f64  ldr    r6, [r5, r6, lsl #2] ; the level's word for D
c05a1f68  asr    r8, r7, r8     ; code A
c05a1f6c  and    sl, sl, #0x1e  ; the lane of B, two bits at a time
c05a1f70  and    r7, r2, #0xf   ; the lane of D
c05a1f74  ldr    r1, [r5, r1, lsl #2] ; the level's word for C
c05a1f78  asr    sl, sb, sl     ; code B
c05a1f7c  and    r8, r8, #3     ; code A, two bits
c05a1f80  asr    r2, r2, #0xb   ; the lane of C: (word >> 11) & 0x1e
c05a1f84  and    sl, sl, #3     ; code B, two bits
c05a1f88  lsl    r7, r7, #1     ; the lane of D, doubled
c05a1f8c  and    r2, r2, #0x1e  ; the lane of C, two bits at a time
c05a1f90  asr    r7, r6, r7     ; code D
c05a1f94  asr    r2, r1, r2     ; code C
c05a1f98  lsl    r8, r8, #4     ; code A << 4
c05a1f9c  and    r7, r7, #3     ; code D, two bits
c05a1fa0  orr    sl, r8, sl, lsl #2
c05a1fa4  and    r2, r2, #3     ; code C, two bits
c05a1fa8  orr    r7, sl, r7
c05a1fac  orr    r6, r7, r2, lsl #6 ; | code C << 6
c05a1fb0  strb   r6, [r0, ip]  ; one byte out
```

⇒ **the grey picks the table word and the lane picks the 2-bit field inside
it**, and the four codes are written **in the source's own pixel order**
(D, B, A, C from the low bits up).

**The output is one byte per source word _per phase_.** The factory's output
index is reset at every phase boundary:

```
c05a1fbc  add  ip, ip, #1      ; the output index advances per source word
c05a1ff4  ldr  ip, [r3, #0x98] ; the limit for this phase
c05a1ffc  movlt ip, #0         ; and it restarts at the phase boundary
```

⇒ the EBC's image buffer is **`phases × bytes-per-frame`** long, and the
DSP reads the slice of the phase it is driving — which matches the phase
table's own shape (`phases × 64` bytes, one 64-byte block per phase).

⇒ the whole host-side chain, as the kernel now runs it:

```
greyscale frame → 4 bpp, four pixels per 16-bit word  (the source window)
                 → the phase table applied per pixel      (drive codes)
                 → one byte per source word, per phase   (the EBC's buffer)
                 → the EBC's DSP → the panel bus
```

> **CORRECTION (2026-11-04).** An earlier reading of this code claimed that
> the second array's fields were *permuted* relative to the greys, and the
> implementation followed that reading: it packed the output byte as
> A | B<<2 | C<<4 | D<<6 and had the second array's C/D fields swapped. The
> instruction sequence above shows otherwise — both arrays use the same
> nibble positions, and the output preserves the source's order. The
> published drive-code bytes were wrong for every pixel but one. Fixed
> (`E-140`), with both cases now pinned by tests that follow the
> instructions.

The Rust implementation is `texet_platform_rk29::waveform::apply_phase_lut`,
with a test that pins the packing and the lane selection.

**So the complete host-side chain is:** a greyscale frame → 4 bpp, four pixels
per 16-bit word → the phase's LUT applied per pixel → one byte of four 2-bit
drive codes per source word → the EBC's DSP buffer → the panel bus.

**The second array — structure is VERIFIED, meaning is INFERRED.** The driver
calls the transformation with **two** arrays, not one
(`ebc_frame_start` @`0xC05A292C`):

```
r0 = the output buffer
r1 = the lane array   (+ 8)
r2 = the framebuffer / image   (+ 8)
```

**VERIFIED** about the second array: it holds one 16-bit word per source
word, and its four 4-bit fields address the four pixels **at the same
nibble positions the greys do** — the pixel whose grey sits at bits 8…11
takes its lane from bits 8…11, the one at 4…7 from 4…7, the one at 12…15
from 12…15, and the one at 0…3 from 0…3. Both arrays are in the order
D, B, A, C from the low bits up. (There is **no permutation** between the
two arrays; an earlier reading of this code claimed one and the
implementation followed it — see the correction below.)

(Which of the two arguments is the image follows from the arithmetic: the
word index comes from the image's greys, and the expanded waveform table is
indexed by grey level — `E-140`.)

**And the second array is _built by the factory_, not read from panel
data.** `check_auto_image_sARM` (@`0xC05A5540`) walks the source words and,
for each one, writes a second word in which **each of the four nibbles is
taken from a 16-bit field of the DSP buffer descriptor** and substituted into
the source word's matching nibble position:

```
c05a5578  ldrh  fp, [sl, #0x24]   ; the descriptor's four values
c05a55ac  andeq r8, fp, #0xf      ; ... the one for the low nibble
c05a55b0  biceq r4, r4, #0xf       ; clear the source's low nibble
c05a55b4  orreq r4, r4, r8        ; and put the value there
         ... the same for the 0xf0, 0xf00 and 0xf000 masks
```

The four substituted values are the **four nibbles of one 16-bit word**, and
the factory sets that word itself:

```
c05a5eb0  mov   fp, #0
c05a5eb4  strh  fp, [sl, #0x24]    ; ... or
c05a5ed4  mov   fp, #1
c05a5ed8  strh  fp, [sl, #0x24]
```

The array's length is `width × height / 16` and the descriptor is at
`ebc_info + 0x174` (read at `0xC05A1EA8`; `ebc_dsp_buf_get` @`0xC05A802C`
walks the buffer list and never touches that field).

⇒ **no panel data is needed for the host-side transformation.** The second
array is a derived mask, and the values in it are chosen by the factory. The
earlier reading — "the array is panel data, it has to come from the device's
own storage" — was wrong, and the capture is *not* more valuable because of
it.

⇒ what the field *means* (the pixel's position in the DSP group, a timing
slot, a mask of which pixels take part in the update) is still `INFERRED` —
and it no longer matters **for the RST row**: that row's expanded table is a
**broadcast**, so every 2-bit field of a level's word holds the same code and
the substitution cannot change the result (`E-141`).

⚠ **That was over-generalised (`E-280`, 2026-11-10).** The broadcast property
was established on the **RST** row — the only row that goes through
`rst_format_change` — and it does **not** hold for the tables the compositor
actually drives: measured on this board's own container, the `0xD1` GC16 row
drives all sixteen grey levels **with a code per lane**, and the `0x111`
default row is a two-level table whose black and white codes sit in two
different lanes. So the second array's values **can** change the codes, and
the driver's zero-filled array is what the factory's own derived pattern
amounts to (`E-143`) — not a neutral choice. The claim "no panel data is
needed for the host-side transformation" still stands as far as it goes: the
array is derived, not read from the panel.

The first eight bytes of both arrays are a header the driver skips (+8).

## 4. What the HAL can do about it

`crates/platform-rk29/src/ebc.rs` now carries:

* `ScanCtrl` — `REG 0x04`;
* `DspCtrl` — `REG 0x08`;
* `WinDsp` — the five window/DSP registers `0x20`, `0x2C`, `0x30`, `0x34`,
  `0x38`, with the factory's encodings, and `EbcDriver::program_win_dsp`;
* `EbcDriver::program_image_addr` (`0x24`/`0x28`) and
  `EbcDriver::program_frame_start` (the same pair with the `0xA000_0000`
  start flag in the address word, §3b);
* `EbcDriver::clear_border` (`0x40`..`0x4C`);
* `EbcDriver::write_completion` (`0x50 = 0xFFFF`);
* `waveform::apply_phase_lut` — the host-side pixel transformation (§3c);
* `EbcDriver::dispatch(mode)` — the op-path plan.

The register map (`crates/platform-rk29/src/regs.rs`) carries the offsets with
the disassembly cited per entry.

## 5. What is still open

* **The phase table's destination** — **CLOSED 2026-11-04**: `epd_lut_data_get`
  writes the decoded `phases × 64` byte table into the driver struct at
  `ebc + 0x138`, and `full_win_mode_data_change` (@`0xC05A1EA8`) consumes it
  per pixel (§3a). The remaining link is the *bus* level, not the software.
* **The scan-parameter block `0x0C..0x38`** — the field meanings are
  `INFERRED`; the driver packs them from `ebc_info` and the mode data.
* **The bus timing** on the 8-bit parallel panel bus — `INFERRED` from the
  pin map; measurable only on hardware.
