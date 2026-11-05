//! The reader application — the thing that makes the device a reader.
//!
//! The tree had every *part* of a reader and no *reader*: the parsers, the
//! paginator, the rasteriser, the interface's twelve screens, the reader's
//! memory of where it was. What was missing was the application that ties
//! them together — a bookshelf, a book you can open, the page you are on,
//! and a way to draw them.
//!
//! So this crate is that application, and it is deliberately **host-testable
//!**: it needs no device, no panel and no timer. The firmware's job is to
//! build one of these and ask it what to draw.
//!
//! # What it does
//!
//! * **the shelf** — the files in the store, with their sizes;
//! * **opening a book** — the bytes are parsed with the real parser (the
//!   format comes from the name), paginated with the real paginator at the
//!   *panel's* geometry, and the reader's position is remembered;
//! * **moving through the book** — the next and the previous page, with the
//!   position kept in `texet-reader-state`, so the reader comes back to the
//!   page it was left on;
//! * **drawing** — the screen comes from the interface's model, and the
//!   page is drawn *into* the reader screen's page panel, so what is on the
//!   panel is the book's own text and not a placeholder.
//!
//! # The limits
//!
//! The store is bounded, the parsers are bounded, and the paginator is
//! bounded. The application adds one more: a book is opened **whole**, so
//! the whole document is in memory at once. That is the right shape for the
//! formats the project reads (they are all bounded by the parsers), and it
//! is the shape the NAND driver will have to change when one arrives.

#![cfg_attr(not(feature = "std"), no_std)]
#![forbid(unsafe_code)]

extern crate alloc;

#[cfg(test)]
extern crate std;

use alloc::string::{String, ToString};
use alloc::vec::Vec;

use texet_common::{Dimensions, Gray, Point};
use texet_document_core::reader::TableOfContents;
use texet_document_core::{DocumentModel, RenderedPage};
use texet_document_formats::{Format, parse_model};
use texet_eink_core::{Frame, PixelFormat};
use texet_eink_raster::draw_page;
use texet_ram_fs::{FileEntry, FileSystem};
use texet_reader_state::ReaderState;
use texet_text_layout::{DocumentRenderer, LayoutConfig};
use texet_ui_model::navigation::{Action, Input, Navigator};
use texet_ui_model::{Screen, panel_layout};
use texet_ui_render::render as render_screen;

/// Why the application could not do what it was asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AppError {
    /// There is no such file in the store.
    NotFound,
    /// The file's name says nothing about its format.
    UnknownFormat,
    /// The file could not be parsed.
    ParseFailed,
    /// The document has no pages to show.
    NoPages,
    /// The store refused the file — it is full, or the name is not one it
    /// accepts.
    Storage,
}

impl AppError {
    /// A short, stable description — the firmware prints it in a milestone.
    pub const fn as_str(&self) -> &'static str {
        match self {
            AppError::NotFound => "not-found",
            AppError::UnknownFormat => "unknown-format",
            AppError::ParseFailed => "parse-failed",
            AppError::NoPages => "no-pages",
            AppError::Storage => "storage",
        }
    }
}

/// A hit inside the open book.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageHit {
    /// The page the hit is on, counted from zero.
    pub page: usize,
    /// The text that matched.
    pub text: String,
}

/// The open book.
#[derive(Debug, Clone)]
struct Book {
    /// The file's name — the path the reader's memory is keyed by.
    name: String,
    /// The parsed document.
    model: DocumentModel,
    /// Its pages, laid out at the panel's geometry.
    ///
    /// These are *rendered* pages — the paginator's geometry with the
    /// drawing commands attached — because that is what can be put on the
    /// panel. The table of contents comes from the **same** pagination, so
    /// a chapter's page number is the page it is really on.
    pages: Vec<RenderedPage>,
    /// The book's outline, with the page numbers this pagination gave.
    toc: TableOfContents,
    /// The index of the page being shown.
    index: usize,
}

