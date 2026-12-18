//! What the reader remembers between sessions.
//!
//! Closing a book and coming back to the page you left it on is the
//! difference between a document viewer and a reader. This crate is that
//! memory: the **position**, the **bookmarks**, and the **history** of what
//! was read recently.
//!
//! # Why it is its own crate
//!
//! It is not part of the document engine: a document is a file's contents,
//! and this is what the *application* knows about it. It is also not part
//! of the interface model: the model says where the panels go, not what the
//! reader has bookmarked.
//!
//! # The format
//!
//! The store is a small line-oriented text format, hand-written, because
//! the firmware's dependency graph must stay empty (mission §19) and a
//! serialisation format is not worth a dependency:
//!
//! ```text
//! #tb-reader-state 1
//! d <path> <page>
//! b <path> <page> <label>
//! h <path>
//! ```
//!
//! A path and a label are escaped (`\\`, `\s` for a space, `\n` for a
//! newline, `\t` for a tab), so they may contain anything a file name may.
//!
//! Reading is **tolerant**: a line that is not understood is skipped rather
//! than fatal, so a store written by a later version still loads. Writing
//! is **bounded**: the number of documents, bookmarks and history entries
//! is capped, and the caps are checked before the memory is taken.

#![cfg_attr(not(feature = "std"), no_std)]
#![forbid(unsafe_code)]

extern crate alloc;

use alloc::string::{String, ToString};
use alloc::vec::Vec;

use texet_text_layout::settings::{ReaderSettings, TextSize};

/// The most documents the store remembers.
pub const MAX_DOCUMENTS: usize = 512;
/// The most bookmarks one document may carry.
pub const MAX_BOOKMARKS: usize = 256;
/// The most entries in the reading history.
pub const MAX_HISTORY: usize = 64;
/// The longest a path may be, in bytes.
pub const MAX_PATH: usize = 1024;
/// The longest a bookmark's label may be, in bytes.
pub const MAX_LABEL: usize = 256;

/// The longest quote a note may carry.
pub const MAX_QUOTE: usize = 80;

/// The largest page count the state will record — a sanity cap, not a limit
/// the reader is expected to reach.
pub const MAX_PAGES: u32 = 1_000_000;

/// A bookmark: a page, and a label the reader gave it.
///
/// A note carries a **quote** — a short excerpt from the page it was written
/// on. The page moves when the typography changes; the quote does not, so the
/// note can be re-anchored to the page the quote now lives on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bookmark {
    /// The page the bookmark is on.
    pub page: u32,
    /// The reader's own name for it.
    pub label: String,
    /// The quote the note is anchored to, if it is a note.
    pub quote: Option<String>,
}

/// How the library orders its books.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum LibrarySort {
    /// By name, case-insensitively.
    #[default]
    Name,
    /// By size, largest first.
    Size,
    /// By the reading history, most recent first.
    Recent,
}

impl LibrarySort {
    /// The name the state keeps.
    pub const fn title(self) -> &'static str {
        match self {
            LibrarySort::Name => "NAME",
            LibrarySort::Size => "SIZE",
            LibrarySort::Recent => "RECENT",
        }
    }

    /// The sort with the given store name.
    pub fn from_name(name: &str) -> Option<LibrarySort> {
        [LibrarySort::Name, LibrarySort::Size, LibrarySort::Recent]
            .into_iter()
            .find(|sort| sort.title().eq_ignore_ascii_case(name))
    }

    /// The next sort in the cycle.
    pub const fn next(self) -> LibrarySort {
        match self {
            LibrarySort::Name => LibrarySort::Size,
            LibrarySort::Size => LibrarySort::Recent,
            LibrarySort::Recent => LibrarySort::Name,
        }
    }
}

/// What the reader remembers about one document.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DocumentState {
    /// The document's path, as the reader knows it.
    pub path: String,
    /// The page the reader was on.
    pub page: u32,
    /// The document's page count, when it has been paginated; 0 is unknown.
    pub total: u32,
    /// The bookmarks, in the order they were added.
    pub bookmarks: Vec<Bookmark>,
}

