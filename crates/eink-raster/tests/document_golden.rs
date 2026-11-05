//! The whole document path, pinned against a golden frame.
//!
//! This is the end-to-end check of the reader: a **real** document file is
//! parsed, rendered into drawable pages, executed into a frame, and compared
//! byte-for-byte with a committed golden image. If any link in the chain
//! drifts - the parser, the renderer, the executor, the font - this fails.
//!
//! Two pipelines are pinned: the EPUB one and the DOCX one. They share
//! everything except the container — a ZIP holding XHTML against a ZIP
//! holding OOXML — and the DOCX path is the one that runs on the device
//! today, so it is the one that must not drift.
//!
//! The golden is a PGM (P5) of the first page, exactly what the desktop
//! companion displays and what the host CLI writes with `--pgm`.
//!
//! It lives in the **shared corpus** (`tests/golden/`) with its SHA-256
//! sidecar, like every other golden: a frame that is edited on disk without
//! re-blessing must fail, and that only works if the frame and its sidecar
//! are checked by the same code.
mod common;

use common::check_golden;
use texet_common::{Dimensions, Gray};
use texet_document_core::{DocumentModel, Renderer};
use texet_document_formats::{Format, parse};
use texet_eink_core::{Frame, PixelFormat};
use texet_eink_raster::{draw_page, frame_to_pgm};
use texet_text_layout::{DocumentRenderer, LayoutConfig};

const FIXTURE: &str = "../document-formats/tests/fixtures/sample.epub";

#[test]
fn the_epub_sample_renders_to_the_golden_frame() {
    let epub = std::fs::read(FIXTURE).expect("the EPUB fixture");
    let document = parse(&epub, Format::Epub).expect("the EPUB parses");

    // A page small enough to keep the golden image modest - the point is to
    // pin the pipeline, not the device geometry.
    let dims = Dimensions::new(300, 400);
    let renderer = DocumentRenderer::new(LayoutConfig {
        body_size_pt: 1,
        heading_size_pt: 2,
        ..LayoutConfig::default()
    });
    let pages = renderer
        .render(&DocumentModel::Reflowable(document), dims)
        .expect("the document renders");
    assert_eq!(pages.len(), 1, "the fixture is one page");
    assert!(!pages[0].ops.is_empty(), "the page has drawing commands");

    let mut frame = Frame::new(dims, PixelFormat::Gray4);
    frame.fill(Gray::WHITE);
    draw_page(&mut frame, &pages[0]);

    let rendered = frame_to_pgm(&frame);

    // `UPDATE_GOLDEN=1 cargo test -p texet-eink-raster --test document_golden`
    // re-blesses the golden after a deliberate change.
    check_golden("epub-sample", &rendered, dims.width, dims.height);
}

/// The DOCX fixture: a real OOXML package.
const DOCX_FIXTURE: &str = "../../tests/fixtures/sample.docx";

#[test]
fn the_docx_sample_renders_to_the_golden_frame() {
    let docx = std::fs::read(DOCX_FIXTURE).expect("the DOCX fixture");
    let document = parse(&docx, Format::Docx).expect("the DOCX parses");

    // The same geometry as the EPUB golden, so the two frames can be
    // compared by eye.
    let dims = Dimensions::new(300, 400);
    let renderer = DocumentRenderer::new(LayoutConfig {
        body_size_pt: 1,
        heading_size_pt: 2,
        ..LayoutConfig::default()
    });
    let pages = renderer
        .render(&DocumentModel::Reflowable(document), dims)
        .expect("the document renders");
    assert!(!pages.is_empty(), "the document has pages");
    assert!(!pages[0].ops.is_empty(), "the page has drawing commands");

    let mut frame = Frame::new(dims, PixelFormat::Gray4);
    frame.fill(Gray::WHITE);
    draw_page(&mut frame, &pages[0]);

    let rendered = frame_to_pgm(&frame);

    // `UPDATE_GOLDEN=1 cargo test -p texet-eink-raster --test document_golden`
    // re-blesses the golden after a deliberate change.
    check_golden("docx-sample", &rendered, dims.width, dims.height);
}
