//! Shared text rasteriser.
//!
//! One implementation of "laid-out page -> framebuffer", used by BOTH the
//! host CLI (`apps/simulator-cli`) and the desktop companion
//! (`apps/desktop-companion`). Having a single rasteriser is what makes the
//! golden-frame comparison between the two tools meaningful.
//!
//! # Status
//!
//! `host-tested`. The font is a compact bitmap face — a subset of DejaVu Sans
//! Mono covering ASCII, Latin-1 and **Cyrillic** (see [`font`]). It is
//! readable, but it is a bitmap at one size, so the text size is an integer
//! scale of it. The rasteriser is the seam where a scalable or hinted face
//! would go: a `TextMeasurer` and a glyph source are the only two things that
//! would change.

#![cfg_attr(not(feature = "std"), no_std)]
#![forbid(unsafe_code)]

extern crate alloc;

pub mod font;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use texet_common::{Dimensions, Gray, Point, Rect};
use texet_eink_core::{Frame, PixelFormat};
use texet_text_layout::Page;

/// Where a glyph's ink lands, used by the dirty-region overlay.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GlyphBox {
    pub rect: Rect,
    pub ch: char,
}

/// The result of rasterising a page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RasterPage {
    pub frame: Frame,
    /// Bounding boxes of every glyph drawn, for the dirty-region overlay.
    pub glyphs: Vec<GlyphBox>,
}

/// Rasterises a laid-out page into a 4-bit grayscale frame.
///
/// Each line is drawn at **its own** size: the layout gave every line a
/// `size_pt` — the pixel scale of that text — and the drawing has to use
/// it, or a heading is laid out for twice the glyphs and drawn at half the
/// size.
///
/// `bold` spans are drawn **fake bold** — the same glyph with its strokes
/// thickened by one base pixel, which is how the factory reader makes a
/// face bold (`Paint.setFakeBoldText(true)`).
pub fn rasterize_page(page: &Page, dims: Dimensions) -> RasterPage {
    let mut frame = Frame::new(dims, PixelFormat::Gray4);
    frame.fill(Gray::WHITE);
    let mut glyphs = Vec::new();

    for line in &page.lines {
        // The horizontal origin comes from the layout (the column's left
        // edge), not from a constant: the rendered frame must agree with the
        // paginator's geometry.
        glyphs.extend(draw_spans(
            &mut frame,
            dims,
            &line.spans,
            line.x,
            line.y,
            line.size_pt.max(1) as u32,
            Gray::BLACK,
        ));
    }

    RasterPage { frame, glyphs }
}

/// Draws a run of spans at `(x, y)`, returning the glyph boxes it drew.
fn draw_spans(
    frame: &mut Frame,
    dims: Dimensions,
    spans: &[texet_document_core::Span],
    x: u32,
    y: u32,
    scale: u32,
    tone: Gray,
) -> Vec<GlyphBox> {
    let mut glyphs = Vec::new();
    let mut x = x;
    let frame_dims = frame.dims();
    let right = dims.width.min(frame_dims.width);
    let cell_height = font::GLYPH_HEIGHT.saturating_mul(scale);
    let height = dims
        .height
        .min(frame_dims.height)
        .saturating_sub(y)
        .min(cell_height);
    for span in spans {
        let bold = span.style.bold;
        for ch in span.text.chars() {
            let advance = font::advance(ch);
            let adv = advance.saturating_mul(scale);
            let width = right.saturating_sub(x).min(adv);
            // The shipped AA atlas crops from the canvas edge, counting white
            // pixels as ink. In narrow dotted marks the side bearing takes up
            // most of the cell and the actual stroke is cut off. Use the intact
            // bitmap mask at this scale instead of stretching the AA remnant.
            let aa = font::aa_glyph(ch, scale);
            let repair = aa.is_some() && matches!(ch, '.' | ',' | ':' | ';' | '!' | '·' | '•');
            if let Some(g) = aa.filter(|_| !repair) {
                for row in 0..height.min(u32::from(g.height)) {
                    for col in 0..width.min(u32::from(g.width)) {
                        let mut cov = g.coverage(col, row);
                        // Fake bold thickens the same glyph by one atlas pixel.
                        if bold && col > 0 {
                            cov = cov.max(g.coverage(col - 1, row));
                        }
                        if cov != 0 {
                            let p = Point::new(x + col, y + row);
                            let background = frame.get(p).unwrap_or(Gray::WHITE);
                            frame.set(p, blend(background, tone, cov));
                        }
                    }
                }
            } else if scale != 0 {
                let g = font::glyph(ch);
                let inset = if repair {
                    // Centre the actual ink in the unchanged advance, even
                    // when the bitmap stores a blank trailing column.
                    let ink_width =
                        g.cols.iter().rposition(|bits| *bits != 0).unwrap_or(0) as u32 + 1;
                    (advance - ink_width) * scale / 2
                } else {
                    0
                };
                for col in 0..g.width.min(width.saturating_sub(inset).div_ceil(scale)) {
                    let extra = if bold && col > 0 {
                        g.cols[col as usize - 1]
                    } else {
                        0
                    };
                    let bits = g.cols[col as usize] | extra;
                    for row in 0..font::GLYPH_HEIGHT.min(height.div_ceil(scale)) {
                        if bits & (1 << row) != 0 {
                            let px = inset + col * scale;
                            let py = row * scale;
                            frame.fill_rect(
                                Rect::new(
                                    x + px,
                                    y + py,
                                    scale.min(width - px),
                                    scale.min(height - py),
                                ),
                                tone,
                            );
                        }
                    }
                }
            }
            glyphs.push(GlyphBox {
                rect: Rect::new(x, y, adv, cell_height),
                ch,
            });
            x = x.saturating_add(adv);
        }
    }
    glyphs
}

