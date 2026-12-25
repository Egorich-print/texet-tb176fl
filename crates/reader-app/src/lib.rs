//! The reader application — the thing that makes the device a reader.
//!
//! The tree had every *part* of a reader and no *reader*: the parsers, the
//! paginator, the rasteriser, the interface's thirteen screens, the reader's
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
//! * **the shelf** — the files in the store, with their sizes, and a card
//!   image's books imported into it (`card`);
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

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

pub mod card;
pub mod cover;
pub mod persist;

use self::card::CardNode;

use texet_common::{Dimensions, Gray, Point, Rect};
use texet_document_core::reader::TableOfContents;
use texet_document_core::{DocumentModel, RenderedPage};
use texet_document_formats::{Format, parse_model};
use texet_eink_core::{Frame, PixelFormat};
use texet_eink_raster::{draw_page, draw_text_in};
use texet_fat32::BytesDevice;
use texet_platform_rk29::frontlight::{BRIGHTNESS_MAX, Frontlight};
use texet_ram_fs::{FileEntry, FileSystem};
use texet_reader_state::ReaderState;
use texet_text_layout::{DocumentRenderer, LayoutConfig};
use texet_ui_kit::{List as UiList, Row as UiRow, StatusBar};
use texet_ui_model::navigation::{Action, Input, Key, Navigator};
use texet_ui_model::{Panel, Screen, panel_layout};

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

/// The reader's overlay menu: the book's contents, and the way out.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct MenuState {
    /// The entry under the focus. The last row is the close row.
    focus: usize,
}

/// What the device's own services know: the clock and the battery.
///
/// Every field is optional on purpose. The firmware sets the status when it
/// has read the RTC or the ADC; before that the Home screen shows `--:--`
/// and `BATTERY --`, not a made-up time or charge.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DeviceStatus {
    /// The hour, 0..=23, when the RTC has been read.
    pub hour: Option<u8>,
    /// The minute, 0..=59.
    pub minute: Option<u8>,
    /// The battery percentage, 0..=100.
    pub battery_percent: Option<u8>,
    /// Whether the charger reports a connected supply.
    pub charging: bool,
}

impl DeviceStatus {
    /// The clock as Home shows it, or the honest placeholder.
    pub fn clock_text(&self) -> String {
        match (self.hour, self.minute) {
            (Some(hour), Some(minute)) if hour < 24 && minute < 60 => {
                format!("{hour:02}:{minute:02}")
            }
            _ => String::from("--:--"),
        }
    }

    /// The battery line as Home shows it.
    pub fn battery_text(&self) -> String {
        match self.battery_percent {
            Some(percent) => format!("BATTERY {}%", percent.min(100)),
            None => String::from("BATTERY --"),
        }
    }
}

/// One bookmark as the Notes screen lists it: which book, which page, and
/// the reader's own label.
#[derive(Debug, Clone)]
struct NoteEntry {
    path: String,
    page: u32,
    label: String,
}

/// How tall one search result row is.
const SEARCH_RESULT_ROW: u32 = 64;
/// How many hits a search keeps. A common word in a long book can occur
/// hundreds of times; the panel scrolls through them.
const SEARCH_HITS: usize = 200;

/// The longest query or note the on-screen keyboard will hold.
const TEXT_MAX_CHARS: usize = 200;

/// The Settings row that carries the front light, counted from zero — the
/// same index [`ReaderApp::activate_setting`] switches on and the same one the
/// Left/Right keys check, so the three cannot drift apart.
const SETTINGS_BACKLIGHT_ROW: usize = 7;

/// One press of the light's own step, in the factory's 0..=52 levels.
const BRIGHTNESS_STEP: u8 = 4;

/// Which keys the on-screen keyboard is showing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SearchLayout {
    /// The Russian layout.
    Cyrillic,
    /// The Latin layout.
    Latin,
    /// Digits and punctuation.
    Symbols,
}

/// One key of the search screen's on-screen keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SearchKey {
    /// A letter, a digit or a punctuation mark.
    Char(char),
    /// The space bar.
    Space,
    /// Delete the last character.
    Delete,
    /// Run the search.
    Enter,
    /// Toggle upper and lower case.
    Shift,
    /// Switch between Cyrillic and Latin.
    Layout,
    /// Switch between letters and digits/punctuation.
    Symbols,
}

/// Which page and case an on-screen keyboard is showing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct KeyboardState {
    /// What the keyboard is showing now.
    layout: SearchLayout,
    /// The letter layout the symbols page returns to.
    letters: SearchLayout,
    /// Whether letters are typed in upper case.
    shift: bool,
}

impl Default for KeyboardState {
    fn default() -> Self {
        KeyboardState {
            layout: SearchLayout::Cyrillic,
            letters: SearchLayout::Cyrillic,
            shift: true,
        }
    }
}

/// The Search screen's own state: the query, its results and the layout.
#[derive(Debug, Default)]
struct SearchState {
    query: String,
    results: Vec<PageHit>,
    submitted: bool,
    keyboard: KeyboardState,
    /// Which hit the reader is looking at: the results scroll, a long book
    /// can have more occurrences than the panel has rows.
    focus: usize,
}

/// The note editor: the text and its keyboard.
#[derive(Debug, Default)]
struct NoteState {
    text: String,
    keyboard: KeyboardState,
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
    /// The open overlay menu, when the reader asked for it.
    menu: Option<MenuState>,
    /// The clock and battery the device's services last reported.
    status: DeviceStatus,
    /// The Search screen's query and results, when that screen is open.
    search: Option<SearchState>,
    /// The note editor, when the reader is writing a note.
    note: Option<NoteState>,
    /// The card's tree, as the last import saw it. The Files screen browses
    /// this snapshot; it never holds the volume open.
    card_tree: Vec<CardNode>,
    /// Where the Files screen is looking, as path components.
    files_dir: Vec<String>,
    /// The titles the card declared for its books, by shelf name.
    meta: Vec<card::BookMeta>,
    /// Whether a card mounted. A shelf without a card is not a broken shelf.
    card_present: bool,
    /// The card's free space in bytes, when one is mounted.
    card_free: Option<u64>,
    /// The front light's brightness, from the factory's front-light model.
    frontlight: Frontlight,
    /// The memory as it was when it was last saved or loaded. Comparing it
    /// with the memory now is what "there is something to save" means — a
    /// flag at every mutation site could be forgotten, a comparison cannot.
    saved_state: String,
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
            menu: None,
            status: DeviceStatus::default(),
            search: None,
            note: None,
            card_tree: Vec::new(),
            files_dir: Vec::new(),
            meta: Vec::new(),
            card_present: false,
            card_free: None,
            // Off by default: the reader does not know the user's preference,
            // so it leaves the light where the factory left it — off — and the
            // reader turns it up or down from the Settings screen.
            frontlight: Frontlight::new(0),
            saved_state: ReaderState::new().to_text(),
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

    /// The reader's memory as text, for a storage service to keep.
    ///
    /// This crate performs no I/O: the firmware's storage service (or the
    /// host's file) decides where the text lives. The format is
    /// `texet-reader-state`'s own, versioned and tolerant on read.
    pub fn state_text(&self) -> String {
        self.state.to_text()
    }

    /// Restores the reader's memory from text.
    ///
    /// The settings travel with the state, so a reader that changed its text
    /// size comes back at that size. If a book is open, it is re-opened at
    /// the stored page; otherwise the next `open` resumes where the state says.
    pub fn restore_state(&mut self, text: &str) {
        self.state = ReaderState::from_text(text);
        self.settings = self.state.settings;
        self.saved_state = self.state.to_text();
        if let Some(book) = &self.book {
            let name = book.name.clone();
            let _ = self.open(&name);
        }
    }

    /// The clock and battery the device's services last reported.
    pub fn device_status(&self) -> DeviceStatus {
        self.status
    }

    /// Records the clock and battery for the Home screen.
    ///
    /// The application does not read the RTC or the ADC itself: the
    /// firmware's power and clock services do, and hand the result over.
    pub fn set_device_status(&mut self, status: DeviceStatus) {
        self.status = status;
    }

    /// The front light's current level, 0..=52.
    pub fn brightness_level(&self) -> u8 {
        self.frontlight.level()
    }

    /// The front light's current brightness, as a percentage, 0..=100.
    pub fn brightness_percent(&self) -> u8 {
        self.frontlight.percent()
    }

    /// Sets the front light, clamped to the factory's ceiling. Reports
    /// whether anything changed, so a touch that lands on the same level is
    /// a no-op.
    pub fn set_brightness(&mut self, level: u8) -> bool {
        self.frontlight.set_level(level)
    }

    /// Toggles the front light between off and a comfortable reading level
    /// (half the factory ceiling). Returns whether it changed.
    pub fn toggle_light(&mut self) -> bool {
        let next = if self.frontlight.is_off() {
            (texet_platform_rk29::frontlight::BRIGHTNESS_MAX / 2).min(52)
        } else {
            0
        };
        self.frontlight.set_level(next)
    }

    /// The front light's level for the status bar — `None` when the light is
    /// off, so an unused light adds nothing to every page.
    fn brightness_display(&self) -> Option<String> {
        if self.frontlight.is_off() {
            None
        } else {
            Some(format!("{}%", self.brightness_percent()))
        }
    }