/// The reader's memory.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReaderState {
    /// The documents the reader knows.
    pub documents: Vec<DocumentState>,
    /// The documents that were opened recently, **newest first**.
    pub history: Vec<String>,
    /// The typographic settings the reader chose.
    pub settings: ReaderSettings,
    /// How the library orders its books.
    pub library_sort: LibrarySort,
}

impl ReaderState {
    /// An empty memory.
    pub fn new() -> Self {
        ReaderState::default()
    }

    /// Records that a document was opened, at `page`.
    ///
    /// The document moves to the front of the history. Opening a document
    /// that is already known keeps its bookmarks and its position — a book
    /// that has been read before is not a new book.
    pub fn open(&mut self, path: &str, page: u32) {
        if path.is_empty() || path.len() > MAX_PATH {
            return;
        }
        self.set_page(path, page);
        self.touch(path);
    }

    /// Records that a document was opened, **keeping the page it was left
    /// on**.
    ///
    /// This is what a reader does when it opens a book: it goes back to
    /// where you were. Sending you to the first page instead would throw
    /// away the position, which is the whole point of remembering it.
    pub fn touch(&mut self, path: &str) {
        if path.is_empty() || path.len() > MAX_PATH {
            return;
        }
        if !self.documents.iter().any(|d| d.path == path) {
            if self.documents.len() >= MAX_DOCUMENTS {
                return;
            }
            self.documents.push(DocumentState {
                path: path.to_string(),
                page: 0,
                total: 0,
                bookmarks: Vec::new(),
            });
        }
        self.history.retain(|p| p != path);
        self.history.insert(0, path.to_string());
        self.history.truncate(MAX_HISTORY);
    }

    /// Records the page the reader is on.
    ///
    /// A document that is not known yet is created.
    pub fn set_page(&mut self, path: &str, page: u32) {
        if path.is_empty() || path.len() > MAX_PATH {
            return;
        }
        if let Some(document) = self.documents.iter_mut().find(|d| d.path == path) {
            document.page = page;
            return;
        }
        if self.documents.len() >= MAX_DOCUMENTS {
            return;
        }
        self.documents.push(DocumentState {
            path: path.to_string(),
            page,
            total: 0,
            bookmarks: Vec::new(),
        });
    }

    /// The page the reader left a document on, if it is known.
    pub fn position(&self, path: &str) -> Option<u32> {
        self.documents
            .iter()
            .find(|d| d.path == path)
            .map(|d| d.page)
    }

    /// How the library orders its books.
    pub fn library_sort(&self) -> LibrarySort {
        self.library_sort
    }

    /// Sets the library's order.
    pub fn set_library_sort(&mut self, sort: LibrarySort) {
        self.library_sort = sort;
    }

    /// The document's page count, when it has been paginated.
    pub fn total_pages(&self, path: &str) -> Option<u32> {
        self.documents
            .iter()
            .find(|d| d.path == path)
            .map(|d| d.total)
            .filter(|total| *total > 0)
    }

    /// Records the page count of a document the reader has opened.
    ///
    /// Returns whether the document was known and the count accepted.
    pub fn set_total_pages(&mut self, path: &str, total: u32) -> bool {
        if total == 0 || total > MAX_PAGES {
            return false;
        }
        let Some(document) = self.documents.iter_mut().find(|d| d.path == path) else {
            return false;
        };
        document.total = total;
        true
    }

    /// Adds a bookmark.
    ///
    /// Returns `false` when the bookmark could not be added: the label is
    /// too long, or the document already carries the most bookmarks it may.
    /// A bookmark on a page that already has one replaces it — a reader
    /// does not want two bookmarks on the same page.
    pub fn add_bookmark(&mut self, path: &str, page: u32, label: &str) -> bool {
        self.add_bookmark_at(path, page, label, None)
    }

    /// Adds a note: a bookmark with a **quote** from the page.
    ///
    /// The quote is what re-anchors the note after a typography change; it
    /// must be short, and it is refused when empty or over the bound.
    pub fn add_anchored_bookmark(
        &mut self,
        path: &str,
        page: u32,
        label: &str,
        quote: &str,
    ) -> bool {
        if quote.is_empty() || quote.len() > MAX_QUOTE {
            return false;
        }
        self.add_bookmark_at(path, page, label, Some(quote))
    }

