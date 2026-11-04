//! The ten benchmark scenarios of mission §10.5.
//!
//! Every scenario produces **two** frames: the panel's state before the
//! update, and the frame after it. The difference between them is what the
//! panel would have to be driven over — the benchmark measures the work, not
//! a difference it made up.
//!
//! The content is the **product's own**: the scenarios are built from the
//! real document pipeline (render → rasterise) and the real interface model,
//! so what is measured is the work the firmware actually does — not a
//! synthetic stand-in that happens to be cheaper.
//!
//! Every scenario is deterministic: no randomness, no clock, no
//! environment. Two runs on the same machine measure the same work.

use texet_common::{Dimensions, Gray, Point, Rect};
use texet_document_core::{Block, Document, DocumentModel, Renderer, Span};
use texet_eink_core::{Frame, PixelFormat, RefreshIntent};
use texet_text_layout::{DocumentRenderer, LayoutConfig, TextMeasurer};

/// The panel's real geometry: 600 × 800, portrait, 4 bpp.
pub const PANEL: Dimensions = Dimensions::new(600, 800);

/// The pixel scale the preview font is drawn at.
const SCALE: u32 = 2;

/// One line of text, in the reader's metrics.
const LINE_HEIGHT: u32 = 13 * SCALE;

/// One scenario: what changes on the panel, and how.
#[derive(Debug, Clone, Copy)]
pub struct Scenario {
    /// The scenario's name, as the mission lists it.
    pub name: &'static str,
    /// What the scenario does, in one line.
    pub description: &'static str,
    /// The panel's state before the update.
    pub before: fn() -> Frame,
    /// The panel's state after the update — this is the work that is timed.
    pub after: fn() -> Frame,
    /// The refresh intent the application would ask for.
    pub intent: RefreshIntent,
}

/// Every scenario, in the mission's order.
pub fn all() -> Vec<Scenario> {
    vec![
        Scenario {
            name: "one-line-update",
            description: "one line of a page of text changes",
            before: || reader_page(0),
            after: || edited_page(),
            intent: RefreshIntent::Interactive,
        },
        Scenario {
            name: "cursor-move",
            description: "the text cursor moves by one character",
            before: || reader_page(0),
            after: || cursor_page(0),
            intent: RefreshIntent::Interactive,
        },
        Scenario {
            name: "text-scroll",
            description: "the view scrolls up by one line",
            before: || reader_page(0),
            after: || scrolled_page(0),
            intent: RefreshIntent::Interactive,
        },
        Scenario {
            name: "menu-open",
            description: "the interface's panel system opens over the reader",
            before: || reader_page(0),
            after: || interface_page(),
            intent: RefreshIntent::Interactive,
        },
        Scenario {
            name: "page-turn",
            description: "the next page of the document is shown",
            before: || reader_page(0),
            after: || reader_page(1),
            intent: RefreshIntent::Quality,
        },
        Scenario {
            name: "image-display",
            description: "a greyscale picture is drawn over the page",
            before: || reader_page(0),
            after: || picture_page(),
            intent: RefreshIntent::Quality,
        },
        Scenario {
            name: "video-sequence",
            description: "a sequence of frames, each a moving object",
            before: || video_frame(0),
            after: || video_frame(1),
            intent: RefreshIntent::Fast,
        },
        Scenario {
            name: "full-refresh",
            description: "every pixel of the screen changes",
            before: || full_white(),
            after: || full_dark(),
            intent: RefreshIntent::Quality,
        },
        Scenario {
            name: "partial-update",
            description: "a small region changes — the status line",
            before: || reader_page(0),
            after: || status_line_page(),
            intent: RefreshIntent::Interactive,
        },
        Scenario {
            name: "grayscale-to-monochrome",
            description: "the same content is thresholded to monochrome",
            before: || picture_page(),
            after: || monochrome_page(),
            intent: RefreshIntent::Quality,
        },
    ]
}

// --- the document -----------------------------------------------------------

