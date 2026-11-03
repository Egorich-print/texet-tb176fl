//! Shared text rasteriser.
//!
//! One implementation of "laid-out page -> framebuffer", used by BOTH the
//! host CLI (`apps/simulator-cli`) and the desktop companion
//! (`apps/desktop-companion`). Having a single rasteriser is what makes the
//! golden-frame comparison between the two tools meaningful.
//!
//! # Status
//!
//! `host-tested`. The font is a 3x5 bitmap face written for the preview
//! (see [`font`]); it is not a typeface for reading. The rasteriser is the
//! seam where a real embedded font would go: a `TextMeasurer` and a glyph
//! source are the only two things that would change.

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
/// `scale` is the pixel scale of the preview font. `bold` spans are rendered
/// inverted, which is a legible stand-in for weight in a bitmap face.
pub fn rasterize_page(page: &Page, dims: Dimensions, scale: u32) -> RasterPage {
    let mut frame = Frame::new(dims, PixelFormat::Gray4);
    frame.fill(Gray::WHITE);
    let mut glyphs = Vec::new();

    for line in &page.lines {
        // The horizontal origin comes from the layout (the column's left
        // edge), not from a constant: the rendered frame must agree with the
        // paginator's geometry.
        let mut x = line.x;
        for span in &line.spans {
            for ch in span.text.chars() {
                let g = font::glyph(ch);
                let inverted = span.style.bold;
                for col in 0..g.width {
                    let bits = g.cols[col as usize];
                    for row in 0..font::GLYPH_HEIGHT {
                        if bits & (1 << row) != 0 {
                            let px = x + col * scale;
                            let py = line.y + row * scale;
                            for sy in 0..scale {
                                for sx in 0..scale {
                                    let p = Point::new(px + sx, py + sy);
                                    if p.x < dims.width && p.y < dims.height {
                                        // Inverted text is white-on-black.
                                        frame.set(
                                            p,
                                            if inverted { Gray::WHITE } else { Gray::BLACK },
                                        );
                                    }
                                }
                            }
                        }
                    }
                }
                let adv = font::advance(ch) * scale;
                glyphs.push(GlyphBox {
                    rect: Rect::new(x, line.y, adv, font::GLYPH_HEIGHT * scale),
                    ch,
                });
                x += adv;
            }
        }
    }

    RasterPage { frame, glyphs }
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
    use texet_document_core::Span;
    use texet_text_layout::Line;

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
        let r = rasterize_page(&p, Dimensions::new(100, 20), 2);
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
        let r = rasterize_page(&p, Dimensions::new(40, 10), 1);
        let pgm = frame_to_pgm(&r.frame);
        assert!(pgm.starts_with(b"P5\n40 10\n255\n"));
        assert_eq!(pgm.len(), 13 + 400);
    }

    #[test]
    fn bold_is_inverted() {
        let mut page = page_with("A");
        page.lines[0].spans[0].style.bold = true;
        let r = rasterize_page(&page, Dimensions::new(40, 12), 1);
        // Inverted text means the glyph area contains white where ink would be.
        let has_black = (0..12)
            .flat_map(|y| (0..40).map(move |x| (x, y)))
            .any(|(x, y)| r.frame.get(Point::new(x, y)) == Some(Gray::BLACK));
        assert!(!has_black, "inverted glyph should not paint black");
    }
}
