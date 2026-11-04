//! The whole document path, pinned against a golden frame.
//!
//! This is the end-to-end check of the reader: a **real** EPUB file is
//! parsed, rendered into drawable pages, executed into a frame, and compared
//! byte-for-byte with a committed golden image. If any link in the chain
//! drifts - the parser, the renderer, the executor, the font - this fails.
//!
//! The golden is a PGM (P5) of the first page, exactly what the desktop
//! companion displays and what the host CLI writes with `--pgm`.
use texet_common::{Dimensions, Gray};
use texet_document_core::{DocumentModel, Renderer};
use texet_document_formats::{Format, parse};
use texet_eink_core::{Frame, PixelFormat};
use texet_eink_raster::{draw_page, frame_to_pgm};
use texet_text_layout::{DocumentRenderer, LayoutConfig};

const FIXTURE: &str = "../document-formats/tests/fixtures/sample.epub";
const GOLDEN: &str = "tests/golden/epub-sample.pgm";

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
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        std::fs::write(GOLDEN, &rendered).expect("the golden is written");
        eprintln!("golden re-blessed: {GOLDEN} ({} bytes)", rendered.len());
        return;
    }

    let golden = std::fs::read(GOLDEN).expect("the golden frame");
    assert_eq!(
        rendered.len(),
        golden.len(),
        "the rendered page changed size"
    );
    assert_eq!(
        rendered, golden,
        "the rendered page drifted from the golden"
    );
}
