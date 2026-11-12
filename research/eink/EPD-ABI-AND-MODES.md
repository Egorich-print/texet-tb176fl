# EPD ABI, modes and waveform format — teXet TB-176FL factory kernel

**Date:** 2026-10-31 · **Status:** recovered by static analysis, nothing executed
**Confidence vocabulary:** as in `research/EVIDENCE-INDEX.md`.

This document is the P1 deliverable of MISSION-002: the E-Ink driver
reconstructed out of the **factory kernel image**. It closes the gap left by
MISSION-001 ("controller type, register map, waveform format — UNKNOWN") to
the extent the factory image allows, and states plainly what is still open.

Everything here was produced by *reading* the factory kernel — no binary was
executed, the original firmware image was never written to. Disassembly
artifacts used: `/tmp/texet-work/` (`kernel_0.Image`, `System.map`,
`ebc_driver.asm`, `ebc_io_ctl.asm`, `epd_lut_data_get.asm`, `set_epd_info.asm`);
these are regenerable with the method in `research/eink/EPD-REVERSE-METHOD.md`.

---

## 1. The factory kernel

Both RKFW boot images (normal and recovery) carry the **byte-identical**
kernel Image (SHA-256
`8d4c01a89bd54ce12adfb9ab8b758a2003c077733c73f1178e64c54e52b74b5c`,
5 339 176 bytes, uncompressed ARM Image, load address `0x60408000`,
virtual `0xC0408000`):

```
Linux version 2.6.32.27 (songhongyang@xrz123-OptiPlex-780)
    (gcc version 4.4.0 (GCC)) #1870 PREEMPT Thu Jan 23 10:16:11 CST 2014
```

