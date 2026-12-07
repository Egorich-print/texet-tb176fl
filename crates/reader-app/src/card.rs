//! Books coming off a card.
//!
//! The product's books live on a FAT32 card (ADR-0016) and the reader's
//! store is RAM (`crates/ram-fs`), so the two meet here: this module walks
//! the card, keeps the files that are books, and copies them into the store
//! within the store's own limits. The card is only ever **read**.
//!
//! The source is a trait rather than the filesystem itself, so the policy —
//! which files are books, how deep to walk, what to skip — is testable
//! without an image, and a different medium (NAND, a USB gadget) can feed the
//! same policy later.
//!
//! What this is not: a mount. Nothing on the host or the board attaches a
//! real card yet — there is no SD host driver and the slot's presence is
//! unproven (C-09) — so the only card this code has read is an image in
//! memory.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use texet_document_formats::Format;
use texet_fat32::{BlockDevice, Fat32};
use texet_ram_fs::FileSystem;

/// How deep into the card's tree the import walks.
const MAX_DEPTH: usize = 4;
/// How many entries the import looks at, so a pathological card cannot spin.
const MAX_ENTRIES: usize = 4096;

/// Why a card could not be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CardError {
    /// The volume, the directory or the file could not be read.
    Unreadable,
}

/// One file a card holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardFile {
    /// The name within its directory.
    pub name: String,
    /// Whether it is a directory.
    pub is_dir: bool,
    /// The size in bytes; zero for a directory.
    pub size: u32,
}

/// Where a card's files come from.
pub trait CardSource {
    /// Lists a directory; the empty path is the card's root.
    fn list(&mut self, path: &str) -> Result<Vec<CardFile>, CardError>;
    /// Reads a file by path.
    fn read(&mut self, path: &str) -> Result<Vec<u8>, CardError>;
}

impl<D: BlockDevice> CardSource for Fat32<D> {
    fn list(&mut self, path: &str) -> Result<Vec<CardFile>, CardError> {
        let entries = self.list_path(path).map_err(|_| CardError::Unreadable)?;
        Ok(entries
            .into_iter()
            .map(|entry| {
                let is_dir = entry.is_dir();
                CardFile {
                    name: entry.name,
                    is_dir,
                    size: entry.size,
                }
            })
            .collect())
    }

    fn read(&mut self, path: &str) -> Result<Vec<u8>, CardError> {
        self.read_path(path).map_err(|_| CardError::Unreadable)
    }
}

/// One entry the import saw on the card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardNode {
    /// The path from the card's root, without a leading slash.
    pub path: String,
    /// The name within its directory.
    pub name: String,
    /// Whether it is a directory.
    pub is_dir: bool,
    /// Its size in bytes; zero for a directory.
    pub size: u32,
}

/// A book on the card, and the title its own bytes declare.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BookMeta {
    /// The name on the shelf.
    pub name: String,
    /// The title the document gives itself; empty when it declares none.
    pub title: String,
    /// The book's cover, scaled to one library row, when it carries one.
    pub cover: Option<crate::cover::Cover>,
}

/// What an import did.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CardImport {
    /// The books copied into the store.
    pub imported: usize,
    /// The files the card holds that are not books this reader opens.
    pub skipped: usize,
    /// The books the store could not take: no room, too many files, a name
    /// it will not hold, or a file the card would not give up.
    pub refused: usize,
    /// Every entry the walk looked at, in the card's order: the map the Files
    /// screen browses, so the browser never has to hold the volume open.
    pub nodes: Vec<CardNode>,
    /// The titles the imported books declare, so the shelf can show a book
    /// by its title and not only by its file name.
    pub meta: Vec<BookMeta>,
}

impl CardImport {
    /// Every entry the walk looked at.
    pub fn total(&self) -> usize {
        self.imported + self.skipped + self.refused
    }
}

