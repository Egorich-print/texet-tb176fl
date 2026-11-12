# EPD driver ABI recovered from artefacts

**Status:** static analysis only; nothing executed.  
**Artefacts:** vendor APK `AlReaderTexet_20140819_1409134290.apk`
(sha256 `0039d18060f56b02cc2bfad9ea9dde5705afbe11120a857a9568edbf3504e5b2`),
and carved firmware ELF set `research/factory-firmware/extracted/carved/elf_*.so`.
Companion mode table: `research/eink/EPD-MODE-ENUMERATION.md`.  
Kernel-side ABI detail and register map: `research/eink/EPD-ABI-AND-MODES.md`.

## 1. Recovered ioctl-style ABI

The panel is **not** driven through `_IOW`/`_IOR`/`_IOWR`-encoded request numbers.
The kernel EBC character driver (`/dev/ebc`, registered by `rk29_ebc_init`,
function `ebc_io_ctl` at `0xC05A4C88`) consumes four raw command values:

| Raw cmd | Direction | Size | Semantics (kernel code) |
|---:|---|---:|---|
| `0x7000` | kernel→user | 56 B (0x38) | allocate/return empty buffer; `ebc_empty_buf_get`, then `copy_to_user`; mode field irrelevant. Also tears down boot animation on first successful call. |
| `0x7001` | user→kernel | 56 B (0x38) | submit update: `copy_from_user`, validates phys offset (`ebc_find_buf_by_phy_addr`), fills window fields, `ebc_add_to_dsp_buf_list`, wakes `ebc_thread`. **Blocks until completion if descriptor mode field == 8** (`prepare_to_wait`/`schedule`). |
| `0x7002` | user→kernel | 40 B (0x28) | read LUT state: writes 30 bytes from `[lut_ctx+0x1E]`, bit-inverted per byte, at user buffer +8. |
| `0x7003` | kernel→user | 56 B (0x38) | current buffer descriptor (no allocation). |

56-byte descriptor layout (user struct offsets): `+0x00` buffer pool offset (empty
path), `+0x04` mode (submit path), `+0x08/+0x0C` base A/B, `+0x10..+0x20`,
`+0x34` values from `ebc_info`; submit window fields: `+0x20` 1/3-scale flag,
`+0x24` y, `+0x28` x, `+0x2C` height, `+0x30` width. `VERIFIED` as code
behaviour; `x/y` naming of window fields is `INFERRED`. Evidence:
`research/eink/EPD-ABI-AND-MODES.md` §3, and kallsyms/symbol map of the factory kernel.

### `/dev/graphics/fb0` userspace wrapper

Carved `elf_10.so` (SurfaceFlinger `android::DisplayHardware`, image offset
`0x018C1A40`) and `elf_15.so` (`android::FramebufferNativeWindow`,
image offset `0x0197E240`) both contain the symbols
`...requestEpdMode(int)`. Both contain `ioctl`, and both contain the literal
strings `/dev/graphics/fb0` (only in helper libraries; see below). The
documented mechanism is that `requestEpdMode(int)` forwards its **int argument
verbatim as the ioctl command** — i.e. the caller passes one of the raw
`0x7000..0x7003` values above. This is `INFERRED` from the kernel-side
`ebc_io_ctl` dispatch (`cmd − 0x7000`, range `0..3`) and the absence of
any `_IOC` encoding in that handler; not directly demonstrated by a decoded
call site in `elf_10`/`elf_15` (those have nonstandard section headers and were
not fully disassembled here).

### Carved royalty/evidence: EPD HAL

`elf_124.so`, `elf_125.so`, `elf_126.so` (all advertise themselves as
`epd.rk29board.so` / "Rockchip EPD HAL Stub") are the only carved objects
that name both `/dev/ebc` and `/dev/graphics/fb0`. Their strings:
`GET_EBC_BUFFER failed`, `SET_EBC_SEND_BUFFER failed`, `ebc_buffer_base`,
`open /dev/ebc failed`, `ioctl failed while trying to get status/reset
display/repaint`, plus `epd_repaint_display`, `epd_reset_display`,
`epd_get_status`. They therefore expose a thin HAL over the `0x7000..0x7003`
ioctl set; exact call sites and which raw command number each HAL helper uses
were **not** decoded in this pass (no ARM32 disassembler was available), so
the mapping of HAL helper → raw code is `UNKNOWN`.

No conventional `_IOW/_IOR/_IOWR` magic/direction/type/size request code was
recovered from any userspace ELF, because the driver uses raw command words.

## 2. Waveform / LUT handling

Kernel side:
- `epd_lut_from_nand_init` / `epd_lut_from_spi_init` load the waveform LUT
  from flash (`VERIFIED` by symbol/kallsyms name).