`VERIFIED` — carved from the image at offsets `0x67E40` / `0x627E40`
(Android `bootimg` headers at `0x63E40` / `0x623E40`, page size 16 KiB,
`kernel_addr=0x60408000` = `KERNEL_IMG`, `tags_addr=0x60088000` = the tree's
`params_phys`, `ramdisk_addr=0x62000000` = the cmdline's `initrd=`).

The kernel keeps a full **kallsyms** table (28 604 symbols), which was
recovered to `System.map` — this is what makes the reconstruction
*symbol-accurate* rather than guesswork. Every function below is named from
that table.

**The vendor EBC driver is built into the kernel.** The public RK2918 tree
has no EBC driver; the factory kernel does. 66 `ebc`/`epd` symbols, spanning
`0xC05A05A8..0xC05A8C50` plus init/I2C hooks. `VERIFIED`.

---

## 2. Device model and buffer management

The driver registers a **character device named `/dev/ebc`** (`rk29_ebc_init`:
`register_chrdev_region` + `cdev_add` + `class_create` + `device_create`;
name string `"ebc"` at pool `0xC0863454`), distinct from `fb0` — `VERIFIED`.

Frame buffers are a **pool of 4-bpp EBC-format buffers** allocated in
`rk29_ebc_probe`:

* pool size = `width × height × bpp / 8` with `bpp = 4`
  (`[info+0x2C] = 4`) — `VERIFIED`;
* working image copy `width × height × 2` bytes (`VERIFIED`, probe);
* per-buffer phys offset handed to user space, `ebc_mmap` maps it
  (`ebc_phy_buf_base_get` called from `ebc_mmap`) — `VERIFIED`;
* panel geometry is **600 × 800**, portrait (`set_epd_info`: 0x320 = 800 scan
  lines, 0x258 = 600 pixels per line — the factory's pair is height × width;
  plus derived values 896 and 270; scale `VERIFIED` from disasm constants).
  The panel is run in portrait: the *kernel* sees 800 wide / 600 high.

`set_epd_info(info+0x94, info+0x40, NULL, NULL)` is called **both** by
`rk29_ebc_probe` and by `rk29fb_probe` — the fb driver and the EBC driver
share the panel-info structure. `VERIFIED` (cross-reference scan).

---

## 3. The ioctl ABI (`ebc_io_ctl`, `0xC05A4C88`)

Entry: `sub r1, r1, #0x7000; cmp r1, #3; ldrls pc, [pc, r1, lsl #2]` —
**four ioctl commands numbered 0x7000–0x7003** plus a default that returns 0.
`VERIFIED`.

| Cmd | Direction | Arg | Semantics |
|---|---|---|---|
| `0x7000` | kernel→user | 56-byte struct | **Get empty buffer.** Takes a buffer from the empty list (`ebc_empty_buf_get`), fills the descriptor, `copy_to_user` 0x38 bytes, then `blocking_notifier_call_chain(&ebc_notifier, 1, NULL)`. |
| `0x7001` | user→kernel | 56-byte struct | **Submit update.** `copy_from_user` 0x38 bytes; validates phys offset (`ebc_find_buf_by_phy_addr(phy_base + offset)`); fills the buffer struct's window fields; `ebc_add_to_dsp_buf_list`; wakes `ebc_thread` (`__wake_up_sync`). If the struct's mode field == 8, the ioctl **blocks** until the update completes (`prepare_to_wait`/`schedule` loop on `[info+0x168]`). |
| `0x7002` | user→kernel | 40-byte struct | **Read current LUT state.** `copy_from_user` 0x28 bytes; then writes 30 bytes read from `[lut_ctx+0x1E]`, **bit-inverted per byte**, at offset +8 of the user buffer (loop `ldrb/mvn/strb` over 0x1E bytes). |
| `0x7003` | kernel→user | 56-byte struct | **Get current buffer info** — same descriptor fields as `0x7000` but without allocating an empty buffer. |

The 56-byte descriptor layout (relative offsets in the user struct, from the
`copy_to_user` field moves):

| Offset | Field (best reading) | Source field in `ebc_info` |
|---|---|---|
| `+0x00` | buffer offset in the pool (empty-buffer path) / — | `ebc_empty_buf_get` |
| `+0x04` | (used by submit as **mode**) | user-provided |
| `+0x08` | phys/virt base A | `[info+0x98]` |
| `+0x0C` | phys/virt base B | `[info+0x94]` |
| `+0x10` | value | `[info+0xB4]` |
| `+0x14` | value | `[info+0xB0]` |
| `+0x18` | value | `[info+0xBC]` |
| `+0x1C` | value | `[info+0xC0]` |
| `+0x20` | value | `[info+0xC4]` |
| `+0x34` | value | `[info+0xC8]` |

Submit-path window fields consumed from the user struct: `+0x20` is a
**1/3-scale flag** (when set, the y and height fields `+0x24`/`+0x2C` are
multiplied by 3 — the fast/mono modes run on a third-height buffer), `+0x24`
→ y, `+0x28` → x, `+0x2C` → height, `+0x30` → width (stored into the buffer
struct at `+0x14/+0x18/+0x1C/+0x20`). `VERIFIED` as code behaviour; the
*x vs y* naming of the window fields is `INFERRED` from the register-writing
functions below.

Bootup animation support: `support_bootup_ani()` returns 1, and `0x7000`
tears down the boot animation workqueue if one is running
(`boot_ani_deinit` + `destroy_workqueue`). `VERIFIED`.

### Reconciliation with `requestEpdMode`

MISSION-001 observed `android::DisplayHardware::requestEpdMode(int)` and
`android::FramebufferNativeWindow::requestEpdMode(int)` calling `ioctl` on
`/dev/graphics/fb0`. The kernel side explains the mechanism: **the int
argument is the raw ioctl command** (the ebc handler consumes it verbatim as
`cmd − 0x7000`; no `_IOC` encoding). No literal `0x7000..0x7003` constants
appear in the carved userspace ELF — the constant arrives as the caller's
argument. The exact user-space call sites (which command SurfaceFlinger
passes for which transition) are an open item, closable by disassembling the
carved `elf_10`/`elf_15` (their section headers are nonstandard; method noted
in the reverse-method doc).

**Correction 2026-11-12 (`E-329`) — the hypothesis above is `REJECTED`, and the
open item is closed.** The carved windows were the wrong source: the **whole**
userland is inside the factory image (`/lib` in `system.img`; see
`tools/kernel-recover/extract-system-libs.py`). Read out of the real files:

* **`requestEpdMode` issues no ioctl at all.** `DisplayHardware::requestEpdMode(int)`
  is 6 bytes (`ldr r0,[r0,#0x48]` + a tail call) and
  `FramebufferNativeWindow::requestEpdMode(int)` is 20 bytes: it reads a vendor
  callback at `[object+0x98]` and calls it with the int **unchanged**, returning
  `-ENOSYS` if the callback is absent. The int is a **mode id**, not a command.
* **The numbers the vendor's own code passes are `1`, `2`, `6` and `8`** — mode
  ids, not ioctl commands (`0x7000`…`0x7003`).
* **The number is never transformed**: parcel `0x401` → `layer->mode` (`+0x08`,
  `str r7, [r3, 8]`) → the vendor callback → the EBC descriptor's **`+0x04`**
  field (`gralloc.rk29board.so`, `fcn.0000345C`), which the kernel's dispatcher
  consumes as the mode id. The ioctl command (`0x7000`/`0x7001`, **raw words**,
  no `_IOC` encoding) is chosen by the submitting layer, independently of the
  mode.
* The framework's `packed-switch` in `ViewRoot.requestEpdMode(View;I)Z` covers
  **11** cases (`0..10`); the driver's dispatcher accepts **13** (`0..12`) — the
  framework's space is a subset of the driver's, and the ids are shared.

Full chain, addresses and reproduction:
`research/eink/EPD-USERSPACE-MODE-CHAIN.md`.

---

## 4. Refresh modes

`ebc_register_update` (`0xC05A2130`) is the mode dispatcher. `VERIFIED`:

* the current mode is `[mode_tbl+0xC]` where `mode_tbl = [info+0x174]`;
* the mode must be **0..12** (`cmp r3, #0xc; bhi → error path`);
* a jump table over the 13 modes selects argument tuples for the panel-op
  call, and three bitmask tests select *which* op is invoked:

| Bitmask test | Modes | Op called |
|---|---|---|
| `1<<m & 0x522` | 1, 5, 8, 10 | `op[0x10]` with (r1=0, r2=0x10000000, r3=0x08000000) |
| `1<<m & 0x1A01` | 0, 9, 11, 12 | `op[0x14]` with (r0=info pointer, r1=0, r2=0) |
| `1<<m & 0xCC` | 2, 3, 6, 7 | `op[0x10]` with (r1=0x20000000, r2=0x10000000, r3=0x08000000) |

  The masks are computed by the dispatcher as `1 + 0x1A00` (= 0x1A01) and
  `1 + 0x522` patterns over the mode bit; **the two op masks are disjoint**
  — no mode runs both op paths. Modes outside all three masks (e.g. 4, 13+)
  skip the first op call entirely. *(Correction 2026-10-31, found in audit:
  an earlier revision of this table misread the second mask as 0x1A02.)*

Per-mode argument tuples into the final `blx` (jump table at `0xC05A21E4`,
code blocks at `0xC05A2218..0xC05A2268`). **`r3` is the mode id itself** in
every path — the special paths set it redundantly, the default paths leave
the dispatch loop's mode id in place — so the per-mode content is `(r1, r2)`:

| Mode | r1 | r2 | Reading |
|---|---|---|---|
| 0 | 5 | 0 | special |
| 2, 12 | 6 | 0 | special |
| 5 | 1 | 0 | special |
| 6 | 4 | 0 | special |
| 10 | 3 | 0 | special |
| 1, 3, 4, 7, 8, 9, 11 | 2 | 0 | default |

*(Correction 2026-10-31, found in audit: an earlier revision listed `r3=0`
for the default rows and `r3=6` for mode 6 — the raw paths carry the mode
id in `r3`.)*

This **matches the onyx-rc2-ebc user-space mode numbering (0–12, with a hole
at 7 there)** in range, which is strong corroboration for the Rockchip EBC
ABI being stable across generations — while the *register* semantics remain
RK29xx-specific.

**The semantic names are now known (2026-11-03), from Rockchip's own header.**
`drivers/gpu/drm/rockchip/ebc-dev/ebc_dev.h` defines the same four ioctls
this device exposes (`EBC_GET_BUFFER (0x7000)`, `EBC_SEND_BUFFER (0x7001)`,
`EBC_GET_BUFFER_INFO (0x7002)`, `EBC_SET_FULL_MODE_NUM (0x7003)`) and a
`panel_refresh_mode` enum whose first thirteen entries are:

| id | vendor name | id | vendor name |
|---|---|---|---|
| 0 | `EPD_AUTO` | 7 | `EPD_PART_GC16` |
| 1 | `EPD_OVERLAY` | 8 | `EPD_PART_GL16` |
| 2 | `EPD_FULL_GC16` | 9 | `EPD_PART_GLR16` |
| 3 | `EPD_FULL_GL16` | 10 | `EPD_PART_GLD16` |
| 4 | `EPD_FULL_GLR16` | 11 | `EPD_PART_GCC16` |
| 5 | `EPD_FULL_GLD16` | 12 | `EPD_A2` |
| 6 | `EPD_FULL_GCC16` | | |

The structural cross-check is exact: the vendor enum is `AUTO, OVERLAY, FULL×5,
PART×5, A2`, and the device's dispatcher indeed carries five distinct full
modes (2..=6) and five distinct partial modes (7..=11). The id→name mapping is
therefore **`CORROBORATED` by the vendor ABI** — not read off this device, so
still a strong prior rather than a measurement (`E-097`,
`research/device/RK2906-SOFTWARE-RECON.md` §4.2). The names are exposed in code
as `ModeId::vendor_name()` / `ModeId::vendor_family()`.

`epd_lut_data_get` special-cases modes 1–6 for waveform selection and uses
default tables for the rest (see §7), which is consistent with 1–6 being the
primary greyscale refresh modes.

### 4a. What the thirteen modes mean, and the mapping onto the compositor

The vendor enum continues past 12 — `EPD_A2_FAST` (13), `EPD_DU` (14),
`EPD_DU4` (15), `EPD_A2_ENTER` (16), `EPD_RESET` (17), `EPD_SUSPEND` (18),
`EPD_RESUME` (19), `EPD_POWER_OFF` (20), `EPD_FORCE_FULL` (21). **This driver's
dispatcher accepts only 0..=12**, so the "fast monochrome" family on *this*
device is **`EPD_A2` (mode 12) alone** — `DU`/`DU4` are not reachable, and the
older `E-044` phrasing "fast mono (A2/DU)" resolves to **A2 only**.

Mapping onto the five semantic kinds the compositor cares about:

| kind | modes | vendor names |
|---|---|---|
| auto | 0 | `EPD_AUTO` |
| overlay | 1 | `EPD_OVERLAY` |
| full | 2..=6 | `EPD_FULL_{GC16, GL16, GLR16, GD16, GCC16}` |
| partial | 7..=11 | `EPD_PART_{GC16, GL16, GLR16, GD16, GCC16}` |
| fast mono | 12 | `EPD_A2` |

The five suffixes (`GC16`, `GL16`, `GLR16`, `GD16`, `GCC16`) are the **waveform
families**: the same five appear in both the full and the partial set, which is
why the vendor exposes ten ids for five waveform families — the choice between
full and partial is a different axis from the waveform itself.

In code: `ModeId::kind()` returns `ModeKind::{Auto, Overlay, Full, Partial,
FastMono, Unknown}` (`crates/platform-rk29/src/mode.rs`). The compositor's own
`RefreshMode` (`Full` / `Partial` / `FastMono`) stays hardware-independent, so the
bridge lives in the hardware crate; `EPD_OVERLAY` has no counterpart in the
compositor's vocabulary yet — an overlay update draws on top of the previous
image instead of rewriting it, which the compositor does not model.

---

## 5. EBC register map (write surface observed in the driver)

All through the ioremapped register base (`[info+0xD8]`; physical
`"ebc reg"` resource, see §6). Only offsets the driver actually writes are
listed — **no address is asserted that the binary does not touch.**

| Offset | Written by | Value / meaning (as far as the code shows) |
|---|---|---|
| `0x04` | `ebc_power_set` | scan/timing: `(((info[0x94] + 3) >> 2) + info[0x9C] + 5) << 16 \| 0x6400 \| 3` — the 800 panel dimension and a `0x14` timing constant |
| `0x08` | `ebc_dsp_ctl_set` | DSP control: `0xC0000000 \| 0x30000 \| r2 \| r3` |
| `0x0C, 0x10, 0x14, 0x18, 0x1C, 0x20, 0x2C, 0x30, 0x34, 0x38` | `ebc_panel_scan_set` / `ebc_win_dsp_set` | panel scan + window parameter block (per-field values from the mode/window data) |
| `0x24, 0x28` | `ebc_image_addr_set` | image source address pair |
| `0x3C` | `rk29_ebc_irq` (read + write) | **interrupt status/ack**; ack by writing bits: `0x40, 0x80, 0x100, 0x10` |
| `0x40, 0x44, 0x48, 0x4C` | `ebc_border_set` | border control, cleared to 0 |
| `0x50` | `ebc_dsp_ctl_set`, `ebc_image_addr_set`, `rk29_ebc_irq` | window line count — `0xFFFF` = "all lines" |

`VERIFIED` as a write set with call-site attribution. The bit-field *names*
above that go beyond "written by" (e.g. which field is window x vs y) are
`INFERRED` from the ioctl window plumbing and marked as such in the source
annotations. A same-generation comparison (RK3568 upstream EBC) is
architecture-only and must not be mapped onto these offsets.

---

## 6. Platform resources — the hardware anchors

From the factory kernel's board data (the only occurrence of these values in
the image; `VERIFIED`):