/// Blends a coverage level between the background and the ink.
///
/// Coverage is the fraction of the pixel the glyph covers; the panel has
/// sixteen tones, so it is quantised to 0..=15 and rounded once, on the
/// mixed value. A full pixel is exactly the ink and an empty one exactly the
/// background, whatever tone the run is drawn in.
fn blend(background: Gray, ink: Gray, coverage: u8) -> Gray {
    let c = u32::from(coverage.min(15));
    let bg = u32::from(background.0);
    let ink = u32::from(ink.0);
    Gray(((bg * (15 - c) + ink * c + 7) / 15) as u8)
}

/// Draws a rendered page's commands into a frame.
///
/// This is the other half of the document path: the renderer decides *what*
/// to draw and *where*, this executes it. It is the same drawing code the
/// paginator path uses, so a book rendered through `DocumentRenderer` and one
/// rasterised straight from a `Page` come out identical.
///
/// Every text run is drawn at **its own** size — the `size_pt` the layout
/// gave it, which is the pixel scale of that text. That is what makes a
/// heading a heading: the layout measures it at twice the body's advance
/// and reserves twice the line height, and the drawing has to agree.
pub fn draw_page(frame: &mut Frame, page: &texet_document_core::RenderedPage) -> Vec<GlyphBox> {
    let dims = frame.dims();
    let mut glyphs = Vec::new();
    for op in &page.ops {
        match op {
            texet_document_core::DrawOp::FillRect { rect, tone } => {
                for y in rect.y..rect.y.saturating_add(rect.height) {
                    for x in rect.x..rect.x.saturating_add(rect.width) {
                        let p = Point::new(x, y);
                        if p.x < dims.width && p.y < dims.height {
                            frame.set(p, Gray(*tone & 0x0F));
                        }
                    }
                }
            }
            texet_document_core::DrawOp::Text {
                rect,
                spans,
                size_pt,
            } => {
                glyphs.extend(draw_spans(
                    frame,
                    dims,
                    spans,
                    rect.x,
                    rect.y,
                    (*size_pt).max(1) as u32,
                    Gray::BLACK,
                ));
            }
            texet_document_core::DrawOp::Image {
                rect,
                pixels,
                width,
                height,
            } => {
                draw_image(frame, *rect, pixels, *width, *height);
            }
        }
    }
    glyphs
}

/// One source pixel's tone — four bits of grey, two pixels per byte, low
/// nibble first.
fn source_tone(pixels: &[u8], width: u32, x: u32, y: u32) -> u32 {
    let index = (y as usize * width as usize + x as usize) / 2;
    let byte = pixels.get(index).copied().unwrap_or(0);
    if x.is_multiple_of(2) {
        u32::from(byte & 0x0F)
    } else {
        u32::from(byte >> 4)
    }
}

