//! The golden-frame corpus (mission §20.4).
//!
//! The mission asks for reference images for: **text**, **book pages**,
//! **tables**, **Markdown**, **JSON**, **documents**, **UI components** and
//! **partial updates**. The corpus covers all eight:
//!
//! | golden | what it pins |
//! |---|---|
//! | `hello-scale1` | plain text, at the smallest size |
//! | `epub-sample-scale1` | a book page, through the EPUB pipeline |
//! | `docx-sample-scale1` | a book page, through the DOCX pipeline |
//! | `table-scale1` | a table — the layout engine's row breaking |
//! | `markdown-scale1` | the Markdown parser's output, rendered |
//! | `json-scale1` | the JSON parser's output, rendered |
//! | `csv-scale1` | a CSV file, through the CSV parser and the table layout |
//! | `russian-scale1` | a Russian page — the face's Cyrillic coverage, pinned |
//! | `cyrillic-markdown-scale1` | the Markdown chain, with Cyrillic in it |
//! | `picture` | a PNG, decoded into the panel's own grey |
//! | `ui-home` | the interface's home screen, at the panel's real geometry |
//! | `ui-settings` | another screen, so the layout rules are pinned too |
//! | `ui-reader` | the reader screen — the header and the book in its panel |
//! | `partial-update` | the panel's state after a partial refresh |
//! | `partial-update-plan` | the scheduler's *plan* for that refresh |
//!
//! The last one is a text golden, not an image: what the panel is asked to
//! refresh is as much a part of the behaviour as how it is drawn, and a
//! change in the plan must be as visible as a change in the pixels.
//!
//! # Two scales, because the device draws at the second one
//!
//! Every **text** frame comes twice: `-scale1` at the reader's *small* text
//! size and `-scale2` at the reader's *default* one. The device draws its
//! body text at scale 2 — thirty-pixel glyphs — and the corpus used to carry
//! only scale 1, so a measurer that was wrong above scale 1 passed every one
//! of its frames: **the path the device takes was not pinned at all**.
//! The frames are named after the scale they are drawn at, so a frame's size
//! is visible in its name.
//!
//! # The layout is the reader's own
//!
//! The corpus asks the **reader's settings** for the layout — the same call
//! the firmware and the host preview make — so the line heights follow the
//! text size and a line is always at least as tall as the glyphs it holds.
//!
//! Re-bless the whole corpus with:
//!
//! ```text
//! UPDATE_GOLDEN=1 cargo test -p texet-eink-raster --test golden_corpus
//! ```

mod common;

use texet_common::{Dimensions, Gray, Point, Rect};
use texet_document_core::{
    Block, Cell, Document, DocumentModel, FixedContent, FixedDocument, FixedPage, Renderer, Span,
};
use texet_eink_compositor::Compositor;
use texet_eink_core::{Frame, PixelFormat, RefreshIntent};
use texet_eink_raster::{draw_page, frame_to_pgm};
use texet_eink_simulator::SimulatedPanel;
use texet_text_layout::settings::{ReaderSettings, TextSize};
use texet_text_layout::{DocumentRenderer, LayoutConfig};
use texet_ui_model::{Panel, Screen, panel_layout};

use common::{check_golden, check_golden_text, fixture};

/// The panel's real geometry.
const PANEL: Dimensions = Dimensions::new(600, 800);

/// The rasteriser's own text measurement.
///
/// The **library's** measurer, not a copy of it: a copy is a second
/// implementation that can drift from the one the firmware uses, and this
/// one already had — it ignored the pixel scale, so a heading was measured
/// at the body's width while it was drawn at twice that.
use texet_eink_raster::font::FontMeasurer;

