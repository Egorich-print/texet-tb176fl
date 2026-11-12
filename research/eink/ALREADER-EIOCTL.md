# The AlReader E-Ink interface: the ioctl layer, or the lack of one

**Date:** 2026-11-09 · **Source:** `SRC-APK`
(`AlReaderTexet_20140819_1409134290.apk`, SHA-256
`0039d18060f56b02cc2bfad9ea9dde5705afbe11120a857a9568edbf3504e5b2`) ·
**Method:** static analysis only. Nothing was executed, and the physical
device was not touched.

**Where the artefact is.** The APK is **not** in the repository and is **not**
referenced by `research/eink/artifacts/README.md` (that file documents only the
two waveform containers). On the owner's machine it sits at:

```
/Users/egorich/Downloads/Telegram Desktop/AlReaderTexet_20140819_1409134290.apk
```

Hash and size verified identical to `SRC-APK`: 4 742 914 bytes,
`sha256 0039d180…04e5b2`.

---

## 1. Bottom line

**The APK does not carry a readable ioctl layer, and it cannot.** `VERIFIED`.

Exhaustively:

| Check | Result |
|---|---|
| APK zip entries under `lib/` or ending `.so` | **none** (619 entries total) |
| `ioctl` anywhere in `classes.dex` | **0 hits** |
| `/dev/…` string anywhere in `classes.dex` | **0 hits** |
| `0x7000`–`0x7003` literals in the E-Ink classes (`N2EpdController`, `com/fndroid/`, `com/onyx/android/sdk/device/`, `AlApp`) | **0 hits** (all 88 `0x700x` hits in the DEX are CP949/CP950 charset tables and font-style bitmasks) |
| `_IOW`/`_IOR`/`_IOC` encodings | **none** — consistent with the kernel, which uses raw command words |

So the premise of this pass — that the vendor reader drives the panel through
an ioctl interface *of its own* that the APK would document — is **REJECTED**
as applied to the ioctl layer itself. The APK documents the **Java-level
contract above** that ioctl, and that is what this note recovers.

The reason is structural, and it is worth stating plainly: the reader app is
an ordinary Android app. It talks to a **vendor-modified `framework.jar`**
through reflection; the framework talks to the kernel. The ioctl numbers live
in the framework and in `libui.so` — neither of which is in the RKFW package
(this is the same blocker the earlier passes recorded, now confirmed from the
app side).

## 2. What the APK *does* carry: the Onyx SDK **source drop**

`VERIFIED`. The APK ships a RAR archive at the odd path `com/onyx/android.rar`
(ZIP header offset `0x16fde9`, 61 652 bytes, CRC-32 `0x030cf2fe`, extracted
SHA-256 `1d22487bd5b17974ead4133c2ba50c4cbfe9905a6d1c0bd21ea6916a42b39201`).
It contains **60 entries of original Onyx SDK Java source**, including the
whole `android/sdk/device/` package:

```
android/sdk/device/RK2906Factory.java     ← our SoC
android/sdk/device/F430Factory.java
android/sdk/device/IMX6Factory.java
android/sdk/device/IMX508Factory.java
android/sdk/device/IDeviceFactory.java
android/sdk/device/DeviceInfo.java
android/sdk/device/EpdController.java
android/sdk/device/FrontLightController.java
android/sdk/device/Platforms.java
android/jni/NativeFileUtil.java
```

This is **better evidence than the DEX**: it is the vendor's original source,
not a decompilation. All source citations below are from this archive
(`RK2906Factory.java` sha-256 `d7286f45…25a48`,
`IDeviceFactory.java` sha-256 `cddb020e…5bb6`,
`F430Factory.java` sha-256 `6a007b16…4c6`). The other four RARs in the APK
(`fi/harism/curl/curl*.rar`) are unrelated page-curl sources; `assets/` holds
only patterns, help and images — **no LUT blob** (`VERIFIED`, confirming
`EPD-ABI-FROM-ARTIFACTS.md` §2).

## 3. Which vendor path the TB-176FL actually takes