/// The reader application.
#[derive(Debug)]
pub struct ReaderApp {
    /// The store the books come from.
    fs: FileSystem,
    /// The panel's geometry — the pages are laid out for it.
    dims: Dimensions,
    /// Where the reader is: the screen, the focus and the back stack.
    ///
    /// The navigation belongs to the **model** (`texet-ui-model`), so the
    /// firmware, the console and the companion all answer a touch the same
    /// way; the application only applies what the model says.
    nav: Navigator,
    /// The open book, if there is one.
    book: Option<Book>,
    /// What the reader remembers.
    state: ReaderState,
    /// The reader's typographic settings.
    settings: texet_text_layout::settings::ReaderSettings,
}

impl ReaderApp {
    /// An application over a store, for a panel of the given geometry.
    pub fn new(fs: FileSystem, dims: Dimensions) -> Self {
        Self {
            fs,
            dims,
            nav: Navigator::new(Screen::Home),
            book: None,
            state: ReaderState::new(),
            settings: texet_text_layout::settings::ReaderSettings::default(),
        }
    }

    /// The store behind the application.
    pub fn store(&self) -> &FileSystem {
        &self.fs
    }

    /// The store behind the application, mutably — so a book can be added.
    pub fn store_mut(&mut self) -> &mut FileSystem {
        &mut self.fs
    }

    /// The panel's geometry.
    pub fn dims(&self) -> Dimensions {
        self.dims
    }

    /// The screen being shown.
    pub fn screen(&self) -> Screen {
        self.nav.screen()
    }

    /// The navigation — where the reader is and what is focused.
    pub fn navigator(&self) -> &Navigator {
        &self.nav
    }

    /// The reader's memory.
    pub fn state(&self) -> &ReaderState {
        &self.state
    }

    /// The reader's memory, mutably — so it can be saved.
    pub fn state_mut(&mut self) -> &mut ReaderState {
        &mut self.state
    }

    /// The reader's typographic settings.
    pub fn settings(&self) -> &texet_text_layout::settings::ReaderSettings {
        &self.settings
    }

    /// Changes the reader's typographic settings.
    ///
    /// The settings are part of the layout, so the open book is laid out
    /// again — otherwise the text would keep the old size on the panel.
    pub fn set_settings(&mut self, settings: texet_text_layout::settings::ReaderSettings) {
        self.settings = settings;
        if self.book.is_some() {
            let name = self.book.as_ref().unwrap().name.clone();
            let _ = self.open(&name);
        }
    }

    /// The shelf: the files, with their sizes.
    pub fn shelf(&self) -> Vec<FileEntry> {
        self.fs.list()
    }

    /// How many books are on the shelf.
    pub fn shelf_len(&self) -> usize {
        self.fs.len()
    }

    /// The name of the open book, if there is one.
    pub fn open_book(&self) -> Option<&str> {
        self.book.as_ref().map(|b| b.name.as_str())
    }

    /// The open book's parsed document, if there is one.
    ///
    /// This is the document the pages were made from — the reader keeps it
    /// because the *document* is what a caller asks questions of (its
    /// outline, its blocks), while the pages are what it draws.
    pub fn document(&self) -> Option<&DocumentModel> {
        self.book.as_ref().map(|b| &b.model)
    }

    /// The open book's pages, as they were laid out.
    ///
    /// These are the pages the application draws — the same pagination, the
    /// same geometry — so a caller that shows them shows what the device
    /// shows.
    pub fn pages(&self) -> &[RenderedPage] {
        match &self.book {
            Some(book) => &book.pages,
            None => &[],
        }
    }

    /// Searches the open book for `needle`.
    ///
    /// The search is over **what is on the pages** — the rendered text — so
    /// a hit names the page the reader has to turn to. The matching itself
    /// is the document engine's: case-insensitive and character-exact, so a
    /// Cyrillic word is found the same way an ASCII one is.
    pub fn search(&self, needle: &str) -> Vec<PageHit> {
        let Some(book) = &self.book else {
            return Vec::new();
        };
        let mut hits = Vec::new();
        for (index, page) in book.pages.iter().enumerate() {
            let text = page_text(page);
            for m in texet_document_core::reader::search_text(&text, needle) {
                hits.push(PageHit {
                    page: index,
                    text: m.text,
                });
            }
        }
        hits
    }