    fn add_bookmark_at(&mut self, path: &str, page: u32, label: &str, quote: Option<&str>) -> bool {
        if label.len() > MAX_LABEL {
            return false;
        }
        let Some(document) = self.documents.iter_mut().find(|d| d.path == path) else {
            return false;
        };
        if let Some(existing) = document.bookmarks.iter_mut().find(|b| b.page == page) {
            existing.label = label.to_string();
            existing.quote = quote.map(String::from);
            return true;
        }
        if document.bookmarks.len() >= MAX_BOOKMARKS {
            return false;
        }
        document.bookmarks.push(Bookmark {
            page,
            label: label.to_string(),
            quote: quote.map(String::from),
        });
        true
    }

    /// Moves an anchored bookmark from one page to another.
    ///
    /// The quote stays with the bookmark; only its page changes. Returns
    /// whether a bookmark was moved.
    pub fn reanchor_bookmark(&mut self, path: &str, from: u32, to: u32) -> bool {
        let Some(document) = self.documents.iter_mut().find(|d| d.path == path) else {
            return false;
        };
        let Some(bookmark) = document
            .bookmarks
            .iter_mut()
            .find(|bookmark| bookmark.page == from)
        else {
            return false;
        };
        if bookmark.page == to {
            return false;
        }
        bookmark.page = to;
        true
    }

    /// Removes the bookmark on `page`.
    ///
    /// Returns whether there was one.
    pub fn remove_bookmark(&mut self, path: &str, page: u32) -> bool {
        let Some(document) = self.documents.iter_mut().find(|d| d.path == path) else {
            return false;
        };
        let before = document.bookmarks.len();
        document.bookmarks.retain(|b| b.page != page);
        document.bookmarks.len() != before
    }

    /// The bookmarks of a document, in the order they were added.
    pub fn bookmarks(&self, path: &str) -> &[Bookmark] {
        self.documents
            .iter()
            .find(|d| d.path == path)
            .map(|d| d.bookmarks.as_slice())
            .unwrap_or(&[])
    }

    /// The documents opened recently, newest first.
    pub fn history(&self) -> &[String] {
        &self.history
    }

    /// Forgets a document — its position, its bookmarks and its place in
    /// the history.
    pub fn forget(&mut self, path: &str) -> bool {
        let before = self.documents.len();
        self.documents.retain(|d| d.path != path);
        self.history.retain(|p| p != path);
        self.documents.len() != before
    }

    /// The store as text.
    pub fn to_text(&self) -> String {
        let mut out = String::from("#tb-reader-state 1\n");
        for document in &self.documents {
            out.push_str("d ");
            out.push_str(&escape(&document.path));
            out.push(' ');
            out.push_str(&document.page.to_string());
            out.push(' ');
            out.push_str(&document.total.to_string());
            out.push('\n');
            for bookmark in &document.bookmarks {
                out.push_str(if bookmark.quote.is_some() { "q " } else { "b " });
                out.push_str(&escape(&document.path));
                out.push(' ');
                out.push_str(&bookmark.page.to_string());
                if let Some(quote) = &bookmark.quote {
                    out.push(' ');
                    out.push_str(&escape(quote));
                }
                out.push(' ');
                out.push_str(&escape(&bookmark.label));
                out.push('\n');
            }
        }
        for path in &self.history {
            out.push_str("h ");
            out.push_str(&escape(path));
            out.push('\n');
        }
        out.push_str("o ");
        out.push_str(self.library_sort.title());
        out.push('\n');
        out.push_str("s ");
        out.push_str(self.settings.size.title());
        out.push(' ');
        out.push_str(&self.settings.margin.to_string());
        out.push(' ');
        out.push_str(&self.settings.leading.to_string());
        out.push('\n');
        out
    }