    /// Steps the front light by `delta` (±1 of the factory's 52 levels).
    ///
    /// A small step so a held key sweeps through the range in a few presses;
    /// the level wraps within 0..=52. Returns whether anything changed.
    pub fn adjust_brightness(&mut self, delta: i8) -> bool {
        let step = i32::from(delta.clamp(-4, 4));
        let current = i32::from(self.frontlight.level());
        let next = (current + step).clamp(0, BRIGHTNESS_MAX as i32) as u8;
        self.frontlight.set_level(next)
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
        self.state.settings = settings;
        // The book is re-laid out, not re-opened: the screen the reader is
        // on (the reader's page or the settings that changed the size) must
        // stay the screen they are on.
        if let Some(name) = self.book.as_ref().map(|b| b.name.clone())
            && let Ok(index) = self.load(&name)
        {
            self.state.set_page(&name, index as u32);
            if let Some(book) = &self.book {
                self.state.set_total_pages(&name, book.pages.len() as u32);
            }
            self.reanchor_notes(&name);
        }
    }

    /// The shelf: the files, with their sizes.
    pub fn shelf(&self) -> Vec<FileEntry> {
        self.fs.list()
    }

    /// The label a book is shown under: the title it declares, or its name.
    pub fn title_of<'a>(&'a self, name: &'a str) -> &'a str {
        match self.meta.iter().find(|meta| meta.name == name) {
            Some(meta) if !meta.title.is_empty() => &meta.title,
            _ => name,
        }
    }

    /// The cover the card's book carried, scaled to one library row.
    pub fn cover_of(&self, name: &str) -> Option<&cover::Cover> {
        self.meta
            .iter()
            .find(|meta| meta.name == name)
            .and_then(|meta| meta.cover.as_ref())
    }

    /// The shelf as the reader sees it: a label per book, in shelf order.
    pub fn shelf_labels(&self) -> Vec<String> {
        self.shelf_entries()
            .iter()
            .map(|entry| self.title_of(&entry.name).to_string())
            .collect()
    }