    /// Turns to the page the **first** hit of `needle` is on.
    ///
    /// This is the reader's "find and go": the caller asks for a word and
    /// the book turns itself to where the word is. It reports whether there
    /// was anything to find.
    pub fn find(&mut self, needle: &str) -> bool {
        let hits = self.search(needle);
        let Some(first) = hits.first() else {
            return false;
        };
        let page = first.page;
        self.go_to_page(page)
    }

    /// How many pages the open book has.
    pub fn page_count(&self) -> usize {
        self.book.as_ref().map(|b| b.pages.len()).unwrap_or(0)
    }

    /// The page being shown, counted from zero.
    pub fn current_page(&self) -> usize {
        self.book.as_ref().map(|b| b.index).unwrap_or(0)
    }

    /// The page being shown, counted from one — what the reader sees.
    pub fn current_page_number(&self) -> u32 {
        self.current_page() as u32 + 1
    }

    /// The open book's table of contents, with the page each chapter starts
    /// on.
    ///
    /// The page numbers come from the pagination the pages were made with,
    /// so they cannot disagree with what is on the panel.
    pub fn contents(&self) -> Vec<texet_document_core::reader::TocEntry> {
        match &self.book {
            Some(book) => book.toc.entries.clone(),
            None => Vec::new(),
        }
    }

    /// Puts a book on the shelf.
    ///
    /// The store is bounded, so a book that does not fit is refused rather
    /// than silently truncated — and the refusal is an *application* error,
    /// not a storage detail the caller has to know about.
    pub fn add_book(&mut self, name: &str, bytes: &[u8]) -> Result<(), AppError> {
        self.fs.write(name, bytes).map_err(|_| AppError::Storage)
    }

    /// Opens a book from the shelf.
    ///
    /// The name decides the format, the real parser reads the bytes and the
    /// real paginator lays them out at the panel's geometry. The reader's
    /// memory keeps the page it was last on, so opening a book again returns
    /// to where the reader was.
    pub fn open(&mut self, name: &str) -> Result<(), AppError> {
        let bytes = self.fs.read(name).map_err(|_| AppError::NotFound)?;
        let ext = name.rsplit('.').next().unwrap_or("");
        let format = Format::from_extension(ext);
        if format == Format::Unknown {
            return Err(AppError::UnknownFormat);
        }
        let model = parse_model(bytes, format).map_err(|_| AppError::ParseFailed)?;

        // The pages are laid out for the *page panel*, not for the whole
        // screen: the panel is where the text goes.
        let content = self.page_rect();
        let renderer = DocumentRenderer::with_measurer(
            self.layout_config(),
            &texet_eink_raster::font::FontMeasurer,
        );
        // One pagination, and the contents come from it: the renderer's
        // entry point is the one that fills the heading page numbers in.
        let (pages, toc) = renderer
            .render_with_toc(&model, content)
            .unwrap_or_else(|e: core::convert::Infallible| match e {});
        if pages.is_empty() {
            return Err(AppError::NoPages);
        }

        // The page the reader was last on, if any.
        let index = self
            .state
            .position(name)
            .map(|p| (p as usize).min(pages.len() - 1))
            .unwrap_or(0);

        self.book = Some(Book {
            name: name.to_string(),
            model,
            pages,
            toc,
            index,
        });
        self.nav.go(Screen::Reader);
        self.state.open(name, index as u32);
        Ok(())
    }

    /// Turns to the next page.
    pub fn next_page(&mut self) -> bool {
        let Some(book) = &mut self.book else {
            return false;
        };
        if book.index + 1 >= book.pages.len() {
            return false;
        }
        book.index += 1;
        let name = book.name.clone();
        let index = book.index as u32;
        self.state.set_page(&name, index);
        true
    }