    /// Reads a store from text.
    ///
    /// A line that is not understood is **skipped**, not fatal: a store
    /// written by a later version, or a file that has been edited by hand,
    /// still loads the part that is understood.
    pub fn from_text(text: &str) -> ReaderState {
        let mut state = ReaderState::new();
        for line in text.lines() {
            let line = line.trim_end();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            // The path and the label are escaped, so they carry no spaces
            // of their own: the fields are unambiguous. The label is the
            // *rest* of the line, so a hand-edited label may still contain
            // spaces.
            let mut parts = line.splitn(5, ' ');
            let kind = parts.next().unwrap_or("");
            match kind {
                "d" => {
                    let (Some(path), Some(page)) = (parts.next(), parts.next()) else {
                        continue;
                    };
                    let Ok(page) = page.parse::<u32>() else {
                        continue;
                    };
                    let total = parts
                        .next()
                        .and_then(|value| value.parse::<u32>().ok())
                        .filter(|total| *total <= MAX_PAGES)
                        .unwrap_or(0);
                    let path = unescape(path);
                    if path.is_empty() || path.len() > MAX_PATH {
                        continue;
                    }
                    if state.documents.iter().any(|d| d.path == path) {
                        continue;
                    }
                    if state.documents.len() >= MAX_DOCUMENTS {
                        continue;
                    }
                    state.documents.push(DocumentState {
                        path,
                        page,
                        total,
                        bookmarks: Vec::new(),
                    });
                }
                "b" => {
                    let (Some(path), Some(page), Some(first)) =
                        (parts.next(), parts.next(), parts.next())
                    else {
                        continue;
                    };
                    let Ok(page) = page.parse::<u32>() else {
                        continue;
                    };
                    let path = unescape(path);
                    // A serialized label escapes its spaces; a hand-edited
                    // label may still contain them, and the label is the rest
                    // of the line (the q branch already receives it whole).
                    let label = match parts.next() {
                        Some(rest) => {
                            let mut joined = String::from(first);
                            joined.push(' ');
                            joined.push_str(rest);
                            joined
                        }
                        None => String::from(first),
                    };
                    let label = unescape(&label);
                    if path.is_empty() || path.len() > MAX_PATH || label.len() > MAX_LABEL {
                        continue;
                    }
                    let Some(document) = state.documents.iter_mut().find(|d| d.path == path) else {
                        continue;
                    };
                    if document.bookmarks.len() >= MAX_BOOKMARKS {
                        continue;
                    }
                    document.bookmarks.push(Bookmark {
                        page,
                        label,
                        quote: None,
                    });
                }
                "q" => {
                    let (Some(path), Some(page), Some(quote), Some(label)) =
                        (parts.next(), parts.next(), parts.next(), parts.next())
                    else {
                        continue;
                    };
                    let Ok(page) = page.parse::<u32>() else {
                        continue;
                    };
                    let path = unescape(path);
                    let quote = unescape(quote);
                    let label = unescape(label);
                    if path.is_empty()
                        || path.len() > MAX_PATH
                        || quote.is_empty()
                        || quote.len() > MAX_QUOTE
                        || label.len() > MAX_LABEL
                    {
                        continue;
                    }
                    let Some(document) = state.documents.iter_mut().find(|d| d.path == path) else {
                        continue;
                    };
                    if document.bookmarks.len() >= MAX_BOOKMARKS {
                        continue;
                    }
                    document.bookmarks.push(Bookmark {
                        page,
                        label,
                        quote: Some(quote),
                    });
                }
                "o" => {
                    let Some(name) = parts.next() else {
                        continue;
                    };
                    let Some(sort) = LibrarySort::from_name(name) else {
                        continue;
                    };
                    state.library_sort = sort;
                }
                "s" => {
                    let (Some(name), Some(margin), Some(leading)) =
                        (parts.next(), parts.next(), parts.next())
                    else {
                        continue;
                    };
                    let (Ok(margin), Ok(leading)) = (margin.parse::<u32>(), leading.parse::<u32>())
                    else {
                        continue;
                    };
                    let Some(size) = TextSize::from_name(name) else {
                        continue;
                    };
                    if margin > 4096 || leading > 4096 {
                        continue;
                    }
                    state.settings = ReaderSettings {
                        size,
                        margin,
                        leading,
                    };
                }
                "h" => {
                    let Some(path) = parts.next() else { continue };
                    let path = unescape(path);
                    if path.is_empty() || path.len() > MAX_PATH {
                        continue;
                    }
                    if state.history.contains(&path) {
                        continue;
                    }
                    if state.history.len() >= MAX_HISTORY {
                        continue;
                    }
                    state.history.push(path);
                }
                _ => {}
            }
        }
        state
    }
}