`VERIFIED`. `DeviceInfo` registers the factories in a fixed order and takes the
first that reports itself present (`DeviceInfo.java:65-70`, selection loop at
`:112-117`):

| Factory | `isPresent()` test | On TB-176FL? |
|---|---|---|
| `RK2818Factory` | `MANUFACTURER=="unknown" && MODEL=="ebook" && DEVICE=="ebook"` | no |
| **`RK2906Factory`** | **`Build.HARDWARE.contains("rk29")`** (`:558`) | **yes — RK2906** |
| `RK3026Factory` | `Build.HARDWARE=="rk30board"` | no |
| `IMX508Factory` | `MANUFACTURER=="unknown" && MODEL=="imx50_rdp" && DEVICE=="imx50_rdp"` | no |
| `F430Factory` | `Build.HARDWARE=="SP6820A"` (`:244`) | no |
| `IMX6Factory` | `Build.HARDWARE.contains("freescale")` | no |

The app's own device detection agrees: `AlApp.java:158` matches
`MODEL=="tb-176fl" && DEVICE=="tb-176fl"` → `EINK_TEXET1761` → `device = 7`
(`AlApp.java:178`), and `AlApp.isDevice0()` returns that `device`
(`AlApp.java:215`).

**So the SDK controller for this board is `RK2906Controller`** — and that class
is a *thin* wrapper. It overrides only four E-Ink methods — `getEpdMode`,
`setEpdMode(View, EPDMode)`, `invalidate(View, UpdateMode)` and
`postInvalidate(View, UpdateMode)` (`RK2906Factory.java:380-424`) — of which
the first two are:

```java
public EpdController.EPDMode getEpdMode() { return mCurrentMode; }

public boolean setEpdMode(View view, EPDMode mode) {
    int m = this.convertFromEpdMode(mode);
    if (ReflectUtil.invokeMethodSafely(sMethodViewRequestEpdMode,
            view, Integer.valueOf(m)) != null) { mCurrentMode = mode; return true; }
    return false;
}
```

and it does **not** override `refreshScreen`, `refreshScreenRegion`, `moveTo`,
`lineTo`, `setVCom`, `updateWaveform` or `getVCom` — those are the
`IDeviceFactory.DefaultController` **no-ops** (`IDeviceFactory.java:386-402`
and `:468-478`). `VERIFIED` (method list of `RK2906Factory.java` vs
`IDeviceFactory.java`).

> **Consequence.** The Onyx SDK's *region-carrying* E-Ink API — the one that
> would have told us how the vendor expresses a partial-update rectangle — is
> **inert on this board**. The shipping reader can only ask the framework for a
> whole-screen mode and then invalidate. Whatever region semantics the vendor
> wanted are therefore in the framework, not in the SDK. `VERIFIED`.

## 4. Contract A — the vendor-modified `android.view.View` (the live path)

`VERIFIED` from `classes.dex` (smali `com/neverland/alr/AlView.smali`).

The app resolves two **vendor extensions of `android.view.View`** by reflection
and calls them with **raw integer literals**:

| Java method (on `android.view.View`) | Descriptor | Value the app passes | Where |
|---|---|---|---|
| `postInvalidate` | `(I)V` | **`98`** (`0x62`) | `AlView.java:267, 287`; smali `AlView.smali:6971` `const/16 v3, 0x62` |
| `requestEpdMode` | `(I)V` | **`1`** | `AlView.java:274, 298` |

The selection logic (`AlView.java:260-311`, the `isDevice0() == 7` branch —
i.e. exactly the TB-176FL):

```java
if (AlApp.isDevice0() == 7 || AlApp.isDevice0() == 10) {
    this.eINKCounter++;
    if (AlApp.SCREEN_MODE == 0 && this.eINKCounter > PrefManager.getEINKMax()) {
        this.eINKCounter = 0;
        this.invalidateMethod0 = View.class.getMethod("postInvalidate", Integer.TYPE);
        if (this.invalidateMethod0 == null)
            this.invalidateMethod1 = View.class.getMethod("requestEpdMode", Integer.TYPE);
        if (this.invalidateMethod0 != null)  this.invalidateMethod0.invoke(this, 98);
        else if (this.invalidateMethod1 != null) this.invalidateMethod1.invoke(this, 1);
        else invalidate();
    } else invalidate();
}
```