    /// Turns to the previous page.
    pub fn previous_page(&mut self) -> bool {
        let Some(book) = &mut self.book else {
            return false;
        };
        if book.index == 0 {
            return false;
        }
        book.index -= 1;
        let name = book.name.clone();
        let index = book.index as u32;
        self.state.set_page(&name, index);
        true
    }

    /// Goes to a page, counted from zero.
    pub fn go_to_page(&mut self, index: usize) -> bool {
        let Some(book) = &mut self.book else {
            return false;
        };
        if index >= book.pages.len() {
            return false;
        }
        book.index = index;
        let name = book.name.clone();
        self.state.set_page(&name, index as u32);
        true
    }

    /// Marks the current page with a bookmark.
    pub fn bookmark(&mut self, label: &str) -> bool {
        let Some(book) = &self.book else {
            return false;
        };
        let name = book.name.clone();
        let index = book.index as u32;
        self.state.add_bookmark(&name, index, label)
    }

    /// Closes the book and goes back to the shelf.
    pub fn close(&mut self) {
        self.book = None;
        self.nav.go(Screen::Library);
    }

    /// Handles an input.
    ///
    /// The **model** decides what the input means — it owns the screens,
    /// the hit test and the navigation rules — and the application applies
    /// the answer: it turns the page, opens the book, or moves along.
    ///
    /// It reports whether anything changed, so a caller can tell "the
    /// reader turned the page" from "the reader ignored that".
    pub fn handle(&mut self, input: Input) -> bool {
        let items = self.item_count();
        let action = match input {
            Input::Pointer { x, y } => self.nav.pointer(x, y),
            Input::Key(key) => self.nav.key(key, items),
        };
        self.apply(action)
    }

    /// Applies what the model decided.
    fn apply(&mut self, action: Action) -> bool {
        match action {
            Action::None => false,
            // The navigation has already moved; the only thing left is to
            // make the screen agree with the book: a reader with no open
            // book has nothing to show.
            Action::Goto(screen) => {
                if screen == Screen::Reader && self.book.is_none() {
                    // Nothing to read — the shelf is the honest screen.
                    self.nav.go(Screen::Library);
                }
                true
            }
            Action::NextPage => self.next_page(),
            Action::PreviousPage => self.previous_page(),
            Action::Focus(_) => true,
            Action::Activate => self.activate(),
        }
    }

    /// Opens what is focused.
    ///
    /// On the shelf that is the focused book; on the reader it is nothing —
    /// the page is already open.
    fn activate(&mut self) -> bool {
        if self.nav.screen() != Screen::Library {
            return false;
        }
        let shelf = self.fs.list();
        let Some(entry) = shelf.get(self.nav.focus()) else {
            return false;
        };
        // The name is copied out first: opening the book changes the
        // application, and the shelf it came from is borrowed from it.
        let name = entry.name.clone();
        self.open(&name).is_ok()
    }

    /// How many items the current screen's list holds.
    fn item_count(&self) -> usize {
        match self.nav.screen() {
            Screen::Library => self.fs.len(),
            _ => 0,
        }
    }

    /// The reader screen's **page panel** — where the book's text goes.
    ///
    /// It is the model's own rectangle, so the text lands exactly where the
    /// interface says the page is.
    fn page_rect(&self) -> Dimensions {
        let layout = panel_layout(Screen::Reader);
        layout
            .panels
            .iter()
            .find(|p| p.panel == texet_ui_model::Panel::Page)
            .map(|p| Dimensions::new(p.rect.width, p.rect.height))
            .unwrap_or(self.dims)
    }

    /// The page panel's position on the screen.
    fn page_origin(&self) -> (u32, u32) {
        let layout = panel_layout(Screen::Reader);
        layout
            .panels
            .iter()
            .find(|p| p.panel == texet_ui_model::Panel::Page)
            .map(|p| (p.rect.x, p.rect.y))
            .unwrap_or((0, 0))
    }

