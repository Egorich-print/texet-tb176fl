# The factory reader's E-Ink chain — and the five numbers that were "blocked"

**Date:** 2026-11-12 · **Evidence ID:** `E-328` · **Nothing was flashed, nothing was
executed, no device was touched.** Every fact below is read out of files that are
already in this repository's factory-image carve, or out of the owner's copy of the
later reader APK.

---

## 1. What was missing, and why it was thought to be missing

`E-216` established that the AlReader APK carries **no ioctl layer**: no `lib/`, no
`.so`, no `ioctl` string, no `/dev/` string. The reader drives the panel through the
**vendor-modified framework**, and the refresh contract crosses the Java API boundary
as an `int` — `View.postInvalidate(98)` in the later APK, `View.requestEpdMode(1)` as
the fallback. `E-216` closed that with:

> **`BLOCKED_HARDWARE`** for the framework-side values (`View.EPD_*`, the
> `EpdController$Wave/Mode/Region` enums, the decomposition of `98`), which live in
> `framework.jar` **on the device**.

That was the reasoning: `framework.jar` is on the device, so its contents need the
device. **It does not.** The factory image this repository already has carries
`/framework/framework.jar` — the **modified framework the reader actually talks to** —
and the six numbers are sitting in it.

## 2. The artefacts, and where they came from

| Artefact | From | Size | SHA-256 |
|---|---|---|---|
| `/framework/framework.jar` | **the factory image** (`system.img`, inode 381) | 2 953 066 B | `4269b0ce9282f32b786caa50fac15e506d47621e5fdf4f355b83cd011b14fde5` |
| `classes.dex` (inside it) | the same jar | 6 957 668 B | `1474f96009e7935d60496ca05615b23cc801d4319a0fa665ff405eedfa7e5d54` |
| `/app/AlReaderTexet_sign_20140218.apk` | **the factory image** — the reader on our board | 4 825 417 B | `c2d7248895e71dff26df92791f57b77f878445c91d3bb9a87769a1ed48813bf8` |
| `/app/EbookReader_bk6024fl_TEXET-new_0226.apk` | **the factory image** — a second reader | 2 274 083 B | `8f2e392d95ba56aa2528470e40d8ec575e7fb578f0dffc71b3784d4e860e00d0` |
| `AlReaderTexet_20140819_1409134290.apk` | the owner's copy of the **later** build (already known as `SRC-APK`) | 4 742 914 B | `0039d18060f56b02cc2bfad9ea9dde5705afbe11120a857a9568edbf3504e5b2` |

**Two reader APKs ship in the factory image**, and **neither has native libraries**
(544 and 179 zip entries, zero `.so`) — which confirms `E-216`'s negative on the later
APK for the one that matters more.

`E-216` analysed the **later** APK (2014-08-19) because it was the one on disk. The
**factory** APK (2014-02-18) is the build that actually shipped on this board, and it
was never analysed.

## 3. The six numbers (`VERIFIED`)

Read out of the factory framework's own dex with `baksmali` (through `apktool`):

| Field (`android.view.View`) | Value |
|---|---|
| `EPD_NULL` | **−1** |
| `EPD_AUTO` | **0** |
| `EPD_FULL` | **1** |
| `EPD_A2` | **2** |
| `EPD_PART` | **3** |
| `EPD_OED_PART` | **10** (`0xa`) |

Two more names come with them: `Settings.System.EPD_FULL_TIMEOUT = "epd_full_timeout"`
and `Context.EPD_SERVICE = "epd"`.

**The framework's own code confirms the reading independently** (`CORROBORATED`),
because it branches on exactly these numbers:

```java
// android.view.View.requestEpdMode(int mode)   — the factory framework
mIsInA2 = (mode == 2);                       // 2 == EPD_A2
if (mode == 0 || mode == 3 || mode == 10)    // AUTO, PART, OED_PART
    mDefaultMode = mode;
```

⇒ `mode == 2` being the A2 case and `0 / 3 / 10` being the "default mode" set is
exactly what the field values say. The numbers are not inferred from the names; the
**code uses them**.