So: **prefer `View.postInvalidate(98)`; fall back to `View.requestEpdMode(1)`.**
`postInvalidate(int)` does not exist in stock Android — it is a vendor
addition to the framework's `View`. `VERIFIED`.

The refresh is **not** every frame: it fires once every
`PrefManager.getEINKMax()` draws (`PrefManager.java:594` → the
`keymain_eink_quality` preference), and only while `AlApp.SCREEN_MODE == 0`.
`VERIFIED`.

**The critical caveat.** `98` and `1` are **not** among the kernel's raw EBC
commands (`0x7000`–`0x7003`), and `98` is not among the kernel's 13 mode ids
(0–12). Therefore the int that crosses the *Java* API boundary is **not** the
raw ioctl command; the framework translates it. This **narrows** the
`INFERRED` statement in `EPD-ABI-FROM-ARTIFACTS.md` §1 ("`requestEpdMode(int)`
forwards its int argument verbatim as the ioctl command"), which was reasoned
from the **native** symbols `android::DisplayHardware::requestEpdMode(int)` /
`android::FramebufferNativeWindow::requestEpdMode(int)` only. There are two
functions of that name: the **native** one (raw command) and the **Java**
`android.view.View.requestEpdMode(int)` (a mode). The app uses the latter.
`VERIFIED` for the two functions existing separately / the values the app
passes; `INFERRED` for the translation being the framework's job.

How `98` decomposes into waveform/mode bits is **`UNKNOWN`** — it is not
`0x7000`-style, and it is not a bare kernel mode id.

## 5. Contract B — the Onyx SDK's own mode mapping

`VERIFIED` (`RK2906Factory.java`, `createController()` at `:81-92`):

```java
sMethodViewRequestEpdMode = ReflectUtil.getMethodSafely(class_view, "requestEpdMode", int.class);
sViewNull  = ReflectUtil.getStaticIntFieldSafely(class_view, "EPD_NULL");
sViewFull  = ReflectUtil.getStaticIntFieldSafely(class_view, "EPD_FULL");
sViewA2    = ReflectUtil.getStaticIntFieldSafely(class_view, "EPD_A2");
sViewAuto  = ReflectUtil.getStaticIntFieldSafely(class_view, "EPD_AUTO");
sViewPart  = ReflectUtil.getStaticIntFieldSafely(class_view, "EPD_PART");
```

The five `EPD_*` constants are **static fields of the framework's
`android.view.View`** — their numeric values are framework-side and remain
`UNKNOWN`. The app-side mapping (`RK2906Factory.java`, `convertFromEpdMode` /
`convertFromUpdateMode`) is fully readable:

| SDK `EPDMode` | → framework int | | SDK `UpdateMode` | → framework int |
|---|---|---|---|---|
| `FULL` | `EPD_FULL` | | `GU` | `EPD_PART` |
| `AUTO` | `EPD_AUTO` | | `GU_FAST` | `EPD_PART` |
| `TEXT` | `EPD_PART` | | `GC` | `EPD_FULL` |
| `AUTO_PART` | `EPD_PART` | | `DW` | `EPD_A2` |
| `AUTO_BLACK_WHITE` | `EPD_A2` | | | |
| `AUTO_A2` | `EPD_A2` | | | |

`VERIFIED`. Note the shape of it: the **SDK's** `EPDMode` vocabulary
(full/auto/text/auto-part/black-white/auto-A2) collapses onto the
**framework's** five (`FULL`, `PART`, `A2`, `AUTO`, `NULL`) — and the framework's
five are the same five names the earlier pass saw in the DEX string table
(`EPD_NULL`, `EPD_FULL`, `EPD_A2`, `EPD_AUTO`, `EPD_PART`).

**But the reader does not drive this path on the TB-176FL.** Both of the
app's `EpdController` call sites sit inside
`if (AlApp.isDevice0() == 3 || AlApp.isDevice0() == 8)` — the *generic* E-Ink
branch, not the teXet branch: `AlView.java:331-334`
(`EpdController.invalidate(this, UpdateMode.GC)`) and
`AlReader3Activity.java:421-425`
(`EpdController.refreshScreen(vis_text, UpdateMode.GC)`). `VERIFIED`. On
RK2906 the SDK controller *is* instantiated (`DeviceInfo` picks `RK2906Factory`
by `Build.HARDWARE`) and its static initialiser resolves
`View.requestEpdMode(int)` plus the five `View.EPD_*` ints — so the factory
framework is **expected to expose exactly that surface** — but the reader
never calls it here, and `refreshScreen`/`refreshScreenRegion` would be no-ops
even if it did (§3). `INFERRED` (the framework surface), `VERIFIED` (the
gating).

**One cross-check worth keeping.** The reader's fallback (§4) calls the *same*
method the SDK uses — `android.view.View.requestEpdMode(int)` — but with a
literal instead of a named constant. If the reader's literal `1` means "a full
update", then the framework's `EPD_FULL` is very likely also `1`, i.e. the
familiar ordering `EPD_NULL=0, EPD_FULL=1, …`. `INFERRED` — the framework's
actual values remain `UNKNOWN`.

## 6. Contract C — `android.hardware.EpdController.setRegion(…)`

`VERIFIED`, and it is the **only** place in the APK where an E-Ink *argument
structure* is spelled out. `com/neverland/util/N2EpdController.java:48-65`:

```java
cls3 = Class.forName("android.hardware.EpdController");
cls  = Class.forName("android.hardware.EpdController$Wave");
cls4 = Class.forName("android.hardware.EpdController$Mode");
cls5 = Class.forName("android.hardware.EpdController$Region");
cls2 = Class.forName("android.hardware.EpdController$RegionParams");
RegionParamsConstructor = cls2.getConstructor(Integer.TYPE, Integer.TYPE,
                                               Integer.TYPE, Integer.TYPE, cls);
mtSetRegion = cls3.getMethod("setRegion", String.class, cls5, cls2, cls4);
```

So the framework entry point is

```
EpdController.setRegion(String dir, Region region, RegionParams params, Mode mode)
```

and the **argument struct** is

```
RegionParams = { int a; int b; int c; int d; Wave wave; }     ← 4 ints + 1 enum
```

(`smali com/neverland/util/N2EpdController.smali:182-232` shows the
`Integer.TYPE ×4` + `Wave` `Class[]` and the 4-element `getMethod` parameter
array: `String, Region, RegionParams, Mode`.) `VERIFIED`.

The app's own enum vocabularies (ordinal-indexed into the framework's enums,
`N2EpdController.java:19-29`):

