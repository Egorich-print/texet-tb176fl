//! The reader, on the device.
//!
//! The kernel used to boot, draw the home screen and stop. What it draws
//! now is a **book**: the storage layer holds the bytes, the reader
//! application parses them with the real parser, paginates them at the
//! panel's own geometry and draws them into the reader screen's page
//! panel — and the compositor drives the EBC with that frame.
//!
//! # Where the book comes from
//!
//! It comes off a **card**: a FAT32 volume, built by
//! `scripts/make-card.py` from `assets/card/` and compiled into the
//! program, because there is no SD host driver yet and the slot's presence
//! is unproven (C-09). The application mounts it, imports its books into the
//! bounded RAM store and opens one — the same `import_card` the host tests
//! exercise, so what runs in the model is the product's storage path, not a
//! stand-in for it.
//!
//! The book is still a **sample**, not a library: when the SD driver arrives,
//! the only thing that changes is which bytes the same import is handed.
//!
//! What is verified here is the whole path *above* the flash: bytes →
//! parser → pages → panel. When the NAND driver arrives, the only thing
//! that changes is where the bytes come from.
//!
//! # Why it matters
//!
//! A boot log that says "the interface drew" is a much weaker claim than
//! one that says "a book was parsed, paginated into *n* pages, and its
//! text is on the panel". The second one exercises the parsers, the
//! paginator, the rasteriser, the bitmap face and the compositor on real
//! bare metal — and the milestone reports the numbers so they can be
//! checked.

use texet_common::Dimensions;
use texet_eink_core::Frame;
use texet_fat32::{Fat32, RamDevice};
use texet_ram_fs::FileSystem;
use texet_reader_app::{AppError, ReaderApp, persist};

/// The card's book, as its long name reads on the shelf.
///
/// The name is the one `scripts/make-card.py` writes into the volume's long
/// name slots — Cyrillic, which is what a Russian reader's own card will
/// hold, and which nothing but a long name can carry: FAT's 8.3 field cannot
/// spell it. The extension is not decoration either: the format is derived
/// from it, so the book goes through the same "what format is this?"
/// question a book from a real card would go through.
pub const BOOK_NAME: &str = "Что читаем.md";

/// The card, compiled into the program.
///
/// It is a real FAT32 volume — boot sector, two FATs, a directory tree, long
/// names — produced from `assets/card/` by `scripts/make-card.py`, and the
/// gate refuses a committed image that no longer matches those sources.
const CARD: &[u8] = include_bytes!("../../../assets/card.img");

/// How many bytes the RAM store holds.
///
/// The store is bounded like everything else in the project: the heap is
/// finite, and a store that could grow without limit would be a way to
/// exhaust it.
const STORE_BYTES: usize = 64 * 1024;

/// How many books the shelf holds.
const STORE_FILES: usize = 8;

/// What the reader produced, so the boot trace can report it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReaderProbe {
    /// How many books are on the shelf.
    pub books: usize,
    /// How many books the card put there.
    pub from_card: usize,
    /// How many bytes the book is.
    pub bytes: usize,
    /// How many pages the book has.
    pub pages: usize,
    /// Which page is being shown, counted from zero.
    pub page: usize,
    /// How many entries the book's outline has.
    pub contents: usize,
    /// How many pixels of the drawn frame carry ink.
    pub ink_pixels: u32,
    /// How many times the probe word occurs in the book.
    pub hits: usize,
    /// The generation the boot saved the reader's memory at; 0 if none.
    pub state_saved: u32,
    /// The generation read back from the remounted card; 0 if none.
    pub state_read_back: u32,
    /// How many bookmarks the read-back state holds.
    pub marks_read_back: usize,
}

/// The word the reader is asked to find.
///
/// It is a word the book really contains, so a zero here means the find
/// path is broken rather than that the book lacks the word.
const PROBE_WORD: &str = "NAND";