/// Copies the books a card holds into a store.
///
/// The walk is bounded by depth and by the number of entries, the store is
/// bounded by its own limits, and a file the card will not give up is
/// counted rather than aborting the import — one unreadable book does not
/// cost the library.
pub fn import_into<S: CardSource>(source: &mut S, store: &mut FileSystem) -> CardImport {
    let mut state = Walk {
        seen: 0,
        report: CardImport::default(),
    };
    walk(source, store, "", 0, &mut state);
    state.report
}

struct Walk {
    seen: usize,
    report: CardImport,
}

fn walk<S: CardSource>(
    source: &mut S,
    store: &mut FileSystem,
    path: &str,
    depth: usize,
    state: &mut Walk,
) {
    if state.seen >= MAX_ENTRIES {
        return;
    }
    let entries = match source.list(path) {
        Ok(entries) => entries,
        Err(_) => {
            state.report.skipped += 1;
            return;
        }
    };
    for entry in entries {
        if state.seen >= MAX_ENTRIES {
            return;
        }
        state.seen += 1;
        if !wanted(&entry.name) {
            state.report.skipped += 1;
            continue;
        }
        let child = join(path, &entry.name);
        state.report.nodes.push(CardNode {
            path: child.clone(),
            name: entry.name.clone(),
            is_dir: entry.is_dir,
            size: entry.size,
        });
        if entry.is_dir {
            if depth < MAX_DEPTH {
                walk(source, store, &child, depth + 1, state);
            } else {
                state.report.skipped += 1;
            }
            continue;
        }
        if !is_book(&entry.name) {
            state.report.skipped += 1;
            continue;
        }
        // The directory's size is the size the file will be read at: a book
        // the store cannot take is refused before the card is spent on it,
        // not after the bytes are in hand.
        if !store.fits(&entry.name, entry.size as usize) {
            state.report.refused += 1;
            continue;
        }
        let bytes = match source.read(&child) {
            Ok(bytes) => bytes,
            Err(_) => {
                state.report.refused += 1;
                continue;
            }
        };
        if store.write(&entry.name, &bytes).is_ok() {
            state.report.imported += 1;
            if let Some(meta) = book_meta(&bytes, &entry.name) {
                state.report.meta.push(meta);
            }
        } else {
            state.report.refused += 1;
        }
    }
}

/// Whether a name is worth looking at at all: no dot-files, no editor and
/// system cruft, no volume bookkeeping.
fn wanted(name: &str) -> bool {
    if name.is_empty() || name.starts_with('.') || name.starts_with('$') || name.starts_with('~') {
        return false;
    }
    !name.eq_ignore_ascii_case("System Volume Information")
}

/// Whether a file is a book this reader opens: a reflowable document, not a
/// picture.
pub fn is_book(name: &str) -> bool {
    let extension = name.rsplit('.').next().unwrap_or("");
    let format = Format::from_extension(extension);
    format != Format::Unknown && format.is_reflowable()
}

/// How large a book may be and still be parsed for its title.
///
/// The import already holds the bytes; parsing them again to ask what the
/// book calls itself would double the peak for a large document, so a big
/// book is listed under its file name instead.
const META_MAX_BYTES: usize = 2 * 1024 * 1024;

/// What a book declares about itself, if it is small enough to parse for it.
///
/// One parse answers both questions the shelf asks — the title and the cover
/// — and the cover is scaled here, so the library never holds a cover's
/// megabytes, only a row's worth of them.
pub(crate) fn book_meta(bytes: &[u8], name: &str) -> Option<BookMeta> {
    if bytes.len() > META_MAX_BYTES {
        return None;
    }
    let extension = name.rsplit('.').next().unwrap_or("");
    let format = Format::from_extension(extension);
    if format == Format::Unknown || !format.is_reflowable() {
        return None;
    }
    let model = texet_document_formats::parse_model(bytes, format).ok()?;
    let title: String = model.title().trim().chars().take(120).collect();
    let cover = model.cover().and_then(crate::cover::thumbnail);
    if title.is_empty() && cover.is_none() {
        return None;
    }
    Some(BookMeta {
        name: String::from(name),
        title,
        cover,
    })
}