    /// The shelf in the order the library screen shows it.
    fn shelf_entries(&self) -> Vec<FileEntry> {
        let mut shelf = self.fs.list();
        match self.state.library_sort() {
            texet_reader_state::LibrarySort::Name => {
                shelf.sort_by_key(|entry| entry.name.to_lowercase());
            }
            texet_reader_state::LibrarySort::Size => {
                shelf.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.name.cmp(&b.name)));
            }
            texet_reader_state::LibrarySort::Recent => {
                let history = self.state.history();
                shelf.sort_by(|a, b| {
                    let left = history
                        .iter()
                        .position(|path| path == &a.name)
                        .unwrap_or(usize::MAX);
                    let right = history
                        .iter()
                        .position(|path| path == &b.name)
                        .unwrap_or(usize::MAX);
                    left.cmp(&right)
                        .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
                });
            }
        }
        shelf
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

    /// Puts every book a card holds on the shelf.
    ///
    /// The card is read, never written; what the store cannot take is
    /// reported rather than silently dropped. This is the storage path the
    /// product wants — books come off the card, not out of the image — and
    /// it is what the board will use once the SD slot is proven.
    pub fn import_books<S: card::CardSource>(&mut self, source: &mut S) -> card::CardImport {
        let report = card::import_into(source, &mut self.fs);
        self.card_tree = report.nodes.clone();
        self.meta = report.meta.clone();
        self.files_dir.clear();
        report
    }

    /// Mounts a FAT32 card **image** and puts its books on the shelf.
    ///
    /// While no SD host driver exists, the card is an image in memory: this
    /// is the same import the board will run, with the volume handed to it
    /// instead of being found on a bus.
    pub fn import_card(&mut self, image: &[u8]) -> Result<card::CardImport, AppError> {
        let mut volume = match texet_fat32::Fat32::mount(BytesDevice::new(image)) {
            Ok(volume) => volume,
            Err(_) => {
                // A card that will not mount is not a broken reader: the
                // screens say there is no card, and every book already in the
                // store stays readable.
                self.card_present = false;
                self.card_free = None;
                return Err(AppError::Storage);
            }
        };
        self.card_present = true;
        let report = self.import_books(&mut volume);
        self.card_free = Some(volume.free_bytes());
        Ok(report)
    }

    /// Whether a card is mounted.
    ///
    /// A shelf is not empty because it is broken: with no card the library
    /// screen says so, and the reader still reads what it already has.
    pub fn card_present(&self) -> bool {
        self.card_present
    }

    /// The mounted card's free space in bytes, when there is a card.
    pub fn card_free_bytes(&self) -> Option<u64> {
        self.card_free
    }

    /// The card was taken out: forget its tree and its titles, keep the books.
    ///
    /// The books were copied into the store when the card was read, so a
    /// reader who pulls the card mid-book keeps the page, the bookmarks and
    /// the pages after it — which is what the plan asks for.
    pub fn eject_card(&mut self) {
        self.card_present = false;
        self.card_free = None;
        self.card_tree.clear();
        self.meta.clear();
        self.files_dir.clear();
    }

    /// The entries of the card directory the Files screen is in.
    ///
    /// Directories come first, then files, each by name — the order a file
    /// manager uses, and the order the rows are drawn in.
    pub fn files_entries(&self) -> Vec<CardNode> {
        let parent: String = self.files_dir.join("/");
        let mut entries: Vec<CardNode> = self
            .card_tree
            .iter()
            .filter(|node| {
                let directory = node.path.rsplit_once('/').map(|(dir, _)| dir).unwrap_or("");
                directory == parent
            })
            .cloned()
            .collect();
        entries.sort_by(|left, right| {
            right
                .is_dir
                .cmp(&left.is_dir)
                .then_with(|| left.name.to_lowercase().cmp(&right.name.to_lowercase()))
        });
        entries
    }

    /// Where the browser is, as the reader sees it.
    pub fn files_path(&self) -> String {
        if self.files_dir.is_empty() {
            String::from("/")
        } else {
            format!("/{}/", self.files_dir.join("/"))
        }
    }

    /// Acts on a row of the Files screen: enters a directory, opens a book.
    ///
    /// A book opens only if the import put it in the store. A file that was
    /// refused reports itself by not opening — the alternative would be a tap
    /// that appears to work and a reader that stays empty.
    pub fn files_open(&mut self, index: usize) -> bool {
        let entries = self.files_entries();
        let Some(entry) = entries.get(index).cloned() else {
            return false;
        };
        if entry.is_dir {
            self.files_dir.push(entry.name);
            self.nav.set_focus(0);
            return true;
        }
        self.open(&entry.name).is_ok()
    }

    /// Goes up one directory, reporting whether there was one to go up to.
    pub fn files_up(&mut self) -> bool {
        if self.files_dir.pop().is_some() {
            self.nav.set_focus(0);
            true
        } else {
            false
        }
    }

    /// Saves the reader's memory to the card, into the slot it is not using.
    ///
    /// The generation written is returned: it is what a caller reports and
    /// what the next save builds on.
    pub fn save_state<D: texet_fat32::WritableBlockDevice>(
        &mut self,
        volume: &mut texet_fat32::Fat32<D>,
    ) -> Result<u32, persist::PersistError> {
        let generation = persist::save(volume, &self.state)?;
        self.saved_state = self.state.to_text();
        Ok(generation)
    }

    /// Whether the memory has changed since the last save or load.
    pub fn dirty(&self) -> bool {
        self.state.to_text() != self.saved_state
    }

    /// Saves if there is anything to save, and reports the generation.
    ///
    /// This is the call a firmware makes when the reader turns a page, takes
    /// a bookmark or leaves a screen: nothing is written when nothing
    /// changed, so the card is not rewritten for a tap that only moved the
    /// focus.
    pub fn autosave<D: texet_fat32::WritableBlockDevice>(
        &mut self,
        volume: &mut texet_fat32::Fat32<D>,
    ) -> Option<u32> {
        if !self.dirty() {
            return None;
        }
        self.save_state(volume).ok()
    }

    /// Reads the newest state the card holds, if a slot verifies.
    ///
    /// The settings travel with it, so the page is laid out the way the
    /// reader left it — not the way the defaults would have it.
    pub fn load_state<D: texet_fat32::BlockDevice>(
        &mut self,
        volume: &mut texet_fat32::Fat32<D>,
    ) -> bool {
        let Some(slot) = persist::load(volume) else {
            return false;
        };
        self.state = slot.state;
        self.settings = self.state.settings;
        self.saved_state = self.state.to_text();
        true
    }

    /// Opens a book from the shelf.
    ///
    /// The name decides the format, the real parser reads the bytes and the
    /// real paginator lays them out at the panel's geometry. The reader's
    /// memory keeps the page it was last on, so opening a book again returns
    /// to where the reader was.
    pub fn open(&mut self, name: &str) -> Result<(), AppError> {
        let index = self.load(name)?;
        self.menu = None;
        self.state.open(name, index as u32);
        if let Some(book) = &self.book {
            self.state.set_total_pages(name, book.pages.len() as u32);
        }
        self.reanchor_notes(name);
        self.nav.go(Screen::Reader);
        Ok(())
    }

    /// Reads and lays out a book **without moving the screen**.
    ///
    /// Opening a book from the shelf moves to the reader; changing a
    /// setting re-lays out the open book and must leave the reader on the
    /// settings screen. Both want the same parse and pagination, so that
    /// work lives here and the screen is the caller's decision.
    fn load(&mut self, name: &str) -> Result<usize, AppError> {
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
        Ok(index)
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
        self.menu = None;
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
        // The note editor is modal while it is open.
        if self.note.is_some() {
            return self.handle_note(input);
        }
        // The search screen owns its keyboard and results while it is open.
        if self.nav.screen() == Screen::Search && self.search.is_some() {
            return self.handle_search(input);
        }
        // The menu is a modal overlay: while it is open it takes every
        // input, so a tap cannot turn the page behind it.
        if self.menu.is_some() {
            return self.handle_menu(input);
        }
        // The Files screen's back key walks up the card's tree first; only at
        // the card's root does it leave the screen.
        if self.nav.screen() == Screen::Files && input == Input::Key(Key::Back) && self.files_up() {
            return true;
        }
        // On the Settings screen, Left/Right adjust the focused row when it is
        // the backlight. Up/Down keep moving the focus: a screen with eight
        // rows cannot spend its navigation keys on one control, and taking
        // them made its own card and sort rows unreachable (the three tests
        // this broke were right).
        if self.nav.screen() == Screen::Settings && self.nav.focus() == SETTINGS_BACKLIGHT_ROW {
            match input {
                Input::Key(Key::Right) => return self.adjust_brightness(1),
                Input::Key(Key::Left) => return self.adjust_brightness(-1),
                _ => {}
            }
        }
        if let Input::Pointer { x, y } = input
            && let Some(changed) = self.pointer_on_list(x, y)
        {
            return changed;
        }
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
                if screen != Screen::Reader {
                    self.menu = None;
                }
                if screen == Screen::Search {
                    self.search = Some(SearchState::default());
                } else {
                    self.search = None;
                }
                self.note = None;
                if screen == Screen::Reader && self.book.is_none() {
                    // Nothing to read — the shelf is the honest screen.
                    self.nav.go(Screen::Library);
                }
                true
            }
            Action::NextPage => self.next_page(),
            Action::PreviousPage => self.previous_page(),
            Action::Menu => {
                if let Some(book) = &self.book {
                    // With a table of contents, the first chapter is the
                    // focus; on a book without headings, the bookmark row is.
                    let focus = if book.toc.entries.is_empty() { 0 } else { 3 };
                    self.menu = Some(MenuState { focus });
                    true
                } else {
                    false
                }
            }
            Action::Focus(_) => true,
            Action::Activate => self.activate(),
        }
    }

    /// Opens what is focused.
    ///
    /// On the shelf that is the focused book; on the reader it is nothing —
    /// the page is already open.
    fn activate(&mut self) -> bool {
        match self.nav.screen() {
            Screen::Home => self
                .recent_names()
                .get(self.nav.focus())
                .cloned()
                .map(|name| self.open(&name).is_ok())
                .unwrap_or(false),
            Screen::Library => {
                let shelf = self.shelf_entries();
                let Some(entry) = shelf.get(self.nav.focus()) else {
                    return false;
                };
                // The name is copied out first: opening the book changes the
                // application, and the shelf it came from is borrowed from it.
                let name = entry.name.clone();
                self.open(&name).is_ok()
            }
            Screen::Notes => {
                let Some(entry) = self.notes_entries().get(self.nav.focus()).cloned() else {
                    return false;
                };
                if self.open(&entry.path).is_err() {
                    return false;
                }
                let _ = self.go_to_page(entry.page as usize);
                true
            }
            Screen::Settings => self.activate_setting(self.nav.focus()),
            Screen::Files => self.files_open(self.nav.focus()),
            _ => false,
        }
    }

    /// Applies the setting under the focus.
    ///
    /// Only the rows that change the layout act: the face and the about row
    /// are information. A change re-lays out the open book, which is what
    /// makes the setting visible on the page the reader returns to.
    fn activate_setting(&mut self, index: usize) -> bool {
        let mut settings = self.settings;
        match index {
            0 => settings.size = settings.size.next(),
            1 => settings.margin = next_margin(settings.margin),
            2 => settings.leading = next_leading(settings.leading),
            5 => {
                let next = self.state.library_sort().next();
                self.state.set_library_sort(next);
                return true;
            }
            6 => {
                self.nav.go(Screen::Files);
                return true;
            }
            // 7 is the backlight: one factory step up, wrapping at the
            // ceiling back to off, so Enter alone can reach both ends.
            SETTINGS_BACKLIGHT_ROW => {
                let level = self.frontlight.level();
                let next = if level >= BRIGHTNESS_MAX {
                    0
                } else {
                    (level + BRIGHTNESS_STEP).min(BRIGHTNESS_MAX)
                };
                self.frontlight.set_level(next);
                return true;
            }
            8 => {
                if let Some(action) = self.nav.back() {
                    self.apply(action);
                }
                return true;
            }
            _ => return false,
        }
        self.set_settings(settings);
        true
    }

    /// How many items the current screen's list holds.
    fn item_count(&self) -> usize {
        match self.nav.screen() {
            Screen::Home => self.recent_names().len(),
            Screen::Library => self.fs.len(),
            Screen::Notes => self.notes_entries().len(),
            Screen::Settings => 9,
            Screen::Files => self.files_entries().len(),
            _ => 0,
        }
    }

    /// The panel a list screen's rows live in.
    fn list_panel_rect(&self, screen: Screen) -> Option<Rect> {
        let panel = match screen {
            Screen::Home => Panel::RecentDocuments,
            Screen::Library => Panel::DocumentList,
            Screen::Notes => Panel::NoteList,
            Screen::Settings => Panel::SettingRow,
            Screen::Files => Panel::FileList,
            _ => return None,
        };
        panel_layout(screen)
            .panels
            .iter()
            .find(|p| p.panel == panel)
            .map(|p| p.rect)
    }

    /// The rectangle the rows are drawn in.
    ///
    /// It is inset from the panel's border, and it starts **below** the
    /// panel's label: the renderer draws the label first, and a row that
    /// began at the border would leave one lonely glyph of it in the margin.
    fn list_rect(&self, screen: Screen) -> Option<Rect> {
        let top = if screen == Screen::Home { 56 } else { 8 };
        const SIDE: u32 = 8;
        let panel = self.list_panel_rect(screen)?;
        Some(Rect::new(
            panel.x + SIDE,
            panel.y + top,
            panel.width.saturating_sub(2 * SIDE),
            panel.height.saturating_sub(top + SIDE),
        ))
    }

    /// The rows a list screen shows.
    ///
    /// The list is built from the same state the screen draws, so the row
    /// under a finger is the row the reader saw. The kit's window follows
    /// the focus, so drawing and the hit test agree without the
    /// application tracking a scroll offset of its own.
    /// Every bookmark, newest book first, as the Notes screen lists them.
    fn notes_entries(&self) -> Vec<NoteEntry> {
        let mut entries = Vec::new();
        for path in self.state.history() {
            for bookmark in self.state.bookmarks(path) {
                let page_label = format!("с. {}", bookmark.page.saturating_add(1));
                // The menu's own label for a plain book is the page number;
                // do not print it twice.
                let label = if bookmark.label == page_label {
                    format!("{} {}", clip(path, 20), page_label)
                } else {
                    format!("{} {} {}", clip(path, 20), page_label, bookmark.label)
                };
                entries.push(NoteEntry {
                    path: path.clone(),
                    page: bookmark.page,
                    label,
                });
            }
        }
        entries
    }

    /// A short quote from the current page, for anchoring a note.
    fn page_quote(&self) -> Option<String> {
        let book = self.book.as_ref()?;
        let page = book.pages.get(book.index)?;
        let text = normalize_text(&page_text(page));
        if text.is_empty() {
            return None;
        }
        Some(clip_bytes(&text, texet_reader_state::MAX_QUOTE).to_string())
    }

    /// The page whose text contains the longest prefix of `quote`.
    ///
    /// A quote can be cut by a page boundary after a typography change: the
    /// words are all still there, but on two pages. The anchor then falls
    /// back to shorter prefixes (40, 24, 16, 8 characters) so the note
    /// follows its text instead of being lost.
    fn find_quote_page(&self, quote: &str) -> Option<usize> {
        let book = self.book.as_ref()?;
        let chars: Vec<char> = quote.chars().collect();
        let mut candidates = alloc::vec![quote.to_string()];
        for cut in [40usize, 24, 16, 8] {
            if chars.len() > cut {
                candidates.push(chars[..cut].iter().collect());
            }
        }
        for candidate in candidates {
            if let Some(found) = book
                .pages
                .iter()
                .position(|rendered| normalize_text(&page_text(rendered)).contains(&candidate))
            {
                return Some(found);
            }
        }
        None
    }

    /// Re-anchors notes whose quote is no longer on the recorded page.
    ///
    /// A typography change moves page boundaries, not the text. A note keeps
    /// its quote, so it is moved to the page the quote now lives on; a quote
    /// that is no longer on any page stays where it was and is left alone.
    fn reanchor_notes(&mut self, name: &str) {
        let Some(book) = &self.book else {
            return;
        };
        let quotes: Vec<(u32, String)> = self
            .state
            .bookmarks(name)
            .iter()
            .filter_map(|bookmark| bookmark.quote.clone().map(|quote| (bookmark.page, quote)))
            .collect();
        let mut moves = Vec::new();
        for (page, quote) in quotes {
            let quote = normalize_text(&quote);
            let still_there = book
                .pages
                .get(page as usize)
                .map(|rendered| normalize_text(&page_text(rendered)).contains(&quote))
                .unwrap_or(false);
            if still_there {
                continue;
            }
            if let Some(found) = self.find_quote_page(&quote) {
                moves.push((page, found as u32));
            }
        }
        for (from, to) in moves {
            self.state.reanchor_bookmark(name, from, to);
        }
    }

    /// A known book's page, page count and rounded percentage.
    ///
    /// None when the book has not been opened: the state records the total
    /// only after a pagination, and a guess would be worse than a size.
    fn book_progress(&self, name: &str) -> Option<(u32, u32, u8)> {
        let page = self.state.position(name)?;
        let total = self.state.total_pages(name)?;
        let percent = ((page.saturating_add(1)) * 100 + total / 2) / total;
        Some((page, total, percent.min(100) as u8))
    }

    /// The recent books that are still on the shelf, most recent first.
    fn recent_names(&self) -> Vec<String> {
        let shelf = self.fs.list();
        self.state
            .history()
            .iter()
            .filter(|name| shelf.iter().any(|entry| &entry.name == *name))
            .cloned()
            .collect()
    }

    fn list_for(&self, screen: Screen) -> Option<UiList> {
        let rows: Vec<UiRow> = match screen {
            Screen::Home => self
                .recent_names()
                .iter()
                .map(|name| {
                    let row = UiRow::new(clip_ellipsis(self.title_of(name), 43).to_string())
                        .with_lead(self.shelf_lead());
                    match self.book_progress(name) {
                        Some((page, total, percent)) => row
                            .with_value(format!("с. {}/{}", page.saturating_add(1), total))
                            .with_progress(percent),
                        None => row.with_value(
                            self.state
                                .position(name)
                                .map(|page| format!("с. {}", page.saturating_add(1)))
                                .unwrap_or_else(|| String::from("Новая")),
                        ),
                    }
                })
                .collect(),
            Screen::Library => self
                .shelf_entries()
                .iter()
                .map(|entry| {
                    let row = UiRow::new(clip_ellipsis(self.title_of(&entry.name), 43).to_string())
                        .with_lead(self.shelf_lead());
                    match self.book_progress(&entry.name) {
                        Some((_, _, percent)) => {
                            row.with_value(format!("{percent}%")).with_progress(percent)
                        }
                        None => row.with_value(format_label(&entry.name)),
                    }
                })
                .collect(),
            Screen::Notes => self
                .notes_entries()
                .iter()
                .map(|entry| UiRow::new(clip(&entry.label, 44).to_string()))
                .collect(),
            Screen::Files => self
                .files_entries()
                .iter()
                .map(|node| {
                    let row = UiRow::new(clip(&node.name, 40).to_string());
                    if node.is_dir {
                        row.with_value(String::from("Папка"))
                    } else if card::is_book(&node.name) && self.fs.contains(&node.name) {
                        row.with_value(node.size.to_string())
                    } else if card::is_book(&node.name) {
                        // The import could not take it — there was no room.
                        // A tap does nothing, and the row says why.
                        row.with_value(String::from("Не открыт"))
                    } else {
                        row.with_value(String::from("Файл"))
                    }
                })
                .collect(),
            Screen::Settings => alloc::vec![
                UiRow::new("Размер текста").with_value(match self.settings.size.title() {
                    "SMALL" => "Мелкий",
                    "NORMAL" => "Обычный",
                    "LARGE" => "Крупный",
                    _ => "Очень крупный",
                }),
                UiRow::new("Поля").with_value(format!("{} пикс.", self.settings.margin)),
                UiRow::new("Интервал").with_value(format!("{} пикс.", self.settings.leading)),
                UiRow::new("Шрифт").with_value("teXet Mono"),
                UiRow::new("О книге").with_value("TB-176FL"),
                UiRow::new("Сортировка").with_value(match self.state.library_sort() {
                    texet_reader_state::LibrarySort::Name => "Название",
                    texet_reader_state::LibrarySort::Size => "Размер",
                    texet_reader_state::LibrarySort::Recent => "Недавние",
                }),
                UiRow::new("Карта памяти").with_value(String::from("Файлы")),
                UiRow::new("ПОДСВЕТКА").with_value(
                    self.brightness_display()
                        .unwrap_or_else(|| String::from("ВЫКЛ"))
                ),
                UiRow::new("НАЗАД"),
            ],
            _ => return None,
        };
        let mut list = UiList::new(rows);
        if !list.is_empty() {
            list.focus = self.nav.focus().min(list.len() - 1);
        }
        Some(list)
    }

    /// A tap on a list screen.
    ///
    /// The row under the finger becomes the focus and is then activated: the
    /// library opens that book, the settings only move the focus. `None`
    /// means the point belongs to another screen (or outside the panel), and
    /// the model's navigation answers it.
    fn pointer_on_list(&mut self, x: u32, y: u32) -> Option<bool> {
        let screen = self.nav.screen();
        let panel = self.list_panel_rect(screen)?;
        let point = Point::new(x, y);
        if !panel.contains(point) {
            return None;
        }
        let rect = self.list_rect(screen)?;
        if !rect.contains(point) {
            // The margin between the border and the rows: a finger there is
            // not a row, and it must not open the focused one.
            return Some(false);
        }
        let Some(index) = self.list_for(screen)?.hit(rect, x, y) else {
            // The blank space below the last row.
            return Some(false);
        };
        let moved = self.nav.focus() != index;
        self.nav.set_focus(index);
        let activated = self.apply(Action::Activate);
        Some(moved || activated)
    }

    /// Answers an input while the contents menu is open.
    fn handle_menu(&mut self, input: Input) -> bool {
        let Some(menu) = self.menu else {
            return false;
        };
        match input {
            Input::Key(Key::Back) => {
                self.menu = None;
                true
            }
            Input::Key(Key::Up) => {
                let next = menu.focus.saturating_sub(1);
                self.menu = Some(MenuState { focus: next });
                next != menu.focus
            }
            Input::Key(Key::Down) => {
                let last = self
                    .menu_list()
                    .map(|list| list.len().saturating_sub(1))
                    .unwrap_or(0);
                let next = (menu.focus + 1).min(last);
                self.menu = Some(MenuState { focus: next });
                next != menu.focus
            }
            Input::Key(Key::Ok) => self.activate_menu(menu.focus),
            // Left and right would turn the page behind the overlay.
            Input::Key(_) => true,
            Input::Pointer { x, y } => {
                let point = Point::new(x, y);
                let outer = self.menu_outer_rect();
                if !outer.contains(point) {
                    // A tap outside the menu closes it, as a dialog would.
                    self.menu = None;
                    return true;
                }
                let rect = self.menu_list_rect();
                if !rect.contains(point) {
                    return true;
                }
                let Some(index) = self.menu_list().and_then(|list| list.hit(rect, x, y)) else {
                    return true;
                };
                self.activate_menu(index)
            }
        }
    }

    /// Applies the menu's focused row and closes the menu.
    ///
    /// Row 0 is the bookmark action; the contents entries follow; the last
    /// row only closes. A book without headings keeps the bookmark row, so
    /// a plain TXT can be marked from the same menu.
    fn activate_menu(&mut self, index: usize) -> bool {
        if index == 1 {
            self.menu = None;
            self.note = Some(NoteState::default());
            return true;
        }
        if index == 2 {
            self.menu = None;
            let action = self.nav.go(Screen::Search);
            return self.apply(action);
        }
        if index == 0 {
            let Some(book) = self.book.as_ref() else {
                self.menu = None;
                return false;
            };
            let name = book.name.clone();
            let page = book.index as u32;
            if self
                .state
                .bookmarks(&name)
                .iter()
                .any(|bookmark| bookmark.page == page)
            {
                self.state.remove_bookmark(&name, page);
                self.menu = None;
                return true;
            }
            // The label is the chapter the page is in, when the paginator
            // knows one; a plain TXT gets the page number.
            let label = book
                .toc
                .entries
                .iter()
                .rev()
                .find(|entry| {
                    entry
                        .page
                        .map(|start| start as usize <= book.index)
                        .unwrap_or(false)
                })
                .map(|entry| clip(&entry.text, 24).to_string())
                .unwrap_or_else(|| format!("с. {}", page.saturating_add(1)));
            let added = self.state.add_bookmark(&name, page, &label);
            self.menu = None;
            return added;
        }
        if let Some(page) = self
            .book
            .as_ref()
            .and_then(|book| book.toc.entries.get(index - 3))
            .and_then(|entry| entry.page)
        {
            let _ = self.go_to_page(page as usize);
        }
        self.menu = None;
        true
    }

    /// The menu's list: the contents, indented by level, then `CLOSE`.
    fn menu_list(&self) -> Option<UiList> {
        let book = self.book.as_ref()?;
        let bookmarked = self
            .state
            .bookmarks(&book.name)
            .iter()
            .any(|bookmark| bookmark.page == book.index as u32);
        let mut rows: Vec<UiRow> = alloc::vec![
            UiRow::new(if bookmarked {
                "Убрать закладку"
            } else {
                "Добавить закладку"
            }),
            UiRow::new("Заметка"),
            UiRow::new("Поиск по книге"),
        ];
        rows.extend(book.toc.entries.iter().map(|entry| {
            let indent = "  ".repeat(entry.level.saturating_sub(1) as usize);
            let label = format!("{indent}{}", entry.text);
            let value = entry
                .page
                .map(|page| page.saturating_add(1).to_string())
                .unwrap_or_default();
            UiRow::new(clip(&label, 40).to_string()).with_value(value)
        }));
        rows.push(UiRow::new("Закрыть"));
        let mut list = UiList::new(rows);
        list.focus = self
            .menu
            .map(|menu| menu.focus)
            .unwrap_or(0)
            .min(list.len().saturating_sub(1));
        Some(list)
    }

    /// The contents overlay's rectangle: a modal panel inside the screen.
    fn menu_outer_rect(&self) -> Rect {
        Rect::new(
            24,
            88,
            self.dims.width.saturating_sub(48),
            self.dims.height.saturating_sub(160),
        )
    }

    /// Where the menu's rows are drawn.
    fn menu_list_rect(&self) -> Rect {
        let outer = self.menu_outer_rect();
        Rect::new(
            outer.x + 8,
            outer.y + 48,
            outer.width.saturating_sub(16),
            outer.height.saturating_sub(56),
        )
    }

    /// Draws the contents overlay over the page.
    fn draw_menu(&self, frame: &mut Frame) {
        let outer = self.menu_outer_rect();
        frame.fill_rect(outer, Gray::WHITE);
        // The same two-pixel border a panel carries.
        frame.fill_rect(Rect::new(outer.x, outer.y, outer.width, 2), Gray::BLACK);
        frame.fill_rect(
            Rect::new(outer.x, outer.bottom().saturating_sub(2), outer.width, 2),
            Gray::BLACK,
        );
        frame.fill_rect(Rect::new(outer.x, outer.y, 2, outer.height), Gray::BLACK);
        frame.fill_rect(
            Rect::new(outer.right().saturating_sub(2), outer.y, 2, outer.height),
            Gray::BLACK,
        );
        let header = Rect::new(outer.x + 2, outer.y + 2, outer.width.saturating_sub(4), 40);
        texet_ui_kit::Text::new("МЕНЮ ЧТЕНИЯ")
            .scale(2)
            .inverted()
            .draw(frame, header);
        if let Some(list) = self.menu_list() {
            list.draw(frame, self.menu_list_rect());
        }
    }

    /// The Search screen's own input: the keyboard and the results.
    fn handle_search(&mut self, input: Input) -> bool {
        match input {
            Input::Key(Key::Back) => {
                self.search = None;
                let action = self.nav.back().unwrap_or(Action::None);
                self.apply(action)
            }
            Input::Pointer { x, y } => {
                let point = Point::new(x, y);
                for (key, rect) in self.search_keys() {
                    if rect.contains(point) {
                        return self.search_key(key);
                    }
                }
                if self.search.as_ref().map(|s| s.submitted).unwrap_or(false) {
                    let rect = self.search_results_rect();
                    if rect.contains(point) {
                        let row = ((y - rect.y) / SEARCH_RESULT_ROW) as usize;
                        let (first, _) = self.search_window();
                        let hit = self
                            .search
                            .as_ref()
                            .and_then(|state| state.results.get(first + row))
                            .cloned();
                        if let Some(hit) = hit {
                            self.search = None;
                            self.nav.go(Screen::Reader);
                            let _ = self.go_to_page(hit.page);
                            return true;
                        }
                    }
                }
                false
            }
            Input::Key(key) => self.search_keyboard_key(key),
        }
    }

    /// The arrow and OK keys while the hits are shown.
    ///
    /// The panel shows a window of them; moving the focus scrolls the
    /// window, and OK opens the page the focused hit is on — which is what a
    /// find that reports a page number is for.
    fn search_keyboard_key(&mut self, key: Key) -> bool {
        let ready = self
            .search
            .as_ref()
            .is_some_and(|state| state.submitted && !state.results.is_empty());
        if !ready {
            return false;
        }
        match key {
            Key::Up | Key::Down => {
                let Some(state) = &mut self.search else {
                    return false;
                };
                let last = state.results.len().saturating_sub(1);
                let next = if key == Key::Up {
                    state.focus.saturating_sub(1)
                } else {
                    (state.focus + 1).min(last)
                };
                let moved = next != state.focus;
                state.focus = next;
                moved
            }
            Key::Ok => {
                let hit = self
                    .search
                    .as_ref()
                    .and_then(|state| state.results.get(state.focus).cloned());
                let Some(hit) = hit else {
                    return false;
                };
                self.search = None;
                self.nav.go(Screen::Reader);
                let _ = self.go_to_page(hit.page);
                true
            }
            _ => false,
        }
    }

    /// The slice of hits the panel shows, as (first, count).
    fn search_window(&self) -> (usize, usize) {
        let rect = self.search_results_rect();
        let visible = (rect.height / SEARCH_RESULT_ROW).max(1) as usize;
        let Some(state) = &self.search else {
            return (0, 0);
        };
        let total = state.results.len();
        let count = visible.min(total);
        if count == 0 {
            return (0, 0);
        }
        let focus = state.focus.min(total - 1);
        // The focused hit sits as near the middle as the ends allow.
        let first = focus.saturating_sub(count / 2).min(total - count);
        (first, count)
    }

    /// Applies one key of the search keyboard.
    fn search_key(&mut self, key: SearchKey) -> bool {
        if key == SearchKey::Enter {
            let Some(query) = self.search.as_ref().map(|state| state.query.clone()) else {
                return false;
            };
            let results: Vec<PageHit> = self.search(&query).into_iter().take(SEARCH_HITS).collect();
            if let Some(state) = &mut self.search {
                state.results = results;
                state.submitted = true;
                state.focus = 0;
                return true;
            }
            return false;
        }
        let Some(state) = &mut self.search else {
            return false;
        };
        let changed = edit_keyboard(key, &mut state.keyboard, &mut state.query);
        if changed.is_some() {
            state.submitted = false;
            state.results.clear();
        }
        changed.unwrap_or(false)
    }

    /// The Search screen's panel.
    fn search_panel_rect(&self) -> Option<Rect> {
        panel_layout(Screen::Search)
            .panels
            .iter()
            .find(|p| p.panel == Panel::SearchResults)
            .map(|p| p.rect)
    }

    /// The keys of the on-screen keyboard and where they sit.
    ///
    /// Nine columns fit the 584-pixel panel with a 64-pixel row. The special
    /// row is toggle, space, delete and enter, spanning 2, 3, 2 and 2
    /// columns.
    fn search_keys(&self) -> Vec<(SearchKey, Rect)> {
        let Some(panel) = self.search_panel_rect() else {
            return Vec::new();
        };
        let keyboard = self
            .search
            .as_ref()
            .map(|state| state.keyboard)
            .unwrap_or_default();
        self.keyboard_keys(panel, keyboard)
    }

    /// The keys of a keyboard drawn in `panel` with the given layout.
    fn keyboard_keys(&self, panel: Rect, keyboard: KeyboardState) -> Vec<(SearchKey, Rect)> {
        let layout = keyboard.layout;
        let shift = keyboard.shift;
        let rows: Vec<&str> = match layout {
            SearchLayout::Cyrillic => {
                alloc::vec!["ЙЦУКЕНГШЩ", "ЗХФЫВАПРО", "ЛДЖЭЯЧСМИ", "ТЬБЮЁЪ.,!",]
            }
            SearchLayout::Latin => alloc::vec!["QWERTYUIO", "PASDFGHJK", "LZXCVBNM."],
            SearchLayout::Symbols => {
                alloc::vec!["123456789", "0.,!?@:;/", "()[]{}\"'<", ">+-=_*&#%",]
            }
        };
        let slot = panel.width.saturating_sub(16) / 9;
        let key_h = 64u32;
        let total_h = (rows.len() as u32 + 1) * key_h;
        let y0 = panel
            .y
            .saturating_add(panel.height.saturating_sub(total_h + 8));
        let mut keys = Vec::new();
        for (row_index, row) in rows.iter().enumerate() {
            for (column, ch) in row.chars().enumerate() {
                let shown = if shift || layout == SearchLayout::Symbols {
                    ch
                } else {
                    ch.to_lowercase().next().unwrap_or(ch)
                };
                let x = panel.x + 8 + column as u32 * slot;
                keys.push((
                    SearchKey::Char(shown),
                    Rect::new(
                        x + 1,
                        y0 + row_index as u32 * key_h + 1,
                        slot.saturating_sub(2),
                        key_h - 2,
                    ),
                ));
            }
        }
        let y = y0 + rows.len() as u32 * key_h;
        let mut x = panel.x + 8;
        for (slots, key) in [
            (1u32, SearchKey::Shift),
            (1, SearchKey::Symbols),
            (1, SearchKey::Layout),
            (3, SearchKey::Space),
            (1, SearchKey::Char('.')),
            (1, SearchKey::Delete),
            (1, SearchKey::Enter),
        ] {
            let width = slot * slots;
            keys.push((
                key,
                Rect::new(x + 1, y + 1, width.saturating_sub(2), key_h - 2),
            ));
            x += width;
        }
        keys
    }

    /// The area above the keyboard where the results are listed.
    fn search_results_rect(&self) -> Rect {
        let Some(panel) = self.search_panel_rect() else {
            return Rect::EMPTY;
        };
        let top = panel.y + 64;
        let bottom = self
            .search_keys()
            .first()
            .map(|(_, rect)| rect.y)
            .unwrap_or(panel.bottom())
            .saturating_sub(8);
        Rect::new(
            panel.x + 8,
            top,
            panel.width.saturating_sub(16),
            bottom.saturating_sub(top),
        )
    }

    /// The note editor's input.
    fn handle_note(&mut self, input: Input) -> bool {
        match input {
            Input::Key(Key::Back) => {
                self.note = None;
                true
            }
            Input::Key(Key::Ok) => self.save_note(),
            Input::Pointer { x, y } => {
                let point = Point::new(x, y);
                for (key, rect) in self.note_keys() {
                    if rect.contains(point) {
                        if key == SearchKey::Enter {
                            return self.save_note();
                        }
                        let Some(note) = &mut self.note else {
                            return false;
                        };
                        return edit_keyboard_limited(
                            key,
                            &mut note.keyboard,
                            &mut note.text,
                            texet_reader_state::MAX_LABEL,
                        )
                        .unwrap_or(false);
                    }
                }
                false
            }
            Input::Key(_) => false,
        }
    }

    /// Saves the note as a bookmark label on the page it was written on.
    fn save_note(&mut self) -> bool {
        let Some(note) = &self.note else {
            return false;
        };
        let text = note.text.trim().to_string();
        if text.is_empty() {
            self.note = None;
            return true;
        }
        let Some(book) = &self.book else {
            self.note = None;
            return false;
        };
        let name = book.name.clone();
        let page = book.index as u32;
        let quote = self.page_quote();
        let saved = match quote {
            Some(quote) => self.state.add_anchored_bookmark(&name, page, &text, &quote),
            None => self.state.add_bookmark(&name, page, &text),
        };
        if saved {
            self.note = None;
        }
        saved
    }

    /// The note editor's rectangle: the same modal panel as the menu.
    fn note_outer_rect(&self) -> Rect {
        Rect::new(
            24,
            88,
            self.dims.width.saturating_sub(48),
            self.dims.height.saturating_sub(160),
        )
    }

    /// Where the note's keyboard sits: the bottom of the modal.
    fn note_keyboard_area(&self) -> Rect {
        let outer = self.note_outer_rect();
        let height = 5 * 64 + 8;
        Rect::new(
            outer.x + 8,
            outer
                .y
                .saturating_add(outer.height.saturating_sub(height + 8)),
            outer.width.saturating_sub(16),
            height,
        )
    }

    /// The note keyboard's keys.
    fn note_keys(&self) -> Vec<(SearchKey, Rect)> {
        let keyboard = self
            .note
            .as_ref()
            .map(|note| note.keyboard)
            .unwrap_or_default();
        self.keyboard_keys(self.note_keyboard_area(), keyboard)
    }

    /// Draws the modal note editor: title, text and keyboard.
    fn draw_note(&self, frame: &mut Frame) {
        let outer = self.note_outer_rect();
        frame.fill_rect(outer, Gray::WHITE);
        let border = 2;
        frame.fill_rect(
            Rect::new(outer.x, outer.y, outer.width, border),
            Gray::BLACK,
        );
        frame.fill_rect(
            Rect::new(
                outer.x,
                outer.bottom().saturating_sub(border),
                outer.width,
                border,
            ),
            Gray::BLACK,
        );
        frame.fill_rect(
            Rect::new(outer.x, outer.y, border, outer.height),
            Gray::BLACK,
        );
        frame.fill_rect(
            Rect::new(
                outer.right().saturating_sub(border),
                outer.y,
                border,
                outer.height,
            ),
            Gray::BLACK,
        );
        let header = Rect::new(outer.x + 2, outer.y + 2, outer.width.saturating_sub(4), 40);
        texet_ui_kit::Text::new("Заметка")
            .scale(2)
            .inverted()
            .draw(frame, header);

        let keyboard = self.note_keyboard_area();
        let text_rect = Rect::new(
            outer.x + 8,
            header.bottom() + 8,
            outer.width.saturating_sub(16),
            keyboard.y.saturating_sub(header.bottom() + 16),
        );
        let (text, keyboard_state) = match &self.note {
            Some(note) => (note.text.as_str(), note.keyboard),
            None => ("", KeyboardState::default()),
        };
        if text.is_empty() {
            let _ = draw_text_in(
                frame,
                frame.dims(),
                "Введите заметку",
                text_rect.x,
                text_rect.y,
                1,
                Gray::BLACK,
            );
        } else {
            let max_lines = (text_rect.height / 18) as usize;
            for (index, line) in wrap_text(text, text_rect.width, max_lines)
                .iter()
                .enumerate()
            {
                let _ = draw_text_in(
                    frame,
                    frame.dims(),
                    line,
                    text_rect.x,
                    text_rect.y + index as u32 * 18,
                    1,
                    Gray::BLACK,
                );
            }
        }
        self.draw_keyboard(frame, keyboard, keyboard_state);
    }

    /// Draws one keyboard in an area, with its own layout and case.
    fn draw_keyboard(&self, frame: &mut Frame, area: Rect, keyboard: KeyboardState) {
        for (key, rect) in self.keyboard_keys(area, keyboard) {
            draw_key(frame, rect, &key_label(key, keyboard.layout));
        }
    }

    /// Draws the Search screen: query, results and keyboard.
    fn draw_search(&self, frame: &mut Frame) {
        let Some(panel) = self.search_panel_rect() else {
            return;
        };
        let (query, submitted, results, keyboard) = match &self.search {
            Some(state) => (
                state.query.as_str(),
                state.submitted,
                state.results.as_slice(),
                state.keyboard,
            ),
            None => ("", false, &[] as &[PageHit], KeyboardState::default()),
        };
        let prompt = if query.is_empty() {
            String::from("Введите слово")
        } else {
            format!(
                "> {}",
                query
                    .chars()
                    .rev()
                    .take(32)
                    .collect::<Vec<_>>()
                    .into_iter()
                    .rev()
                    .collect::<String>()
            )
        };
        let _ = draw_text_in(
            frame,
            frame.dims(),
            &prompt,
            panel.x + 8,
            panel.y + 18,
            2,
            Gray::BLACK,
        );

        if submitted {
            let rect = self.search_results_rect();
            if results.is_empty() {
                let _ = draw_text_in(
                    frame,
                    frame.dims(),
                    "Ничего не найдено",
                    rect.x,
                    rect.y + 8,
                    2,
                    Gray::BLACK,
                );
            } else {
                let (first, count) = self.search_window();
                let focus = self.search.as_ref().map(|state| state.focus).unwrap_or(0);
                for slot in 0..count {
                    let index = first + slot;
                    let Some(hit) = results.get(index) else {
                        continue;
                    };
                    let row = Rect::new(
                        rect.x,
                        rect.y + slot as u32 * SEARCH_RESULT_ROW,
                        rect.width,
                        SEARCH_RESULT_ROW.saturating_sub(4),
                    );
                    let focused = index == focus;
                    if focused {
                        frame.fill_rect(row, Gray::BLACK);
                    }
                    let label = format!(
                        "с. {} {}",
                        hit.page.saturating_add(1),
                        snippet(&hit.text, query, 25)
                    );
                    let _ = draw_text_in(
                        frame,
                        frame.dims(),
                        &label,
                        row.x + 4,
                        row.y + 14,
                        2,
                        if focused { Gray::WHITE } else { Gray::BLACK },
                    );
                }
            }
        }

        self.draw_keyboard(frame, panel, keyboard);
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
            .map(|p| {
                Dimensions::new(
                    p.rect.width.saturating_sub(8),
                    p.rect.height.saturating_sub(8),
                )
            })
            .unwrap_or(self.dims)
    }

    /// The page panel's position on the screen.
    fn page_origin(&self) -> (u32, u32) {
        let layout = panel_layout(Screen::Reader);
        layout
            .panels
            .iter()
            .find(|p| p.panel == texet_ui_model::Panel::Page)
            .map(|p| (p.rect.x + 4, p.rect.y + 4))
            .unwrap_or((0, 0))
    }

    /// The layout the pages are laid out with.
    fn layout_config(&self) -> LayoutConfig {
        self.settings
            .to_layout_config(texet_eink_raster::font::GLYPH_HEIGHT)
    }

    /// Goes to a screen, applying the model's decision.
    ///
    /// The application's own screens are the shell's; this is the entry point
    /// a host tool or the firmware uses to move between them without faking a
    /// touch. It reports whether anything changed.
    pub fn go_to_screen(&mut self, screen: Screen) -> bool {
        let action = self.nav.go(screen);
        self.apply(action)
    }

    /// The status line for a screen: the left segment names the screen, the
    /// middle carries the page, the right the count or the book.
    fn status_bar(&self, screen: Screen) -> StatusBar {
        let bar = StatusBar::new(title_ru(screen));
        match screen {
            Screen::Home => bar.with_right("teXet"),
            Screen::Library => {
                let books = self.fs.len();
                if books == 0 {
                    bar.with_right(if self.card_present {
                        "0"
                    } else {
                        "Нет карты"
                    })
                } else {
                    bar.with_right(format!("{}/{}", (self.nav.focus() + 1).min(books), books))
                }
            }
            Screen::Files => {
                let right = match self.card_free {
                    Some(free) => free_text(free),
                    None => String::from("Нет карты"),
                };
                bar.with_center(self.files_path()).with_right(right)
            }
            Screen::Reader => match &self.book {
                Some(book) => {
                    let pages = book.pages.len().max(1);
                    let percent = ((book.index + 1) * 100 + pages / 2) / pages;
                    let chapter = book
                        .toc
                        .entries
                        .iter()
                        .rev()
                        .find(|entry| {
                            entry
                                .page
                                .map(|start| start as usize <= book.index)
                                .unwrap_or(false)
                        })
                        .map(|entry| clip(&entry.text, 24))
                        .unwrap_or("");
                    let center = if chapter.is_empty() {
                        format!("{}/{} {}%", book.index + 1, pages, percent.min(100))
                    } else {
                        format!(
                            "{}/{} {}% {}",
                            book.index + 1,
                            pages,
                            percent.min(100),
                            chapter
                        )
                    };
                    // The book's own title, not the file's name: the shelf
                    // calls it by name, the reader should too. The light's
                    // level joins it only when the light is on, so a light
                    // nobody turned up does not put "0 %" on every page.
                    let label = self.title_of(&book.name);
                    let right = match self.brightness_display() {
                        Some(light) => format!("{} {}", clip(label, 20), light),
                        None => clip(label, 28).to_string(),
                    };
                    bar.with_center(center).with_right(right)
                }
                None => bar,
            },
            Screen::Search => match &self.search {
                Some(state) if state.submitted && !state.results.is_empty() => {
                    let total = state.results.len();
                    bar.with_right(format!("{}/{}", state.focus.min(total - 1) + 1, total))
                }
                _ => bar,
            },
            _ => bar,
        }
    }

    /// Draws the inverted system header with the screen's status line.
    fn draw_status(&self, frame: &mut Frame, layout: &texet_ui_model::Layout, screen: Screen) {
        let Some(header) = layout.panels.first().map(|p| p.rect) else {
            return;
        };
        self.status_bar(screen).draw(frame, header);
    }

    fn draw_home(&self, frame: &mut Frame) {
        let ink = Gray::BLACK;
        let dims = self.dims;
        for item in panel_layout(Screen::Home).panels {
            let r = item.rect;
            let x = r.x + 12;
            let y = r.y + 16;
            let mut line = |text: &str, dy: u32, scale: u32| {
                let _ = draw_text_in(frame, dims, text, x, y + dy, scale, ink);
            };
            match item.panel {
                Panel::Clock => {
                    line("ЧАСЫ", 0, 2);
                    line(&self.status.clock_text(), 44, 6);
                }
                Panel::DeviceState => {
                    line("ЗАРЯД", 0, 2);
                    let battery = self
                        .status
                        .battery_percent
                        .map(|p| format!("{}%", p.min(100)))
                        .unwrap_or_else(|| String::from("--"));
                    line(&battery, 44, 6);
                }
                Panel::RecentDocuments => line("НЕДАВНИЕ", 0, 2),
                Panel::SystemFunctions => {
                    line("НАСТРОЙКИ", 0, 2);
                    line("Текст и свет", 44, 2);
                }
                Panel::LibraryShortcut => {
                    line("БИБЛИОТЕКА", 0, 2);
                    line(&format!("Книг: {}", self.fs.len()), 44, 2);
                }
                _ => continue,
            }
            frame.fill_rect(Rect::new(x, r.y, r.width.saturating_sub(24), 3), ink);
        }
        self.draw_list_screen(frame, Screen::Home);
        self.draw_covers(frame, Screen::Home);
    }

    fn draw_library(&self, frame: &mut Frame) {
        self.draw_list_screen(frame, Screen::Library);
        self.draw_covers(frame, Screen::Library);
    }

    /// The space a shelf row reserves for a cover.
    ///
    /// It is reserved on **every** row of the screen or on none: a list whose
    /// labels start at two different places reads as a mistake.
    fn shelf_lead(&self) -> u32 {
        if self.meta.iter().any(|meta| meta.cover.is_some()) {
            cover::COVER_WIDTH + 12
        } else {
            0
        }
    }

    /// The books a list screen shows, in the order it shows them.
    fn names_on(&self, screen: Screen) -> Vec<String> {
        match screen {
            Screen::Library => self
                .shelf_entries()
                .iter()
                .map(|entry| entry.name.clone())
                .collect(),
            Screen::Home => self.recent_names(),
            _ => Vec::new(),
        }
    }

    /// Draws each book's cover into the space its row reserved.
    fn draw_covers(&self, frame: &mut Frame, screen: Screen) {
        let (Some(rect), Some(list)) = (self.list_rect(screen), self.list_for(screen)) else {
            return;
        };
        for (index, name) in self.names_on(screen).iter().enumerate() {
            let Some(image) = self.cover_of(name) else {
                continue;
            };
            let Some(row) = list.row_rect(rect, index) else {
                continue;
            };
            let invert = index == list.focus;
            let x0 = row.x + 6;
            let y0 = row.y + (row.height.saturating_sub(image.height)) / 2;
            for y in 0..image.height {
                for x in 0..image.width {
                    let dst = Point::new(x0 + x, y0 + y);
                    if dst.x < frame.dims().width && dst.y < frame.dims().height {
                        let tone = image.tone(x, y);
                        let tone = if invert { 15 - tone } else { tone };
                        frame.set(dst, Gray::new(tone));
                    }
                }
            }
        }
    }

    /// Draws the reading settings as rows in the settings panel.
    fn draw_settings(&self, frame: &mut Frame) {
        self.draw_list_screen(frame, Screen::Settings);
    }

    /// Draws a list screen's rows in its panel.
    ///
    /// The rows are the widget kit's, and they are at least the 64-pixel
    /// touch minimum: the old rows were 28 px tall, which a finger cannot
    /// hit and which the model's own accessibility rule forbids.
    fn draw_list_screen(&self, frame: &mut Frame, screen: Screen) {
        let (Some(rect), Some(list)) = (self.list_rect(screen), self.list_for(screen)) else {
            return;
        };
        if list.is_empty() {
            let message = match screen {
                Screen::Home => "Откройте книгу в библиотеке",
                Screen::Notes => "Заметок пока нет",
                Screen::Files if self.card_present => "Карта памяти пуста",
                Screen::Library if self.card_present => "На карте пока нет книг",
                Screen::Files | Screen::Library => "Вставьте карту памяти",
                _ => "На карте пока нет книг",
            };
            draw_text_in(
                frame,
                frame.dims(),
                message,
                rect.x + 4,
                rect.y + 8,
                1,
                Gray::BLACK,
            );
            return;
        }
        list.draw(frame, rect);
    }

    /// Draws the current screen into a frame.
    ///
    /// The screen comes from the interface's model, the status line replaces
    /// the model's placeholder header, and the open book's page is drawn
    /// **into** the reader screen's page panel — so what is on the panel is
    /// the book's own text. The list screens draw their rows from the same
    /// state the navigation uses; the row under the focus is inverted.
    pub fn render(&self, frame: &mut Frame) {
        let screen = self.nav.screen();
        let layout = panel_layout(screen);
        frame.fill(Gray::WHITE);
        self.draw_status(frame, &layout, screen);
        match screen {
            Screen::Home => self.draw_home(frame),
            Screen::Library => self.draw_library(frame),
            Screen::Notes => self.draw_list_screen(frame, Screen::Notes),
            Screen::Files => self.draw_list_screen(frame, Screen::Files),
            Screen::Search => self.draw_search(frame),
            Screen::Settings => self.draw_settings(frame),
            Screen::Reader => {
                if self.note.is_some() {
                    self.draw_note(frame);
                    return;
                }
                if self.menu.is_some() {
                    self.draw_menu(frame);
                    return;
                }
                let Some(book) = &self.book else {
                    texet_ui_kit::Text::new("Сначала откройте книгу")
                        .scale(2)
                        .draw(frame, Rect::new(28, 112, 544, 48));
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
            Screen::Network
            | Screen::Remote
            | Screen::SystemInfo
            | Screen::Diagnostics
            | Screen::Firmware
            | Screen::Developer => self.draw_placeholder(frame, screen),
        }
    }

    fn draw_placeholder(&self, frame: &mut Frame, screen: Screen) {
        let layout = panel_layout(screen);
        let Some(panel) = layout
            .panels
            .iter()
            .find(|p| p.panel != Panel::SystemHeader)
        else {
            return;
        };
        let rect = panel.rect;
        let _ = draw_text_in(
            frame,
            frame.dims(),
            if screen == Screen::SystemInfo {
                "УСТРОЙСТВО"
            } else {
                "НЕДОСТУПНО В ЭТОЙ СБОРКЕ"
            },
            rect.x + 12,
            rect.y + 16,
            2,
            Gray::BLACK,
        );
        let reason = match screen {
            Screen::Network => "Нет драйвера Wi-Fi",
            Screen::Remote => "Удалённый доступ отключён",
            Screen::SystemInfo => "teXet TB-176FL",
            Screen::Diagnostics => "Диагностика отключена",
            Screen::Firmware => "Обновление не поддерживается",
            Screen::Developer => "Режим разработчика выключен",
            _ => "",
        };
        let _ = draw_text_in(
            frame,
            frame.dims(),
            reason,
            rect.x + 12,
            rect.y + 56,
            2,
            Gray::BLACK,
        );
    }

    /// Draws the current screen into a fresh frame of the panel's geometry.
    pub fn render_to_frame(&self) -> Frame {
        let mut frame = Frame::new(self.dims, PixelFormat::Gray4);
        self.render(&mut frame);
        frame
    }
}

fn title_ru(screen: Screen) -> &'static str {
    match screen {
        Screen::Home => "ГЛАВНАЯ",
        Screen::Library => "БИБЛИОТЕКА",
        Screen::Reader => "ЧТЕНИЕ",
        Screen::Search => "ПОИСК",
        Screen::Notes => "ЗАМЕТКИ",
        Screen::Settings => "НАСТРОЙКИ",
        Screen::Files => "ФАЙЛЫ",
        Screen::Network => "СЕТЬ",
        Screen::Remote => "ДОСТУП",
        Screen::SystemInfo => "СИСТЕМА",
        Screen::Diagnostics => "ДИАГНОСТИКА",
        Screen::Firmware => "ПРОШИВКА",
        Screen::Developer => "РАЗРАБОТЧИК",
    }
}