/// The layout the device lays a page out with, at a given text size.
///
/// The corpus asks the **reader's own settings** for the layout, the same
/// call the firmware and `tb176fl-sim` make: the line heights then follow
/// the text size, and a line is always at least as tall as the glyphs it
/// holds.
///
/// It used to build the layout by hand, out of `LayoutConfig::default()`
/// with a few fields changed — and the default's heights were the ones for
/// a smaller face, so a heading at scale 2 (thirty pixels) had a line box
/// of twenty-eight under it and the line ran into the heading.
fn layout(size: TextSize) -> LayoutConfig {
    ReaderSettings::with_size(size).to_layout_config(texet_eink_raster::font::GLYPH_HEIGHT)
}

/// The reader screen's page panel — where the book is laid out.
fn page_panel() -> texet_ui_model::Placement {
    panel_layout(Screen::Reader)
        .panels
        .into_iter()
        .find(|p| p.panel == Panel::Page)
        .expect("the reader screen has a page panel")
}

/// The rectangle the device lays a book out in.
///
/// It is the model's own rectangle, so a frame taken at this size is a page
/// of the device's reader screen and not a page of the host's imagination.
fn device_page() -> Dimensions {
    let rect = page_panel().rect;
    Dimensions::new(rect.width, rect.height)
}

/// Renders a document's first page at the given size and scale.
fn render(document: Document, dims: Dimensions, size: TextSize) -> Frame {
    let measurer = FontMeasurer;
    let renderer = DocumentRenderer::with_measurer(layout(size), &measurer);
    let model = DocumentModel::Reflowable(document);
    let pages = renderer.render(&model, dims).unwrap_or_default();
    let mut frame = Frame::new(dims, PixelFormat::Gray4);
    frame.fill(Gray::WHITE);
    if let Some(page) = pages.first() {
        let _glyphs = draw_page(&mut frame, page);
    }
    frame
}

/// Checks a document's first page against a golden — on the device's page.
fn check_document(name: &str, document: Document, size: TextSize) {
    let dims = device_page();
    let frame = render(document, dims, size);
    check_golden(
        name,
        &frame_to_pgm(&frame),
        frame.dims().width,
        frame.dims().height,
    );
}

/// A document with a table in it.
///
/// The table's cells are short so that the row breaking is visible: a cell
/// that has to wrap changes the height of every row below it.
fn table_document() -> Document {
    let mut doc = Document::new();
    doc.blocks.push(Block::Heading {
        level: 1,
        spans: vec![Span::plain("Memory map")],
    });
    let cell = |text: &str| Cell {
        spans: vec![Span::plain(text)],
        colspan: 1,
    };
    doc.blocks.push(Block::Table {
        header: true,
        rows: vec![
            vec![cell("region"), cell("base"), cell("size")],
            vec![cell("DRAM"), cell("0x60000000"), cell("256 MiB")],
            vec![cell("waveform"), cell("0x6BE00000"), cell("1 MiB")],
            vec![cell("EBC"), cell("0x10114000"), cell("64 KiB")],
        ],
    });
    doc
}

/// A Russian page — the corpus's proof that the face draws Cyrillic.
///
/// The reader is a Russian-market device: the FB2 decoder reads `windows-1251`,
/// the search is Cyrillic-aware, and the text and Markdown readers take
/// UTF-8. A golden frame of Russian text makes "the reader can read Russian"
/// a pinned fact rather than a claim — and a face that lost its Cyrillic
/// coverage would change every pixel of it.
fn russian_document() -> Document {
    let mut document = Document::new();
    document.blocks.push(Block::Heading {
        level: 1,
        spans: vec![Span::plain("Привет, мир")],
    });
    document.blocks.push(Block::Paragraph {
        spans: vec![Span::plain(
            "Электронная книга teXet TB-176FL: экран 600×800, четыре бита на пиксель.",
        )],
    });
    document.blocks.push(Block::Paragraph {
        spans: vec![Span::plain("Ёжик в тумане — ёжик, «ёлка», 1 234 567.")],
    });
    document
}

