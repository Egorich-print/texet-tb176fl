# What the code does with 896 (info+0xB0) and 600 (info+0xB4)

**Status:** static reading of two artefacts, 2026-12-10. No board, no build, no gate.
Q1's static half (`docs/EMULATOR-PLAN.md`, Stage 1). **Inputs:** `research/device/rkflashtool/kernel-from-device.bin` (raw ARM, VA = file +
`0xC0408000`; symbols via `recover_factory_kernel.find_kallsyms_array`, 28 604
symbols) and `/lib/hw/gralloc.rk29board.so` from `carved/system.img` (read with
`tools/kernel-recover/ext3.py`; sha256 `523f0e89...2445`, ARM mode, `.text` VA ==
file offset). **Method:** linear Capstone sweeps of kernel `0x198000-0x19E800` and `0x1A0400-0x1A0A00` for the displacements `#0xb0`/`#0xb4` (an `add rX,base,#0xb0`
would have matched too; none appears), each hit read in its function. Names are recovered kallsyms, not guesses.

Descriptor (`set_epd_info`, file `0x19D470`): `+0x94`=0x320 (800), `+0x98`=0x258 (600),
`+0xB0`=0x380 (896), `+0xB4`=0x258 (600), `+0xBC`=0x320, `+0xC0`=0x258.

## 1. Every use of [reg+0xB0] / [reg+0xB4] in the EBC driver

| file off | instruction | function | what happens to the value |
|---|---|---|---|
| `0x199D40` | `ldr ip, [r3, #0xb4]` | `ebc_win_dsp_set` | ip = 600 |
| `0x199D44` | `ldr r1, [r3, #0xb0]` | `ebc_win_dsp_set` | r1 = 896 |
| `0x199D4C` | `orr r1, r1, ip, lsl #16` | `ebc_win_dsp_set` | 896 \| (600<<16); cached `+0x108` (`0x199D50`) |
| `0x199D58` | `str r1, [r2, #0x2c]` | `ebc_win_dsp_set` | **REG 0x2C = 0x02580380**: low 896, high 600 |
| `0x199FC0` | `ldr r7, [r3, #0xb0]` | `full_win_mode_data_change` | r7 = 896 -> inner bound |
| `0x199FE4` | `cmp ip, r7, asr #2` | `full_win_mode_data_change` | bound = **224 B per line** |
| `0x19A0DC` | `ldr r4, [r3, #0xb0]` | `direct_mode_data_change` | r4 = 896 -> inner bound |
| `0x19A0F8` | `cmp r6, r4, asr #2` | `direct_mode_data_change` | bound = **224 B per line** |
| `0x19A8D0` | `ldr ip, [r4, #0xb4]` | `ebc_frame_start` | 600 -> `str ip,[r4,#0x1c]` (`0x19A8EC`) |
| `0x19A8D4` | `ldr r0, [r4, #0xb0]` | `ebc_frame_start` | 896 -> `str r0,[r4,#0x20]` (`0x19A8F0`) |
| `0x19A964` | `ldr ip, [r4, #0xb4]` | `ebc_frame_start` | same pair, 2nd mode path |
| `0x19A968` | `ldr r0, [r4, #0xb0]` | `ebc_frame_start` | same pair (`0x19A980`/`0x19A984`) |

Both `ebc_frame_start` copies are followed by `bl 0xC05A1EA8` / `bl 0xC05A200C` (`0x19A92C`, `0x19A954`): the `*_mode_data_change` functions that divide `0xB0` by 4.

## 2. The loop that decides the roles (identical shape in both functions)

```
0x199FF4  ldr  ip, [r3, #0x98]   ; 600 -> outer bound (whole lines)
0x199FF8  cmp  r4, ip            ; for (row = 0; row < 600; row++)
0x199FC0  ldr  r7, [r3, #0xb0]   ; 896 -> inner bound
0x199FE4  cmp  ip, r7, asr #2    ; while (b < 896/4) -> 224 bytes per line
0x199FB0  strb r6, [r0, ip]      ; one output byte per iteration
0x19A0D4  add  ip, ip, #2        ; (direct mode) two input bytes per output byte
```

`0x199EDC`/`0x199EF0` also apply `asr #2` to the two plane extents. Per line:
**896/2 = 448 source bytes -> 896/4 = 224 destination bytes** (896 px at 4 bpp = 448 B, at
2 bpp = 224 B). Both divisions are of the 896. 600 is never divided or multiplied; it appears
only as a bound over whole lines (`0x199FF4`, `0x19A114`). Cross-check with our producer
(`docs/EMULATOR-PLAN.md` section 1): 600 rows of 448 B = 400 B data + 48 B pad = 800 px +
96 px at 4 bpp.

## 3. Userspace: gralloc.rk29board.so

4 bpp converter `0x1D30` (reached through the alignment thunk `0x3DE4`; byte-tail twin `0x1EF0`):

