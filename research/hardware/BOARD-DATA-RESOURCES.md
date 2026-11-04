# Board-data resources — what the device itself declares

**Date:** 2026-11-04 · **Source:** the factory kernel's own board-data blob
(`kernel` partition payload, uncompressed RKAF content) · **Status:** `VERIFIED`.

This is the closest thing to a device-side peripheral map that exists without
running anything: the board-data blob the kernel boots with, listing the
resources *this* board declares. It is device evidence, not tree evidence —
which matters, because the public RK2918 tree is the wrong die (`E-002b`).

## How it was obtained

The RK29 kernel carries two linked blobs: a packed table of NUL-separated
resource names, and a table of records

```
{ u32 start; u32 end; u32 name_ptr; u32 flags; }
```

with `flags` `0x200` = `IORESOURCE_MEM` and `0x400` = `IORESOURCE_IRQ`. The
records point into the name table by virtual address, so the blob's load base
has to be known first; it is recovered by anchoring on a resource whose address
is already established (`ebc reg` → `0xC086347D`).

```bash
# carve the kernel partition payload out of the factory image
IMG=research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img
dd if="$IMG" of=/tmp/kernel.bin bs=512 skip=16384 count=32768

python3 tools/kernel-recover/parse_board_data.py /tmp/kernel.bin
```

## The table

| Resource | Start | End | Type | Size |
|---|---|---|---|---|
| `gpu_irq` | `0x00000029` | `0x00000029` | IRQ | 41 |
| `lcdc irq` | `0x0000002D` | `0x0000002D` | IRQ | 45 |
| `ebc irq` | `0x0000002F` | `0x0000002F` | IRQ | 47 |
| `lcdc reg` | `0x1010C000` | `0x1010FFFF` | MEM | 16 KiB |
| `ebc reg` | `0x10114000` | `0x10117FFF` | MEM | 16 KiB |
| `gpu_base` | `0x10120000` | `0x10123FFF` | MEM | 16 KiB |
| `ebc buf` | `0x6BE00000` | `0x6BFFFFFF` | MEM | 1 MiB |
| **`win1 buf`** | **`0x6BF00000`** | **`0x6C7FFFFF`** | MEM | **9 MiB** |
| `gpu_mem` | `0x70000000` | `0x70000000` | MEM | — |

## What this confirms

* **The EBC register block is device-verified, not just tree-verified**: base
  `0x10114000`, 16 KiB, **IRQ 47** — exactly what the RK2918 tree says, but here
  it comes from the board's own data, so the E-Ink work is not riding on a tree
  guess.
* The same holds for the **waveform window** `ebc buf` = `0x6BE00000`,
  1 MiB — identical to the `WAV_ADDR` in the factory parameter block and to
  Rockchip's own RK2906 OEM packet.
* The **LCDC** block (`0x1010C000`, IRQ 45) and the **GPU** block
  (`0x10120000`, IRQ 41) are now known *from this board*.
* `gpu_mem` = `0x70000000` — the VPU/GPU memory window, matching the
  `vpu_mem` allocation the kernel makes (`arch/arm/mach-rk29/vpu_mem.c`).

## `win1 buf` = 9 MiB at `0x6BF00000` — the panel's framebuffer window

**Settled 2026-11-04 by the kernel's own strings.** The resource names sit
consecutively in the board-data blob in exactly the order the framebuffer
driver asks for them:

```
rk29-fb
lcdc reg
lcdc irq
win1 buf
ebc buf
```

and the driver that consumes them says what the window is for:

```
line_length = %d, yres_virtual = %d, win1_buf only = %dB
%s sorry!!! win1 buf is not enough
<3>%s %s: failed to get win1 memory
```

So `win1 buf` is the **display window's framebuffer memory** — the Rockchip
`rk29-fb` driver requests `lcdc reg`, `lcdc irq`, `win1 buf` and `ebc buf`, and
refuses an fb whose `line_length × yres_virtual` does not fit in the window
("win1 buf is not enough").

Two corroborations:

* **`win0 buf` does not exist anywhere in the kernel** (0 hits, vs 2 for
  `win1 buf`). The board uses **window 1 only**, and this board has exactly one
  display — the E-Ink panel. Window 1 *is* the panel's window.
* the framebuffer devices are `fb0` and `fb1` (`fb0_set_par`, `fb0 framebuffer_alloc`,
  `>> fb1 dsp win0 info device_create_file err`), i.e. the LCDC exposes two
  framebuffers and the driver registers a `dsp win0 info` attribute under `fb1`.

That makes the 9 MiB window the **pre-allocated framebuffer for the E-Ink
panel**, right above the 1 MiB waveform window — two device-owned memory
regions for one panel: pixels below, waveform above.

**Still open:** the exact pixel format and resolution the panel runs at. The
driver compares `line_length` and `yres_virtual` against the window, but the
values themselves come from the running kernel's `fb0_set_par`, i.e. from the
device. Settled by one read on the book:
`/sys/class/graphics/fb0/{bits_per_pixel,line_length,xres,yres}` (Android) or
`fb_var` on `/dev/graphics/fb0`.

**One bound is already available:** the framebuffer has to fit in the 9 MiB
window, so for a 600×800 panel the pixel format can be at most **16 bpp**
(600·800·4 = 1.9 MiB, ·8 = 3.8 MiB, ·16 = 7.7 MiB, ·32 = 15.4 MiB — which does
*not* fit). The E-Ink pipeline therefore cannot be 32 bpp per pixel, which is
consistent with a greyscale panel that the EBC pushes over an 8-bit bus.

## Reproducing / caveats

* The parser is heuristic in one respect: it scans the whole payload for
  16-byte records that look like resources, so a stray coincidence could in
  principle be listed. Every entry above is either already known from other
  evidence or is a plausible, address-shaped value; the three EBC entries match
  the tree, the parameter block and Rockchip's own OEM packet.
* The board-data blob also contains **regulator** entries (`ACT_LDO1..4`,
  `ACT_DCDC1..2`) with their own layout (`name_ptr`, limits in µV — `ACT_LDO1`
  = 600 000 µV … 3 900 000 µV) and a `phy_power_en` / `poweronpin` entry.
  Those are decoded separately in `docs/hardware/POWER-TREE.md`.