### The same five names, from the other side

The Onyx EPD SDK — whose **Java source** the later APK ships as the RAR
`com/onyx/android.rar` — resolves that surface by reflection:

```java
// com.onyx.android.sdk.device.RK2906Factory$RK2906Controller  (the vendor's own
// controller for OUR SoC — Build.HARDWARE.contains("rk29"))
sViewNull = ReflectUtil.getStaticIntFieldSafely(View.class, "EPD_NULL");
sViewFull = ReflectUtil.getStaticIntFieldSafely(View.class, "EPD_FULL");
sViewA2   = ReflectUtil.getStaticIntFieldSafely(View.class, "EPD_A2");
sViewAuto = ReflectUtil.getStaticIntFieldSafely(View.class, "EPD_AUTO");
sViewPart = ReflectUtil.getStaticIntFieldSafely(View.class, "EPD_PART");
```

**Five names, two independent sources** — the SDK's list and the framework's fields —
and they agree. `E-216` read the SDK half and marked the framework half
`BLOCKED_HARDWARE`; the framework half was in this repository all along.

## 4. What the framework does with the number (`VERIFIED`)

```java
// android.view.ViewRoot.requestEpdMode(View child, int mode) — the factory framework
switch (mode) {
  case 1:  mRequestEpdFull = true;        break;   // EPD_FULL  → a FULL refresh
  case 2:  mA2Views.add(child);           break;   // EPD_A2    → an A2 region
  case 0:  case 3:  case 11:  mDefaultMode = mode; break;
  default:  mA2Views.remove(child);
}
```

and then:

```java
// android.view.ViewRoot.applyEpdMode(boolean, int defaultMode, ArrayList)
IBinder sf = ServiceManager.getService("SurfaceFlinger");
sf.transact(0x3fd, ...);   // prepare: surface id
sf.transact(0x401, ...);   // set the mode: surface id + defaultMode
```

⇒ **The Java int is a *mode*, not an ioctl command** (`E-216`'s narrowing, now
confirmed from the framework side): the framework carries it to SurfaceFlinger as a
**transaction**, and the native side turns it into the EBC command.

## 5. What the factory reader asks for (`VERIFIED`)

The factory reader (the one on our board) resolves its own device, and on **our**
model it takes the vendor's EPD path:

```java
// com.neverland.alr.AlApp
DEVICE_TEXET176 = 6;      // and MODEL == "tb-176fl" && DEVICE == "tb-176fl" → device = 6
DEVICE_TOLINO    = 5;      // the branch that uses postInvalidate(34) is NOT ours
```

**How the flag reaches the number** (`VERIFIED`): the vendor's detection sets a
boolean per profile, and each one assigns its own number:

| flag | number | constant |
|---|---|---|
| `EINK_SONY` | 1 | `DEVICE_SONY_PRST1` |
| `EINK_ONYXRU` | 3 | `DEVICE_ONYXRU` |
| `EINK_TEXET138` | 4 | `DEVICE_TEXET138` |
| `EINK_TOLINO` | 5 | `DEVICE_TOLINO` |
| **`EINK_TEXET176`** | **6** | `DEVICE_TEXET176` |
| `EINK_ONYXOTHER` | 7 | `DEVICE_ONYXOTHER` |

⇒ **our board is `EINK_TEXET176` ⇒ `device = 6`** (`DEVICE_TEXET176`).

**A refinement of `E-216`, not a refutation.** `E-216` rejected "an `EINK_TEXET176`
device profile" on the grounds that `EINK_TEXET138`/`EINK_TEXET1761`/`EINK_TEXET1762`/
`EINK_NOOK`/`EINK_SONY` are **debug-info local-variable names**, not string constants
used by code. That stands for the **strings** — and it is worth keeping, because the
*names* are not the contract. But the **booleans** are real: the factory APK's
`AlApp` carries `EINK_TEXET176` as an actual flag (the local's own debug name is
`"EINK_TEXET176"`), and it is that flag that selects `device = 6`. So the profile
exists in the code as a *branch*, not as a *named constant*.

