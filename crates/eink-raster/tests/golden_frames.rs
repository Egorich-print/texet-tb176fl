//! The plain-text golden frame.
//!
//! The rest of the corpus is in `golden_corpus.rs`; this one stays separate
//! because it is the *smallest* possible frame, and it is the first thing
//! anyone should read to understand what a golden frame is.

mod common;

use texet_common::Dimensions;
use texet_document_core::{Block, Document, Span};
use texet_eink_raster::{frame_to_pgm, rasterize_page};
use texet_text_layout::{LayoutConfig, Paginator};

use common::check_golden;

/// The rasteriser's own text measurement — the **library's** measurer, not
/// a copy of it. A copy is a second implementation that can drift from the
/// one the firmware uses.
use texet_eink_raster::font::FontMeasurer;

fn render_frame() -> Vec<u8> {
    let mut doc = Document::new();
    doc.blocks.push(Block::Paragraph {
        spans: vec![Span::plain("Hello, world!")],
    });
    doc.blocks.push(Block::Paragraph {
        spans: vec![Span::plain("Second line of golden fixture.")],
    });
    let measurer = FontMeasurer;
    let paginator = Paginator::new(LayoutConfig {
        body_size_pt: 1,
        heading_size_pt: 2,
        margin_left: 4,
        margin_right: 4,
        margin_top: 4,
        margin_bottom: 4,
        ..LayoutConfig::default()
    });
    let pages = paginator.paginate_document(&doc, Dimensions::new(160, 80), &measurer);
    let r = rasterize_page(&pages[0], Dimensions::new(160, 80));
    frame_to_pgm(&r.frame)
}

#[test]
fn golden_hello_frame() {
    check_golden("hello", &render_frame(), 160, 80);
}