/// A book's format, as a library row says it: short, and never a guess.
///
/// A byte count tells a reader nothing; the format tells them what they are
/// about to open. A name whose extension names no format says so.
fn format_label(name: &str) -> &'static str {
    let extension = name.rsplit('.').next().unwrap_or("");
    match Format::from_extension(extension) {
        Format::PlainText => "TXT",
        Format::Markdown => "MD",
        Format::Json => "JSON",
        Format::Csv => "CSV",
        Format::Epub => "EPUB",
        Format::Fb2 => "FB2",
        Format::Docx => "DOCX",
        Format::Odt => "ODT",
        Format::Html => "HTML",
        Format::Rtf => "RTF",
        Format::Png => "PNG",
        Format::Jpeg => "JPG",
        Format::Unknown => "?",
    }
}

/// A free-space figure the status bar can carry: whole megabytes, whole
/// kilobytes, or bytes when it is less than one.
fn free_text(bytes: u64) -> String {
    const KB: u64 = 1024;
    const MB: u64 = 1024 * 1024;
    if bytes >= MB {
        format!("{} МБ", bytes / MB)
    } else if bytes >= KB {
        format!("{} КБ", bytes / KB)
    } else {
        format!("{bytes} Б")
    }
}

/// The next margin in the settings ladder.
///
/// The values are whole millimetres of margin at this panel's scale: 16 is
/// a wide column, 32 a narrow one. A margin from a stored file that is not
/// on the ladder starts the ladder again, so the control never gets stuck.
fn next_margin(margin: u32) -> u32 {
    match margin {
        16 => 24,
        24 => 32,
        _ => 16,
    }
}