```java
// com.neverland.alr.AlView.setRecalc(int, int)
if (AlApp.isDevice0() == 6 /*TEXET176*/ || AlApp.isDevice0() == 4 /*TEXET138*/) {
    Method m = View.class.getMethod("requestEpdMode", int.class);
    m.invoke(this, Integer.valueOf(1));       // ← 1
}
```

**⇒ The factory reader on this board asks for mode 1 — which is `EPD_FULL`.** With the
framework's numbers now known, that is not a guess: `EPD_FULL = 1`, and the framework
turns `1` into `mRequestEpdFull = true`.

**The other branch is not ours.** `AlView.invalidate()` reflectively calls
`postInvalidate(34)` under `isDevice0() == 5` — **`DEVICE_TOLINO`**. On our model that
branch is not taken. (The *later* APK calls `postInvalidate(98)` instead; and the
factory framework has **no** `postInvalidate(int)` method at all — only
`postInvalidate()`, `postInvalidate(IIII)` and the two `postInvalidateDelayed` overloads
— so on this board the vendor's own reader would fall through to `super.invalidate()`
if it ever took that branch. It does not.)

## 6. Where the chain ends: `/dev/ebc` (`VERIFIED`)

The native half is in the factory image as well. Rockchip's EPD HAL for this board —
`epd.rk29board.so`, strings `"Rockchip EPD HAL Stub"` and `"EpdHalStub"` — carries:

```
/dev/graphics/fb0
Successfully opened %s, read/write
EPD is not busy  ·  EPD is still busy painting
Display repainted successfully  ·  Display reset successfully
```

**`/dev/ebc`** is the character device this project already recovered from the factory
kernel — `E-043`: `/dev/ebc` with the ioctls `0x7000–0x7003`, thirteen refresh modes
(0–12), and the waveform container. So the vendor's own reader ends at **the very
device our kernel drives**, and the chain is now closed end to end:

```
AlReader (factory APK, device 6)
  → View.requestEpdMode(1)          = EPD_FULL
  → ViewRoot.requestEpdMode          → mRequestEpdFull = true
  → ViewRoot.applyEpdMode            → SurfaceFlinger transact 0x401 (surface, mode)
  → epd.rk29board.so                 → open("/dev/ebc")
  → the EBC ioctls this project recovered (E-043)
```

### 6.1 Correction 2026-11-12 (`E-329`) — which library opens which device

The string list above was read out of a **131 072-byte carve window**, and such a
window carries the strings of its **neighbours**. Read out of the **real files**
(`/lib` inside the factory image), the owners are:

| string | really in |
|---|---|
| `/dev/ebc`, `ebc_fd`, `GET_EBC_BUFFER`, `SET_EBC_SEND_BUFFER`, `newA2Region`, `fb_setA2Region` | **`hw/gralloc.rk29board.so`** |
| `FullScreenSubDityFlag` | **`hw/copybit.rk29board.so`** |
| `EpdHalStub`, `Rockchip EPD HAL Stub`, `/dev/graphics/fb0` | **`hw/epd.rk29board.so`** |

So the sentence *"the EPD HAL opens `/dev/ebc`"* is **wrong as written**: the EPD
**HWC stub** opens **`/dev/graphics/fb0`** and drives it with the fb driver's own
commands (`0x6004` repaint, `0x6005` reset, `0x6006` status), while **`/dev/ebc`**
is opened by **gralloc**, which is the layer that owns the 56-byte EBC descriptor
and the mode field in it. The chain still ends at the device our kernel drives —
but it ends there through **gralloc**, not through the HAL stub.

`tools/kernel-recover/extract-system-libs.py` prints this attribution directly.
The full native chain, with addresses, is in
`research/eink/EPD-USERSPACE-MODE-CHAIN.md`.

**And the mode numbers line up**: the framework's `EPD_FULL = 1` is the *Java*
vocabulary; the kernel's thirteen modes (`EPD_AUTO = 0 … EPD_A2 = 12`) are the *driver*
vocabulary, and the framework's own `mDefaultMode` carries a mode id from the driver's
set — the two layers meet at the SurfaceFlinger transaction.

