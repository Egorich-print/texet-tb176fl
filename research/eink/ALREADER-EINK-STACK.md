# The AlReader E-Ink stack — what the teXet reader APK reveals

**Date:** 2026-11-02 (R1 pass) · **Source:** `SRC-APK`
(`AlReaderTexet_20140819_1409134290.apk`, SHA-256
`0039d18060f56b02cc2bfad9ea9dde5705afbe11120a857a9568edbf3504e5b2`) — DEX
string-table and constant analysis, plus native-symbol scans of the factory
ELFs. Nothing executed.

## 1. The reader drives the panel through the Onyx EPD SDK

`classes.dex` carries the full **`com.onyx.android.sdk.device`** stack
(`EpdController`, `EpdManager`, `EpdController.java`, switch tables for
`EpdController$EPDMode`, `$UpdateMode`, `$UpdatePolicy`, `$UpdateScheme`)
plus reflection shims (`clEpdController`, `clEpdControllerMode`, …,
`getEpdMode`, `setEpdMode`, `requestEpdMode`, `mEpdController`). `VERIFIED`
(DEX string table indices; dump in `/tmp/texet-work/dex_strings.txt`,
regenerable).

The mode vocabulary visible in the DEX strings:

| Axis | Values seen |
|---|---|
| `EPDMode` | `EPD_NULL`, `EPD_A2`, `EPD_AUTO`, `EPD_FULL`, `EPD_PART` |
| `EINK_UPDATE_MODE` | `FULL`, `PARTIAL` |
| `EINK_WAIT_MODE` | `WAIT`, `NOWAIT` |
| `EINK_WAVEFORM_MODE` | `DU`, `GC16` (+ `AUTO_*`, `GC_MASK`, regional masks) |
| device profile | **`EINK_TEXET176`** (alongside `EINK_TEXET138`, `EINK_ONYX*`, `EINK_NOOK`, `EINK_SONY`, `EINK_TOLINO`) |

`EINK_TEXET176` is the strongest single correlation found: the Onyx SDK
ships an explicit **teXet TB-176 profile**. The reader's refresh menu maps
onto `EPD_FULL`/`EPD_PART`/`EPD_A2`/`EPD_AUTO` — the same four-way
full/partial/A2/auto split the kernel dispatcher's mode families suggest.

## 2. The native layer underneath (factory ELFs)

The mangled symbols around `requestEpdMode` in the carved native libraries:

* `android::DisplayHardware::requestEpdMode(int)` (const) — `elf_10`
* `android::FramebufferNativeWindow::requestEpdMode(int)` — `elf_10`,
  second ELF (image offset `0x1987314` region)
* **`android::FramebufferNativeWindow::setA2Region(Region const&)`** —
  NEW: the A2 (fast-mono) mode takes a **region parameter**, matching the
  kernel's 1/3-scale fast-mono window path (`E-043`)
* **`android::FramebufferNativeWindow::setUpdateRegion(Region const&)`** —
  NEW: partial updates carry an explicit region

`VERIFIED` (mangled strings adjacent to the code in `elf_10_full.so` and the
`0x1987314` ELF). These extend the recovered kernel ABI: the userspace
surface is `requestEpdMode(int)` + region setters, which map onto the
submit-ioctl's window fields.

## 3. What could NOT be recovered from the image (and why)

The exact integer values the userspace passes (`EPDMode`→int mapping and the
final ioctl cmd) are **not recoverable from this image**:

* The framework class `android/hardware/EpdController` (the reflection
  target) is **not present** anywhere in the factory update image — the
  system partition's framework is not part of what this RKFW package ships
  (0 hits for the class name across the full package).
* The native ELFs carrying `requestEpdMode` have **deliberately destroyed
  ELF section headers and a truncated `PT_DYNAMIC`** (anti-RE: every
  section-header field overwritten with the same value; the dynamic table
  reduced to one null entry). Program headers survive, so the image loads,
  but dynsym/relr cannot be walked. A full-code capstone sweep found the PLT
  stubs but no `ioctl` syscall pattern in the carved regions.

Closing method (device day): pull `/system/framework/framework.jar` +
`/system/lib/libui.so` etc. from the running device; then the `EPDMode`
enum ordinals and the wrapper's `requestEpdMode` argument are one `baksmali`
away. `BLOCKED_HARDWARE` (image-side).

## 4. Consequences for the project

* The mode-family reading in `EPD-ABI-AND-MODES.md` §4 gains userspace
  corroboration: full / partial / A2(fast) / auto are the four families the
  shipping reader actually selects between.
* The 13 kernel modes now have a *likely* coarse mapping — but ordinals
  remain unproven, so `UNKNOWN` stands for per-id semantics.
* The region setters (`setA2Region`, `setUpdateRegion`) should be exposed by
  our compositor backend the same way — they already are, functionally
  (window fields in the submit ioctl).

---