/// The next leading in the settings ladder.
fn next_leading(leading: u32) -> u32 {
    match leading {
        2 => 4,
        4 => 6,
        _ => 2,
    }
}

/// Applies the editing keys to a text and a keyboard.
///
/// `None` is Enter: the caller decides whether that runs a search or saves a
/// note. Every other key is handled here, so the search field and the note
/// buffer share one editing path.
fn edit_keyboard(key: SearchKey, keyboard: &mut KeyboardState, text: &mut String) -> Option<bool> {
    edit_keyboard_limited(key, keyboard, text, usize::MAX)
}

/// Applies the editing keys under an additional UTF-8 byte ceiling.
///
/// A note is stored as a reader-state bookmark label, which is bounded in
/// bytes (texet_reader_state::MAX_LABEL). Refusing a character past that
/// ceiling keeps the draft inside what the state can save; search still uses
/// the character ceiling alone.
fn edit_keyboard_limited(
    key: SearchKey,
    keyboard: &mut KeyboardState,
    text: &mut String,
    max_bytes: usize,
) -> Option<bool> {
    let room = |text: &String, ch: char| {
        text.chars().count() < TEXT_MAX_CHARS
            && text.len().saturating_add(ch.len_utf8()) <= max_bytes
    };
    match key {
        SearchKey::Char(ch) => {
            if room(text, ch) {
                text.push(ch);
            }
            Some(true)
        }
        SearchKey::Space => {
            if room(text, ' ') {
                text.push(' ');
            }
            Some(true)
        }
        SearchKey::Delete => {
            text.pop();
            Some(true)
        }
        SearchKey::Shift => {
            keyboard.shift = !keyboard.shift;
            Some(true)
        }
        SearchKey::Layout => {
            let next = match keyboard.layout {
                SearchLayout::Symbols => keyboard.letters,
                SearchLayout::Cyrillic => SearchLayout::Latin,
                SearchLayout::Latin => SearchLayout::Cyrillic,
            };
            keyboard.layout = next;
            keyboard.letters = next;
            Some(true)
        }
        SearchKey::Symbols => {
            if keyboard.layout == SearchLayout::Symbols {
                keyboard.layout = keyboard.letters;
            } else {
                keyboard.letters = keyboard.layout;
                keyboard.layout = SearchLayout::Symbols;
            }
            Some(true)
        }
        SearchKey::Enter => None,
    }
}