/// The paragraphs of the reader's document.
///
/// They are short on purpose: a paragraph that fits on one line makes a
/// "one line of text changes" scenario change exactly one line, which is
/// the smallest change a reader ever makes.
const PARAGRAPHS: &[&str] = &[
    "The teXet TB-176FL is a reader.",
    "It shows documents on electronic paper.",
    "There is no glass in front of the reader.",
    "Nothing on the panel is lit.",
    "So nothing on it costs power to keep.",
    "A refresh takes time.",
    "The panel is driven, phase by phase.",
    "The old image fades into the new one.",
    "It is not replaced by it.",
    "That is the whole reason for the shape of the software.",
    "The compositor keeps track of what changed.",
    "The scheduler decides how much of the panel to disturb.",
    "Everything here is written in Rust.",
    "It runs on a bare-metal ARM processor.",
    "There is no operating system underneath it.",
    "The heap is a bump allocator.",
    "Nothing is ever freed, so nothing is ever allocated twice.",
    "The kernel starts in QEMU, and the same driver runs on the board.",
    "The panel is six hundred pixels wide.",
    "It is eight hundred pixels tall.",
    "Every pixel holds four bits of grey.",
    "A drive code is two bits per phase.",
    "The EBC reads one byte per source word, per phase.",
    "The factory's own kernel does the same thing.",
];

/// The document the reader scenarios show.
fn the_document(edited: bool) -> Document {
    let mut doc = Document::new();
    doc.blocks.push(Block::Heading {
        level: 1,
        spans: vec![Span::plain("The teXet TB-176FL")],
    });
    for (index, text) in PARAGRAPHS.iter().enumerate() {
        // The "edited" variant changes exactly one line — the fourth.
        let text = if edited && index == 3 {
            "It shows documents on electronic paper, slowly."
        } else {
            *text
        };
        doc.blocks.push(Block::Paragraph {
            spans: vec![Span::plain(text)],
        });
    }
    doc
}

/// The rasteriser's own text measurement, so the paginator measures the
/// same way the firmware does.
struct FontMeasurer;

impl TextMeasurer for FontMeasurer {
    fn measure(&self, text: &str, size_pt: u16) -> u32 {
        texet_eink_raster::font::text_width(text, if size_pt == 0 { 1 } else { size_pt as u32 })
    }
}

/// The reader's layout.
fn layout() -> LayoutConfig {
    LayoutConfig {
        body_size_pt: SCALE as u16,
        heading_size_pt: (SCALE * 2) as u16,
        line_height: (texet_eink_raster::font::GLYPH_HEIGHT * SCALE) + 4,
        heading_line_height: (texet_eink_raster::font::GLYPH_HEIGHT * SCALE * 2) + 6,
        margin_left: 24,
        margin_right: 24,
        margin_top: 24,
        margin_bottom: 24,
        ..LayoutConfig::default()
    }
}

/// The document's pages, as the real renderer lays them out.
fn rendered_pages(edited: bool) -> Vec<texet_document_core::RenderedPage> {
    let measurer = FontMeasurer;
    let renderer = DocumentRenderer::with_measurer(layout(), &measurer);
    let model = DocumentModel::Reflowable(the_document(edited));
    renderer.render(&model, PANEL).unwrap_or_default()
}

/// A page of the reader, drawn with the real rasteriser.
fn reader_page(index: usize) -> Frame {
    let pages = rendered_pages(false);
    let mut frame = Frame::new(PANEL, PixelFormat::Gray4);
    frame.fill(Gray::WHITE);
    if let Some(page) = pages.get(index) {
        let _glyphs = texet_eink_raster::draw_page(&mut frame, page);
    }
    frame
}

/// The same page, with one line of it changed.
fn edited_page() -> Frame {
    let pages = rendered_pages(true);
    let mut frame = Frame::new(PANEL, PixelFormat::Gray4);
    frame.fill(Gray::WHITE);
    if let Some(page) = pages.first() {
        let _glyphs = texet_eink_raster::draw_page(&mut frame, page);
    }
    frame
}