## Addendum (2026-11-03): the `epd.rk29board.so` helper

An artefact pass over the carved binaries found a board-specific native
helper that the earlier pass had not connected to the EBC device:

* `elf_124` / `elf_125` / `elf_126` — **`epd.rk29board.so`**, the
  Rockchip board helper for this platform.
* It exposes **`GET_EBC_BUFFER`** and **`SET_EBC_SEND_BUFFER`** and talks to
  **`/dev/ebc`** together with **`/dev/graphics/fb0`** — i.e. the userspace
  side of the same character device the kernel's `ebc_io_ctl` serves.
* That closes one link in the chain: the userspace surface
  (`requestEpdMode` + the region setters) is not a private SurfaceFlinger
  convention — it sits on the same `/dev/ebc` node the kernel driver exposes.

**Still `UNKNOWN`:** the mapping from the helpers to the raw command numbers
`0x7000`–`0x7003`. The helpers take a descriptor, not a command word, so the
correspondence has to be established from the call sites.

**Also confirmed:** the vendor **APK carries no native libraries and no LUT
blob**. The `EPDMode`/`UpdateMode`/`EINK_WAVEFORM_MODE` vocabulary above
comes entirely from the DEX string tables; the waveform data is not in the
APK.

See `research/eink/EPD-ABI-FROM-ARTIFACTS.md` and
`research/eink/EPD-MODE-ENUMERATION.md`.

---

## Addendum (2026-11-09): the ioctl layer, and two corrections

**See `research/eink/ALREADER-EIOCTL.md`** for the full pass on the ioctl
layer. Headline: **the APK carries no ioctl layer at all** — no `lib/`, no
`.so`, no `ioctl` string, no `/dev/` string, no `0x700x` literal in any E-Ink
class (`VERIFIED`). The reader drives the panel through the **framework**, not
through an app-private ioctl.

Two readings in §1 above do not survive the deeper pass. Both are
`REJECTED`; neither changes a hardware fact.

* **There is no `EINK_TEXET176` device profile.** The names `EINK_TEXET138`,
  `EINK_TEXET1761`, `EINK_TEXET1762`, `EINK_NOOK`, `EINK_SONY` listed in the
  table above are **DEX debug-info *local variable names*** in `AlApp.smali`
  (`.local v4, "EINK_TEXET138":Z`), not string constants used by any code.
  `EINK_TEXET176` (bare) **does not exist anywhere in the APK**.
* **The `EINK_WAVEFORM_MODE_*` / `EINK_UPDATE_MODE_*` / `EINK_WAIT_MODE_*`
  vocabulary is not ours.** Those *are* real string constants, but they live
  **only** in `IMX6Factory` and `IMX508Factory` (Freescale platforms).
  `RK2906Factory` — the controller this board actually selects, because
  `Build.HARDWARE.contains("rk29")` — contains **zero** of them.

What the deeper pass *adds*:

* The APK ships the Onyx SDK **as source**, in the RAR at `com/onyx/android.rar`
  (60 files) — the authoritative text for the SDK, better than a decompilation.
* The teXet branch of the reader calls the vendor-modified
  `android.view.View` with **two raw integers**: **`postInvalidate(98)`**
  (`0x62`) and, as fallback, **`requestEpdMode(1)`**. `VERIFIED` (smali
  `AlView.smali:6971` `const/16 v3, 0x62`). These are *not* raw EBC commands
  (`0x7000`–`0x7003`) and not kernel mode ids (0–12), so the int that crosses
  the **Java** API boundary is a **mode**, and the framework translates it —
  which narrows the "the int argument is the raw ioctl command" inference in
  `EPD-ABI-FROM-ARTIFACTS.md` §1, which was reasoned from the **native**
  `requestEpdMode(int)` symbols alone.
* The SDK's richer `EPDMode` vocabulary collapses onto the framework's five
  `View.EPD_{NULL,FULL,A2,AUTO,PART}` (`TEXT`/`AUTO_PART`→`EPD_PART`,
  `AUTO_BLACK_WHITE`/`AUTO_A2`→`EPD_A2`). Note that the **reader does not
  drive the SDK's `EpdController` on this board** — both of its call sites
  are inside `if (AlApp.isDevice0() == 3 || AlApp.isDevice0() == 8)`, the
  generic E-Ink branch, not the teXet branch (`AlView.java:331-334`,
  `AlReader3Activity.java:421-425`); the teXet branch uses the raw integers
  above instead.
* The only app-private **native** E-Ink contract in the APK,
  `com.fndroid.epdControlApi` → `libepdcontrolapi.so`
  (`epdGetwavmode`/`epdRedraw`/`epdScale`/`epdSuspendDraw`/`epdfulldraw`),
  belongs to `F430Factory` (`Build.HARDWARE == "SP6820A"`), a **different
  SoC** — and the `.so` is in neither the APK nor the factory image.