| Resource | Start | End | Flags | Meaning |
|---|---|---|---|---|
| `"ebc reg"` | `0x10114000` | `0x10117FFF` | IORESOURCE_MEM | EBC register block, 16 KiB — **matches the public tree's `RK29_EBC_PHYS`/`SZ_16K`** (`arch/arm/mach-rk29/include/mach/rk29_iomap.h`) |
| `"ebc irq"` | `47` | `47` | IORESOURCE_IRQ | **IRQ 47** — matches `IRQ_EBC = RK29XX_IRQ(15)` in the tree |
| `"ebc buf"` | `0x6BE00000` | `0x6BEFFFFF` | IORESOURCE_MEM | **the waveform/LUT buffer window — this is `WAV_ADDR`** (1 MiB) |

The probe ioremaps `"ebc reg"` → `[info+0xD8]` and the second MEM resource
(`"ebc buf"`) → `[info+0x16C]`, then:

```
get_lut_position() == 1  →  epd_lut_from_nand_init(lut_window)
otherwise                →  epd_lut_from_spi_init()
epd_lut_op_register(&info[0x130])
```

`get_lut_position` is a compiled-in stub returning **1** → **this device
loads the waveform from the `0x6BE00000` window** (filled by the bootloader
from NAND — the loader prints `wav_addr = %x`, `VERIFIED` in the decrypted
`FlashBoot`). The SPI-flash path exists (`epd_spi_flash_register` is called
from `spi_flash_probe`) but is not taken on this board.