fn join(path: &str, name: &str) -> String {
    if path.is_empty() {
        name.to_string()
    } else {
        format!("{path}/{name}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AppError, ReaderApp};
    use alloc::vec;
    use texet_common::Dimensions;

    /// A card in memory: paths and bytes, with the directories derived.
    #[derive(Debug)]
    struct MapCard {
        files: Vec<(String, Vec<u8>)>,
        refuse: Vec<String>,
    }

    impl MapCard {
        fn new(files: &[(&str, &[u8])]) -> Self {
            Self {
                files: files
                    .iter()
                    .map(|(path, bytes)| (path.to_string(), bytes.to_vec()))
                    .collect(),
                refuse: Vec::new(),
            }
        }

        /// A card whose bytes for this path cannot be read: a corrupt chain
        /// reads exactly like this at the source's boundary.
        fn refusing(mut self, path: &str) -> Self {
            self.refuse.push(path.to_string());
            self
        }
    }

    impl CardSource for MapCard {
        fn list(&mut self, path: &str) -> Result<Vec<CardFile>, CardError> {
            let prefix = if path.is_empty() {
                String::new()
            } else {
                format!("{path}/")
            };
            let mut out: Vec<CardFile> = Vec::new();
            for (file, bytes) in &self.files {
                let Some(rest) = file.strip_prefix(prefix.as_str()) else {
                    continue;
                };
                let (name, is_dir) = match rest.split_once('/') {
                    Some((directory, _)) => (directory, true),
                    None => (rest, false),
                };
                if name.is_empty() || out.iter().any(|entry| entry.name == name) {
                    continue;
                }
                out.push(CardFile {
                    name: name.to_string(),
                    is_dir,
                    size: if is_dir { 0 } else { bytes.len() as u32 },
                });
            }
            Ok(out)
        }

        fn read(&mut self, path: &str) -> Result<Vec<u8>, CardError> {
            if self.refuse.iter().any(|name| name == path) {
                return Err(CardError::Unreadable);
            }
            self.files
                .iter()
                .find(|(file, _)| file == path)
                .map(|(_, bytes)| bytes.clone())
                .ok_or(CardError::Unreadable)
        }
    }

    fn reader(store_bytes: usize) -> ReaderApp {
        ReaderApp::new(FileSystem::new(store_bytes, 16), Dimensions::new(600, 800))
    }

    /// A card source that counts the reads it was asked for: the import must
    /// not spend a card read on a book the store cannot take anyway.
    struct Counted<S: CardSource> {
        inner: S,
        reads: usize,
    }

    impl<S: CardSource> CardSource for Counted<S> {
        fn list(&mut self, path: &str) -> Result<Vec<CardFile>, CardError> {
            self.inner.list(path)
        }
        fn read(&mut self, path: &str) -> Result<Vec<u8>, CardError> {
            self.reads += 1;
            self.inner.read(path)
        }
    }

    #[test]
    fn a_book_that_cannot_fit_is_refused_without_reading_the_card() {
        // reader(1024) allows files of 1024 / 4 = 256 bytes.
        let mut reader = reader(1024);
        let huge = vec![b'x'; 512];
        let mut card = Counted {
            inner: MapCard::new(&[("huge.txt", &huge)]),
            reads: 0,
        };
        let report = reader.import_books(&mut card);
        assert_eq!(report.imported, 0);
        assert_eq!(report.refused, 1);
        assert_eq!(card.reads, 0, "a book that cannot fit must not be read");
        assert_eq!(reader.shelf_len(), 0);
    }

    #[test]
    fn a_book_that_fits_is_read_exactly_once() {
        let mut reader = reader(64 * 1024);
        let mut card = Counted {
            inner: MapCard::new(&[("small.txt", b"Hello.")]),
            reads: 0,
        };
        let report = reader.import_books(&mut card);
        assert_eq!(report.imported, 1);
        assert_eq!(card.reads, 1);
    }

    #[test]
    fn a_card_fills_the_shelf_with_its_books() {
        let mut reader = reader(64 * 1024);
        let mut card = MapCard::new(&[
            ("hello.txt", b"Hello from the card."),
            ("Books/deep.md", b"# Chapter\n\nText from a directory."),
            ("Books/cover.png", b"\x89PNG\r\n\x1a\n"),
            (".texet/settings.conf", b"sort=name"),
            ("junk.xyz", b"nothing at all"),
        ]);
        let report = reader.import_books(&mut card);
        assert_eq!(report.imported, 2);
        assert_eq!(report.skipped, 3);
        assert_eq!(report.refused, 0);
        assert_eq!(report.total(), 5);
        assert_eq!(reader.shelf_len(), 2);
        reader.open("hello.txt").expect("the card's book opens");
        assert!(reader.page_count() >= 1);
        reader.open("deep.md").expect("the nested book opens");
    }

    #[test]
    fn a_store_that_cannot_take_a_book_refuses_it() {
        let mut reader = reader(4);
        let mut card = MapCard::new(&[("hello.txt", b"Hello from the card.")]);
        let report = reader.import_books(&mut card);
        assert_eq!(report.imported, 0);
        assert_eq!(report.refused, 1);
        assert_eq!(reader.shelf_len(), 0);
    }

    #[test]
    fn a_file_the_card_will_not_give_up_is_refused_not_fatal() {
        let mut reader = reader(64 * 1024);
        let mut card = MapCard::new(&[("good.txt", b"Good."), ("broken.txt", b"Broken.")])
            .refusing("broken.txt");
        let report = reader.import_books(&mut card);
        assert_eq!(report.imported, 1);
        assert_eq!(report.refused, 1);
        assert_eq!(reader.shelf_len(), 1);
    }

    #[test]
    fn something_that_is_not_a_card_is_refused() {
        let mut reader = reader(4096);
        assert_eq!(
            reader.import_card(b"this is not a volume").unwrap_err(),
            AppError::Storage
        );
    }

    const BPS: usize = 512;
    const RESERVED: usize = 32;
    const TOTAL: usize = 64;
    const DATA: usize = RESERVED + 2;

    fn set_fat(image: &mut [u8], cluster: u32, value: u32) {
        for copy in 0..2 {
            let base = (RESERVED + copy) * BPS + cluster as usize * 4;
            image[base..base + 4].copy_from_slice(&value.to_le_bytes());
        }
    }

    fn fat_entry(name: &[u8; 11], attributes: u8, cluster: u32, size: u32) -> [u8; 32] {
        let mut entry = [0u8; 32];
        entry[..11].copy_from_slice(name);
        entry[11] = attributes;
        entry[20..22].copy_from_slice(&((cluster >> 16) as u16).to_le_bytes());
        entry[26..28].copy_from_slice(&(cluster as u16).to_le_bytes());
        entry[28..32].copy_from_slice(&size.to_le_bytes());
        entry
    }

    /// A FAT32 volume with HELLO.TXT in the root and SUBDIR/INNER.TXT in it.
    fn image() -> Vec<u8> {
        let mut image = vec![0u8; TOTAL * BPS];
        image[11..13].copy_from_slice(&(BPS as u16).to_le_bytes());
        image[13] = 1;
        image[14..16].copy_from_slice(&(RESERVED as u16).to_le_bytes());
        image[16] = 2;
        image[19..21].copy_from_slice(&(TOTAL as u16).to_le_bytes());
        image[21] = 0xF8;
        image[32..36].copy_from_slice(&(TOTAL as u32).to_le_bytes());
        image[36..40].copy_from_slice(&1u32.to_le_bytes());
        image[44..48].copy_from_slice(&2u32.to_le_bytes());
        image[510] = 0x55;
        image[511] = 0xAA;
        set_fat(&mut image, 0, 0x0FFF_FFF8);
        set_fat(&mut image, 1, 0x0FFF_FFFF);
        for cluster in 2..=5 {
            set_fat(&mut image, cluster, 0x0FFF_FFFF);
        }
        let root = DATA * BPS;
        image[root..root + 32].copy_from_slice(&fat_entry(b"HELLO   TXT", 0x20, 3, 5));
        image[root + 32..root + 64].copy_from_slice(&fat_entry(b"SUBDIR     ", 0x10, 4, 0));
        let sub = root + 2 * BPS;
        image[sub..sub + 32].copy_from_slice(&fat_entry(b"INNER   TXT", 0x20, 5, 5));
        let hello = root + BPS;
        image[hello..hello + 5].copy_from_slice(b"hello");
        let inner = root + 3 * BPS;
        image[inner..inner + 5].copy_from_slice(b"inner");
        image
    }

    #[test]
    fn a_card_image_puts_its_books_on_the_shelf() {
        let mut reader = reader(64 * 1024);
        let report = reader.import_card(&image()).expect("the image mounts");
        assert_eq!(report.imported, 2);
        assert_eq!(report.refused, 0);
        assert_eq!(reader.shelf_len(), 2);
        reader.open("INNER.TXT").expect("the nested book opens");
        assert!(reader.page_count() >= 1);
    }

    #[test]
    fn a_card_that_will_not_mount_leaves_the_shelf_alone() {
        let mut app = ReaderApp::new(FileSystem::new(64 * 1024, 8), Dimensions::new(600, 800));
        app.add_book("kept.txt", "# Kept\n\nText.\n".as_bytes())
            .expect("the book fits");
        assert!(!app.card_present(), "no card has been mounted");
        assert_eq!(
            app.import_card(b"this is not a volume").unwrap_err(),
            AppError::Storage
        );
        assert!(!app.card_present());
        assert_eq!(app.shelf_len(), 1, "the shelf keeps what it had");
        assert!(app.open("kept.txt").is_ok(), "and the book still opens");
    }

    #[test]
    fn taking_the_card_out_keeps_the_books_it_imported() {
        let bytes = include_bytes!("../../../assets/card.img");
        let mut app = ReaderApp::new(FileSystem::new(64 * 1024, 16), Dimensions::new(600, 800));
        app.import_card(bytes).expect("the card mounts");
        assert!(app.card_present());
        assert!(
            app.card_free_bytes().expect("a mounted card has room") > 0,
            "the free space is reported after the import"
        );
        assert_eq!(app.files_entries().len(), 1, "the card's tree is there");

        app.eject_card();
        assert!(!app.card_present());
        assert!(app.card_free_bytes().is_none());
        assert!(
            app.files_entries().is_empty(),
            "the tree went with the card"
        );
        assert_eq!(app.shelf_len(), 3, "the books it imported stay");
        app.open("Что читаем.md")
            .expect("and it still opens with no card in");
    }

    /// The Files screen, over the same card the import is tested with.

    #[test]
    fn the_shelf_shows_the_title_the_book_declares() {
        let bytes = include_bytes!("../../../assets/card.img");
        let mut app = ReaderApp::new(FileSystem::new(64 * 1024, 16), Dimensions::new(600, 800));
        app.import_card(bytes).expect("the card mounts");
        assert_eq!(
            app.title_of("Что читаем.md"),
            "Что за книга",
            "a markdown book's title is its heading"
        );
        assert!(
            app.cover_of("Что читаем.md").is_none(),
            "a markdown book carries no cover"
        );
        assert_eq!(
            app.title_of("Книга с обложкой.epub"),
            "Книга с обложкой",
            "the EPUB's title is its own"
        );
        assert!(
            app.cover_of("Книга с обложкой.epub").is_some(),
            "the EPUB carries its cover"
        );
        assert_eq!(
            app.title_of("Повесть с обложкой.fb2"),
            "Повесть с обложкой",
            "the FB2's title is its book-title"
        );
        assert!(
            app.cover_of("Повесть с обложкой.fb2").is_some(),
            "the FB2 carries its cover out of its binary"
        );
        assert_eq!(
            app.shelf_labels(),
            alloc::vec![
                String::from("Книга с обложкой"),
                String::from("Повесть с обложкой"),
                String::from("Что за книга"),
            ],
            "the shelf shows all three titles, sorted by file name"
        );
        // The browser still names files by their names, not by their titles.
        assert!(app.go_to_screen(texet_ui_model::Screen::Files));
        assert_eq!(app.files_entries()[0].name, "Books");
    }

    mod files {
        use super::*;
        use texet_ui_model::Screen;
        use texet_ui_model::navigation::{Input, Key};

        fn app_with_card() -> ReaderApp {
            let mut app = ReaderApp::new(FileSystem::new(64 * 1024, 16), Dimensions::new(600, 800));
            app.import_card(&image()).expect("the image mounts");
            assert!(app.go_to_screen(Screen::Files));
            app
        }

        #[test]
        fn the_browser_lists_the_cards_tree() {
            let app = app_with_card();
            assert_eq!(app.screen(), Screen::Files);
            assert_eq!(app.files_path(), "/");
            let roots = app.files_entries();
            assert_eq!(roots.len(), 2);
            assert!(roots[0].is_dir, "a directory comes first");
            assert_eq!(roots[0].name, "SUBDIR");
            assert_eq!(roots[1].name, "HELLO.TXT");
        }

        #[test]
        fn a_directory_is_entered_and_left() {
            let mut app = app_with_card();
            assert!(app.files_open(0));
            assert_eq!(app.files_path(), "/SUBDIR/");
            let inside = app.files_entries();
            assert_eq!(inside.len(), 1);
            assert_eq!(inside[0].name, "INNER.TXT");
            assert!(app.files_up());
            assert_eq!(app.files_path(), "/");
            assert!(!app.files_up(), "the card's root has nowhere to go up to");
        }

        #[test]
        fn a_book_opens_straight_from_the_browser() {
            let mut app = app_with_card();
            // HELLO.TXT is the second row: the directory comes first.
            assert!(app.files_open(1));
            assert_eq!(app.open_book(), Some("HELLO.TXT"));
            assert!(app.page_count() >= 1);
            assert_eq!(app.screen(), Screen::Reader);
        }

        #[test]
        fn the_settings_screen_has_a_way_into_the_browser() {
            let mut app = ReaderApp::new(FileSystem::new(64 * 1024, 16), Dimensions::new(600, 800));
            app.import_card(&image()).expect("the image mounts");
            assert!(app.go_to_screen(Screen::Settings));
            for _ in 0..6 {
                app.handle(Input::Key(Key::Down));
            }
            assert!(app.handle(Input::Key(Key::Ok)));
            assert_eq!(app.screen(), Screen::Files);
        }

        #[test]
        fn the_back_key_walks_up_before_it_leaves() {
            let mut app = app_with_card();
            assert!(app.files_open(0));
            assert_eq!(app.files_path(), "/SUBDIR/");
            assert!(app.handle(Input::Key(Key::Back)));
            assert_eq!(
                app.screen(),
                Screen::Files,
                "back stays on the browser while it is inside the tree"
            );
            assert_eq!(app.files_path(), "/");
            assert!(app.handle(Input::Key(Key::Back)));
            assert_eq!(
                app.screen(),
                Screen::Home,
                "at the root, back leaves the screen"
            );
        }
    }
}