- `0x7002` returns 30 bytes of LUT state (`[lut_ctx+0x1E]`), bit-inverted
  per byte (`VERIFIED`).
- `epd_lut_data_get` special-cases modes 1–6 for waveform selection and uses
  default tables otherwise (`VERIFIED`).
- Working image buffer is `width×height×2` bytes, pool buffers are 4 bpp
  (`VERIFIED`).

APK side: the APK ships no native libraries at all (only `classes.dex`), so it
cannot be the source of ioctl codes. It contains waveform/mode *constants* used
against `android.hardware.EpdController` / `View.requestEpdMode`:
- `N2EpdController`: `WAVE_GC=0`, `WAVE_GU=1`, `WAVE_DU=2`, `WAVE_A2=3`,
  `WAVE_GL16=4`, `WAVE_AUTO=5`; `MODE_BLINK=0`, `MODE_ACTIVE=1`,
  `MODE_ONESHOT=2`, `MODE_CLEAR=3`, `MODE_ACTIVE_ALL=4`,
  `MODE_ONESHOT_ALL=5`, `MODE_CLEAR_ALL=6`.
- Onyx SDK `EpdController`: `EPDMode` = FULL(0), AUTO(1), TEXT(2),
  AUTO_PART(3), AUTO_BLACK_WHITE(4), AUTO_A2(5); `UpdateMode` = None(0),
  DW(1), GU(2), GU_FAST(3), GC(4), ANIMATION(5), ANIMATION_QUALITY(6),
  GC4(7).
- Device detection recognizes TB-176FL via `MODEL=="tb-176fl"` and
  `DEVICE=="tb-176fl"` (`DEVICE_TEXET176FL = 6`); teXet waveforms mapped to
  `EINK_TEXET1761/1762` etc.

No `res/raw` or asset blob matching the `fread-ink/inkwave` wave-table container
format (`research/references/WAVETABLE-FORMAT.md`) was found in the APK
(`assets/` holds only patterns/help/images; `res/` only icons). So the APK
contributed **mode-name vocabulary only**, not a LUT blob.

## 3. Frontlight

`/sys/class/leds/lcd-backlight/brightness` (given in established context); not
an ioctl. Out of scope for this ABI doc beyond mention.

## Unknowns

- Exact mapping from Android `View.requestEpdMode(int)` call sites in
  `elf_10`/`elf_15` to which `0x7000..0x7003` value and to which kernel mode
  0..12. Not decoded (no ARM32 disassembler on hand).
- Exact HAL-helper-to-raw-command mapping in `elf_124..126`.
- Semantic names for kernel modes 0..12 (`INFERRED` only; see mode table).

---

## Addendum 2026-11-12 (`E-328`) — the `WAVE_*` vocabulary, and the framework's side of it

Two things that were recorded here are now confirmed from **two more** sources,
and one is new.

**The `WAVE_*` constants are the SDK's own vocabulary, and the SDK resolves the
framework's side by name.** `com.onyx.android.sdk.device.RK2906Factory`
— the vendor's controller for **our** SoC — reads the framework's EPD surface
by reflection:

```java
sViewNull = ReflectUtil.getStaticIntFieldSafely(View.class, "EPD_NULL");
sViewFull = ReflectUtil.getStaticIntFieldSafely(View.class, "EPD_FULL");
sViewA2   = ReflectUtil.getStaticIntFieldSafely(View.class, "EPD_A2");
sViewAuto = ReflectUtil.getStaticIntFieldSafely(View.class, "EPD_AUTO");
sViewPart = ReflectUtil.getStaticIntFieldSafely(View.class, "EPD_PART");
```

and the factory framework's own `android.view.View` carries those five fields
with the values **`EPD_NULL = −1`, `EPD_AUTO = 0`, `EPD_FULL = 1`, `EPD_A2 = 2`,
`EPD_PART = 3`** (plus `EPD_OED_PART = 10`). Five names, two independent
sources, agreeing.

**The reader's int is a *mode*, not an ioctl command** — the framework carries
it to SurfaceFlinger as transaction `0x401` with the surface id and the mode,
and Rockchip's EPD HAL (`epd.rk29board.so`, in the factory image) opens
**`/dev/ebc`**.

**New: the region geometry is built in two variants.** The teXet branch builds
`(0, 0, 600, 800)` — this board's panel — and the `NOOK120` branch builds
`(0, 0, 758, 1024)`. The 600 × 800 was already recorded above; the second
geometry is new, and the branch that uses it is **not** this board.

Full record: `research/eink/ALREADER-FACTORY-EPD-CHAIN.md`.
