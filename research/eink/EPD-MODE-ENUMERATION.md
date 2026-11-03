# EPD mode enumeration — teXet TB-176FL

Companion ABI: `research/eink/EPD-ABI-FROM-ARTIFACTS.md`.  
Confidence: `VERIFIED` = decoded constant / kernel code; `INFERRED` =
plausible, labelled.

## A. Kernel driver modes (authoritative, static count: 13, ids 0..12)

Source: factory kernel symbol `ebc_register_update` (`0xC05A2130`),
documented in `research/eink/EPD-ABI-AND-MODES.md` §4. Mode id is `[mode_tbl+0xC]`,
validated as `0..12`; `r3` passed to the panel op is the mode id itself.
Two op-path bitmasks: `1<<m & 0x522` selects op[0x10] (1,5,8,10); `1<<m & 0x1A01`
selects op[0x14] (0,9,11,12); `1<<m & 0xCC` selects op[0x10] with different
args (2,3,6,7). Modes 4 and (holes) skip the first op call.

| id | (r1,r2) into final blx | op path | semantic name | source/confidence |
|---:|---|---|---|---|
| 0 | (5,0) | op[0x14] | (unnamed) | VERIFIED dispatch; name UNKNOWN |
| 1 | (2,0) | op[0x10] mask 0x522 | (unnamed) | VERIFIED dispatch; name UNKNOWN |
| 2 | (6,0) | op[0x10] mask 0xCC | (unnamed) | VERIFIED dispatch; name UNKNOWN |
| 3 | (2,0) | op[0x10] mask 0xCC | (unnamed) | VERIFIED dispatch; name UNKNOWN |
| 4 | (2,0) | none | (unnamed) | VERIFIED dispatch; name UNKNOWN |
| 5 | (1,0) | op[0x10] mask 0x522 | (unnamed) | VERIFIED dispatch; name UNKNOWN |
| 6 | (4,0) | op[0x10] mask 0xCC | (unnamed) | VERIFIED dispatch; name UNKNOWN |
| 7 | (2,0) | op[0x10] mask 0xCC | (unnamed) | VERIFIED dispatch; name UNKNOWN |
| 8 | (2,0) | op[0x10] mask 0x522 | (unnamed) | VERIFIED dispatch; name UNKNOWN |
| 9 | (2,0) | op[0x14] | (unnamed) | VERIFIED dispatch; name UNKNOWN |
| 10 | (3,0) | op[0x10] mask 0x522 | (unnamed) | VERIFIED dispatch; name UNKNOWN |
| 11 | (2,0) | op[0x14] | (unnamed) | VERIFIED dispatch; name UNKNOWN |
| 12 | (6,0) | op[0x14] | (unnamed) | VERIFIED dispatch; name UNKNOWN |

Additional constraint: `epd_lut_data_get` special-cases modes 1–6 for waveform
selection and defaults for the rest; `INFERRED` that modes 1–6 are the primary
greyscale refresh modes. No timing values in ms were recovered for any mode.

Range corroboration: onyx-rc2-ebc uses modes 0–12 with a hole at 7; RK29xx
uses all 13. This is `INFERRED` semantic alignment, not name alignment.

## B. N2EpdController constants (AlReader teXet build, from APK, dex)

File/source: `com.neverland.util.N2EpdController` (jadx-decompiled).
These are names for `android.hardware.EpdController.setRegion(...)` mode argument.

| id | constant |
|---:|---|
| 0 | `MODE_BLINK` |
| 1 | `MODE_ACTIVE` |
| 2 | `MODE_ONESHOT` |
| 3 | `MODE_CLEAR` |
| 4 | `MODE_ACTIVE_ALL` |
| 5 | `MODE_ONESHOT_ALL` |
| 6 | `MODE_CLEAR_ALL` |

Wave arg: `WAVE_GC=0`, `WAVE_GU=1`, `WAVE_DU=2`, `WAVE_A2=3`,
`WAVE_GL16=4`, `WAVE_AUTO=5`. (These feed `EpdController$Wave`, NOT the
kernel 0..12 table above; bridge between them is `UNKNOWN`.)

Region arg: `REGION_APP_1=0..REGION_APP_4=3`.

## C. Onyx Android SDK EpdController enums (APK)

Source: `com.onyx.android.sdk.device.EpdController`.

`EPDMode`: FULL=0, AUTO=1, TEXT=2, AUTO_PART=3, AUTO_BLACK_WHITE=4,
AUTO_A2=5.  
`UpdateMode`: None=0, DW=1, GU=2, GU_FAST=3, GC=4, ANIMATION=5,
ANIMATION_QUALITY=6, GC4=7.  
`UpdatePolicy`: Automatic=0, GUIntervally=1.  
`UpdateScheme`: None=0, SNAPSHOT=1, QUEUE=2, QUEUE_AND_MERGE=3.

## D. Mapping between layers — status

No direct evidence maps Android `View.requestEpdMode(int)` / Onyx EPDMode ids
onto kernel modes 0..12, and none maps the kernel (r1,r2) tuples onto GC/GU/DU/A2
waveform categories. The only numerical overlap is a common mode count
(≈13 levels), which is `INFERRED` alignment, not proof.
