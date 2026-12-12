//! The reader's page rectangle is **pinned**.
//!
//! The device lays a book out in the reader screen's page panel, and the
//! host preview (`tb176fl-sim`) lays it out in the same rectangle. That is
//! not a detail: the preview used to lay the book out over the whole
//! panel, which is 16 px wider and 64 px taller, so the lines broke
//! differently, a page held one line more, and "page 3" of the preview was
//! not "page 3" of the book (E-348).
//!
//! So the rectangle is written down here. If the interface model's geometry
//! changes, this test fails — and whoever changes it has to say so, because
//! the numbers below are the numbers the glass is laid out with.

use texet_common::Dimensions;
use texet_ui_model::{
    GUTTER, HEADER_HEIGHT, MARGIN, PANEL_HEIGHT, PANEL_WIDTH, Panel, Screen, panel_layout,
};

/// The panel the device has.
const PANEL: Dimensions = Dimensions::new(600, 800);

fn reader_page() -> texet_common::Rect {
    panel_layout(Screen::Reader)
        .panels
        .iter()
        .find(|p| p.panel == Panel::Page)
        .map(|p| p.rect)
        .expect("the reader screen has a page panel")
}

#[test]
fn the_reader_page_is_where_the_book_is_laid_out() {
    let page = reader_page();
    assert_eq!(page.x, MARGIN, "the page starts on the page margin");
    assert_eq!(
        page.y,
        HEADER_HEIGHT + GUTTER,
        "the page starts below the header and its gutter"
    );
    assert_eq!(
        page.width,
        PANEL_WIDTH - 2 * MARGIN,
        "the page is the panel less one margin on each side"
    );
    assert_eq!(
        page.height,
        PANEL_HEIGHT - (HEADER_HEIGHT + GUTTER + MARGIN),
        "the page is the panel less the header, its gutter and the bottom margin"
    );
}

#[test]
fn the_page_fits_the_panel_with_its_margins() {
    let page = reader_page();
    assert!(
        page.x + page.width + 8 <= PANEL.width,
        "the page and its right margin must fit the panel"
    );
    assert!(
        page.y + page.height + 8 <= PANEL.height,
        "the page and its bottom margin must fit the panel"
    );
}

#[test]
fn the_page_area_is_the_same_for_every_panel_size() {
    // The layout is computed from whatever size it is given, so the host
    // preview and the firmware agree **by construction** — the preview asks
    // the model for the rectangle and lays the book out in it.
    for (width, height) in [(600u32, 800u32), (1200, 1600), (300, 400)] {
        let layout = texet_ui_model::layout(Screen::Reader, Dimensions::new(width, height));
        let page = layout
            .panels
            .iter()
            .find(|p| p.panel == Panel::Page)
            .map(|p| p.rect)
            .expect("the reader screen has a page panel");
        // The page keeps the **same margins as the rest of the interface**:
        // one scale, so the reader cannot drift away from the screens around
        // it (`texet_ui_model::{MARGIN, GUTTER, HEADER_HEIGHT}`).
        assert_eq!(
            page.x,
            texet_ui_model::MARGIN,
            "the page starts on the page margin"
        );
        assert_eq!(
            page.width,
            width - 2 * texet_ui_model::MARGIN,
            "the page ends on the page margin"
        );
        assert_eq!(
            page.y,
            texet_ui_model::HEADER_HEIGHT + texet_ui_model::GUTTER,
            "the page starts under the header and its gutter"
        );
        assert_eq!(
            page.height,
            height
                - (texet_ui_model::HEADER_HEIGHT + texet_ui_model::GUTTER + texet_ui_model::MARGIN),
            "the page ends on the bottom margin"
        );
    }
}