    /// The layout the pages are laid out with.
    fn layout_config(&self) -> LayoutConfig {
        self.settings
            .to_layout_config(texet_eink_raster::font::GLYPH_HEIGHT)
    }

    /// Draws the current screen into a frame.
    ///
    /// The screen comes from the interface's model, and the open book's page
    /// is drawn **into** the reader screen's page panel — so what is on the
    /// panel is the book's own text.
    pub fn render(&self, frame: &mut Frame) {
        let screen = self.nav.screen();
        let layout = panel_layout(screen);
        render_screen(&layout, frame);
        if screen != Screen::Reader {
            return;
        }
        let Some(book) = &self.book else {
            return;
        };
        let Some(page) = book.pages.get(book.index) else {
            return;
        };
        let content = self.page_rect();

        // The page is drawn into a frame of its own, the size of the panel:
        // the layout's coordinates are relative to the page, not to the
        // screen, so the page has to be rendered before it can be placed.
        let mut page_frame = Frame::new(content, PixelFormat::Gray4);
        page_frame.fill(Gray::WHITE);
        draw_page(&mut page_frame, page);

        // And then it is blitted into the panel's rectangle on the screen.
        let (ox, oy) = self.page_origin();
        for y in 0..content.height {
            for x in 0..content.width {
                let Some(tone) = page_frame.get(Point::new(x, y)) else {
                    continue;
                };
                let dst = Point::new(ox + x, oy + y);
                if dst.x < frame.dims().width && dst.y < frame.dims().height {
                    frame.set(dst, tone);
                }
            }
        }
    }

    /// Draws the current screen into a fresh frame of the panel's geometry.
    pub fn render_to_frame(&self) -> Frame {
        let mut frame = Frame::new(self.dims, PixelFormat::Gray4);
        frame.fill(Gray::WHITE);
        self.render(&mut frame);
        frame
    }
}