**`WAV_ADDR = 0x6BE00000` is thereby resolved** (see
`RK2918-MEMORY-MAP.md` §WAV_ADDR): it is the EPD waveform buffer that the
bootloader populates. Because it lies above the 128 MiB DRAM figure that the
RKAF *template* states, that figure must be the template's value, not this
board's DRAM size; the board's real DRAM must cover `0x6BF00000`
(≥ 192 MiB ⇒ a 256 MiB part). `INFERRED` (strong).

Clocks (from the probe's `clk_get` name arguments, `VERIFIED`):
`aclk_lcdc` (re-parented to `general_pll`, then `clk_set_rate` from board
data), `hclk_lcdc`, `hclk_disp_matrix`, `aclk_ddr_lcdc`, `aclk_disp_matrix`,
`hclk_cpu_display`, power domain `pd_display`; failure strings name
`ebook_hclk`. The EBC hangs off the **LCDC/display-matrix clock domain**, not
a dedicated EBC clock.

Temperature source: `is_use_tps85185()` returns **1** (compiled-in), so
`epd_lut_data_get` takes temperature from `tps65185_temperature_get()`
(I²C PMIC); the alternative path is `epd_get_temperature()` (NTC ADC).
`VERIFIED`. The panel power PMIC is the **TPS65185** (`tps65185_probe_after_ebc`,
`tps65185_power_set`, `papyrus_hw_send_powerdown` strings) — `VERIFIED`.

---

## 7. Waveform (LUT) container format

Reconstructed from `epd_lut_from_spi_init` (header check), `epd_lut_data_get`
(selection), `zip_decode`/`rst_format_change` (decompression). Confidence:
`VERIFIED` for the code paths cited, `INFERRED` where noted.

### 7.1 Source and header

The waveform lives in the 1 MiB window at `0x6BE00000` (§6). The SPI-flash
variant of the loader validates an 18-byte header at the start of the
waveform file:

```
+8:  'r' 'k' 'f' ':' 'v'      (bytes at header offsets 8..12)
+13: version digit A          (used ×100)
+15: version digit B          (used ×10)
+17: checksum byte            (100*A + 10*B + (b17 − K) == 0x65, K = 0x14D0
                               — the constant is RE-DERIVED from the raw
                               instruction encodings, see §7.1a)
```

i.e. a `"rkf:v…"` version header with a decimal checksum — the same
version-string convention as `Loader DDR Init Version 2.06` in the DDR blob.
`VERIFIED` as a byte-check sequence, **and the constant is now re-derived**
from the instruction encodings rather than quoted (see §7.1a).

### 7.2 Per-mode temperature tables and records

`epd_lut_data_get(mode, …)`:

1. temperature is clamped to `0..49` (0x31);
2. the mode selects a **temperature-boundary table** (byte scan, 0-terminated,
   up to 50 entries) and an **offset table** (u32 offsets into the blob):

The mode reaches the waveform through **two** dispatch tables, and both were
replayed under Unicorn (2026-11-04) to get this right:

1. the mode id picks a block in the 13-entry jump table at `0xC05A21E4`; the
   block supplies the **LUT slot** `r1`
   (`mov r1, #imm`): 0→5, 1→2, 2→6, 3→2, 4→2, 5→1, 6→4, 7→2, 8→2, 9→2,
   10→3, 11→2, 12→6;
2. the slot picks one of six copies of the selection code
   (`sub r6, r6, #1` @`0xC05A08B0`; `cmp r6, #5` / `ldrls pc, [pc, r6, lsl #2]`
   @`0xC05A08CC`), and each copy carries its own temperature table.

| Mode path (temp table) | offset table (word base) | modes that read it |
|---|---|---|
| `0x91` | `0x74` | 5 (`EPD_FULL_GLD16`) |
| `0xD1` | `0xB4` | 0 (`EPD_AUTO`), 1 (`EPD_OVERLAY`), 3 (`EPD_FULL_GL16`), 4 (`EPD_FULL_GLR16`), 7 (`EPD_PART_GC16`), 8 (`EPD_PART_GL16`), 9 (`EPD_PART_GLR16`), 11 (`EPD_PART_GCC16`) |
| `0x151` | `0x134` | 10 (`EPD_PART_GLD16`) |
| `0x191` | `0x174` | 6 (`EPD_FULL_GCC16`) |
| `0x111` | `0xF4` | 2 (`EPD_FULL_GC16`), 12 (`EPD_A2`) |

   Offset table base = temp-table base − 0x1D in every case — and the **byte**
   offset of that table is *four times* the word base
   (`ldr r2, [blob, (band + base) << 2]` @`0xC05A0958`).

> ⚠️ **Correction (2026-11-04).** The table above previously read
> "mode 1 → `0x91`, mode 2 → `0xD1`, mode 3 → `0x151`, …, default → `0x111`".
> That was the **copy index mistaken for the mode id**, and it was wrong for
> every mode but one: the mode id never reaches a copy directly — it goes
> through the jump table and the slot table first. The wrong reading made
> `crates/platform-rk29`'s `ModePath::for_mode_id` (and the phase counts
> derived from it) report the wrong waveform per mode; both are fixed, and
> the mapping is now pinned by
> `the_mode_to_path_mapping_matches_the_driver`.
3. `wave_record = blob[off_tbl[idx]]` where `idx` = number of boundary bytes
   ≤ temperature;