/// The label a keyboard key shows in a layout.
fn key_label(key: SearchKey, layout: SearchLayout) -> String {
    match key {
        SearchKey::Char(ch) => ch.to_string(),
        SearchKey::Space => match layout {
            SearchLayout::Latin => String::from("SPACE"),
            _ => String::from("ПРОБЕЛ"),
        },
        SearchKey::Delete => String::from("DEL"),
        SearchKey::Enter => String::from("OK"),
        SearchKey::Shift => String::from("SHIFT"),
        SearchKey::Symbols => {
            if layout == SearchLayout::Symbols {
                String::from("ABC")
            } else {
                String::from("?123")
            }
        }
        SearchKey::Layout => match layout {
            SearchLayout::Cyrillic => String::from("EN"),
            _ => String::from("RU"),
        },
    }
}

/// Wraps a note into lines that fit `max_width`, at most `max_lines`.
fn wrap_text(text: &str, max_width: u32, max_lines: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        let candidate = if line.is_empty() {
            String::from(word)
        } else {
            format!("{line} {word}")
        };
        if texet_eink_raster::font::text_width(&candidate, 1) <= max_width {
            line = candidate;
            continue;
        }
        if !line.is_empty() {
            lines.push(line);
            if lines.len() >= max_lines {
                return lines;
            }
        }
        line = String::from(word);
    }
    if !line.is_empty() && lines.len() < max_lines {
        lines.push(line);
    }
    lines
}