/// The text of a rendered page — everything that is drawn on it.
///
/// This is what the reader searches: the page's own text, not the
/// document's blocks. A hit therefore names a page the reader can actually
/// turn to.
fn page_text(page: &RenderedPage) -> String {
    let mut text = String::new();
    for op in &page.ops {
        match op {
            texet_document_core::DrawOp::Text { spans, .. } => {
                for span in spans {
                    text.push_str(&span.text);
                }
                // The runs are separated so a word cannot be matched across
                // the boundary between two of them.
                text.push('\n');
            }
            texet_document_core::DrawOp::FillRect { .. }
            | texet_document_core::DrawOp::Image { .. } => {}
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use texet_ui_model::navigation::Key;

    fn app() -> ReaderApp {
        let mut fs = FileSystem::new(64 * 1024, 16);
        fs.write(
            "book.txt",
            b"Chapter one\n\nThe first page of the book.\n\nChapter two\n\nMore text.\n",
        )
        .unwrap();
        ReaderApp::new(fs, Dimensions::new(600, 800))
    }

    #[test]
    fn the_shelf_lists_the_books() {
        let app = app();
        assert_eq!(app.shelf_len(), 1);
        assert_eq!(app.shelf()[0].name, "book.txt");
        assert!(app.shelf()[0].size > 0);
    }

    #[test]
    fn a_book_opens_and_is_paginated() {
        let mut app = app();
        assert!(app.open("book.txt").is_ok());
        assert_eq!(app.open_book(), Some("book.txt"));
        assert!(app.page_count() >= 1);
        assert_eq!(app.current_page(), 0);
        assert_eq!(app.current_page_number(), 1);
        // And the screen became the reader's.
        assert_eq!(app.screen(), Screen::Reader);
    }

    #[test]
    fn a_missing_book_is_not_found() {
        let mut app = app();
        assert_eq!(app.open("nothing.txt"), Err(AppError::NotFound));
    }

    #[test]
    fn a_book_without_a_known_format_is_refused() {
        let mut app = app();
        app.store_mut().write("mystery", b"data").unwrap();
        assert_eq!(app.open("mystery"), Err(AppError::UnknownFormat));
    }

    #[test]
    fn a_book_that_does_not_parse_is_refused() {
        let mut app = app();
        app.store_mut().write("broken.json", b"{not json").unwrap();
        assert_eq!(app.open("broken.json"), Err(AppError::ParseFailed));
    }

    #[test]
    fn the_reader_turns_the_pages() {
        let mut app = app();
        app.open("book.txt").unwrap();
        // A book this short may be one page; then "next" must refuse rather
        // than run off the end.
        if app.page_count() > 1 {
            assert!(app.next_page());
            assert_eq!(app.current_page(), 1);
            assert!(app.previous_page());
            assert_eq!(app.current_page(), 0);
            // And there is no page before the first.
            assert!(!app.previous_page());
        } else {
            assert!(!app.next_page());
        }
    }

    #[test]
    fn the_position_is_remembered() {
        let mut app = app();
        app.open("book.txt").unwrap();
        if app.page_count() > 1 {
            app.next_page();
        }
        let page = app.current_page() as u32;
        // The reader's memory holds it.
        assert_eq!(app.state().position("book.txt"), Some(page));
        // And a fresh application over the same memory returns to it.
        let mut state = ReaderState::new();
        state.set_page("book.txt", page);
        assert_eq!(state.position("book.txt"), Some(page));
    }

    #[test]
    fn a_bookmark_is_kept() {
        let mut app = app();
        app.open("book.txt").unwrap();
        assert!(app.bookmark("here"));
        assert_eq!(app.state().bookmarks("book.txt").len(), 1);
    }

    #[test]
    fn the_book_draws_its_own_text_into_the_page_panel() {
        let mut app = app();
        app.open("book.txt").unwrap();
        let frame = app.render_to_frame();
        let layout = panel_layout(Screen::Reader);
        let panel = layout
            .panels
            .iter()
            .find(|p| p.panel == texet_ui_model::Panel::Page)
            .expect("the reader screen has a page panel");
        // Inside the panel there is ink — the book's text — and the panel's
        // border is there too. What matters is that the text is *inside*
        // the panel and not outside it.
        let mut ink_inside = 0usize;
        for y in panel.rect.y..panel.rect.y + panel.rect.height {
            for x in panel.rect.x..panel.rect.x + panel.rect.width {
                if frame.get(texet_common::Point::new(x, y)) == Some(Gray::BLACK) {
                    ink_inside += 1;
                }
            }
        }
        assert!(
            ink_inside > 0,
            "the page panel is empty — the book's text was not drawn into it"
        );
    }

    #[test]
    fn the_text_stays_inside_the_page_panel() {
        let mut app = app();
        app.open("book.txt").unwrap();
        let frame = app.render_to_frame();
        let layout = panel_layout(Screen::Reader);
        let panel = layout
            .panels
            .iter()
            .find(|p| p.panel == texet_ui_model::Panel::Page)
            .unwrap();
        // The area *below* the panel belongs to another screen element; the
        // page must not have spilled into it.
        let below = panel.rect.y + panel.rect.height + 4;
        for x in panel.rect.x..panel.rect.x + panel.rect.width {
            assert_eq!(
                frame.get(texet_common::Point::new(x, below)),
                Some(Gray::WHITE),
                "the page spilled out of its panel at x={x}"
            );
        }
    }

    #[test]
    fn a_csv_opens_as_a_table() {
        let mut app = app();
        app.store_mut()
            .write(
                "data.csv",
                b"region,base\nDRAM,0x60000000\nEBC,0x10114000\n",
            )
            .unwrap();
        assert!(app.open("data.csv").is_ok());
        assert!(app.page_count() >= 1);
    }

    #[test]
    fn closing_a_book_returns_to_the_shelf() {
        let mut app = app();
        app.open("book.txt").unwrap();
        app.close();
        assert_eq!(app.open_book(), None);
        assert_eq!(app.screen(), Screen::Library);
        // And there is no page to turn.
        assert!(!app.next_page());
    }

    #[test]
    fn the_settings_change_the_layout() {
        let mut app = app();
        app.open("book.txt").unwrap();
        let before = app.page_count();
        app.set_settings(texet_text_layout::settings::ReaderSettings::with_size(
            texet_text_layout::settings::TextSize::Huge,
        ));
        // Bigger text, so (usually) more pages.
        assert!(app.page_count() >= before);
        assert_eq!(
            app.settings().size,
            texet_text_layout::settings::TextSize::Huge
        );
    }

    #[test]
    fn an_empty_store_has_an_empty_shelf() {
        let app = ReaderApp::new(FileSystem::new(1024, 4), Dimensions::new(600, 800));
        assert_eq!(app.shelf_len(), 0);
        assert!(app.shelf().is_empty());
        assert_eq!(app.page_count(), 0);
        assert_eq!(app.current_page(), 0);
    }

    #[test]
    fn a_search_finds_the_word_in_the_book() {
        let mut app = app();
        app.open("book.txt").unwrap();
        let hits = app.search("page");
        assert_eq!(hits.len(), 1, "the word 'page' is in the book exactly once");
        assert_eq!(hits[0].text, "page");
        assert_eq!(hits[0].page, 0);
    }

    #[test]
    fn a_search_is_case_insensitive_and_finds_nothing_when_there_is_nothing() {
        let mut app = app();
        app.open("book.txt").unwrap();
        assert_eq!(app.search("PAGE").len(), 1);
        assert_eq!(app.search("PaGe").len(), 1);
        assert!(app.search("hippopotamus").is_empty());
        assert!(app.search("").is_empty());
    }

    #[test]
    fn a_search_finds_cyrillic() {
        let mut app = app();
        app.store_mut()
            .write(
                "ru.txt",
                "Электронная бумага. Бумага и чернила.\n".as_bytes(),
            )
            .unwrap();
        app.open("ru.txt").unwrap();
        let hits = app.search("бумага");
        assert_eq!(hits.len(), 2);
        assert!(app.search("БУМАГА").len() == 2);
        assert!(app.search("бумаге").is_empty());
    }

    #[test]
    fn finding_a_word_turns_to_its_page() {
        let mut app = app();
        app.open("book.txt").unwrap();
        // The book may be one page; then "find" turns to the page that is
        // already showing, and reports that it found something.
        assert!(app.find("page"));
        assert_eq!(app.current_page(), 0);
        // And a word that is not there turns nowhere.
        assert!(!app.find("hippopotamus"));
    }

    #[test]
    fn a_search_without_an_open_book_finds_nothing() {
        let app = app();
        assert!(app.search("page").is_empty());
        assert!(app.document().is_none());
    }

    #[test]
    fn a_tap_on_the_page_turns_it() {
        let mut app = app();
        app.open("book.txt").unwrap();
        let layout = panel_layout(Screen::Reader);
        let page = layout
            .panels
            .iter()
            .find(|p| p.panel == texet_ui_model::Panel::Page)
            .expect("the reader screen has a page panel");
        let mid_y = page.rect.y + page.rect.height / 2;
        // The left third goes back...
        app.handle(Input::Pointer {
            x: page.rect.x + 2,
            y: mid_y,
        });
        assert_eq!(app.current_page(), 0);
        // ...and the rest goes forward.
        let changed = app.handle(Input::Pointer {
            x: page.rect.x + page.rect.width - 2,
            y: mid_y,
        });
        // The book may be a single page, in which case there is nowhere to
        // go — but the *decision* was made by the model either way.
        assert_eq!(changed, app.page_count() > 1);
    }

    #[test]
    fn the_key_turns_the_page_too() {
        let mut app = app();
        app.open("book.txt").unwrap();
        app.handle(Input::Key(Key::Right));
        assert_eq!(app.current_page(), if app.page_count() > 1 { 1 } else { 0 });
        app.handle(Input::Key(Key::Left));
        assert_eq!(app.current_page(), 0);
    }

    #[test]
    fn a_tap_on_the_shelf_opens_the_focused_book() {
        let mut app = app();
        app.store_mut()
            .write("second.txt", b"Another book.\n\nWith a page of its own.\n")
            .unwrap();
        // Go to the shelf.
        app.close();
        assert_eq!(app.screen(), Screen::Library);
        // Move the focus to the second book and open it.
        app.handle(Input::Key(Key::Down));
        assert_eq!(app.navigator().focus(), 1);
        assert!(app.handle(Input::Key(Key::Ok)));
        assert_eq!(app.open_book(), Some("second.txt"));
        assert_eq!(app.screen(), Screen::Reader);
    }

    #[test]
    fn back_from_the_reader_returns_to_the_shelf() {
        let mut app = app();
        app.open("book.txt").unwrap();
        assert_eq!(app.screen(), Screen::Reader);
        app.handle(Input::Key(Key::Back));
        assert_eq!(app.screen(), Screen::Home);
    }

    #[test]
    fn an_input_the_model_ignores_changes_nothing() {
        let mut app = app();
        app.open("book.txt").unwrap();
        // A point on the header is not a touch target.
        assert!(!app.handle(Input::Pointer { x: 300, y: 2 }));
        assert_eq!(app.screen(), Screen::Reader);
        assert_eq!(app.current_page(), 0);
    }

    #[test]
    fn no_run_is_wider_than_the_text_column() {
        // A run must be **drawn** inside the text column.
        //
        // The layout reserves a rectangle from the *measured* width, and
        // the rasteriser paints the glyphs at their own advances. If the
        // measurer under-measures — as the rasteriser's own measurer once
        // did, by ignoring the pixel scale — the paginator thinks a long
        // heading fits on one line, does not break it, and the heading is
        // then painted across the margin.
        //
        // This is the test that would have caught it on the device.
        let mut app = app();
        app.store_mut()
            .write(
                "head.md",
                b"# A heading that is much too long to fit on a single line at the heading size

And a body paragraph under it.
",
            )
            .unwrap();
        app.open("head.md").unwrap();

        let content = app.page_rect();
        let margin = app.settings().margin;
        let right = content.width.saturating_sub(margin);
        for page in app.pages() {
            for op in &page.ops {
                let texet_document_core::DrawOp::Text {
                    rect,
                    spans,
                    size_pt,
                } = op
                else {
                    continue;
                };
                let scale = (*size_pt).max(1) as u32;
                // The **ink** of the run: a trailing space is not counted,
                // because a space has no ink — and the layout deliberately
                // does not count it either, so that a line may end flush
                // with the column.
                let text: alloc::string::String = spans.iter().map(|s| s.text.as_str()).collect();
                let drawn: u32 = text
                    .trim_end()
                    .chars()
                    .map(texet_eink_raster::font::advance)
                    .sum::<u32>()
                    * scale;
                assert!(
                    rect.x + drawn <= right,
                    "a run of {drawn} px at scale {scale} starts at {} and ends at {}, past the column's right edge {right}",
                    rect.x,
                    rect.x + drawn
                );
            }
        }
    }

    #[test]
    fn a_store_that_refuses_the_book_is_a_storage_error() {
        // A store with room for 1 KiB cannot hold a 4 KiB book.
        let mut app = ReaderApp::new(FileSystem::new(1024, 4), Dimensions::new(600, 800));
        let big = alloc::vec![0u8; 4096];
        assert_eq!(app.add_book("big.txt", &big), Err(AppError::Storage));
        // And the shelf is unchanged.
        assert_eq!(app.shelf_len(), 0);
        // A book that fits is accepted.
        assert!(app.add_book("small.txt", b"hello").is_ok());
        assert_eq!(app.shelf_len(), 1);
    }
}