/// The reader's page with the text cursor drawn under the first line.
fn cursor_page(index: usize) -> Frame {
    let mut frame = reader_page(index);
    // A caret under the first line — a few pixels, the smallest change an
    // application makes.
    let x = 24 + 6 * SCALE;
    let y = 24 + 3 * LINE_HEIGHT;
    frame.fill_rect(Rect::new(x, y, 2, LINE_HEIGHT), Gray::BLACK);
    frame
}

/// The reader, scrolled up by one line.
///
/// The scroll is a real blit of the real rendered page, offset by a line —
/// which is what a reader does when it scrolls: it moves the content, and
/// the whole screen changes, not just the line that came in.
fn scrolled_page(index: usize) -> Frame {
    let page = reader_page(index);
    let mut frame = Frame::new(PANEL, PixelFormat::Gray4);
    frame.fill(Gray::WHITE);
    frame.blit(&page, 0, -(LINE_HEIGHT as i64));
    frame
}

/// The reader with the device's own interface drawn over it — the "menu".
fn interface_page() -> Frame {
    let mut frame = reader_page(0);
    let layout = texet_ui_model::panel_layout(texet_ui_model::Screen::Home);
    texet_ui_render::render(&layout, &mut frame);
    frame
}

/// A page with a greyscale picture drawn over it.
///
/// The tones are the panel's own four-bit greys, so the picture is something
/// the panel can actually show.
fn picture_page() -> Frame {
    let mut frame = reader_page(0);
    let area = Rect::new(40, 300, 520, 400);
    for row in 0..16u32 {
        for col in 0..16u32 {
            let tone = ((row * 7 + col * 3) % 16) as u8;
            frame.fill_rect(
                Rect::new(
                    area.x + col * (area.width / 16),
                    area.y + row * (area.height / 16),
                    area.width / 16,
                    area.height / 16,
                ),
                Gray(tone),
            );
        }
    }
    frame
}

/// One frame of a "video": a block that moves.
fn video_frame(step: usize) -> Frame {
    let mut frame = Frame::new(PANEL, PixelFormat::Gray4);
    frame.fill(Gray::WHITE);
    let x = 40 + (step as u32) * 17;
    frame.fill_rect(Rect::new(x, 400, 120, 90), Gray::BLACK);
    frame
}

/// The screen, entirely white.
fn full_white() -> Frame {
    let mut frame = Frame::new(PANEL, PixelFormat::Gray4);
    frame.fill(Gray::WHITE);
    frame
}

/// The screen, entirely dark — every pixel differs from [`full_white`].
fn full_dark() -> Frame {
    let mut frame = Frame::new(PANEL, PixelFormat::Gray4);
    frame.fill(Gray::BLACK);
    frame
}

/// The reader with the status line changed at the bottom.
fn status_line_page() -> Frame {
    let mut frame = reader_page(0);
    frame.fill_rect(Rect::new(0, 760, PANEL.width, 40), Gray::WHITE);
    frame.fill_rect(Rect::new(0, 760, PANEL.width, 40), Gray::MID);
    let text = "BAT 87%  WIFI 2  12:41";
    let _glyphs = texet_eink_raster::draw_text_in(&mut frame, PANEL, text, 12, 768, 2, Gray::BLACK);
    frame
}

/// The greyscale picture, thresholded to monochrome.
///
/// The panel is **always** 4 bpp: the "monochrome" mode is a threshold of
/// the greys, not a different frame format. Thresholding into a Mono1 frame
/// would be measuring a format this display cannot show, so the threshold
/// stays in the panel's own format — which is also what the companion's
/// "monochrome" preview mode does.
fn monochrome_page() -> Frame {
    let source = picture_page();
    let mut frame = Frame::new(PANEL, PixelFormat::Gray4);
    frame.fill(Gray::WHITE);
    for y in 0..PANEL.height {
        for x in 0..PANEL.width {
            let p = Point::new(x, y);
            let g = source.get(p).unwrap_or(Gray::WHITE);
            frame.set(
                p,
                if g < Gray::MID {
                    Gray::BLACK
                } else {
                    Gray::WHITE
                },
            );
        }
    }
    frame
}