/// Draws one on-screen key: a dark rounded box with a paper label.
///
/// The dark keys follow the reference keyboard's look. The corners are cut
/// by a two-pixel radius — there is no anti-aliased shape drawing on this
/// panel, and a rounded corner is cheaper than the four tiny arcs it would
/// take to smooth one. The label is paper because the key is ink.
fn draw_key(frame: &mut Frame, rect: Rect, label: &str) {
    if rect.is_empty() {
        return;
    }
    let radius = 2u32;
    for y in rect.y..rect.bottom() {
        let inset = if y < rect.y + radius {
            radius - (y - rect.y)
        } else if y + radius >= rect.bottom() {
            radius.saturating_sub(rect.bottom().saturating_sub(1 + y))
        } else {
            0
        };
        let left = rect.x.saturating_add(inset);
        let right = rect.right().saturating_sub(inset);
        frame.fill_rect(
            Rect::new(left, y, right.saturating_sub(left), 1),
            Gray::BLACK,
        );
    }
    // A letter or a punctuation mark gets the larger face; a word keeps
    // scale 1 so SHIFT and ПРОБЕЛ still fit their keys.
    let scale = if label.chars().count() == 1 { 3 } else { 1 };
    let width = texet_eink_raster::font::text_width(label, scale);
    if width > rect.width.saturating_sub(8) {
        return;
    }
    let x = rect.x + (rect.width - width) / 2;
    let glyph = texet_eink_raster::font::GLYPH_HEIGHT * scale;
    let y = rect.y + rect.height.saturating_sub(glyph) / 2;
    let _ = draw_text_in(frame, frame.dims(), label, x, y, scale, Gray::WHITE);
}

