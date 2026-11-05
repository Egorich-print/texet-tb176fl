//! The reader, on the device.
//!
//! The kernel used to boot, draw the home screen and stop. What it draws
//! now is a **book**: the storage layer holds the bytes, the reader
//! application parses them with the real parser, paginates them at the
//! panel's own geometry and draws them into the reader screen's page
//! panel — and the compositor drives the EBC with that frame.
//!
//! # Why the book is compiled in
//!
//! The NAND driver does not exist yet: the RK2906 controller's command set
//! is unknown (`Q-002`), so there is nothing on the board to read a book
//! *from*. The store is therefore RAM, and the book is a constant in the
//! image — a **sample**, not a library.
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
use texet_reader_app::{AppError, ReaderApp};
use texet_ram_fs::FileSystem;

/// The built-in book's name on the shelf.
///
/// The extension is not decoration: the format is derived from it, so the
/// book goes through the same "what format is this?" question a book from
/// the NAND would go through.
pub const BOOK_NAME: &str = "tb176fl.md";

/// The built-in book.
const BOOK: &str = include_str!("book.md");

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
}

/// The word the reader is asked to find.
///
/// It is a word the book really contains, so a zero here means the find
/// path is broken rather than that the book lacks the word.
const PROBE_WORD: &str = "NAND";

/// Builds the reader over the RAM store and opens the built-in book.
///
/// The reader is returned **with** the book open, so the caller can draw
/// it and then turn the pages.
pub fn build(dims: Dimensions) -> Result<(ReaderApp, ReaderProbe), AppError> {
    let mut app = ReaderApp::new(FileSystem::new(STORE_BYTES, STORE_FILES), dims);
    app.add_book(BOOK_NAME, BOOK.as_bytes())?;
    app.open(BOOK_NAME)?;

    let frame = app.render_to_frame();
    let probe = ReaderProbe {
        books: app.shelf_len(),
        bytes: BOOK.len(),
        pages: app.page_count(),
        page: app.current_page(),
        contents: app.contents().len(),
        ink_pixels: count_ink(&frame),
        hits: app.search(PROBE_WORD).len(),
    };
    Ok((app, probe))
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
            if let Some(tone) = frame.get(texet_common::Point::new(x, y)) {
                if !tone.is_white() {
                    count += 1;
                }
            }
        }
    }
    count
}