4. `wave_record` = `{u32 size; u8 zip_data[size]}` (size read as the low
   byte, so size < 256);
5. `zip_decode(dst, record+4, (size+3)/4)` decompresses, then
   `rst_format_change(src, dst2)` converts into the final form: a
   `size × 64`-byte buffer — **`size` phases × 16 grey levels × 4 bytes**;
6. the per-pixel application (`full_win_mode_data_change`) extracts the 4-bit
   grey level of each source pixel (`ubfx` nibble extraction) and indexes a
   **16-entry u32 table** per phase — the per-level command word for that
   phase.

So the runtime LUT model is: *for each phase of the waveform, one u32
command word per 4-bit grey level*, exactly the shape the datasheet's
"programmable LUT / 16 grey levels / multi-phase" language predicts, applied
by the driver rather than generated on-the-fly by the EBC block. The claim
"the RK2918 EPD block computes the waveform itself" is therefore **not**
supported: the driver unpacks per-level phase words from flash and the EBC
consumes them. `VERIFIED` (code) / `INFERRED` (hardware division of labour).

The `zip_*` codec is **byte-level static Huffman** (256 symbols, weights
transmitted separately in the blob; MSB-first bitstream, decode root entry
510). Fully recovered and validated by emulating the actual kernel code
under Unicorn — algorithm, table layout and the blob-level facts below are
in `research/eink/VENDOR-LUT-CODEC.md`; a Rust decoder lives in
`crates/platform-rk29/src/lutcodec.rs`. *(Correction 2026-11-02, found by
whole-image BL xref: `spi_flash_write` does NOT use the codec — the real
callers are `epd_lut_data_get` (decode ×5) and `epd_lut_analying` (the one
`zip_init`).)*