/// 16.16 fixed point: one whole unit.
const ONE: u64 = 1 << 16;

/// The centre of destination pixel `d`, in source pixels (16.16).
///
/// The destination pixel's **edges** map to the source's edges, so the whole
/// picture is used and none of it is cropped: destination pixel `d` covers
/// the source range `[d·src/dst, (d+1)·src/dst)` and is sampled at the centre
/// of that range.
fn source_centre(d: u32, dst_len: u32, src_len: u32) -> u64 {
    ((2 * u64::from(d) + 1) * u64::from(src_len) * ONE) / (2 * u64::from(dst_len))
}

/// The filter's radius in source pixels (16.16).
///
/// When the picture is **enlarged**, the radius is one source pixel — the
/// filter interpolates between the neighbours, which is what makes a
/// photograph look like a photograph and not like a mosaic. When it is
/// **reduced**, the radius grows to the destination pixel's own footprint in
/// the source, so every source pixel contributes and the reduction averages
/// instead of aliasing.
fn filter_radius(dst_len: u32, src_len: u32) -> u64 {
    let footprint = (ONE * u64::from(src_len)).div_ceil(u64::from(dst_len));
    footprint.max(ONE)
}

/// The centre of source pixel `i`, in 16.16.
///
/// The filter samples at **centres**: a source pixel stands for the little
/// square around its middle, and the destination pixel's centre is compared
/// with those. Using the pixel's corner instead would shift the whole
/// picture by half a source pixel.
fn source_pixel_centre(i: u32) -> u64 {
    (2 * u64::from(i) + 1) * (ONE / 2)
}

/// The triangle weight of the source pixel at `pos` for a sample at `centre`.
///
/// A triangle filter: the weight falls linearly from the centre to the edge
/// of the support and is zero outside it. It never overshoots, so the result
/// stays between the source's darkest and lightest tones.
fn triangle_weight(pos: u64, centre: u64, radius: u64) -> u64 {
    radius.saturating_sub(pos.abs_diff(centre))
}

/// The source pixels the filter reaches, inclusive.
fn tap_range(centre: u64, radius: u64, src_len: u32) -> (u32, u32) {
    let first = centre.saturating_sub(radius) / ONE;
    let last = ((centre + radius) / ONE).min(u64::from(src_len.saturating_sub(1)));
    (first as u32, last as u32)
}

/// Draws a picture into a rectangle, **sampling** it when the rectangle is
/// not the picture's own size.
///
/// The rectangle is where the picture lands; the width and the height are
/// the picture's own size. When the two agree, the picture is copied pixel
/// for pixel — the old path, unchanged. When they do not, the picture is
/// resampled with a triangle filter: the destination pixel's centre picks the
/// source pixels around it and takes their weighted mean.
///
/// Two properties matter and are the reason for the filter rather than a
/// nearest-neighbour copy:
///
/// * **the mean survives** — a reduction is an average, so the picture does
///   not get brighter or darker as it is scaled;
/// * **nothing overshoots** — a triangle filter cannot produce a tone the
///   source did not have, which matters on a panel with sixteen levels: a
///   ringing edge would show as a grey halo the picture never had.
///
/// The arithmetic is **integer only** (16.16 fixed point): the firmware's
/// dependency graph has to stay empty, and `no_std` has no float
/// arithmetic without a library.
fn draw_image(frame: &mut Frame, rect: Rect, pixels: &[u8], src_w: u32, src_h: u32) {
    if src_w == 0 || src_h == 0 || rect.width == 0 || rect.height == 0 {
        return;
    }
    let dims = frame.dims();

    if rect.width == src_w && rect.height == src_h {
        // The picture's own size: a copy, pixel for pixel.
        for y in 0..src_h {
            for x in 0..src_w {
                let p = Point::new(rect.x + x, rect.y + y);
                if p.x < dims.width && p.y < dims.height {
                    frame.set(p, Gray(source_tone(pixels, src_w, x, y) as u8));
                }
            }
        }
        return;
    }

    let radius_x = filter_radius(rect.width, src_w);
    let radius_y = filter_radius(rect.height, src_h);

    for dy in 0..rect.height {
        let centre_y = source_centre(dy, rect.height, src_h);
        let (y0, y1) = tap_range(centre_y, radius_y, src_h);
        for dx in 0..rect.width {
            let centre_x = source_centre(dx, rect.width, src_w);
            let (x0, x1) = tap_range(centre_x, radius_x, src_w);

            let mut total: u64 = 0;
            let mut weight_sum: u64 = 0;
            for sy in y0..=y1 {
                let wy = triangle_weight(source_pixel_centre(sy), centre_y, radius_y);
                if wy == 0 {
                    continue;
                }
                for sx in x0..=x1 {
                    let wx = triangle_weight(source_pixel_centre(sx), centre_x, radius_x);
                    if wx == 0 {
                        continue;
                    }
                    let w = wx * wy; // 32.32
                    total += w * u64::from(source_tone(pixels, src_w, sx, sy));
                    weight_sum += w;
                }
            }

            // The weighted mean of the source's tones, rounded to the nearest
            // level. A division by zero cannot happen (the weights sum to
            // something), but it is asked for safely rather than assumed.
            let tone = (total + weight_sum / 2)
                .checked_div(weight_sum)
                .unwrap_or(0) as u8;
            let p = Point::new(rect.x + dx, rect.y + dy);
            if p.x < dims.width && p.y < dims.height {
                frame.set(p, Gray(tone));
            }
        }
    }
}