| axis | values |
|---|---|
| `Wave` | `WAVE_GC=0`, `WAVE_GU=1`, `WAVE_DU=2`, `WAVE_A2=3`, `WAVE_GL16=4`, `WAVE_AUTO=5` |
| `Mode` | `MODE_BLINK=0`, `MODE_ACTIVE=1`, `MODE_ONESHOT=2`, `MODE_CLEAR=3`, `MODE_ACTIVE_ALL=4`, `MODE_ONESHOT_ALL=5`, `MODE_CLEAR_ALL=6` |
| `Region` | `REGION_APP_1=0` … `REGION_APP_4=3` |

The app calls it as (`N2EpdController.java:86-92`):

```java
objArr = new Object[]{0, 0, CustomAnimate.ANIMATE_SPEED2, 800, enumsWave[wave]};
regionParams = constructor.newInstance(objArr);
mtSetRegion.invoke(mEpdController, AlApp.myDIR, enumsRegion[region], regionParams, enumsMode[mode]);
```

with `AlApp.myDIR = "AlReader"` (`AlApp.java:95`) and
`CustomAnimate.ANIMATE_SPEED2 = 600` (`CustomAnimate.java:24`). So the region
parameters on the teXet branch are the literal triple **`(0, 0, 600, 800)`** —
i.e. **the vendor reader hard-codes the TB-176FL's own 800×600 panel
geometry** into its E-Ink region parameters. `VERIFIED` for the literals;
`INFERRED` for the reading of the third field as the height (the Nook branch
uses `758, 1024`, so the field order is height-then-width).