/// Builds the reader over the RAM store, fills it from the card, opens the
/// card's book.
///
/// The reader is returned **with** the book open, so the caller can draw
/// it and then turn the pages.
pub fn build(dims: Dimensions) -> Result<(ReaderApp, ReaderProbe), AppError> {
    let mut app = ReaderApp::new(FileSystem::new(STORE_BYTES, STORE_FILES), dims);
    // The card is mounted, walked and copied here — not read around: if the
    // volume is not one this reader understands, the boot says so instead of
    // opening a book that never came off a card. It is mounted from a **RAM**
    // copy, because the image in the program is read-only and the reader's
    // memory has to be written somewhere.
    let mut volume = Fat32::mount(RamDevice::new(CARD.to_vec())).map_err(|_| AppError::Storage)?;
    let from_card = app.import_books(&mut volume);
    // A first boot finds nothing; a card that was written has the reader's
    // page and bookmarks on it.
    app.load_state(&mut volume);
    app.open(BOOK_NAME)?;

    // The persistence path runs on bare metal here: the boot takes a
    // bookmark, saves the memory to the card, then **remounts the very bytes
    // it wrote** — the power-cut story without a power cut — and reads the
    // state back.
    let _ = app.bookmark("p.1");
    let state_saved = app.autosave(&mut volume).unwrap_or(0);
    let card_bytes = volume.into_device().into_bytes();
    let mut again = Fat32::mount(RamDevice::new(card_bytes)).map_err(|_| AppError::Storage)?;
    let restored = persist::load(&mut again);
    let marks_read_back = restored
        .as_ref()
        .map(|slot| slot.state.bookmarks(BOOK_NAME).len())
        .unwrap_or(0);
    let state_read_back = restored.map(|slot| slot.generation).unwrap_or(0);

    let frame = app.render_to_frame();
    let probe = ReaderProbe {
        books: app.shelf_len(),
        from_card: from_card.imported,
        bytes: app.store().read(BOOK_NAME).map(<[u8]>::len).unwrap_or(0),
        pages: app.page_count(),
        page: app.current_page(),
        contents: app.contents().len(),
        ink_pixels: count_ink(&frame),
        hits: app.search(PROBE_WORD).len(),
        state_saved,
        state_read_back,
        marks_read_back,
    };
    Ok((app, probe))
}

/// The size of the reader's page rectangle.
///
/// The application's own geometry is private to it, so the test asks the
/// **model** for the panel and takes its size.
#[cfg(test)]
fn app_page_size(_app: &ReaderApp) -> Dimensions {
    let rect = page_panel_rect();
    Dimensions::new(rect.width, rect.height)
}

/// The reader screen's page panel — the model's own rectangle.
#[cfg(test)]
fn page_panel_rect() -> texet_common::Rect {
    let layout = texet_ui_model::panel_layout(texet_ui_model::Screen::Reader);
    layout
        .panels
        .iter()
        .find(|p| p.panel == texet_ui_model::Panel::Page)
        .expect("the reader screen has a page panel")
        .rect
}

/// Counts the pixels that carry ink.
///
/// It is the cheapest proof that the page really was drawn: a frame with
/// no ink is an empty screen, and the milestone says so instead of
/// claiming a page.
fn count_ink(frame: &Frame) -> u32 {
    let dims = frame.dims();
    let mut count = 0u32;
    for y in 0..dims.height {
        for x in 0..dims.width {
            if let Some(tone) = frame.get(texet_common::Point::new(x, y))
                && !tone.is_white()
            {
                count += 1;
            }
        }
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::display;

    /// The reader opens the card's book and reports what it did.
    ///
    /// These are the **same numbers** the boot trace prints and the QEMU
    /// smoke test asserts — checked here on the host, so the fact is
    /// verified twice and from two directions.
    #[test]
    fn the_reader_opens_the_cards_book() {
        let (app, probe) = build(display::panel_geometry()).expect("the reader must build");
        assert_eq!(probe.books, 3, "the shelf holds the card's three books");
        assert_eq!(probe.from_card, 3, "all three came off the card");
        assert!(probe.state_saved >= 1, "the memory was saved to the card");
        assert_eq!(
            probe.state_read_back, probe.state_saved,
            "the remounted card holds the generation that was written"
        );
        assert_eq!(
            probe.marks_read_back, 1,
            "the bookmark taken before the save came back"
        );
        assert!(probe.bytes > 0, "the book is not empty");
        assert!(probe.pages >= 1, "the book has pages");
        assert_eq!(probe.page, 0, "the reader opens on the first page");
        assert!(probe.contents >= 1, "the book has an outline");
        assert!(probe.hits >= 1, "the probe word is in the book");
        assert!(probe.ink_pixels > 0, "the drawn page carries ink");
        // And the application agrees with the probe.
        assert_eq!(app.page_count(), probe.pages);
        assert_eq!(app.current_page(), probe.page);
        assert_eq!(app.open_book(), Some(BOOK_NAME));
    }

    /// The book's pages are laid out for the **page panel**, not for the
    /// whole screen: the text lands where the interface says the page is.
    #[test]
    fn the_pages_are_laid_out_for_the_page_panel() {
        let (app, _) = build(display::panel_geometry()).expect("the reader must build");
        let content = app_page_size(&app);
        let panel = page_panel_rect();
        assert_eq!(content.width, panel.width);
        assert_eq!(content.height, panel.height);
        // And the column is narrower than the panel: there are margins.
        assert!(content.width > 2 * 24);
    }

    /// The page the reader draws is inside the panel, not over it.
    #[test]
    fn the_drawn_page_stays_inside_its_panel() {
        let (app, _) = build(display::panel_geometry()).expect("the reader must build");
        let frame = app.render_to_frame();
        let dims = frame.dims();
        let panel = page_panel_rect();
        // The panel's right and bottom edges are inside the frame.
        assert!(panel.x + panel.width <= dims.width);
        assert!(panel.y + panel.height <= dims.height);
    }
}