/// Draws a line of text into a frame.
///
/// The interface's panels are labelled, and the interface is not a document —
/// so the text drawing the document renderer uses is exposed on its own.
/// The glyphs come from the same built-in bitmap font, so a panel label and a
/// line of a book are drawn identically.
pub fn draw_text(
    frame: &mut Frame,
    dims: Dimensions,
    text: &str,
    x: u32,
    y: u32,
    scale: u32,
) -> Vec<GlyphBox> {
    draw_text_in(frame, dims, text, x, y, scale, Gray::BLACK)
}

/// Draws a line of text in a given tone.
///
/// The interface needs white text on the inverted status bar, and a document
/// never does — so the tone is a parameter rather than a second drawing
/// routine.
pub fn draw_text_in(
    frame: &mut Frame,
    dims: Dimensions,
    text: &str,
    x: u32,
    y: u32,
    scale: u32,
    tone: Gray,
) -> Vec<GlyphBox> {
    let spans = [texet_document_core::Span::plain(text)];
    draw_spans(frame, dims, &spans, x, y, scale, tone)
}

/// Renders a frame as a binary PGM (P5) image.
///
/// The PGM is what the desktop companion displays, and what a golden-frame
/// test compares.
pub fn frame_to_pgm(frame: &Frame) -> Vec<u8> {
    let dims = frame.dims();
    let mut out = Vec::new();
    out.extend_from_slice(format!("P5\n{} {}\n255\n", dims.width, dims.height).as_bytes());
    for y in 0..dims.height {
        for x in 0..dims.width {
            let g = frame.get(Point::new(x, y)).unwrap_or(Gray::WHITE);
            // 4-bit tone -> 8-bit: 0 is black, 15 is white.
            out.push(g.to_u8());
        }
    }
    out
}

