# EBC DSP RAM window `base + 0x1000 .. 0x2000`: what the factory kernel actually writes

**Status:** reversing/analysis note, 2026-11-06. No code changed, no device touched.
**Controller base:** `ebc reg` = `0x10114000`; window base = `0x10115000`;
size = `0x1000` (4 KiB). IRQ = 47.
**Source of truth:** recovered factory kernel `kernel_0.Image` (VA base `0xC0408000`,
mapping `file_offset = VA - 0xC0408000`). Disassembly produced with
`tools/kernel-recover/disasm.py`; prior comparison in
`research/eink/EBC-FACTORY-DRIVER.md`.

## 1. Factory symbols and addresses

All virtual addresses are factory-kernel VAs. kallsyms lists
`ebc_frame_start` as local text:

| symbol | VA | kallsyms form | role in this note |
|---|---:|---|---|
| `ebc_register_update` | `0xC05A2130` | `t` | caller; selects the operation path and dispatches `op[0x10]/[0x14]` |
| `ebc_frame_start` | `0xC05A27BC` | `t` | **writes registers, then copies DSP stream data into `aperture`.** |
| `full_win_mode_data_change` | `0xC05A1EA8` | `T` | host-side transform called before the frame path |
| `direct_mode_data_change` | `0xC05A200C` | `T` | host-side transform for direct/partial modes |
| `get_auto_image_sARM` | `0xC05A6030` | `T` | compaction/packet generation into `r4+0x18` |
| `ebc_image_addr_set` slot | `op[0x14]` | indirect | host image pointer registration |
| `ebc_dsp_ctl_set` slot | `op[0x10]` | indirect | DSP control word registration |

Factory driver and operation-table metadata (from
`research/eink/EBC-FACTORY-DRIVER.md` §1, `ebc_info + 0xD8`,
operation table VA `0xC0903C94`):

- `ebc_win_dsp_set` = `0xC05A1D20`
- `ebc_dsp_ctl_set` = `0xC05A1E24`
- `ebc_image_addr_set` = `0xC05A1E68`
- `ebc_register_update` = `0xC05A2130`
- `ebc_frame_start` = `0xC05A27BC`
- `ebc_panel_scan_set` = `0xC05A1C24`
- `ebc_power_set` = `0xC05A518C`

These offsets are kernel-file offsets = `VA - 0xC0408000` (e.g.
`0xC05A27BC -> 0x0019A7BC`).

## 2. Two pointers: do not confuse them

`ebc_info` (`r4`) contains at least two unrelated sources of memory. The factory
keeps them separate, and our model must do the same.

### A. Host frame image pointer (EBC registers `+0x24` / `+0x28`)

At `ebc_frame_start` (`0xC05A27BC`):

```asm
c05a2810  ldr   r1, [r4, #0x158]      ; allocated buffer, (stride+3)/4 words
c05a2820  add   r1, r1, #0xa0000000    ; virtual kernel ptr -> physical-ish image addr
c05a2824  str   r1, [r4, #0x100]
...
c05a282c  str   r1, [r2, #0x24]        ; base + 0x24 = host frame image address
c05a283c  str   r6, [r2, #0x28]        ; base + 0x28 = +4 (zero delta)
```

This is the **scan engine's image address**. It is the framebuffer/EBC image
pointer, not the waveform DSP pointer.

### B. DSP stream pointer (copied into `base + 0x1000 .. 0x2000`)

The copy source is computed separately:

```asm
c05a2840  ldr   r2, [r4, #0x13c]     ; DSP stream base pointer
...
c05a284c  str   r2, [r4, #0x18]       ; saved current DSP page base
...
; later, in one of the two branches:
; r2 = [r4, #0x13c] + ([r4, #0xc] << 12)
```

Thus `r4+0x13c` is the start of the DSP command/stream table in main memory,
`r4+0x0c` is its page index, and `[r4,#0x18]` is the current page pointer.
The aperture receives a 4 KiB page selected from that table. The `+0xa0000000`
address physicalisation is applied to the host image pointer only; the DSP
page pointer is used directly as a kernel RAM pointer.

Do **not** describe `base+0x24/+0x28` as the waveform pointer: it is the EBC
scan-image address. Conversely, do not send `r4+0x13c` to `base+0x24`; it
belongs in the `0x1000` aperture.

## 3. What is actually written to the aperture

`ebc_frame_start` has two mutually exclusive strategies, selected by the byte
`r4+0x04` (a runtime count loaded into `ebc_info+4`; the factory sets it to
`r4+0x138` immediately before the call):

