# Panel grey evidence — teXet TB-176FL

**Date:** 2026-11-10 · **Source:** two photographs taken by the device owner ·
**Status:** primary evidence, `CORROBORATED` for what the photographs show.

The project already knew the panel was a **sixteen-level grey** from the
driver's own side: the EBC consumes 4-bit greys packed four to a word
(`PixelFormat::Gray4`), the waveform LUT is *phases × 16 grey levels*, and
the `0xD1` row that the compositor's full and partial refreshes use drives
**all sixteen levels** — mode 2's own row is the two-level one and could
not show grey at all (`E-280`, `crates/platform-rk29/src/mode.rs`).

These photographs are the **device's own side** of the same fact: the screen
the owner sees is in colour, not in black and white.

## 1. Artefacts

Stored with all metadata stripped (no EXIF, no GPS, no camera model), the
same convention as the teardown photographs.

| File | Content | Resolution | SHA-256 |
|---|---|---|---|
| `research/device/panel/photo1-library-screen.jpg` | The device's library screen, with the book covers shaded in grey | 1280×720 | `9969de42fe61e794afb05a93217ffa8f9abcd598fedd987a9d834dfe2f445db5` |
| `research/device/panel/photo2-bare-panel.jpg` | The bare panel (flex tail, `C1`/`C2` markings) showing a continuous-tone picture | 1920×1920 | `8eb75841ebba65e36d24c1b0554acf7b0aa26a129e598c6f046f627c3c3bab1d` |

## 2. What the photographs show

### 2.1 The library screen `CORROBORATED`

The covers in the "recently opened" list are **shaded in several distinct
greys** — the portrait on the first cover, the darker still on the second.
Those are the cover images, drawn as 4-bit greys, exactly as the frame
format allows. The UI chrome around them (the frames, the text, the icons)
is black and white, which is what a 1-bit interface looks like.

### 2.2 The bare panel `CORROBORATED`

The panel, photographed off the device, shows a **continuous-tone** picture:
the face is built out of clearly separable grey steps rather than of a
single ink level. The picture is a halftone of the panel's own sixteen
levels — the glass is driven to intermediate tones and holds them.

### 2.3 The vendor's own material `CORROBORATED`

The vendor's product page and the dictionary's promotional page both show
the device's screens with grey-shaded covers as well. Those images are the
vendor's and are not committed here; they are mentioned because they are
what prompted the question.

## 3. What this settles, and what it does not

**Settles:** the panel shows **sixteen grey levels**, and the device's own
software draws images in them. The console's `THRESHOLD` and `DITHER` view
modes are therefore **not** a claim that the glass is two-level: they model
how a grey target is driven by the **two-level** waveform (`0x111`, mode 12
`EPD_A2`) — the fast monochrome path. `GRAYSCALE` is the faithful view of
the sixteen-level path.

**Does not settle:** what the factory reader does with **text**. Our face
is a 1-bit bitmap subset, so our pages are black and white where the
device can show sixteen — if the factory reader anti-aliases its text, our
pages will look heavier than the device's. That is `UNKNOWN` until the book
is back (`E-288`).