/// Renders a frame as ASCII art, for terminal inspection.
pub fn frame_to_ascii(frame: &Frame) -> String {
    let dims = frame.dims();
    let mut s = String::new();
    for y in 0..dims.height {
        for x in 0..dims.width {
            let g = frame.get(Point::new(x, y)).unwrap_or(Gray::WHITE);
            s.push(match g.0 {
                0..=2 => '#',
                3..=5 => '+',
                6..=9 => '.',
                _ => ' ',
            });
        }
        s.push('\n');
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    use alloc::vec;
    use texet_document_core::{Block, Document, DocumentModel, Renderer, Span};
    use texet_text_layout::{DocumentRenderer, LayoutConfig, Line};

    fn page_with(text: &str) -> Page {
        Page {
            index: 0,
            dims: Dimensions::new(100, 20),
            lines: vec![Line {
                x: 0,
                spans: vec![Span::plain(text)],
                y: 2,
                height: 8,
                size_pt: 2,
            }],
            rules: Vec::new(),
            last: true,
        }
    }

    #[test]
    fn rasterise_marks_ink() {
        let p = page_with("A");
        let r = rasterize_page(&p, Dimensions::new(100, 20));
        assert_eq!(r.glyphs.len(), 1);
        // The 'A' glyph must put ink somewhere.
        let ink = (0..20)
            .flat_map(|y| (0..100).map(move |x| (x, y)))
            .filter(|(x, y)| r.frame.get(Point::new(*x, *y)) == Some(Gray::BLACK))
            .count();
        assert!(ink > 0, "expected ink in the rasterised page");
    }

    fn page_with_scale(text: &str, scale: u16) -> Page {
        let mut page = page_with(text);
        page.lines[0].size_pt = scale;
        page
    }

    /// A Russian line at the body's size must carry **partial coverage**.
    ///
    /// The 1-bit face has exactly two tones; the anti-aliased atlas has the
    /// levels in between, and they are what makes the edge look like an
    /// edge. The text is Russian on purpose: it exercises the Cyrillic
    /// atlas, the punctuation (dashes and quotes) and the rouble sign.
    #[test]
    fn a_russian_line_is_anti_aliased() {
        let text = "Привет, мир! Ёжик — «ёлка», 1 234 567 ₽.";
        let raster = rasterize_page(&page_with_scale(text, 2), Dimensions::new(500, 40));
        let mut levels = [0usize; 16];
        for y in 0..40 {
            for x in 0..500 {
                if let Some(tone) = raster.frame.get(Point::new(x, y)) {
                    levels[usize::from(tone.0)] += 1;
                }
            }
        }
        assert!(levels[0] > 0, "the line has no full ink");
        assert!(levels[15] > 100, "the line has no paper");
        let partial: usize = levels[1..15].iter().sum();
        assert!(
            partial > 100,
            "the Russian line has {partial} partial pixels: it is not anti-aliased"
        );
    }

    /// The interface's labels are drawn at scale 1; they are anti-aliased
    /// too, and the Cyrillic atlas is what the Russian labels use.
    #[test]
    fn a_cyrillic_label_at_scale_one_is_anti_aliased() {
        let raster = rasterize_page(&page_with_scale("Настройки", 1), Dimensions::new(120, 20));
        let mut partial = 0usize;
        for y in 0..20 {
            for x in 0..120 {
                if let Some(tone) = raster.frame.get(Point::new(x, y))
                    && (1..=14).contains(&tone.0)
                {
                    partial += 1;
                }
            }
        }
        assert!(partial > 10, "the label has {partial} partial pixels");
    }

    #[test]
    fn the_clock_colon_keeps_two_solid_dots_and_its_advance() {
        let text = "12:30";
        for scale in [2, 6] {
            let dims = Dimensions::new(font::text_width(text, scale) + 4, 15 * scale + 4);
            let mut frame = Frame::new(dims, PixelFormat::Gray4);
            frame.fill(Gray::WHITE);
            let boxes = draw_text(&mut frame, dims, text, 2, 2, scale);
            let colon = boxes[2].rect;
            assert_eq!(
                colon,
                Rect::new(2 + font::text_width("12", scale), 2, 3 * scale, 15 * scale)
            );
            assert_eq!(boxes[3].rect.x, colon.right());
            for row in 0..colon.height {
                for col in 0..colon.width {
                    let ink = (scale..2 * scale).contains(&col)
                        && ((6 * scale..8 * scale).contains(&row)
                            || (10 * scale..12 * scale).contains(&row));
                    let want = if ink { Gray::BLACK } else { Gray::WHITE };
                    assert_eq!(
                        frame.get(Point::new(colon.x + col, colon.y + row)),
                        Some(want)
                    );
                }
            }
        }
    }

    #[test]
    fn the_search_dot_has_full_contrast_at_small_scales() {
        for scale in [1, 2] {
            let dims = Dimensions::new(3 * scale, 15 * scale);
            let mut frame = Frame::new(dims, PixelFormat::Gray4);
            frame.fill(Gray::BLACK);
            let boxes = draw_text_in(&mut frame, dims, ".", 0, 0, scale, Gray::WHITE);
            assert_eq!(boxes[0].rect.width, dims.width);
            for y in 0..dims.height {
                for x in 0..dims.width {
                    let ink =
                        (scale..2 * scale).contains(&x) && (10 * scale..12 * scale).contains(&y);
                    let want = if ink { Gray::WHITE } else { Gray::BLACK };
                    assert_eq!(frame.get(Point::new(x, y)), Some(want));
                }
            }
        }
    }

    #[test]
    fn clipped_text_matches_the_visible_crop_without_repositioning() {
        // Scale 2 exercises both AA and repaired coverage; 5 uses the ordinary
        // bitmap fallback for the same characters.
        for scale in [2, 5] {
            let dims = Dimensions::new(18 * scale, 16 * scale);
            let mut full = Frame::new(dims, PixelFormat::Gray4);
            full.fill(Gray::WHITE);
            let mut clipped = full.clone();
            let colon_ink_x = 1 + font::text_width("Ж", scale) + if scale == 2 { scale } else { 0 };
            let bounds = Dimensions::new(colon_ink_x + 1, 2 + 11 * scale);
            let boxes = draw_text(&mut full, dims, "Ж:А", 1, 1, scale);
            assert_eq!(draw_text(&mut clipped, bounds, "Ж:А", 1, 1, scale), boxes);
            assert_eq!(
                clipped.get(Point::new(bounds.width - 1, bounds.height - 1)),
                Some(Gray::BLACK)
            );
            for y in 0..dims.height {
                for x in 0..dims.width {
                    let p = Point::new(x, y);
                    let want = if x < bounds.width && y < bounds.height {
                        full.get(p)
                    } else {
                        Some(Gray::WHITE)
                    };
                    assert_eq!(clipped.get(p), want, "scale {scale}, pixel ({x}, {y})");
                }
            }
            let before = clipped.clone();
            draw_text(&mut clipped, dims, ":Ж", u32::MAX, 1, scale);
            draw_text(&mut clipped, dims, "Ж:", 1, u32::MAX, scale);
            assert_eq!(clipped, before);
        }
    }

    #[test]
    fn pgm_header_is_valid() {
        let p = page_with("HI");
        let r = rasterize_page(&p, Dimensions::new(40, 10));
        let pgm = frame_to_pgm(&r.frame);
        assert!(pgm.starts_with(b"P5\n40 10\n255\n"));
        assert_eq!(pgm.len(), 13 + 400);
    }

    /// The bold text must be **visible as bold** — and it must stay readable.
    ///
    /// Bold is a **fake bold**: the same glyph with its strokes thickened by
    /// one base pixel, which is how the factory reader makes a face bold
    /// (`Paint.setFakeBoldText(true)`, `research/simulator/FACTORY-READER-RESOURCES.md`).
    ///
    /// The test used to ask only for "some black and some white" in the
    /// frame. Every page has both — the paper is white and the text is
    /// black — so the assertion held while the bold was a **no-op**: the
    /// cell was filled white and the glyph drawn black, which on a white
    /// page is exactly the plain text, byte for byte (`E-285`).
    ///
    /// The knock-out that replaced the no-op (`E-285`) was legible only
    /// under a magnifier: the word became one solid black band with the
    /// letters knocked out of it in white, and at the body's scale the
    /// letters were too thin to read — a Russian word came out as a black
    /// blob (`E-334`). The four checks below are the ones that can fail.
    #[test]
    fn bold_is_a_thicker_glyph_not_a_knocked_out_block() {
        let mut page = page_with("A");
        page.lines[0].spans[0].style.bold = true;
        let bold = rasterize_page(&page, Dimensions::new(40, 40));
        let plain = rasterize_page(&page_with("A"), Dimensions::new(40, 40));

        // 1. It is not the plain text.
        assert_ne!(
            bold.frame.data(),
            plain.frame.data(),
            "the bold text must not be drawn exactly like the plain text"
        );

        // 2. The bold never **lightens** a stroke. The knock-out did: it
        //    painted the cell black and the letters white, so every stroke
        //    of the plain text became paper in the bold one.
        for y in 0..40u32 {
            for x in 0..40u32 {
                let point = Point::new(x, y);
                if plain.frame.get(point) == Some(Gray::BLACK) {
                    assert_eq!(
                        bold.frame.get(point),
                        Some(Gray::BLACK),
                        "the bold must not lighten the stroke at ({x}, {y})"
                    );
                }
            }
        }

        // 3. The bold carries more ink in total, and **no pixel is
        //    lighter**: fake bold thickens the coverage it already has.
        //    With anti-aliasing the extra ink can be a partial pixel, so the
        //    sum of coverage is the honest measure — the old test looked for
        //    an exact black pixel one base pixel to the left, which was true
        //    only of the 1-bit face.
        let scale = 2;
        let mut plain_ink = 0u32;
        let mut bold_ink = 0u32;
        for y in 0..40u32 {
            for x in 0..40u32 {
                let point = Point::new(x, y);
                let plain_level = u32::from(15 - plain.frame.get(point).unwrap_or(Gray::WHITE).0);
                let bold_level = u32::from(15 - bold.frame.get(point).unwrap_or(Gray::WHITE).0);
                assert!(
                    bold_level >= plain_level,
                    "the bold is lighter than the plain at ({x}, {y})"
                );
                plain_ink += plain_level;
                bold_ink += bold_level;
            }
        }
        assert!(bold_ink > plain_ink, "the bold carries no extra ink");

        // 4. The letter is still a **letter**: the counter of the 'A' —
        //    the hole inside it — is still paper. A letter that had become
        //    a solid block would have no paper left inside its own box.
        let glyph = font::glyph('A');
        let mut paper_inside = 0;
        for y in 2..2 + font::GLYPH_HEIGHT * scale {
            for x in 0..glyph.width * scale {
                if bold.frame.get(Point::new(x, y)) == Some(Gray::WHITE) {
                    paper_inside += 1;
                }
            }
        }
        assert!(
            paper_inside > 0,
            "the bold 'A' has no counter left — it is a block, not a letter"
        );
    }

    /// The whole document path: a parsed document -> drawable pages -> pixels.
    #[test]
    fn a_document_reaches_the_frame() {
        let mut doc = Document::new();
        doc.title = "Test".into();
        doc.blocks.push(Block::Paragraph {
            spans: vec![Span::plain("Hello e-ink")],
        });

        let model = DocumentModel::Reflowable(doc);
        let dims = Dimensions::new(320, 240);
        let renderer = DocumentRenderer::new(LayoutConfig::default());
        let pages = renderer.render(&model, dims).unwrap();
        assert_eq!(pages.len(), 1);
        assert!(!pages[0].ops.is_empty());

        let mut frame = Frame::new(dims, PixelFormat::Gray4);
        frame.fill(Gray::WHITE);
        let glyphs = draw_page(&mut frame, &pages[0]);
        assert!(!glyphs.is_empty(), "the text produced no glyphs");
        assert!(
            glyphs
                .iter()
                .any(|g| g.rect.x < dims.width && g.rect.y < dims.height && g.rect.width > 0),
            "no glyph landed on the page"
        );
    }

    /// A rendered page and a directly rasterised page must agree - the
    /// executor is the same drawing code.
    #[test]
    fn the_executor_and_the_paginator_agree() {
        let mut doc = Document::new();
        doc.blocks.push(Block::Paragraph {
            spans: vec![Span::plain("same page")],
        });
        let dims = Dimensions::new(320, 240);
        let config = LayoutConfig::default();

        let model = DocumentModel::Reflowable(doc.clone());
        let pages = DocumentRenderer::new(config).render(&model, dims).unwrap();
        let mut via_ops = Frame::new(dims, PixelFormat::Gray4);
        via_ops.fill(Gray::WHITE);
        draw_page(&mut via_ops, &pages[0]);

        let laid_out = texet_text_layout::Paginator::new(config).paginate_document(
            &doc,
            dims,
            &texet_text_layout::MonospaceMeasurer { advance: 6 },
        );
        let via_page = rasterize_page(&laid_out[0], dims);

        assert_eq!(via_ops.data(), via_page.frame.data());
    }
}