| entry condition (in `ebc_frame_start`) | site (VA / file) | bytes written to `aperture` | source |
|---|---|---:|---|
| `r4+0x04 > 0x40` (more than 64 chunks pending) | `0xC05A2AD4` / `0x0019AAD4` | exactly `0x1000` (4096) | `([r4,#0x13c]) + (r4+0x0c)<<12)` |
| `r4+0x04 <= 0x40` | `0xC05A2BAC` / `0x0019ABAC` | `(r4+0x04) << 6` bytes, rounded down to whole words (`count << 4` words) | same source |
| `r4+0x04 == 0` | partial path | 0 words | no read; only register housekeeping |

After a full-page pass (`count > 64`):

```asm
c05a2b78  ldrb  r2, [r4, #4]
c05a2b7c  ldr   r3, [r4, #0xc]
c05a2b80  sub   r2, r2, #0x40        ; consume 64 chunks
c05a2b84  strb  r2, [r4, #4]
c05a2b88  add   r3, r3, #1          ; next 4 KiB page
c05a2b8c  str   r3, [r4, #0xc]
```

After a partial pass (`count <= 64`):

- aperture receives the short contiguous tail, `count*64` bytes;
- `base+0x3c` receives `(count << 9) | 0x28`;
- the count byte is consumed and cleared;
- then the partial path performs a much larger control/register sequence
  (0x00/0x08/0x3c/0x50 housekeeping), but that is another layer of the frame
  and is already captured by `E-174`.

So, to answer "what the kernel writes to `base+0x1000..0x2000`":

1. **A raw 4 KiB DSP stream/command page** for `count > 64`, copied word by word
   from `[r4,#0x13c] + index*4096` to `[base+0x1000 + 0..0xffc]`.
2. **A raw tail of that same page**, length `count*64` bytes, for `count <= 64`.
3. The engine's **scan image address** is sent separately to `+0x24/+0x28` and
   is **not** in the aperture. In particular it is not the first word of
   `+0x1000`.

The content of those bytes is **not** a static constant: it is whatever the
currently selected vendor stream page (`r4+0x13c` indexed by `r4+0x0c`) points
at. The factory knows how to produce/populate those pages; this repository's
Rust side does not yet have a DSP stream producer, which is why `C-3` remains open.

## 4. Related factory symbols and runtime constants

- `r4+0x138` is the initial frame count copied into `r4+0x04`:
  `strb r3, [r4,#0x4]` at `0xC05A4648`.
- `r4+0x0c` starts at `0` at probe (`str r2, [r4,#0xc]`, `r2 == 0` at
  `0xC05A4648`).
- The bounds check in `ebc_frame_start` is `cmp r2, #0x40` on the count byte:
  at most 64 chunks, i.e. one 4 KiB page, per full-page pass.
- `REG 0x50 = 0xFFFF` / line-count stores, DSP control word `0xC8030000` /
  `0xD8030000` / `0xF8030000`, and the `+0x3c` values (`0x28`,
  `0x8028`, `(n<<9)|0x28`) are written by the surrounding code, but they are
  register housekeeping, not aperture payload.

## 5. What remains unknown (`C-3`)

We now know **where** the 4 KiB comes from and how much is written:
it is a selected page from a separately allocated DSP stream table. We do not
yet know:

- which vendor file/partition populates `r4+0x13c`;
- how the index (`r4+0x0c`) is advanced/reset by the host driver in steady
  state;
- whether the first word of the copied page is a length/mode header or
  waveform weight data;
- whether the DSP expects a particular endianness or trailing partial page.

The factory image contains no `Einks`/OED LUT container string (`E-150`), so
the content cannot be recovered from the package statically.

## 6. Next required hardware/observation step

On the real board (or a trusted factory-kernel probe/logger, not this project's
bare-metal image), trigger one repeatable refresh in a single known mode and
capture the first and last 16 bytes of the aperture at both moments:

1. Source: `0x10114000 + 0x1000` through `+0x100f`, and
   `0x10114000 + 0x1ff0` through `+0x1fff`.
2. Capture `r4+0x04`, `r4+0x0c`, and `r4+0x13c` from the same frame (via
   serial `printk` or a JTAG register snapshot at `ebc_frame_start+0x...`).
3. Correlate the captured aperture words with the address computed as
   `r4+0x13c + r4+0x0c * 0x1000`.

Only this measurement closes `C-3`. Until then, any Rust implementation of
the DSP RAM window must keep the aperture payload as a parameter and must not
invent a waveform layout or treat `base+0x24` as a waveform address.