/// A text with runs of whitespace collapsed to one space.
///
/// A quote has to survive a line break moving: the rendered page inserts a
/// newline between two drawing runs, and the same words after a typography
/// change may be split differently. The anchor is the words, not the breaks.
fn normalize_text(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A short window of a page around the first case-insensitive match.
///
/// A search result that shows the start of the page is a result the reader
/// has to open to understand. The window starts about half its width before
/// the match, and an ellipsis marks where it was cut.
fn snippet(text: &str, query: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    let lowered = text.to_lowercase();
    let needle = query.to_lowercase();
    let position = lowered
        .find(&needle)
        .map(|byte| lowered[..byte].chars().count());
    let Some(position) = position else {
        return clip(text, max_chars).to_string();
    };
    let chars: Vec<char> = text.chars().collect();
    let start = position.saturating_sub(max_chars / 3);
    let end = start.saturating_add(max_chars).min(chars.len());
    let mut out: String = chars[start..end].iter().collect();
    if start > 0 {
        out.insert(0, '…');
    }
    if end < chars.len() {
        out.push('…');
    }
    out
}

/// The first `max_chars` characters of `text`, on a character boundary.
fn clip(text: &str, max_chars: usize) -> &str {
    match text.char_indices().nth(max_chars) {
        Some((index, _)) => &text[..index],
        None => text,
    }
}

/// The longest UTF-8 prefix of text that fits in max_bytes.
fn clip_bytes(text: &str, max_bytes: usize) -> &str {
    if text.len() <= max_bytes {
        return text;
    }
    let mut end = 0;
    for (index, ch) in text.char_indices() {
        let next = index + ch.len_utf8();
        if next > max_bytes {
            break;
        }
        end = next;
    }
    &text[..end]
}

fn clip_ellipsis(text: &str, max_chars: usize) -> String {
    match text.char_indices().nth(max_chars) {
        Some((index, _)) => {
            let mut out = String::from(&text[..index]);
            out.push('…');
            out
        }
        None => String::from(text),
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
mod tests;