/// The interface's screen, drawn with the real model and renderer.
fn ui_screen(screen: Screen) -> Frame {
    let layout = panel_layout(screen);
    let mut frame = Frame::new(PANEL, PixelFormat::Gray4);
    frame.fill(Gray::WHITE);
    texet_ui_render::render(&layout, &mut frame);
    frame
}

/// A table, at both of the reader's text sizes.
#[test]
fn golden_table_scale1() {
    check_document("table-scale1", table_document(), TextSize::Small);
}

#[test]
fn golden_table_scale2() {
    check_document("table-scale2", table_document(), TextSize::Normal);
}

/// The Markdown chain, at both of the reader's text sizes.
#[test]
fn golden_markdown_scale1() {
    let document = texet_document_formats::parse(
        &fixture("golden-doc.md"),
        texet_document_formats::Format::Markdown,
    )
    .expect("the Markdown fixture must parse");
    check_document("markdown-scale1", document, TextSize::Small);
}

#[test]
fn golden_markdown_scale2() {
    let document = texet_document_formats::parse(
        &fixture("golden-doc.md"),
        texet_document_formats::Format::Markdown,
    )
    .expect("the Markdown fixture must parse");
    check_document("markdown-scale2", document, TextSize::Normal);
}

/// The JSON chain, at both of the reader's text sizes.
#[test]
fn golden_json_scale1() {
    let document = texet_document_formats::parse(
        &fixture("sample.json"),
        texet_document_formats::Format::Json,
    )
    .expect("the JSON fixture must parse");
    check_document("json-scale1", document, TextSize::Small);
}

#[test]
fn golden_json_scale2() {
    let document = texet_document_formats::parse(
        &fixture("sample.json"),
        texet_document_formats::Format::Json,
    )
    .expect("the JSON fixture must parse");
    check_document("json-scale2", document, TextSize::Normal);
}

/// A CSV file, through the CSV parser and the table layout.
#[test]
fn golden_csv_scale1() {
    let document =
        texet_document_formats::parse(&fixture("sample.csv"), texet_document_formats::Format::Csv)
            .expect("the CSV fixture must parse");
    check_document("csv-scale1", document, TextSize::Small);
}

#[test]
fn golden_csv_scale2() {
    let document =
        texet_document_formats::parse(&fixture("sample.csv"), texet_document_formats::Format::Csv)
            .expect("the CSV fixture must parse");
    check_document("csv-scale2", document, TextSize::Normal);
}

/// A Russian page, at both of the reader's text sizes.
#[test]
fn golden_russian_scale1() {
    check_document("russian-scale1", russian_document(), TextSize::Small);
}

#[test]
fn golden_russian_scale2() {
    check_document("russian-scale2", russian_document(), TextSize::Normal);
}

/// A Cyrillic **Markdown** document - the whole chain at once: the Markdown
/// parser, the layout, the face, the rasteriser.
///
/// The `russian` golden above builds its blocks by hand, so it pins the
/// **face**. This one goes through the parser the reader actually uses, so
/// it pins the *chain*: a Russian book in Markdown has to draw the same way
/// on the device as it does on the host. The bold word in it is a **fake
/// bold** — the same glyph with its strokes thickened by one base pixel,
/// the way the factory's own reader makes a face bold — and that is only
/// visible if every step of the chain agrees: a bold that renders as plain
/// text still produces a frame, and the frame would look almost right.
#[test]
fn golden_russian_markdown_scale1() {
    let document = texet_document_formats::parse(
        &fixture("cyrillic-doc.md"),
        texet_document_formats::Format::Markdown,
    )
    .expect("the Russian Markdown fixture must parse");
    check_document("cyrillic-markdown-scale1", document, TextSize::Small);
}

#[test]
fn golden_russian_markdown_scale2() {
    let document = texet_document_formats::parse(
        &fixture("cyrillic-doc.md"),
        texet_document_formats::Format::Markdown,
    )
    .expect("the Russian Markdown fixture must parse");
    check_document("cyrillic-markdown-scale2", document, TextSize::Normal);
}

