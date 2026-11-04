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

## The open one: `win1 buf` = 9 MiB at `0x6BF00000`

A 9 MiB memory window immediately above the E-Ink waveform buffer, declared by
the board and by nothing else in the resource list. Candidates, in order of
likelihood:

| reading | evidence for / against |
|---|---|
| the **LCDC window 1 framebuffer** — the RK29 LCDC has two display windows, and this board declares window 1 but not window 0 | the name `win1` matches the LCDC driver's window naming; 9 MiB is a round preallocated size. Against: nothing in the factory strings names a `win0` resource, and the E-Ink panel's framebuffer would be allocated by the GPU, not from a fixed window |
| the **EBC "DSP" buffer pool** — the driver's `ebc_phy_buf_base_get` / `ebc_virt_buf_base_get` / `ebc_add_to_dsp_buf_list` describe a buffer pool with physical and virtual addresses | the window sits right above the waveform buffer, where a panel-DSP buffer pool would live; the driver maintains a *list* of buffers, which a single flat window does not obviously provide |
| the **framebuffer** for `/dev/graphics/fb0` | `/dev/graphics/fb0` exists on the device; against: the Rockchip fb driver allocates from `gpu_mem`/`vpu_mem`, not from a fixed board window |

**How to settle it:** the live device. `/proc/iomem` (or `/proc/cmdline` +
`/proc/mtd`) plus the EBC driver's own `ebc_phy_buf_base_get` value would name
the window; `dmesg` from a running kernel prints the fb allocation. The
recovery-adb route (`scripts/adb-snapshot.py`) is exactly the tool for that.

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