| offset | instruction | meaning |
|---|---|---|
| `0x1D30` entry, called from `0x4DF8` | - | r0 dst, r1 src, r2 lines, r3 stride, `[sp]` px/line |
| `0x1D38` | `ldm ip, {r7}` | r7 = 5th argument = px per line |
| `0x1D40` | `mul r2, r2, r7` | total px = lines x px/line |
| `0x1D68`-`0x1DC8` | 4x`vld4.8` + 4 stores | 32 px ARGB8888 -> 16 B (4 bpp) |
| `0x1ECC`/`0x1ED0` | `add r3,#0x20`; `cmp r3,r7` | inner steps 32, bound **r7 = px/line** |
| `0x1EDC` | `add fp, fp, r8, lsr #1` | per line: advance dst by stride/2 bytes |
| `0x1EE4` | `cmp sb, r2` / `blo 0x1D68` | outer: stop after total px |

Arguments at `0x4DD4`-`0x4DF8`: `r2 = [r6,#0x10]`, `r3 = [r6,#0x14]`, `[sp] = [r6,#0x0C]`.
So the handle's fields are **+0x0C = px per line, +0x10 = line count, +0x14 = stride** - a
third, separate number (padding is expressible here, unlike in `REG 0x2C`). `0x34AC`-`0x34EC` is the *sizing* path, not the packing one: after the `0x7000` buffer-info
call fills a struct at `sp`, `ldr ip,[sp,#0x10]` + `ldr lr,[sp,#0x14]` -> `mul ip, ip, lr`
(`0x34B8`) -> `asr r2, ip, #1` (`0x34DC`) = **(dim_a x dim_b)/2 bytes** (two pixels per
byte); it never separates the two dimensions, so only the converter's call site can arbitrate.
**No 896, 800 or 600 appears anywhere in the library** - not as immediate, not as literal-pool
word. The 96-px difference is introduced by the kernel descriptor alone.

## 4. The boot-animation producer (0x1A0540-0x1A0900)

**Zero uses of `[reg+0xB0]` or `[reg+0xB4]`.** The range is `buf_list_uninit`/`buf_list_init` (`0x1A0564`, `0x1A05AC`) plus `boot_ani_get_frame` (`0x1A0644`). The
producer takes geometry from a frame record (`+0`, `+4`, `+8`, `+0xC`, `+0x14` of r4) and
from its context argument r6:

```
0x1A0734  ldr  r8, [r6, #0x1c]   ; row advance add sb,sb,r8 (0x1A07C0); also x-clip
0x1A0738  ldr  r1, [r6, #0x20]   ; y-clip: cmp r0,r1; rsbgt r3,r2,r1 (0x1A0774)
```

`ebc_frame_start` stores **600 at +0x1C** and **896 at +0x20** (section 1). If that context
*is* the descriptor, the producer treats 600 as the line extent/stride and 896 as the vertical
limit - the opposite assignment, and 896 as a max-y would then only make sense as a *padded*
height. **Not established:** no direct `bl` to `0xC05A0644` in the 0x190000-0x1D600 sweep and no literal word `0xC05A0644` anywhere in the image, so this function is not demonstrably on any live path, and its r6 identity with `ebc_frame_start`'s descriptor is unproven.

## 5. Verdict

> **896 is the per-line extent (stride in pixels); 600 is the line count.**

1. **Only 896 is divided** (`0x199FE4`, `0x19A0F8`, `0x199EDC`, `0x199EF0`), and the
   division yields *bytes per line*. A line count has no reason to be divided; a width does.
2. **600 is only a bound** over whole lines (`0x199FF4`, `0x19A114`), and the per-line byte
   budget (448 B in, 224 B out) is exactly 896 px at 4/2 bpp.
3. **The padding is per line:** 448 B rows = 400 B + 48 B = 800 + 96 px - Q2's row remainder,
   not 96 extra lines.

Two qualifications: (a) the outer bound is read from `info+0x98` (**the width field, value
600**), not from `info+0xB4`; they are equal here, so **no archived byte proves the count
comes from the 0xB4 field** - only a descriptor with `0x98 != 0xB4` would separate them.
(b) `REG 0x2C`'s **field order is a hardware convention**: the code writes low 896, high 600,
while `REG 0x1C/0x30/0x34` carry `info[0x94] | info[0x98]<<16` = 800 \| 600<<16 and the
horizontal timing registers `0x14`/`0x18` (`0x199CC0`, `0x199CE8`) consume `info[0x98]` =
600 as the line's active length - under which `0x2C` would read low = 896 **lines**. The
arithmetic above says otherwise; the two cannot be reconciled from bytes alone.

## 6. What stays UNKNOWN without silicon

* Whether the DSP reads `0x2C[15:0]` as line extent or line count (hardware field order).
* Whether the 96-px remainder is clocked out (Q2), and whether it carries data or blanking.
* Whether `ebc_frame_start`'s `+0x1C`/`+0x20` context is the object `boot_ani_get_frame`
  reads, and whether any boot animation runs in this image at all.
* The unit of the handle's `+0x14` stride (pixels vs half-bytes): added as `>>1` into a byte
  pointer, which fits a 4 bpp pixel count; the stores filling that field were not traced.