**But this path is switched OFF on this board.** It is reached only under
`if (AlApp.isDevice0() == 2)` (`AlView.java:489-498`, `BaseGridView.java:106`,
`BaseListView.java:86`), and the TB-176FL's `device` is **7**
(`AlApp.java:178`). `VERIFIED`.

## 7. Contract D — the private native library (a different SoC)

`VERIFIED`. `com/fndroid/epdControlApi.java` is the only JNI surface in the
APK:

```java
public static native int  epdGetwavmode();
public static native void epdRedraw();
private static native void epdScale(int i);
public static native void epdSuspendDraw(byte[] bArr);
public static native void epdfulldraw();
static { System.loadLibrary("epdcontrolapi"); }
```

This **is** a private native E-Ink contract — and it is exactly what the task
expected to find. Two independent reasons it does not help us:

1. **The library is not shipped.** The APK has no `lib/` directory; there is no
   `libepdcontrolapi.so` in the APK, in the factory image
   (`grep` over the whole RKFW package and the 162 MB `.img`: **0 hits**), or
   anywhere on the owner's machine (`mdfind`: 0 hits).
2. **It belongs to another platform.** Its only caller is `F430Factory`, whose
   `isPresent()` requires `Build.HARDWARE == "SP6820A"` — a Rockchip
   SP6820A, not an RK2906. The RK2906 factory never touches it.

`epdSuspendDraw(byte[])` is the interesting one: it is the only entry point
that takes an **opaque byte array**, i.e. a parameter block the native side
parses itself rather than a scalar mode. On the SP6820A it is that board's
own descriptor — *not* necessarily this board's 56-byte EBC descriptor, which
has a different kernel behind it — but it shows the shape of the vendor's
habit: a scalar mode word for "how", and a byte blob for "what". `HYPOTHESIS`
— the library is unavailable, so the layout cannot be checked.

## 8. Front light

`VERIFIED`. The vendor's front-light control is **not** an ioctl in the app
(`APIWrap.java:391-424`):

* `PowerManager.setBacklight(int, Context)` / `PowerManager.setBacklight(int)`
  — vendor additions to `android.os.PowerManager`, resolved by reflection;
* brightness is clamped to **0…255** (`APIWrap.java:395`);
* and the same value is written to `Settings.System` key `"screen_brightness"`
  (`APIWrap.java:423`) — i.e. the app reaches the panel's backlight through
  the **standard sysfs route**, not through `/dev/ebc`.

This matches what the project already had (`/sys/class/leds/lcd-backlight/brightness`)
and confirms the scale is **8-bit**. The Onyx SDK's own front-light
(`RK2906Factory.java:350-372`) also goes through
`Settings.System.SCREEN_BRIGHTNESS`. `VERIFIED`.

## 9. Corrections to earlier notes

Two readings in the earlier AlReader note do not survive this pass. Both are
`REJECTED`; neither changes a hardware fact, but both change what the DEX
evidence means.

1. **There is no `EINK_TEXET176` device profile.** The strings the earlier pass
   listed as "device profile" — `EINK_TEXET138`, `EINK_TEXET1761`,
   `EINK_TEXET1762`, `EINK_NOOK`, `EINK_SONY` — are **DEX *debug-info local
   variable names*** in `AlApp.smali` (`.local v4, "EINK_TEXET138":Z` at
   `AlApp.smali:430`), not string constants used by any code. `EINK_TEXET176`
   (without the suffix) **does not exist anywhere in the APK**. `REJECTED` /
   `VERIFIED`.