## 7. The region geometry, re-derived (`VERIFIED`)

`com.neverland.util.N2EpdController` builds the region parameters, and the smali shows
**two** geometries, chosen by the device model:

| Branch | `RegionParams` | Panel |
|---|---|---|
| the teXet branch | `(0, 0, 0x258, 0x320)` | **600 × 800** — this board |
| the `NOOK120` branch | `(0, 0, 0x2f6, 0x400)` | 758 × 1024 |

The 600 × 800 confirms `E-216`'s reading ("the app hard-codes the panel geometry
`(0, 0, 600, 800)`") from a **second, independent path** — this time read out of the
factory APK's own smali rather than the later build's. The second geometry is new: the
later build carries a NOOK-120 branch too, and it is **not** this board's panel.

## 8. What this closes, and what it does not

**Closed** (`E-216`'s `BLOCKED_HARDWARE` on the framework-side values): the six
`View.EPD_*` numbers, the meaning of the reader's int, and the fact that the chain ends
at `/dev/ebc`.

**Still open, and honestly so:**

* the **decomposition of `98`** (the later APK's `postInvalidate(98)`) — that APK is a
  *different build* than the one on our board, its framework is not in this repository,
  and 98 is **not** in the factory framework's EPD vocabulary (−1 … 10). It is a
  *later* framework's contract, not ours;
* the **native** half between the SurfaceFlinger transaction `0x401` and the ioctl —
  the HAL is a *stub* ("Rockchip EPD HAL Stub"), and the translation of the mode id
  into the driver's mode id happens in `libsurfaceflinger.so`, which this repository
  has as a carved binary but has not disassembled;
* the **absolute** panel behaviour (residue, refresh duration) — still the glass's own
  property, still `BLOCKED_HARDWARE` for the same reason as ever: it needs the device.

## 9. How to reproduce it

```bash
# 1. the modified framework, out of the factory image
python3 tools/kernel-recover/ext3.py \
    research/factory-firmware/extracted/carved/system.img \
    cat /framework/framework.jar > /tmp/framework.jar

# 2. the six numbers, read with a standard disassembler
apktool d -f -r -o /tmp/fw-smali /tmp/framework.jar
grep -n "EPD_" /tmp/fw-smali/smali/android/view/View.smali

# 3. the reader that ships on the board
python3 tools/kernel-recover/ext3.py \
    research/factory-firmware/extracted/carved/system.img \
    cat /app/AlReaderTexet_sign_20140218.apk > /tmp/alr.apk
apktool d -f -r -o /tmp/alr-smali /tmp/alr.apk
grep -rn "requestEpdMode\|postInvalidate" /tmp/alr-smali/smali/com/neverland/alr/AlView.smali
```

**A note on method.** A hand-written DEX reader was written for this and **abandoned**:
the pairing of a class's static fields to its `static_values` array is not derivable
from the file alone (142 static fields, 137 values, and the five that have no
initializer are not marked as such), and a parser that gets that pairing wrong produces
numbers that look plausible. `baksmali` — a mature implementation — reads them
correctly, and the values it prints were **cross-checked against the framework's own
use** of them (`mode == 2` ⇒ A2, `0 / 3 / 10` ⇒ default mode). Two independent
readings agreeing is the standard this project's facts are held to; a parser that agrees
with nothing else is not.

---

## Related

* `research/eink/ALREADER-EIOCTL.md` — the ioctl-layer negative (`E-216`); amended
  2026-11-12 with this note.
* `research/eink/EPD-ABI-FROM-ARTIFACTS.md` — the APK's own `WAVE_*` / `MODE_*`
  constants and the region geometry; amended 2026-11-12 with this note.
* `research/eink/EPD-ABI-AND-MODES.md` — the thirteen driver modes.
* `research/EVIDENCE-INDEX.md` — `E-216`, `E-043`, `E-328`.
