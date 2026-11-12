//! The plain-text golden frame.
//!
//! The rest of the corpus is in `golden_corpus.rs`; this one stays separate
//! because it is the *plainest* possible frame, and it is the first thing
//! anyone should read to understand what a golden frame is.
//!
//! It comes in the two sizes the reader has: the small text size (scale 1)
//! and the default one (scale 2 — thirty-pixel glyphs, which is what the
//! device draws). The page is twice as big at the second scale, so the text
//! fills the same share of it. It is big enough for both of its paragraphs
//! at the reader's own margins — a frame that shows one line is not worth
//! looking at.

mod common;

use texet_common::Dimensions;
use texet_document_core::{Block, Document, Span};
use texet_eink_raster::{frame_to_pgm, rasterize_page};
use texet_text_layout::settings::{ReaderSettings, TextSize};
use texet_text_layout::{LayoutConfig, Paginator};

use common::check_golden;

/// The rasteriser's own text measurement — the **library's** measurer, not
/// a copy of it. A copy is a second implementation that can drift from the
/// one the firmware uses.
use texet_eink_raster::font::FontMeasurer;

/// The layout the reader lays a page out with, at a given text size.
fn layout(size: TextSize) -> LayoutConfig {
    ReaderSettings::with_size(size).to_layout_config(texet_eink_raster::font::GLYPH_HEIGHT)
}

fn render_frame(dims: Dimensions, size: TextSize) -> Vec<u8> {
    let mut doc = Document::new();
    doc.blocks.push(Block::Paragraph {
        spans: vec![Span::plain("Hello, world!")],
    });
    doc.blocks.push(Block::Paragraph {
        spans: vec![Span::plain("Second line of golden fixture.")],
    });
    let measurer = FontMeasurer;
    let paginator = Paginator::new(layout(size));
    let pages = paginator.paginate_document(&doc, dims, &measurer);
    let r = rasterize_page(&pages[0], dims);
    frame_to_pgm(&r.frame)
}

/// The smallest frame in the corpus, at the reader's smallest text size.
#[test]
fn golden_hello_frame() {
    check_golden(
        "hello-scale1",
        &render_frame(Dimensions::new(240, 120), TextSize::Small),
        240,
        120,
    );
}

/// The same frame at the reader's **default** text size — the scale the
/// device draws its body text at.
#[test]
fn golden_hello_frame_at_the_device_scale() {
    check_golden(
        "hello-scale2",
        &render_frame(Dimensions::new(480, 240), TextSize::Normal),
        480,
        240,
    );
}