/// A PNG, decoded and drawn on the panel.
///
/// The whole chain: a real PNG file, decoded into the panel's own four-bit
/// grey, laid out as a fixed-layout page and drawn.
///
/// A picture page has no text on it, so it has no scale — the frame is the
/// same at either of the reader's text sizes.
#[test]
fn golden_picture() {
    let bytes = fixture("picture.png");
    let image = texet_document_formats::png::decode_png(&bytes).expect("the PNG must decode");
    assert_eq!(image.width, 120);
    assert_eq!(image.height, 90);

    // A fixed-layout page holds the picture's own pixels, and the page's
    // dimensions are the picture's dimensions.
    let dims = Dimensions::new(image.width, image.height);
    let document = FixedDocument {
        title: "picture".into(),
        pages: vec![FixedPage {
            dims,
            content: FixedContent::Image(image.pixels.clone()),
        }],
    };
    let measurer = FontMeasurer;
    let renderer = DocumentRenderer::with_measurer(layout(TextSize::Normal), &measurer);
    let model = DocumentModel::Fixed(document);
    let pages = renderer.render(&model, dims).unwrap();
    assert_eq!(pages.len(), 1);

    let mut frame = Frame::new(dims, PixelFormat::Gray4);
    frame.fill(Gray::WHITE);
    let _glyphs = draw_page(&mut frame, &pages[0]);
    check_golden("picture", &frame_to_pgm(&frame), dims.width, dims.height);
}

#[test]
fn golden_ui_home() {
    let frame = ui_screen(Screen::Home);
    check_golden(
        "ui-home",
        &frame_to_pgm(&frame),
        frame.dims().width,
        frame.dims().height,
    );
}

#[test]
fn golden_ui_settings() {
    let frame = ui_screen(Screen::Settings);
    check_golden(
        "ui-settings",
        &frame_to_pgm(&frame),
        frame.dims().width,
        frame.dims().height,
    );
}

/// The reader screen: the system header at the top and the book in the
/// page panel below it.
///
/// This is the device's own path, in the device's own three steps — the
/// interface's model says where the page panel is, the book's page is laid
/// out in the panel's rectangle, and the page is blitted into the panel
/// (`crates/reader-app/src/lib.rs` does exactly this). Before this frame
/// existed, nothing pinned the reader screen at all: the corpus had the
/// home screen and the settings screen, and the one the reader actually
/// spends its life in was not among them.
#[test]
fn golden_ui_reader() {
    let frame = ui_reader();
    check_golden(
        "ui-reader",
        &frame_to_pgm(&frame),
        frame.dims().width,
        frame.dims().height,
    );
}

/// The reader screen, with a page of the book in its page panel.
fn ui_reader() -> Frame {
    let layout = panel_layout(Screen::Reader);
    let mut frame = Frame::new(PANEL, PixelFormat::Gray4);
    frame.fill(Gray::WHITE);
    texet_ui_render::render(&layout, &mut frame);

    // The book's page, laid out in the panel's own rectangle.
    let rect = page_panel().rect;
    let dims = Dimensions::new(rect.width, rect.height);
    let page = render(reader_book(), dims, TextSize::Normal);

    // And then blitted into the panel, as the device does.
    for y in 0..dims.height {
        for x in 0..dims.width {
            let Some(tone) = page.get(Point::new(x, y)) else {
                continue;
            };
            let dst = Point::new(rect.x + x, rect.y + y);
            if dst.x < PANEL.width && dst.y < PANEL.height {
                frame.set(dst, tone);
            }
        }
    }
    frame
}

/// The book the reader screen shows.
///
/// Russian, because the reader is a Russian-market device: the face's
/// Cyrillic coverage is pinned here on the screen the reader opens.
fn reader_book() -> Document {
    let mut document = Document::new();
    document.blocks.push(Block::Heading {
        level: 1,
        spans: vec![Span::plain("Глава первая")],
    });
    document.blocks.push(Block::Paragraph {
        spans: vec![Span::plain(
            "Электронная книга teXet TB-176FL: экран 600×800, четыре бита на пиксель.",
        )],
    });
    document.blocks.push(Block::Paragraph {
        spans: vec![Span::plain("Ёжик в тумане — ёжик, «ёлка», 1 234 567.")],
    });
    document
}