/// Escapes a path or a label: a backslash, and the three whitespace
/// characters a line cannot carry.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            ' ' => out.push_str("\\s"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            _ => out.push(c),
        }
    }
    out
}

/// Undoes [`escape`].
fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('\\') => out.push('\\'),
            Some('s') => out.push(' '),
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some(other) => {
                // An unknown escape is kept as it was: the store is
                // tolerant, so it must read back what it wrote.
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

/// The host's file access: reading and writing the store.
///
/// The device will have its own store — on the data partition, once the
/// filesystem exists — so this is deliberately the *host's* business and
/// the crate's business stays the model and the format.
#[cfg(feature = "std")]
pub mod host {
    use super::ReaderState;
    use std::path::Path;

    /// Reads a store from a file.
    ///
    /// A file that is not there is an **empty** store, not an error: the
    /// reader's first run has nothing to remember.
    pub fn load_file(path: &Path) -> ReaderState {
        match std::fs::read_to_string(path) {
            Ok(text) => ReaderState::from_text(&text),
            Err(_) => ReaderState::new(),
        }
    }

    /// Writes a store to a file.
    pub fn save_file(path: &Path, state: &ReaderState) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, state.to_text())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::format;

    #[test]
    fn a_document_keeps_its_position() {
        let mut state = ReaderState::new();
        state.open("/books/one.txt", 0);
        state.set_page("/books/one.txt", 42);
        assert_eq!(state.position("/books/one.txt"), Some(42));
        assert_eq!(state.position("/books/other.txt"), None);
    }

    #[test]
    fn opening_a_book_keeps_the_page_it_was_left_on() {
        let mut state = ReaderState::new();
        state.set_page("/books/one.txt", 42);
        state.touch("/books/one.txt");
        assert_eq!(
            state.position("/books/one.txt"),
            Some(42),
            "reopening a book must not send the reader back to the first page"
        );
    }

    #[test]
    fn opening_a_book_moves_it_to_the_front_of_the_history() {
        let mut state = ReaderState::new();
        state.open("a", 1);
        state.open("b", 1);
        state.open("c", 1);
        assert_eq!(state.history(), ["c", "b", "a"]);
        // Opening it again moves it to the front, not to a second place.
        state.open("a", 2);
        assert_eq!(state.history(), ["a", "c", "b"]);
    }

    #[test]
    fn a_history_is_bounded() {
        let mut state = ReaderState::new();
        for index in 0..(MAX_HISTORY + 10) {
            state.open(&format!("doc{index}"), 0);
        }
        assert_eq!(state.history().len(), MAX_HISTORY);
        // The newest is still there.
        assert_eq!(state.history()[0], format!("doc{}", MAX_HISTORY + 9));
    }

    #[test]
    fn the_documents_are_bounded() {
        let mut state = ReaderState::new();
        for index in 0..(MAX_DOCUMENTS + 10) {
            state.set_page(&format!("doc{index}"), 0);
        }
        assert_eq!(state.documents.len(), MAX_DOCUMENTS);
    }

    #[test]
    fn a_hand_edited_bookmark_label_keeps_its_spaces() {
        let state = ReaderState::from_text("d a 1 1\nb a 1 two words\n");
        assert_eq!(state.bookmarks("a")[0].label, "two words");
    }

    #[test]
    fn a_bookmark_survives_reopening_the_book() {
        let mut state = ReaderState::new();
        state.open("/books/one.txt", 0);
        assert!(state.add_bookmark("/books/one.txt", 12, "the good part"));
        state.set_page("/books/one.txt", 99);
        state.open("/books/one.txt", 0);
        assert_eq!(state.bookmarks("/books/one.txt").len(), 1);
        assert_eq!(state.bookmarks("/books/one.txt")[0].label, "the good part");
    }

    #[test]
    fn a_second_bookmark_on_the_same_page_replaces_the_first() {
        let mut state = ReaderState::new();
        state.open("a", 0);
        assert!(state.add_bookmark("a", 5, "first"));
        assert!(state.add_bookmark("a", 5, "second"));
        assert_eq!(state.bookmarks("a").len(), 1);
        assert_eq!(state.bookmarks("a")[0].label, "second");
    }

    #[test]
    fn a_bookmark_can_be_removed() {
        let mut state = ReaderState::new();
        state.open("a", 0);
        state.add_bookmark("a", 5, "here");
        assert!(state.remove_bookmark("a", 5));
        assert!(!state.remove_bookmark("a", 5));
        assert!(state.bookmarks("a").is_empty());
    }

    #[test]
    fn a_bookmark_on_an_unknown_document_is_refused() {
        let mut state = ReaderState::new();
        assert!(!state.add_bookmark("never opened", 1, "x"));
    }

    #[test]
    fn a_too_long_label_is_refused() {
        let mut state = ReaderState::new();
        state.open("a", 0);
        let label = "x".repeat(MAX_LABEL + 1);
        assert!(!state.add_bookmark("a", 1, &label));
        assert!(state.bookmarks("a").is_empty());
    }

    #[test]
    fn the_bookmarks_are_bounded() {
        let mut state = ReaderState::new();
        state.open("a", 0);
        for page in 0..(MAX_BOOKMARKS + 10) {
            state.add_bookmark("a", page as u32, "x");
        }
        assert_eq!(state.bookmarks("a").len(), MAX_BOOKMARKS);
    }

    #[test]
    fn the_store_round_trips() {
        let mut state = ReaderState::new();
        state.open("/books/a book.txt", 7);
        state.open("/books/b.txt", 0);
        state.add_bookmark("/books/a book.txt", 3, "a note, with a comma");
        state.add_bookmark("/books/a book.txt", 9, "tab\there");
        let text = state.to_text();
        let back = ReaderState::from_text(&text);
        assert_eq!(back, state);
    }

    #[test]
    fn a_path_with_spaces_survives() {
        let mut state = ReaderState::new();
        state.open("/my books/one two.txt", 3);
        let back = ReaderState::from_text(&state.to_text());
        assert_eq!(back.position("/my books/one two.txt"), Some(3));
    }

    #[test]
    fn a_line_that_is_not_understood_is_skipped() {
        let text = "#tb-reader-state 1\n\
                    x something new\n\
                    d /books/a.txt 4\n\
                    d /books/b.txt not-a-number\n\
                    d /books/c.txt 9\n";
        let state = ReaderState::from_text(text);
        assert_eq!(state.position("/books/a.txt"), Some(4));
        assert_eq!(state.position("/books/b.txt"), None);
        assert_eq!(state.position("/books/c.txt"), Some(9));
    }

    #[test]
    fn a_bookmark_for_an_unknown_document_is_skipped() {
        let text = "#tb-reader-state 1\nb /books/never.txt 3 x\n";
        let state = ReaderState::from_text(text);
        assert!(state.bookmarks("/books/never.txt").is_empty());
    }

    #[test]
    fn a_store_with_no_header_still_loads() {
        let state = ReaderState::from_text("d /books/a.txt 4\n");
        assert_eq!(state.position("/books/a.txt"), Some(4));
    }

    #[test]
    fn a_store_is_bounded_when_it_is_read() {
        let mut text = String::new();
        for index in 0..(MAX_DOCUMENTS + 100) {
            text.push_str(&format!("d /books/{index}.txt 1\n"));
        }
        let state = ReaderState::from_text(&text);
        assert_eq!(state.documents.len(), MAX_DOCUMENTS);
    }

    #[test]
    fn the_settings_survive_a_round_trip() {
        let mut state = ReaderState::new();
        state.settings = ReaderSettings {
            size: TextSize::Large,
            margin: 40,
            leading: 8,
        };
        let back = ReaderState::from_text(&state.to_text());
        assert_eq!(back.settings, state.settings);
    }

    #[test]
    fn a_settings_line_that_is_not_understood_is_skipped() {
        let text = "#tb-reader-state 1\ns NONSENSE 10 10\ns HUGE 40 8\n";
        let state = ReaderState::from_text(text);
        // The first line was not understood; the second was.
        assert_eq!(state.settings.size, TextSize::Huge);
        assert_eq!(state.settings.margin, 40);
    }

    #[test]
    fn the_settings_can_be_changed() {
        let mut state = ReaderState::new();
        assert_eq!(state.settings.size, TextSize::Normal);
        state.settings.size = TextSize::Small;
        assert_eq!(state.settings.size, TextSize::Small);
    }

    #[test]
    fn the_page_count_survives_a_round_trip() {
        let mut state = ReaderState::new();
        state.open("/books/a.txt", 3);
        assert!(state.set_total_pages("/books/a.txt", 120));
        let back = ReaderState::from_text(&state.to_text());
        assert_eq!(back.position("/books/a.txt"), Some(3));
        assert_eq!(back.total_pages("/books/a.txt"), Some(120));
    }

    #[test]
    fn an_old_line_without_a_total_loads_with_an_unknown_total() {
        let state = ReaderState::from_text("d /books/a.txt 4\n");
        assert_eq!(state.position("/books/a.txt"), Some(4));
        assert_eq!(state.total_pages("/books/a.txt"), None);
    }

    #[test]
    fn the_page_count_is_bounded() {
        let mut state = ReaderState::new();
        state.open("a", 0);
        assert!(!state.set_total_pages("a", 0));
        assert!(!state.set_total_pages("a", MAX_PAGES + 1));
        assert!(!state.set_total_pages("unknown", 10));
        assert!(state.set_total_pages("a", 10));
        assert_eq!(state.total_pages("a"), Some(10));
    }

    #[test]
    fn an_anchored_note_survives_a_round_trip() {
        let mut state = ReaderState::new();
        state.open("a", 2);
        assert!(state.add_anchored_bookmark("a", 2, "note", "the quote"));
        let back = ReaderState::from_text(&state.to_text());
        let bookmarks = back.bookmarks("a");
        assert_eq!(bookmarks.len(), 1);
        assert_eq!(bookmarks[0].page, 2);
        assert_eq!(bookmarks[0].label, "note");
        assert_eq!(bookmarks[0].quote.as_deref(), Some("the quote"));
    }

    #[test]
    fn an_old_bookmark_line_has_no_quote() {
        let state = ReaderState::from_text("d a 1\nb a 1 old\n");
        assert_eq!(state.bookmarks("a")[0].quote, None);
    }

    #[test]
    fn a_note_can_be_reanchored_without_losing_its_quote() {
        let mut state = ReaderState::new();
        state.open("a", 2);
        state.add_anchored_bookmark("a", 2, "note", "quote");
        assert!(state.reanchor_bookmark("a", 2, 5));
        let bookmark = &state.bookmarks("a")[0];
        assert_eq!(bookmark.page, 5);
        assert_eq!(bookmark.quote.as_deref(), Some("quote"));
    }

    #[test]
    fn the_library_sort_survives_a_round_trip() {
        let mut state = ReaderState::new();
        assert_eq!(state.library_sort(), LibrarySort::Name);
        state.set_library_sort(LibrarySort::Size);
        let back = ReaderState::from_text(&state.to_text());
        assert_eq!(back.library_sort(), LibrarySort::Size);
    }

    #[test]
    fn an_old_state_has_the_name_sort() {
        let state = ReaderState::from_text("d a 1\n");
        assert_eq!(state.library_sort(), LibrarySort::Name);
    }

    #[test]
    fn the_sorts_form_a_wrapping_cycle() {
        assert_eq!(LibrarySort::Name.next(), LibrarySort::Size);
        assert_eq!(LibrarySort::Size.next(), LibrarySort::Recent);
        assert_eq!(LibrarySort::Recent.next(), LibrarySort::Name);
        assert_eq!(LibrarySort::from_name("recent"), Some(LibrarySort::Recent));
    }

    #[test]
    fn a_document_can_be_forgotten() {
        let mut state = ReaderState::new();
        state.open("a", 1);
        state.add_bookmark("a", 1, "x");
        assert!(state.forget("a"));
        assert!(!state.forget("a"));
        assert!(state.position("a").is_none());
        assert!(state.bookmarks("a").is_empty());
        assert!(state.history().is_empty());
    }
}