2. **The `EINK_WAVEFORM_MODE_*` / `EINK_UPDATE_MODE_*` / `EINK_WAIT_MODE_*`
   vocabulary is not ours.** Those *are* real string constants, but they live
   **only** in `IMX6Factory` and `IMX508Factory` (Freescale platforms) — e.g.
   `IMX6Factory$IMX6Controller.smali:839-919`. `RK2906Factory` contains
   **zero** of them. `REJECTED` / `VERIFIED`.

The teXet-relevant part of the earlier note stands: the Onyx SDK stack, the
`View.requestEpdMode(int)` reflection surface, and the mode tables are all
there. What changed is that the mode vocabulary was read off the wrong
platform's constants.

## 10. Unknowns

| # | Unknown | Why it is unknown |
|---|---|---|
| 1 | The numeric values of `android.view.View.EPD_{NULL,FULL,A2,AUTO,PART}` | They live in the framework's `framework.jar`, which the RKFW package does not ship |
| 2 | How `98` (`0x62`) decomposes into waveform/mode/flags | Same reason; the framework does the translation |
| 3 | The framework's `EpdController$Wave/Mode/Region` enum values | Same reason |
| 4 | The mapping from `EPD_FULL`/`EPD_PART`/`EPD_A2` onto the kernel's 13 modes 0–12 | Needs the framework, or the native `libui.so` |
| 5 | The contents of `libepdcontrolapi.so` and its `epdSuspendDraw(byte[])` descriptor | The library is not in the APK, the image, or on disk |
| 6 | Whether the *factory* reader (`EbookReader_bk6024fl_TEXET-new_0226.apk`, on the device at `/system/app/`) uses the same contract | It is a different application; it was not read in this pass |
| 7 | The `epd.rk29board.so` HAL helper → raw `0x7000`–`0x7003` mapping | Unchanged open item (`EPD-ABI-FROM-ARTIFACTS.md` §1) |

Items 1–4 are `BLOCKED_HARDWARE` (the framework lives on the device, not in
the image). Items 5–7 are `UNKNOWN`.

## 11. What this changes for our panel driver

**It removes one open question and hardens two others.** The APK does not
contain an ioctl layer, so the raw EBC command numbers (`0x7000`–`0x7003`) and
the 56-byte descriptor layout stay exactly where the kernel analysis put them
— `EPD-ABI-AND-MODES.md` §3 — and this pass neither confirms nor disturbs
them. What it adds is the **Java-side vocabulary the vendor reader uses**, and
that vocabulary is a useful cross-check on our own mode design.

The most useful new fact is the **shape of the vendor's own mode surface**.
The Onyx SDK that the vendor ships for this SoC resolves exactly five
framework mode constants on `android.view.View` — `EPD_NULL`, `EPD_FULL`,
`EPD_A2`, `EPD_AUTO`, `EPD_PART` — and collapses its richer vocabulary onto
them (`TEXT`/`AUTO_PART → EPD_PART`, `AUTO_BLACK_WHITE`/`AUTO_A2 → EPD_A2`).
That is *almost* the coarse split our compositor's `RefreshMode`
(`Full`/`Partial`/`FastMono`) plus `Auto` models, with one extra value — an
explicit "no update" mode we do not have. It is independent, vendor-side
corroboration that a panel driver needs **three update kinds and an auto**,
not a ten-mode waveform matrix at the API surface — the five waveform families
(`GC16`, `GL16`, `GLR16`, `GD16`, `GCC16`) live *below* that surface, in the
mode id the framework picks, not in the API the app sees. `INFERRED` (the SDK
is written against that framework, but the reader does not call it on this
board — §5).

