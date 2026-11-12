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
//! The frames are drawn on the **device's page** — the reader screen's page
//! panel — and at **both** of the reader's text sizes: the device draws its
//! body text at scale 2, and a corpus that carried only scale 1 did not pin
//! the path the device takes.
//!
//! The measurer is the **device's own** — `texet_eink_raster::font::FontMeasurer`,
//! the real bitmap face. The frames used to be laid out with the *monospace*
//! measurer, which is a different implementation with a different metric: the
//! line breaking they pinned was not the line breaking the device does.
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
use texet_text_layout::settings::{ReaderSettings, TextSize};
use texet_text_layout::{DocumentRenderer, LayoutConfig};

use texet_eink_raster::font::FontMeasurer;

/// The rectangle the device lays a book out in — the reader screen's page
/// panel.
fn device_page() -> Dimensions {
    let rect = texet_ui_model::panel_layout(texet_ui_model::Screen::Reader)
        .panels
        .into_iter()
        .find(|p| p.panel == texet_ui_model::Panel::Page)
        .expect("the reader screen has a page panel")
        .rect;
    Dimensions::new(rect.width, rect.height)
}

/// The layout the device lays a page out with, at a given text size.
fn layout(size: TextSize) -> LayoutConfig {
    ReaderSettings::with_size(size).to_layout_config(texet_eink_raster::font::GLYPH_HEIGHT)
}

const FIXTURE: &str = "../document-formats/tests/fixtures/sample.epub";

#[test]
fn the_epub_sample_renders_to_the_golden_frame() {
    let epub = std::fs::read(FIXTURE).expect("the EPUB fixture");
    let document = parse(&epub, Format::Epub).expect("the EPUB parses");

    // The device's own page: the reader screen's page panel.
    let dims = device_page();
    // The device's own measurer and layout — the monospace measurer is a
    // different metric, and the line breaking it produced was not the line
    // breaking the device does.
    let renderer = DocumentRenderer::with_measurer(layout(TextSize::Small), &FontMeasurer);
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
    check_golden("epub-sample-scale1", &rendered, dims.width, dims.height);
}

/// The same book at the device's **default** text size — the scale the
/// reader actually draws its body text at.
#[test]
fn the_epub_sample_renders_to_the_golden_frame_at_the_device_scale() {
    let epub = std::fs::read(FIXTURE).expect("the EPUB fixture");
    let document = parse(&epub, Format::Epub).expect("the EPUB parses");

    let dims = device_page();
    let renderer = DocumentRenderer::with_measurer(layout(TextSize::Normal), &FontMeasurer);
    let pages = renderer
        .render(&DocumentModel::Reflowable(document), dims)
        .expect("the document renders");
    assert!(!pages.is_empty(), "the document has pages");

    let mut frame = Frame::new(dims, PixelFormat::Gray4);
    frame.fill(Gray::WHITE);
    draw_page(&mut frame, &pages[0]);

    check_golden(
        "epub-sample-scale2",
        &frame_to_pgm(&frame),
        dims.width,
        dims.height,
    );
}

/// The DOCX fixture: a real OOXML package.
const DOCX_FIXTURE: &str = "../../tests/fixtures/sample.docx";

#[test]
fn the_docx_sample_renders_to_the_golden_frame() {
    let docx = std::fs::read(DOCX_FIXTURE).expect("the DOCX fixture");
    let document = parse(&docx, Format::Docx).expect("the DOCX parses");

    // The same geometry as the EPUB golden, so the two frames can be
    // compared by eye.
    let dims = device_page();
    let renderer = DocumentRenderer::with_measurer(layout(TextSize::Small), &FontMeasurer);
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
    check_golden("docx-sample-scale1", &rendered, dims.width, dims.height);
}

/// The DOCX book at the device's **default** text size.
#[test]
fn the_docx_sample_renders_to_the_golden_frame_at_the_device_scale() {
    let docx = std::fs::read(DOCX_FIXTURE).expect("the DOCX fixture");
    let document = parse(&docx, Format::Docx).expect("the DOCX parses");

    let dims = device_page();
    let renderer = DocumentRenderer::with_measurer(layout(TextSize::Normal), &FontMeasurer);
    let pages = renderer
        .render(&DocumentModel::Reflowable(document), dims)
        .expect("the document renders");
    assert!(!pages.is_empty(), "the document has pages");

    let mut frame = Frame::new(dims, PixelFormat::Gray4);
    frame.fill(Gray::WHITE);
    draw_page(&mut frame, &pages[0]);

    check_golden(
        "docx-sample-scale2",
        &frame_to_pgm(&frame),
        dims.width,
        dims.height,
    );
}
