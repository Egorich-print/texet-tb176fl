# ADR-0017: Text is drawn from pre-generated 4-bit anti-aliased atlases

## Status

Accepted (2026-12-02, product plan).

**Implementation (2026-12-02):** every scale the reader uses — the body
sizes 1–4 and the heading sizes 6 and 8 — is generated as 4-bit coverage by
`tools/gen-font-aa.py` (`font_aa.rs` + `font_aa.bin`); the rasteriser
blends it into the panel's Gray4. A scale outside that set falls back to the
bitmap face. Serif, Sans, bold and oblique atlases remain future work.

## Context

The panel is 16-level grey (`PixelFormat::Gray4`), but the current face is a
single 12 px bitmap subset of DejaVu Sans Mono, painted in pure black, and the
text size is an integer scale of that one bitmap (1x…4x). There is no glyph
between the steps, no anti-aliasing, no italic and no second family. The
factory reader uses scalable outline faces with anti-aliasing on
(`E-288`), so our pages are visibly heavier and less comfortable.

The firmware must stay dependency-free; a full TTF rasteriser and shaper is a
large surface for a Cortex-A8 with 256 MiB and no MMU.

## Decision

1. `tools/gen-font.py` generates **pre-rendered atlases** from the pinned
   DejaVu release: Serif, Sans and Mono; four sizes (initially 15/18/22/28 px);
   regular, bold and oblique; Latin, Cyrillic and the punctuation the formats
   emit; 4-bit alpha.
2. The rasteriser blends a glyph's alpha into the panel's Gray4, so a glyph
   has real grey edges without a second pass over the panel.
3. `FontMeasurer` and the glyph source remain the seam. A runtime TTF engine
   is a later, separate decision; it is not required for EPUB/PDF text.
4. User-supplied fonts, if they arrive, are pre-generated atlases too, so the
   firmware keeps one code path.
5. The golden corpus is regenerated deliberately and the change is recorded.

## Consequences

Positive: the largest visual QoL jump available on this panel; deterministic
output (integer metrics, fixed atlases); no third-party dependency; the same
atlas works on host, QEMU and the board.

Cost: image size and RAM for the atlases (bounded, measured); no arbitrary
EPUB font families until a later engine; a size is a preset, not a slider;
the existing goldens change once, on purpose.

## Links

* `crates/eink-raster/src/font.rs`, `crates/eink-raster/src/font_table.rs`
* `crates/eink-raster/src/font_aa.rs`, `font_aa.bin`
* `tools/gen-font.py`, `tools/gen-font-aa.py`
* `docs/KNOWN-LIMITATIONS.md` §6
