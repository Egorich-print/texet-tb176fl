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
/// `bold` spans are rendered inverted, which is a legible stand-in for
/// weight in a bitmap face.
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

/// The opposite tone — white on black, black on white.
fn invert(tone: Gray) -> Gray {
    if tone == Gray::WHITE {
        Gray::BLACK
    } else {
        Gray::WHITE
    }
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
    for span in spans {
        for ch in span.text.chars() {
            let g = font::glyph(ch);
            let inverted = span.style.bold;
            // A bold span is **the glyph knocked out of a filled cell**:
            // the cell takes the ink tone and the glyph is drawn in the
            // opposite one - white on black on a white page.
            //
            // It used to be the other way round: the cell was filled with
            // the *opposite* tone (white) and the glyph was drawn in the
            // ink (black). On a white page that is **nothing at all** - a
            // white block under a black glyph - and the rendered page came
            // out byte-for-byte the page of the same text without the
            // bold. The test that pinned it only asked for "some black and
            // some white", which every page has, so the no-op passed the
            // gate.
            let ink = if inverted { invert(tone) } else { tone };
            if inverted {
                // The cell is the glyph's **advance**, not just its ink: the
                // extra column is the gap after the letter, and filling it
                // makes a bold *word* one continuous band instead of a row
                // of separate badges.
                for col in 0..g.width + 1 {
                    for row in 0..font::GLYPH_HEIGHT {
                        let px = x + col * scale;
                        let py = y + row * scale;
                        for sy in 0..scale {
                            for sx in 0..scale {
                                let p = Point::new(px + sx, py + sy);
                                if p.x < dims.width && p.y < dims.height {
                                    frame.set(p, tone);
                                }
                            }
                        }
                    }
                }
            }
            for col in 0..g.width {
                let bits = g.cols[col as usize];
                for row in 0..font::GLYPH_HEIGHT {
                    if bits & (1 << row) != 0 {
                        let px = x + col * scale;
                        let py = y + row * scale;
                        for sy in 0..scale {
                            for sx in 0..scale {
                                let p = Point::new(px + sx, py + sy);
                                if p.x < dims.width && p.y < dims.height {
                                    frame.set(p, ink);
                                }
                            }
                        }
                    }
                }
            }
            let adv = font::advance(ch) * scale;
            glyphs.push(GlyphBox {
                rect: Rect::new(x, y, adv, font::GLYPH_HEIGHT * scale),
                ch,
            });
            x += adv;
        }
    }
    glyphs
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
                // The image is 4 bpp grey, two pixels per byte, low nibble
                // first - the same packing the compositor uses.
                for y in 0..*height {
                    for x in 0..*width {
                        let idx = (y as usize * *width as usize + x as usize) / 2;
                        let byte = pixels.get(idx).copied().unwrap_or(0);
                        let tone = if x % 2 == 0 { byte & 0x0F } else { byte >> 4 };
                        let tx = rect.x + x;
                        let ty = rect.y + y;
                        let p = Point::new(tx, ty);
                        if p.x < dims.width && p.y < dims.height {
                            frame.set(p, Gray(tone));
                        }
                    }
                }
            }
        }
    }
    glyphs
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

    #[test]
    fn pgm_header_is_valid() {
        let p = page_with("HI");
        let r = rasterize_page(&p, Dimensions::new(40, 10));
        let pgm = frame_to_pgm(&r.frame);
        assert!(pgm.starts_with(b"P5\n40 10\n255\n"));
        assert_eq!(pgm.len(), 13 + 400);
    }

    /// The bold text must be **visible as bold**.
    ///
    /// Bold is a legible stand-in for weight in a bitmap face: the glyph's
    /// cell is filled with the ink tone and the glyph itself is drawn in the
    /// opposite one — white on black on a white page.
    ///
    /// The test used to ask only for "some black and some white" in the
    /// frame. Every page has both — the paper is white and the text is
    /// black — so the assertion held while the bold was a **no-op**: the
    /// cell was filled white and the glyph drawn black, which on a white
    /// page is exactly the plain text, byte for byte. The two checks below
    /// are the ones that can fail.
    #[test]
    fn bold_is_white_on_a_black_block() {
        let mut page = page_with("A");
        page.lines[0].spans[0].style.bold = true;
        let bold = rasterize_page(&page, Dimensions::new(40, 40));
        let plain = rasterize_page(&page_with("A"), Dimensions::new(40, 40));

        assert_ne!(
            bold.frame.data(),
            plain.frame.data(),
            "the bold text must not be drawn exactly like the plain text"
        );

        // Inside the glyph's cell the bold frame is exactly the **inverse**
        // of the plain one: the cell is filled with the ink and the glyph's
        // own strokes are knocked out of it. The cell is the glyph's box,
        // which is narrower than its advance - the gap after the letter
        // stays paper.
        let glyph = font::glyph('A');
        let scale = 2;
        // The cell is the glyph's advance: the ink plus the gap after it,
        // so a bold word is one continuous band.
        let cell_width = (glyph.width + 1) * scale;
        let cell_height = font::GLYPH_HEIGHT * scale;
        for y in 2..2 + cell_height {
            for x in 0..cell_width {
                let point = Point::new(x, y);
                let bold_tone = bold.frame.get(point).unwrap();
                let plain_tone = plain.frame.get(point).unwrap();
                let expected = if plain_tone == Gray::BLACK {
                    Gray::WHITE
                } else {
                    Gray::BLACK
                };
                assert_eq!(
                    bold_tone, expected,
                    "the bold cell must be the inverse of the plain text at ({x}, {y})"
                );
            }
        }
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