The NAND-path blob layout (from `epd_lut_analying`):
`[data …][u32 size @ +0][CRC @ end]` — the function checks
`size ≤ 0x40000`, verifies a `crc_32` over the data against the trailing
word (CRC polynomial `0x04C10DB7`, i.e. CRC-32/MPEG-2 family), checks the
magic `"Einks"` or `"OED"` at **blob+0x1C**, then de-obfuscates the 256 u32
weights at **blob+0x6D0** by XOR with the parity seeds
`0xAA55AA55`/`0x55AA55AA` (Einks order, pool `0xC07DE444`; OED uses the
phase-swapped order) and feeds them to `zip_init`. The SPI-flash path
additionally carries the `"rkf:v…"` version header (§7.1).

### 7.3 What this gives the project

A waveform **parser is writable today** against a dumped `0x6BE00000`
window: header check (§7.1), per-mode tables (§7.2), record walk. What a
parser still cannot do without the device is validate the checksum constant
(§3 above) — the mode names arrived from the vendor ABI on 2026-11-03.

---

## 8. Update flow (mechanism)

1. Android opens `fb0`/`ebc`, gets the empty buffer (`0x7000`), draws 4-bpp
   pixels into the mapped pool window;
2. submits the update (`0x7001`): buffer offset + mode + window
   (+ 1/3-scale flag for the fast modes);