/// A partial refresh, pinned twice: as the panel's resulting state, and as
/// the plan that produced it.
///
/// The plan is what the *panel* is asked to do; the image is what the reader
/// ends up seeing. A change in either is a change in behaviour.
#[test]
fn golden_partial_update() {
    // The reader, and then the reader with a word changed: the old word is
    // erased (black → white) and the new one is drawn a little further
    // along (white → black). That gives **two disjoint runs** of changed
    // pixels on every scanline — which is the case the diff's banding has
    // to get right, and the case where the refresh region is the *bounding
    // box* of the change rather than the change itself.
    let before = {
        let mut frame = Frame::new(PANEL, PixelFormat::Gray4);
        frame.fill(Gray::WHITE);
        frame.fill_rect(Rect::new(24, 60, 136, 26), Gray::BLACK);
        frame
    };
    let after = {
        let mut frame = before.clone();
        frame.fill_rect(Rect::new(100, 60, 40, 26), Gray::WHITE);
        frame.fill_rect(Rect::new(160, 60, 16, 26), Gray::BLACK);
        frame
    };

    let mut compositor = Compositor::new(SimulatedPanel::new(PANEL), PANEL, PixelFormat::Gray4);
    compositor.set_phase_counts(texet_eink_simulator::vendor_phase_counts(22));
    compositor.panel_mut().set_image(&before);
    compositor
        .frame_mut()
        .data_mut()
        .copy_from_slice(after.data());

    let plan = compositor.plan(RefreshIntent::Interactive);
    assert!(plan.update_possible, "the partial refresh must be possible");
    // The region is the bounding box of the two runs: 100..140 and 160..176.
    assert_eq!(
        plan.region,
        Rect::new(100, 60, 76, 26),
        "the refresh must cover the bounding box of the change"
    );
    // The changed pixels are the two runs, not the box between them:
    // 40 columns erased plus 16 drawn, over 26 scanlines.
    assert_eq!(
        plan.changed_pixels,
        (40 + 16) * 26,
        "the changed-pixel count must be the changed pixels, not the region's area"
    );
    assert!(
        plan.changed_pixels < plan.driven_pixels,
        "the region is driven over more than changed — that is the point of the bounding box"
    );

    // The plan, as data.
    let plan_text = format!(
        "mode={:?}\nregion={}x{}+{}+{}\nchanged_pixels={}\ndriven_pixels={}\nestimated_ms={}\nescalated_to_full={}\nupdate_possible={}\n",
        plan.mode,
        plan.region.width,
        plan.region.height,
        plan.region.x,
        plan.region.y,
        plan.changed_pixels,
        plan.driven_pixels,
        plan.estimated_ms,
        plan.escalated_to_full,
        plan.update_possible,
    );
    check_golden_text("partial-update-plan", &plan_text);

    // The panel's state after the refresh.
    let mut compositor = Compositor::new(SimulatedPanel::new(PANEL), PANEL, PixelFormat::Gray4);
    compositor.set_phase_counts(texet_eink_simulator::vendor_phase_counts(22));
    compositor.panel_mut().set_image(&before);
    // The glass holds the previous page, and the driver carries its tones:
    // the simulator's rules are differential, so a panel that still believes
    // the empty page it started with would read every pixel as changed.
    compositor.backend_mut().seed(&before);
    compositor
        .frame_mut()
        .data_mut()
        .copy_from_slice(after.data());
    compositor
        .refresh(RefreshIntent::Interactive)
        .expect("the refresh must run");
    let panel = compositor.backend().to_pgm();
    check_golden("partial-update", &panel, PANEL.width, PANEL.height);
}