The second useful fact is negative and load-bearing: **on RK2906 the vendor's
own region API is inert** (`refreshScreenRegion`/`moveTo`/`lineTo` are no-ops
in `DefaultController`, and `RK2906Controller` does not override them), and
the reader's own teXet branch never asks for a rectangle either. The reader
therefore never expresses a partial-update rectangle itself — it asks for a
mode and invalidates. Our compositor, by contrast, *does* carry explicit
window fields in the submit ioctl (the `+0x20` 1/3-scale flag and the
`+0x24..+0x30` window, `EPD-ABI-AND-MODES.md` §3). That is a **superset** of
what the factory reader needs, so our window fields are not contradicted by
anything in the APK — but it does mean the **A2 fast-mono path must be
exercised by the framework's own region tracking**, and the earlier
`setA2Region(Region const&)` symbol (from `elf_10`/`elf_15`) is the only
remaining evidence that such a region actually reaches the driver.

Finally, the hard numbers worth carrying into the driver work: the vendor
reader's own refresh trigger on this board is **`View.postInvalidate(98)`**,
with **`View.requestEpdMode(1)`** as the fallback. Those are the two integers
the shipping reader passes for *every* E-Ink refresh on the TB-176FL, and
they are the **only** two E-Ink command words anywhere in the APK. If our
driver's mode vocabulary is ever reconciled against the factory's — for
instance to validate the compositor's `Full`/`Partial`/`FastMono` choices
against the real reader — then **`1` and `0x62` are the two ground-truth
values** to match, and they are now recorded in this repository with a
verified byte-level provenance. Note also that `1` is the *same* method the
SDK calls with `EPD_FULL` (§5), so `1` is the best available candidate for
"full update" on this framework — and `0x62` is, by elimination, the
teXet-specific "update this screen now" word that `postInvalidate(int)` takes
instead of a mode.

---

## Addendum 2026-11-12 (`E-328`) — the framework-side values were **not** blocked

This note closed with:

> **`BLOCKED_HARDWARE`** for the framework-side values (`View.EPD_*`, the
> `EpdController$Wave/Mode/Region` enums, the decomposition of `98`), which
> live in `framework.jar` on the device.

**That last clause was wrong in its reasoning, and the values are now read.**
`framework.jar` lives on the device — and it lives **in the factory image this
repository already has**. Read out of `/framework/framework.jar` (the modified
framework, inode 381, SHA-256 `4269b0ce…fde5`):

| `android.view.View` | Value |
|---|---|
| `EPD_NULL` | −1 |
| `EPD_AUTO` | 0 |
| `EPD_FULL` | **1** |
| `EPD_A2` | 2 |
| `EPD_PART` | 3 |
| `EPD_OED_PART` | 10 |

The framework's own code branches on exactly those numbers (`mode == 2` ⇒
`mIsInA2`; `0 / 3 / 10` ⇒ `mDefaultMode`), so the reading is confirmed by use,
not by name.

**And the reader that ships on this board** (the factory APK,
`/app/AlReaderTexet_sign_20140218.apk`, in the factory image — never analysed
before) asks for **mode 1**, i.e. **`EPD_FULL`**, on our model
(`DEVICE_TEXET176 = 6`). The `postInvalidate(34)` path belongs to
`DEVICE_TOLINO = 5` and is **not** ours; the later APK's `postInvalidate(98)`
belongs to a later framework that is not in this repository, and 98 is not in
this framework's EPD vocabulary (−1 … 10).

**The native end of the chain is in the image too**: Rockchip's EPD HAL for this
board (`epd.rk29board.so`) opens **`/dev/ebc`** — the device this project
already recovered (`E-043`).

Full record, with the reproduction commands:
`research/eink/ALREADER-FACTORY-EPD-CHAIN.md`.

**What is still open:** the decomposition of `98` (a later framework's
contract), and the native translation of the mode id between the SurfaceFlinger
transaction `0x401` and the driver's mode id.

**One refinement to `E-216` (2026-11-12).** `E-216` rejected "an `EINK_TEXET176`
device profile" because those names are **debug-info local-variable names**, not
string constants used by code. That stands for the **strings** — but the
**booleans** are real: the factory APK's `AlApp` carries an `EINK_TEXET176`
flag (its local's debug name is `"EINK_TEXET176"`), and that flag is what
selects `device = 6` (`DEVICE_TEXET176`). The profile exists in the code as a
**branch**, not as a named constant.