3. `ebc_thread` (woken via `__wake_up_sync` on a wait queue) takes the
   buffer from the DSP list, `ebc_register_update` dispatches by mode,
   panel ops program the EBC registers (§5) and start the frame
   (`ebc_frame_start`);
4. EBC raises **IRQ 47**; `rk29_ebc_irq` acks via `REG 0x3C`
   (bits `0x10/0x40/0x80/0x100`), re-arms, writes `REG 0x50 = 0xFFFF`,
   and the completion is signalled (the `0x7001` mode-8 sync path and the
   `0x7000` notifier both observe it);
5. VCOM/panel power is managed by `ebc_power_set` (TPS65185 power states,
   `ebc_vcom_power_on/off` GPIOs) with an auto-power-off timer
   (`rk29_ebc_set_auto_power_off`, `rk29_ebc_vdd_power_timeout`).

`VERIFIED` at the call-graph level; individual register write *values* per
mode are partially recovered (§5) and constitute the continuing work.

---

## 9. Open items (each with its closing method)

| Item | Method |
|---|---|
| Semantic names of modes 0–12 | **Partially closed 2026-11-02 (R1)** — see `research/eink/ALREADER-EINK-STACK.md`: the shipping reader (AlReader via the Onyx EPD SDK, profile `EINK_TEXET176`) selects between full / partial / A2 / auto — the four families the kernel dispatch suggests. Per-id ordinals still need `framework.jar` from the device (`BLOCKED_HARDWARE` — the class is not in the update image). |
| ~~Exact checksum constant of the `rkf:v` header~~ **CLOSED 2026-11-03:** **re-derived** from the raw instruction encodings by `tools/kernel-recover/derive_lut_checksum.py` — `0xE2433D53` = A32 `SUB (immediate)`, imm12 field **`0xD53`** (rotate_imm=13, imm8=0x53) → `0x53 ROR 26 = 0x14C0`; `0xE2433010` → `0x10`; total **K = 0x14D0**. *(The earlier note said the imm12 field was `0x3D5`; that was a nibble-order slip — the field is `0xD53`, rotate_imm in the high nibble. The value `0x14D0` was correct.)* |
| Full bit meanings of `REG 0x04/0x08/0x0C..0x38` | Finish the per-function annotation of `ebc_panel_scan_set`, `ebc_win_dsp_set`, `set_epd_info` register-init block; cross-check against the RK2918 datasheet EPD chapter. |
| ~~`zip_decode` algorithm~~ **CLOSED 2026-11-02 (R1):** byte-level static Huffman; full recovery with Unicorn cross-validation in `research/eink/VENDOR-LUT-CODEC.md`, Python reference in `tools/kernel-recover/zip_ref.py`, Rust decoder in `crates/platform-rk29/src/lutcodec.rs` (tested against reference vectors). |
| Userspace `requestEpdMode` call sites | ~~**Partially closed 2026-11-02 (R1)** — the native surface is `requestEpdMode(int)` + `setA2Region(Region)` + `setUpdateRegion(Region)` (`ALREADER-EINK-STACK.md` §2). Exact ioctl integers stay `UNKNOWN`: the carrying ELFs have destroyed section headers and a truncated PT_DYNAMIC (anti-RE), and the reflection target `android.hardware.EpdController` is not in the image. Device-day method: pull `/system/framework` + `/system/lib` from the running device.~~ **CLOSED 2026-11-12 (`E-329`):** the device-day method was unnecessary — `/system/lib` is **in the factory image**, and the whole of `/lib` (127 files) reads out of it with intact symbol tables (`tools/kernel-recover/extract-system-libs.py`). The chain is now mapped end to end and **the mode id is never transformed**: parcel `0x401` → `layer->mode` → the vendor callback → the EBC descriptor's `+0x04` → the driver's mode id. The ioctl commands are separate, **raw** words (`0x7000`/`0x7001`) chosen by the submitting layer. See `research/eink/EPD-USERSPACE-MODE-CHAIN.md`. |
| ~~`/dev` node name of the EBC char device~~ **CLOSED 2026-10-31 (R1):** the `device_create` name argument is the string `"ebc"` (pool at `0xC0863454`) — the node is **`/dev/ebc`**. |
| Waveform contents | Requires the device (NAND dump / `/dev/mem` of `0x6BE00000`) — `BLOCKED_HARDWARE`. *(The waveform file is NOT anywhere in the factory update image — verified 2026-10-31 by scanning the full package for the `rkf:v` magic and waveform-related strings; all hits were Android media-framework false positives.)* |

