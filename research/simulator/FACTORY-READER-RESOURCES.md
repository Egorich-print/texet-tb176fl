# Factory reader resources — what the teXet TB-176FL ships, and what it means for the simulator

**Date:** 2026-11-11 · **Scope:** offline harvest of the factory firmware image
`research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img`
(162 494 052 B, SHA-256 `1804e8b441945b903fc1889c8f8076f98cf1f247647746cf773b7976b884665c`)

**Why this document exists.** The simulator already models the panel's waveform,
ghost and cost. What it does **not** model is how the *factory reader* lays out and
renders text — fonts, sizes, margins, line spacing, anti-aliasing. Everything
below was harvested offline; no device was touched and nothing was executed.

**Confidence vocabulary** (the project's rule, `research/EVIDENCE-INDEX.md`):
`VERIFIED` = read directly from the artefact at the stated offset;
`INFERRED` = a conclusion from verified facts, reasoning stated;
`HYPOTHESIS` = plausible, unconfirmed; `UNKNOWN` = not established, no claim made.

**Machine-readable companion:** `research/simulator/factory-reader-resources.json`
(schema `texet.factory-reader-resources/1`; the schema is documented in §7 of this
document and in the JSON's own `schema_description`).

---

## 0. How the Android userland was reached

The image is **not** a partition dump — it is a Rockchip **RKFW** update container
with a nested **RKAF** package descriptor (`research/boot/flash-path/IMAGE-CONTAINER-FORMAT.md`
§2). The existing extractor `tools/firmware-extract/extract_firmware.py` carves the
RKFW pieces but **does not** reach the Android rootfs, because the RKAF payloads sit
behind a partition table rather than behind a signature.

The RKAF entry table (11 entries × 0x70 B, first entry at file offset `0x2AECC`)
names the payloads. Parsing it with the layout from the project's own document
(`name` @ +0x00, `path` @ +0x20, `ioff` @ +0x60, `noff` @ +0x64, `isize` @ +0x68,
`fsize` @ +0x6C) gives, for the `system` entry:

| field | value |
|---|---|
| name / path | `system` / `Image/system.img` |
| `ioff` | `0x01029000` |
| `isize` | `0x8AA2800` (145 571 840 B) |
| file range in the image | `0x1053E40 … 0x9AF6640` |

The payload at image offset `0x1053E40` is an **ext3 filesystem** (ext2 + journal):

* superblock at byte 1024 of the payload, magic `0xEF53` @ +0x38, `s_state = 1`;
* `s_feature_compat = 0x24` → `HAS_JOURNAL | DIR_INDEX`; `s_feature_incompat = 0x02`
  → `FILETYPE`; `s_feature_ro_compat = 0x01` → `SPARSE_SUPER`;
* `s_log_block_size = 0` (1 KiB blocks), `s_inode_size = 128`, `s_first_ino = 11`
  (the ext3 journal inode), volume label **`system`**;
* `s_lastcheck = 0x5326D4D8` → 2014-03-17 10:56:24 UTC.

The tree's root **is** `/system` — it holds `app/`, `bin/`, `etc/`, `fonts/`,
`framework/`, `lib/`, `usr/`, `xbin/`, `build.prop`, `Руководство.pdf`.

### Carved artefacts (git-ignored, not committed)

| path | bytes | SHA-256 | from image |
|---|---|---|---|
| `research/factory-firmware/extracted/carved/system.img` | 145 369 088 | `d1b4fe25be2f530f58195d8a346c4e6cfc3333e749b5f30a9911f5bac5a64aa2` | offset `0x1053E40`, length `0x8AA2800` |

Everything else in this report was read out of that image in place; the fonts and
APKs are **not** extracted to disk in the repository (the constraint says binaries
stay out of git), and are referenced by their path inside `/system` plus their
SHA-256.

### Device identity (`/system/build.prop`)

`ro.build.version.release = 2.3.1` (GINGERBREAD), `ro.build.version.sdk = 9`,
`ro.build.id = rk29sdk-userdebug`, `ro.product.model = TB-176FL`,
`ro.product.brand = teXet`, `ro.product.manufacturer = Gajah`,
`ro.product.locale.language = ru` / `region = RU`,
`ro.build.fingerprint = teXet/rk29sdk/rk29sdk:2.3.1/GINGERBREAD/…`.
**VERIFIED.**

### One trap worth naming

`research/factory-firmware/original/config.ini` and `original/Language/*.ini` are
**not** the reader's settings — they belong to the **Rockchip Development Tool**
Windows updater (`teXet FW updater.exe`). `config.ini` declares
`DEFAULT_FIRMWARE=teXet_TB-176FL_firmware_v1.0.img` and `DISKVOLUME=TB-176FL`;
`English.ini` says "About Rockchip Development Tool". Their `Lang1FontSize=9` /
`Lang2FontSize=9` values are the **updater's own UI font**, not the reader's text
size. **VERIFIED.**

---

## 1. The font inventory — `/system/fonts`

**29 files. Every one is an outline font. None carries an embedded bitmap strike.**
No `EBDT`/`EBLC`/`CBDT`/`CBLC`/`bloc`/`bdat`/`sbix` table appears in any of them
— so no face is a 1-bit strike font that would force black-and-white.

| # | file | format | bytes | outlines | upem | glyphs | bitmap strike | grey-capable |
|---|---|---|---|---|---|---|---|---|
| 1 | AdobeHeitiStd-Regular.otf | OTF / CFF | 12 265 452 | CFF (Type2) | 1000 | — | no | yes |
| 2 | AdobeMingStd-Light.otf | OTF / CFF | 10 171 708 | CFF (Type2) | 1000 | — | no | yes |
| 3 | AdobeMyungjoStd-Medium.otf | OTF / CFF | 4 101 120 | CFF (Type2) | 1000 | — | no | yes |
| 4 | Clockopia.ttf | TTF / glyf | 6 880 | TrueType quadratic | 2048 | 18 | no | yes |
| 5 | CourierStd-Bold.otf | OTF / CFF | 35 740 | CFF (Type2) | 1000 | — | no | yes |
| 6 | CourierStd-BoldOblique.otf | OTF / CFF | 37 084 | CFF (Type2) | 1000 | — | no | yes |
| 7 | CourierStd-Oblique.otf | OTF / CFF | 37 432 | CFF (Type2) | 1000 | — | no | yes |
| 8 | CourierStd.otf | OTF / CFF | 35 980 | CFF (Type2) | 1000 | — | no | yes |
| 9 | DroidSans-Bold.ttf | TTF / glyf | 191 032 | TrueType quadratic | 2048 | 898 | no | yes |
| 10 | DroidSans.ttf | TTF / glyf | 77 240 | TrueType quadratic | 2048 | 1 037 | no | yes |
| 11 | DroidSansArabic.ttf | TTF / glyf | 35 908 | TrueType quadratic | 2048 | 278 | no | yes |
| 12 | DroidSansFallback.ttf | TTF / glyf | 5 449 508 | TrueType quadratic | 256 | 57 643 | no | yes |
| 13 | DroidSansHebrew.ttf | TTF / glyf | 23 076 | TrueType quadratic | 2048 | 128 | no | yes |
| 14 | DroidSansMono.ttf | TTF / glyf | 117 072 | TrueType quadratic | 2048 | 898 | no | yes |
| 15 | DroidSansThai.ttf | TTF / glyf | 36 028 | TrueType quadratic | 2048 | 100 | no | yes |
| 16 | DroidSerif-Bold.ttf | TTF / glyf | 184 836 | TrueType quadratic | 2048 | 894 | no | yes |
| 17 | DroidSerif-BoldItalic.ttf | TTF / glyf | 189 916 | TrueType quadratic | 2048 | 894 | no | yes |
| 18 | DroidSerif-Italic.ttf | TTF / glyf | 177 176 | TrueType quadratic | 2048 | 894 | no | yes |
| 19 | DroidSerif-Regular.ttf | TTF / glyf | 172 532 | TrueType quadratic | 2048 | 894 | no | yes |
| 20 | MinionPro-Bold.otf | OTF / CFF | 230 912 | CFF (Type2) | 1000 | — | no | yes |
| 21 | MinionPro-BoldIt.otf | OTF / CFF | 276 632 | CFF (Type2) | 1000 | — | no | yes |
| 22 | MinionPro-It.otf | OTF / CFF | 276 140 | CFF (Type2) | 1000 | — | no | yes |
| 23 | MinionPro-Regular.otf | OTF / CFF | 231 312 | CFF (Type2) | 1000 | — | no | yes |
| 24 | MyriadPro-Bold.otf | OTF / CFF | 95 684 | CFF (Type2) | 1000 | — | no | yes |
| 25 | MyriadPro-BoldIt.otf | OTF / CFF | 100 252 | CFF (Type2) | 1000 | — | no | yes |
| 26 | MyriadPro-It.otf | OTF / CFF | 98 064 | CFF (Type2) | 1000 | — | no | yes |
| 27 | MyriadPro-Regular.otf | OTF / CFF | 94 360 | CFF (Type2) | 1000 | — | no | yes |
| 28 | RyoGothicPlusN-Medium.otf | OTF / CFF | 2 407 116 | CFF (Type2) | 1000 | — | no | yes |
| 29 | SymbolStd.otf | OTF / CFF | 29 120 | CFF (Type2) | 1000 | — | no | yes |

**"Grey-capable" = yes** means: the face is a set of outlines, so the rasteriser
computes an 8-bit coverage per pixel and the face can render **any** grey level —
there is no 1-bit strike to force binarisation. **VERIFIED** (read from each
file's own `sfnt` table directory; SHA-256 of each is in the JSON).

Two details worth knowing:

* **`DroidSans.ttf` is not Droid Sans** — its `name` table says family
  **"Roboto"**, subfamily "Regular", version "1.00000; 2011" (`nameID 1/2/5`).
  The vendor dropped Android's Roboto in under the old file name. **VERIFIED.**
* **`DroidSansFallback.ttf`** has `unitsPerEm = 256` and **57 643** glyphs — it is
  the CJK fallback face, and it is the one that will actually render the book's
  Russian text if a Cyrillic cut is missing (the Cyrillic is in `DroidSerif` /
  `DroidSans`). **VERIFIED.**

### The family names actually in the files

`Adobe Heiti Std R`, `Adobe Ming Std L`, `Adobe Myungjo Std M`, `Clockopia`,
`Courier Std` (Regular / Bold / Italic / Bold Italic), `Droid Sans` (+Bold),
`Roboto` (in `DroidSans.ttf`), `Droid Sans Arabic`, `Droid Sans Fallback`,
`Droid Sans Hebrew`, `Droid Sans Mono`, `Droid Sans Thai`, `Droid Serif`
(Regular / Bold / Italic / Bold Italic), `Minion Pro` (×4), `Myriad Pro` (×4),
`Ryo Gothic PlusN M`, `Symbol Std`. **VERIFIED** (`name` table, `nameID 1/2/16`).

---

## 2. `E-288` — does the factory anti-alias its text?

### **Answer: yes, by default.** `VERIFIED`

The evidence is not circumstantial — it is the reader's own default table:

| # | evidence | source |
|---|---|---|
| 1 | The anti-alias preference is registered with the default value the **literal string `"true"`** | `AlReaderTexet_sign_20140218.apk!smali/com/neverland/alr/PrefManager.smali:2450-2466` — key `0x7f09001c` = `keyfont_antial_0`, `PrefOne.getPrefOne(0x10 /*bool*/, "true", "ADD9")` |
| 2 | The profile manager's class initialiser sets `use_cleartype = true` | `ProfileManager.smali:299` (`const/4 v3, 0x1` at `:221`, `sput-boolean v3, …->use_cleartype:Z`) |
| 3 | The page-text `Paint` takes its anti-alias flag straight from that switch | `AlView.smali:329-333` — `mPaint.setAntiAlias(ProfileManager.isClearType())` |
| 4 | The body-text `Paint` does the same, **and forces AA on for any non-zero font weight** | `AlFont.smali:1551-1569` — `setAntiAlias(isClearType() \|\| getFontWeight(mode) != 0)`; so **bold text is always anti-aliased**, even if the user turns the switch off |
| 5 | The header/status `Paint` is anti-aliased unconditionally | `AlBook.smali:3384-3387` — `const/4 v4, 0x1` → `setAntiAlias(true)`, size `11.0f × density`, colour `0xFF000000` |
| 6 | Every face in `/system/fonts` can express grey | §1 above: all 29 are `glyf`/`CFF` outlines, **zero** embedded bitmap strikes |

So the chain closes: the fonts can produce greys → the reader's own default asks
for greys → the panel path carries greys (the EBC consumes **4 bpp grey**, 16
levels — `E-122`/`E-075`).

> **Refinement to the index entry.** `E-288` in `research/EVIDENCE-INDEX.md`
> states the panel is sixteen-level grey and that *"what is 1-bit is our face, not
> the panel"*. This pass adds the **reader-side half** of that sentence: the
> factory reader's text was **not** 1-bit either. The 1-bit text was ours.
> `E-288` is therefore closable on the reader side; the flag can still be turned
> off by the user (`keyfont_antial_<profile>`), and whether the shipped device had
> it changed from the default is **UNKNOWN** without the device's `/data`.

---

## 3. The reader application(s)

The board ships **four** relevant APKs in `/system/app`; three of them can render
text. **VERIFIED** (manifests and smali of the extracted APKs).

### 3.1 The factory text reader: **ALReader**

| field | value |
|---|---|
| APK | `/system/app/AlReaderTexet_sign_20140218.apk` (4 825 417 B, SHA-256 `c2d72488…13bf8`) |
| package | `com.neverland.alreader` |
| version | **1.43** (`versionCode` 140216) |
| label | `AlReader` |
| launcher activity | `com.neverland.alr.AlReader3Activity` (`launchMode=singleTask`, `sharedUserId=android.uid.system`) |
| native libs | **none** |

**Why it is *the* reader:** it is the only app that registers the broad `VIEW`
intent filter — `text/*`, `text/plain`, `text/html`, `text/fb2+xml`, `text/rtf`,
`text/richtext`, `application/x-fb2`, `application/epub+zip`, `application/epub`,
`application/x-mobipocket-ebook`, `application/msword`, `application/vnd.msword`,
`application/vnd.openxmlformats-officedocument.wordprocessingml.document`,
`application/octet-stream`, `application/zip`. Tapping a book of any of those
kinds lands in ALReader. **VERIFIED.**

The layout engine is ALReader's own: `com.neverland.alr.calcVisual` (28 140 lines
of smali) with `calcVisual$OnePage` / `OneWord` / `OneItem`,
`AlFontParameters`, `ProfileManager`, `PrefManager`, `AlView`, `MyTextView`.

The device code matters, because the defaults are per-device:
`AlApp.smali:906-911` maps the `EINK_TEXET176` flag to `device = 6`. The
detection is by `Build.MANUFACTURER` / `Build.MODEL` (`AlApp.smali:674-760`),
so the shipped board selects code **6**. **VERIFIED.**

### 3.2 The teXet front-end: **eBook** (HOME shell)

`/system/app/EbookReader_bk6024fl_TEXET-new_0226.apk` — package `xrz.com.android`,
version 1.0, label **`eBook`**. Its `MainActivity` registers
`category android.intent.category.HOME` — it is the device's **home screen** and
library browser. It launches, by explicit intent:
`org.geometerplus.android.fbreader.FBReader`,
`com.neverland.alr.AlReader3Activity`,
`org.coolreader.CoolReader`,
`org.vudroid.djvudroid.DjvuViewerActivity`,
`com.shy.filebrowser.FileBrowser`,
`org.geometerplus.android.fbreader.library.LibraryActivity`. **VERIFIED.**

### 3.3 The secondary reader: **XRZreader** = FBReader + CoolReader

`/system/app/xrzReader-1.6.5-Eink-Touch-2906-(6024fl)-Inforbar-texet.apk` —
package `org.geometerplus.zlibrary.ui.android`, version **1.6.5**
(`versionCode` 106051), label `XRZreader`. One APK bundling **FBReader**
(`org.geometerplus.*`) and **CoolReader** (`org.coolreader.*`), plus its assets
(`assets/default/styles.xml`, `assets/default/tapzones/*.xml`,
`assets/hyphenationPatterns/*.pattern`, `assets/dictionaries/*.xml`,
`assets/formats/fb2/fb2genres.xml`, `assets/formats/html/*.ent`). It registers
**no** `VIEW` filter for text, so it is opened explicitly by the eBook shell.
**VERIFIED.**

### 3.4 And the image viewer

`/system/app/orion_viewer_0.52.2_armeabi_v7a_20140219_signal.apk` — images, not
text. **VERIFIED.**

> **Note.** This is the *factory* build of ALReader (2014-02-18). The project's
> `research/eink/ALREADER-EINK-STACK.md` studied a **later** ALReader
> (`AlReaderTexet_20140819_1409134290.apk`, from the web). The factory APK
> confirms that finding independently: **no native libraries, no `ioctl`, no
> `/dev/` string** — the reader drives the panel through the framework's
> `requestEpdMode`, not through an app-private path. **VERIFIED.**

---

## 4. The reader's layout constants

All read from `AlReaderTexet_sign_20140218.apk` (apktool-decoded smali). Offsets
below are **line numbers in the named smali file**.

### 4.1 Defaults (the factory profile)

| JSON key | constant | value | source |
|---|---|---|---|
| `default_text_size_px` | default text size | **29 px** | `PrefManager.getDefTextSize()` — `packed-switch` over `AlApp.isDevice0()`: keys 1,2,4,6 → `:pswitch_1` = `0x1d` = 29; key 3,7 → 33; key 5 → `22.5f × density`. Device **6** → **29** |
| `default_font_family` | default body family | **`Serif`** | `PrefManager.getDefTextName()` — `sparse-switch` 0x3/0x7 → `"Noto Serif"`, everything else → `"Serif"` |
| `default_title_font_family` | default title family | **`Serif`** | `PrefManager.getDefTitleName()` — same shape |
| `default_margins_px` | default margins (all four sides) | **32 px** | `PrefManager.smali:2343-2445` — `MARG_TOP0/LEFT0/RIGHT0/BOTTOM0` default `"32"` (or `AlApp.main_fine` when > 0, and `main_fine` defaults to 0) |
| `default_interline` | default inter-line value | **18** (encoded) | `PrefManager.smali:2537-2556` — `keyprofile_interl_0`, pref type `0x200`, default `v4 = 0x12 = 18` |
| `default_antialias` | default anti-alias | **true** | `PrefManager.smali:2450-2466` |

The margin array index order is fixed by `calcVisual.smali:5615-5657`:
**0 = left, 1 = top, 2 = right, 3 = bottom.**

### 4.2 Page geometry

| JSON key | rule | formula | source |
|---|---|---|---|
| `column_width_single_page_px` | column width, one page | `width − marginL − marginR` | `calcVisual.smali:7767-7775` (`standartCalc`) |
| `column_height_px` | column height, all modes | `height − marginB − marginT` | `calcVisual.smali:7777-7785` |
| `column_width_two_page_px` | column width, two pages | `(width >> 1) − marginL − marginR` | `calcVisual.smali:7799-7809` |
| `two_page_right_margin_floor_px` | two-page: right-margin floor | `marginR ≥ 10.0f × density` px | `calcVisual.smali:5794-5819` |
| `margin_negative_semantics` | negative margin = percentage | left/right: `abs(v) × width / 100` (two-page: `/ 200`); top/bottom: `abs(v) × height / 100` | `calcVisual.smali:5659-5778` |
| `margin_slots` | array index order | 0 = left, 1 = top, 2 = right, 3 = bottom | `calcVisual.smali:5615-5657` |

**In two-page mode the margins are per column, not per page.** That is the one
piece of geometry that a simulator must not get wrong. **VERIFIED.**

### 4.3 The line box

The reader does **not** use a fixed line-height multiple. The line box comes from
the font's own metrics (`Paint.FontMetrics`), rounded with `+0.5`:

| JSON key | quantity | formula | source |
|---|---|---|---|
| `line_height_formula` | line height | `round(descent − ascent + leading)` | `AlFont.smali:1818-1840` (`AlFontParameters.height`) |
| `baseline_offsets_px` | `base_ascent` | `round(−ascent)` | `AlFont.smali:1935-1949` |
| `baseline_offsets_px` | `base_line_down` | `round(descent)` | `AlFont.smali:1919-1931` |
| `baseline_offsets_px` | `base_line_up` | `round(leading − ascent)` | `AlFont.smali:1898-1916` |
| `line_height_formula` | `def_line_down` | `round(descent)` (when `font_height_asc` is off) | `AlFont.smali:1843-1851` |
| `def_reserv_px` | reserved space per item | `round(1.0 + density)` px | `AlFont.smali:1873-1889` |
| `word_space_width` | word-space width | `measureText(" ") × getFontSpace(0)`, floored at **2.0 px** | `AlFont.smali:1757-1790` |
| `font_size_clamp_px` | font-size clamp | `[round(3.0 × density + 0.5), 200]` px; a separate flag scales by **0.7** | `AlFont.smali:1649-1692`, `:1638-1645` |
| `text_scale_x` | horizontal stretch | `fontwidth[mode] / 100.0f` | `AlFont.smali:1541-1549` |
| `emulated_italic_skew` | emulated italic | `Paint.setTextSkewX(−0.25f)` | `AlFont.smali:1576-1581` |
| `emulated_bold` | emulated bold | `Paint.setFakeBoldText(true)` | `AlFont.smali:1583-1588` |

**VERIFIED** for every row.

> **Our renderer now does the same thing.** The `emulated_bold` row is the
> one we act on: a bold run is drawn as **the same glyph with its strokes
> thickened by one base pixel** — a fake bold, not a reversed cell. It used
> to be a knock-out, which made a word one solid black band (`E-334`). The
> difference from the factory is the anti-aliasing: the factory forces AA on
> for any non-zero weight (`AlFont.smali:1551-1569`), so its fake bold is
> grey-shaded, while ours is 1-bit and the counters have to survive the
> thickening on their own.

### 4.4 Page furniture

| JSON key | item | fact | source |
|---|---|---|---|
| `page_number_format` | page indicator | format **`"%d/%d"`** (current / total), drawn on the **Progress Line**; the current page is computed as `position / pageSize + 1` | `AlReader3Activity.smali:12380` (the surrounding code calls `getPageSize()` as the "shift" and does `div-int` + `add-int/lit8 … 0x1`) |
| `status_line_geometry` | status row | a dedicated **"Progress Line"** row, can be halved and pressed against the bottom edge | `res/values/strings.xml:372-379` |
| `status_line_geometry` | book info | can be shown in a **Header** and/or a **Status Bar** | `res/values/strings.xml:594-595, 778` |
| `status_paint` | status/header paint | `11.0f × density` px, anti-aliased, black `0xFF000000` | `AlBook.smali:3372-3395` |
| — | clock | the reader can draw a clock, optionally under the text | `ProfileManager.clock_under_text` (`ProfileManager.smali:293, 7008-7016`) |

**VERIFIED.**

### 4.5 Justification and line breaking

| JSON key | question | answer | source |
|---|---|---|---|
| `justification` | is it on by default? | **UNKNOWN** — the justify preference's default was not located in `PrefManager`'s default table | — |
| `characters_per_line` | is there a target "characters per line"? | **No.** There is no such constant anywhere; lines are broken greedily from **measured word widths** against the column width | `calcVisual` methods `addWord` / `addWordToItem0` / `calculateWordLength` — the break decision is a width comparison, never a character count |

---

## 5. How the reader paints

The reader is an ordinary Android application. It **does not** talk to the EBC
itself. **VERIFIED.**

```
  ALReader (com.neverland.alreader)
        │  draws into a SurfaceFlinger surface
        ▼
  /dev/graphics/fb0        800 × 600, bits_per_pixel = 32, virtual_size 800 × 1200 (double buffered)
        │                  ← E-186, measured live on the device (research/device/LIVE-CONSOLE-FACTS.md §5.2)
        ▼
  rk29_fb.c  ──►  ebc_add_to_dsp_buf_list()
        ▼
  EBC registers @ 0x10114000 (IRQ 47)  ──►  8-bit parallel panel bus  ──►  panel
```

| JSON key | fact | value | source / confidence |
|---|---|---|---|
| `app_draws_to` | the app's own E-Ink surface | the vendor-modified `android.view.View.requestEpdMode` only — **no `ioctl`, no `/dev/ebc`, no native library** in the APK | `AlView.smali:6806`; the APK has 0 entries under `lib/` · `VERIFIED` |
| `fb0_geometry` | fb0 format | landscape **800 × 600 @ 32 bpp**, virtual 800 × 1200 (double buffered) | repo fact `E-186`, device-measured · `VERIFIED` |
| `panel_geometry` | panel format | portrait **600 × 800** | repo fact, `EPD-ABI-AND-MODES.md` §2 · `VERIFIED` |
| `fb_to_ebc_handoff` | fb → EBC handoff | `rk29_fb.c` → `ebc_add_to_dsp_buf_list()` → the EBC registers | repo fact, `EBC-PANEL-INTERFACE.md` §14 · `VERIFIED` |
| `ebc_pixel_format` | the frame the EBC consumes | **4 bpp grey**, four pixels per 16-bit word → **16 grey levels** | repo facts `E-122`, `E-075` · `VERIFIED` |
| `ebc_char_device` | the EBC's char device | `/dev/ebc`, four ioctls `0x7000`–`0x7003` | `EPD-ABI-AND-MODES.md` §3 · `VERIFIED` |
| `ebc_image_buffer_geometry` | the EBC's image buffer | a kernel-heap buffer read by DMA: **600 × 896 px at 1 byte per 4 px = 134 400 B per phase** | repo fact, `research/eink/wave3/EBC-IMAGE-BUFFER.md` §0 · `VERIFIED` |
| `two_bit_modes` | two-level mode | `EPD_A2` (mode 12) is the **two-level** fast-mono waveform; modes 2–11 drive **sixteen** levels | repo facts `E-280`, `E-043` · `VERIFIED` |

**The seam.** An anti-aliased glyph arrives at fb0 as 8-bit-per-channel ARGB; the
EBC wants 4-bit grey. The conversion from fb0's 32 bpp to the EBC's 4 bpp lives in
the kernel's `rk29_fb.c`, and **was not disassembled in this pass** — how exactly it
maps 256 coverage levels onto 16 panel levels is **UNKNOWN** (§6).

---

## 6. What this means for the simulator and the companion

Each row says which simulator/companion behaviour this pins down.

| # | fact | what it pins down |
|---|---|---|
| 1 | The panel path carries **4 bpp / 16 grey levels**, and the factory reader anti-aliases by default (`E-288` closed on the reader side) | `crates/eink-simulator`: the **host-side text face must produce greys**, not 1-bit coverage. The simulator's `THRESHOLD`/`DITHER` console modes model the *binary waveform*, not the panel; `GRAYSCALE` is the faithful view — but a **grey-valued text face** is now the correct default for a factory-faithful render. |
| 2 | Every shipped face is an **outline** font; the file named `DroidSans.ttf` is **Roboto**; `DroidSansFallback.ttf` is the 57 643-glyph CJK fallback at upem 256 | `crates/ui-render` / `crates/text-layout`: the **font set is exactly these 29 files**; the default body face resolves to `Droid Serif` (the "Serif" family) and the CJK/emoji fallback is `Droid Sans Fallback`. A simulator that ships its own font must reproduce the *metrics* of these faces, or the line breaks will not match. |
| 3 | Default text size **29 px**, default margins **32 px** on all four sides, default inter-line **18** | `crates/text-layout`: the factory page is `width − 64 px` wide by `height − 64 px` tall with 29 px text. These are the numbers to seed a "factory page" preset. |
| 4 | The line box is the font's **own** `descent − ascent + leading`, not a multiple | `crates/text-layout`: leading must be derived from the face's metrics, **not** a fixed `1.2 × size`. This is the single most likely way for a simulator to drift from the device. |
| 5 | Word space = `measureText(" ") × scale`, floored at 2 px; a separate horizontal stretch factor `fontwidth/100` | `crates/text-layout`: the word-space model must be the measured space width, scaled, with the 2 px floor. |
| 6 | In two-page mode the margins are **per column** (`(width>>1) − marginL − marginR`), and the right margin is floored at `10 × density` px | `crates/text-layout` / `apps/desktop-companion`: a two-column page view must divide the width **before** subtracting margins. |
| 7 | A negative margin means a **percentage of the page** (left/right of the width, top/bottom of the height; ÷200 for two-page) | `crates/text-layout`: the margin model is signed, with a percentage mode — not a plain pixel inset. |
| 8 | There is **no** characters-per-line target; lines break on measured word widths | `crates/text-layout`: a greedy width-based breaker, not a monospace/column-count model. |
| 9 | Page indicator is `"%d/%d"`; there is a "Progress Line" status row (halvable, pressed to the bottom edge) and an optional header | `apps/desktop-companion`: the companion's page chrome should be a bottom status row showing `cur/total`, optionally with a header line, and the bottom row is a *separate band* from the text column. |
| 10 | The reader paints into fb0 (32 bpp) and the EBC consumes 4 bpp; the app has **no** E-Ink path of its own | `crates/eink-simulator`: the companion should render into an 8-bit grey surface and let the simulator quantise, exactly as the device does; the reader-side code needs **no** device-specific E-Ink logic at all. |
| 11 | The device is Android 2.3.1 / SDK 9, locale ru-RU | `apps/desktop-companion`: the factory UI language is **Russian**; any string the companion shows in the "factory look" mode should come from the factory's Russian resources. |

---

## 7. The JSON schema

`research/simulator/factory-reader-resources.json` — schema id
`texet.factory-reader-resources/1`.

| key | type | meaning |
|---|---|---|
| `schema`, `schema_description` | string | schema id and a prose description of it |
| `confidence_vocabulary` | object | the four labels and what each means |
| `source` | object | the image (path/bytes/sha256), the container layout, the list of **carved** blobs (path/bytes/sha256/**image offset and length**), and the Android build properties |
| `e288` | object | the question, the answer, the confidence, the **evidence list** (each entry names file and offset), and the caveat |
| `fonts` | object | `path_in_android_fs`, `count`, `all_outline`, `any_embedded_bitmap_strike`, `note`, and `inventory[]` — one entry per file with `name`, `path_in_android_fs`, `format` (`TTF/glyf` \| `OTF/CFF`), `bytes`, `sha256`, `sfnt_version`, `outline`, `units_per_em`, `num_glyphs`, `tables[]`, `bitmap_strike_tables[]`, `has_embedded_bitmap_strikes`, `gasp`, `os2_*`, `name_ids`, `grey_capable`, `grey_capable_reason`, `confidence` |
| `readers[]` | array | `id`, `role`, `apk_path_in_android_fs`, `apk_bytes`, `apk_sha256`, `package`, `version_name`, `version_code`, `label`, `launcher_activity`, `claims_mime_types[]`, `launches[]`, `native_libs`, `confidence`, `source` |
| `layout_constants[]` | array | `key`, `value`, `unit`, `meaning`, `source`, `confidence`, optional `confidence_note` — one entry per constant (§4) |
| `painting_path[]` | array | `key`, `value`, `unit`, `meaning`, `source`, `confidence`, optional `confidence_note` (§5) |
| `not_the_readers_config` | object | the `config.ini` / `Language/*.ini` red herring, and who really owns it |
| `open_questions[]` | array | `question`, `status` (`UNKNOWN` \| …), `reason` |

**Conventions.** Every fact carries `confidence`, whose value is always **one of
the four labels in `confidence_vocabulary`**; any qualifier (e.g. "repository
fact, device-measured", or "capability verified but default state UNKNOWN") goes
into a separate optional `confidence_note`, never into the label itself. Every
fact that came from a binary carries `source` naming the file and the
line/offset. Offsets into the
firmware image are given as **absolute file offsets** in the image; offsets into
an APK are given as **line numbers in the named apktool-decoded smali file**;
offsets into the repository are given as **paths**. `value: null` means "this
constant does not exist" (and `meaning` says so), never "not measured".

---

## 8. What stayed UNKNOWN

| # | open question | why |
|---|---|---|
| 1 | Whether the device's **shipped** profile had been changed from the factory defaults | the profile lives in the reader's `/data`, which is not in the firmware image |
| 2 | Exact **characters per line** at the factory defaults | no such constant exists; the real number depends on the runtime window size and `DisplayMetrics.density`, neither of which is in the image |
| 3 | Whether **justification** was on by default | the justify preference's default was not located in `PrefManager`'s default table |
| 4 | How `rk29_fb.c` converts fb0's **32 bpp** to the EBC's **4 bpp** | that driver's conversion path was not disassembled in this pass |
| 5 | Whether the **CoolReader / FBReader** layouts inside `xrzReader` use the same geometry | only ALReader's layout engine was read in this pass |
| 6 | The **density** the factory profile's pixel sizes assume | `DisplayMetrics.density` is a runtime value; the profile's `main_fine` defaults to 0, but the density itself is not in the image |
| 7 | The **reader identity on the shipped device** (which of ALReader / XRZreader the owner actually used) | not decidable from the image; the intent filters make ALReader the default handler, but the owner may have preferred the shell's explicit launches |

---

## 9. Provenance and method

* Image read byte-wise only; **nothing was executed**.
* `system.img` carved from the RKAF entry table using the layout already
  documented in `research/boot/flash-path/IMAGE-CONTAINER-FORMAT.md` §2.3.
* The ext3 filesystem was read with a purpose-written read-only parser
  (superblock → group descriptors → inode table → block maps → directory
  entries); the block-map walk was validated by the fact that `/system/app`
  yielded 27 APK archives and `/system/fonts` yielded 29 valid sfnt
  files, every one of which parsed cleanly.
* The APKs were decoded with `apktool` (present in this environment) into
  `/tmp`; the smali line numbers quoted above are from those decodes.
* The fonts were parsed with a purpose-written sfnt reader; every table
  directory was read and no bitmap-strike table was found in any of the 29.
* Nothing under `scripts/`, `firmware/` or any Rust crate was modified; no cargo
  was run; nothing was committed.