---

## 10. Source index

* Factory kernel Image: `research/factory-firmware/extracted/MANIFEST.json`
  (`kernels[0]`, bootimg headers at `0x63E40`/`0x623E40`). Carving and
  kallsyms recovery are now a repository tool:
  `tools/kernel-recover/recover_kernel.py` (+ `disasm.py`); scratch copies
  live in `/tmp/texet-work/` (regenerable from the image).
* Disassembly listings: `ebc_driver.asm`, `ebc_io_ctl.asm`,
  `set_epd_info.asm`, `epd_lut_data_get.asm` (annotated, symbol-accurate via
  the recovered `System.map`).
* Onyx comparison: `research/rk29-reference/REFERENCE-MINING.md` §B.
* Datasheet chapter summary: `research/rk29-reference/RK2918-EPD-CONTROLLER.md`.

---

## Corroboration from the artefacts (independent pass, 2026-11-03)

A second, independent pass over the **same** artefacts reached the same
ioctl codes and the same mode range from a different direction:

* `research/eink/EPD-ABI-FROM-ARTIFACTS.md` — the raw-word command numbers
  recovered from the carved binaries.
* `research/eink/EPD-MODE-ENUMERATION.md` — the mode enumeration and the
  `epd.rk29board.so` helper surface.

Both passes agree on: commands `0x7000`–`0x7003`, **raw words rather than
`_IOC`-encoded request codes**, the `/dev/ebc` character device, and kernel
modes `0..12`. The semantics of the individual modes remain `UNKNOWN` in both
passes — the mode *numbers* are recovered, their *meanings* are not.
