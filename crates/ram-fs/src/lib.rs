//! A bounded, RAM-backed file store.
//!
//! The device has no filesystem yet: the firmware boots, draws the interface
//! and stops, and the `STORAGE_PROBE` milestone reports `skipped`. There is
//! nothing to read and nothing to write on the device.
//!
//! This is the storage layer that does **not** need the device: a store of
//! files in RAM, with explicit limits, that the firmware, the simulator and
//! the tests can all use. The NAND driver proper needs the RK2906
//! controller's command set (`Q-002`), but the *layer above it* — the one
//! that says "a book is a named sequence of bytes" — does not, and it is the
//! layer the reader application has to be written against.
//!
//! # Bounded on purpose
//!
//! Everything here is untrusted: the sizes come from the user, the names
//! come from the user, and the total is bounded by the heap. So the store
//! enforces explicit limits, exactly like the document parsers do:
//!
//! * `MAX_NAME` — the length of a file name;
//! * `max_files` — how many files the store holds;
//! * `max_bytes` — how many bytes the store holds in total;
//! * `max_file_bytes` — how many bytes one file holds.
//!
//! Exceeding a limit is an error, never a panic and never an unbounded
//! allocation.
//!
//! The names are **not** paths: there is no directory tree, because a reader
//! has a *bookshelf*, not a filesystem. That is also why the names are
//! compared exactly — a case-sensitive comparison keeps "Книга.txt" and
//! "книга.txt" apart, as the filesystem they came from does.

#![cfg_attr(not(feature = "std"), no_std)]
#![forbid(unsafe_code)]

extern crate alloc;

#[cfg(test)]
extern crate std;

use alloc::string::{String, ToString};
use alloc::vec::Vec;

/// The longest a file name may be, in bytes.
pub const MAX_NAME: usize = 64;

/// Why a store operation failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FsError {
    /// The name is empty or longer than [`MAX_NAME`].
    BadName,
    /// The store already holds a file with this name.
    NameTaken,
    /// The store holds as many files as it was given room for.
    TooManyFiles,
    /// The file is larger than the per-file limit.
    FileTooLarge,
    /// The store has no room for the file.
    NoSpace,
    /// There is no file with this name.
    NotFound,
}

impl FsError {
    /// A short, stable description — the firmware prints it in a milestone.
    pub const fn as_str(self) -> &'static str {
        match self {
            FsError::BadName => "bad-name",
            FsError::NameTaken => "name-taken",
            FsError::TooManyFiles => "too-many-files",
            FsError::FileTooLarge => "file-too-large",
            FsError::NoSpace => "no-space",
            FsError::NotFound => "not-found",
        }
    }
}

/// One file in the store.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileEntry {
    /// The file's name.
    pub name: String,
    /// Its size, in bytes.
    pub size: usize,
}

/// One file's place in the store.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Slot {
    name: String,
    offset: usize,
    len: usize,
}

/// A bounded, RAM-backed file store.
///
/// The bytes of every file live in one arena, so the store's footprint is
/// *one* allocation plus one per name — not one per file.
#[derive(Debug, Clone)]
pub struct FileSystem {
    arena: Vec<u8>,
    slots: Vec<Slot>,
    max_bytes: usize,
    max_files: usize,
    max_file_bytes: usize,
}

impl FileSystem {
    /// A store with room for `max_bytes` in total and `max_files` files.
    ///
    /// A file may be at most a quarter of the store, so a single file
    /// cannot take the whole thing and leave the bookshelf empty.
    pub fn new(max_bytes: usize, max_files: usize) -> Self {
        let max_file_bytes = (max_bytes / 4).max(1);
        Self {
            arena: Vec::new(),
            slots: Vec::new(),
            max_bytes,
            max_files,
            max_file_bytes,
        }
    }

    /// The store's total capacity, in bytes.
    pub fn capacity(&self) -> usize {
        self.max_bytes
    }

    /// The bytes the store holds.
    pub fn used(&self) -> usize {
        self.arena.len()
    }

    /// How many files the store holds.
    pub fn len(&self) -> usize {
        self.slots.len()
    }

    /// Whether the store is empty.
    pub fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }

    /// The files, in the order they were written.
    pub fn list(&self) -> Vec<FileEntry> {
        self.slots
            .iter()
            .map(|s| FileEntry {
                name: s.name.clone(),
                size: s.len,
            })
            .collect()
    }

    /// Whether the store holds a file with this name.
    pub fn contains(&self, name: &str) -> bool {
        self.slots.iter().any(|s| s.name == name)
    }

    /// Whether a write of `size` bytes under `name` could succeed.
    ///
    /// The import asks this **before** it reads: a book the store cannot
    /// take is refused without spending the card read or the heap on it.
    /// The rules are the store's own — the same ones [`Self::write`]
    /// applies, in the same order.
    pub fn fits(&self, name: &str, size: usize) -> bool {
        self.fit_error(name, size).is_none()
    }

    /// Why a write of `size` bytes under `name` could not succeed.
    fn fit_error(&self, name: &str, size: usize) -> Option<FsError> {
        if name.is_empty() || name.len() > MAX_NAME {
            return Some(FsError::BadName);
        }
        if size > self.max_file_bytes {
            return Some(FsError::FileTooLarge);
        }
        match self.slots.iter().position(|s| s.name == name) {
            // Replacing: the space the old file took is freed first, so the
            // new file is measured against the space it will actually have.
            //
            // The total bound has to be checked here too: freeing the old
            // file and then appending the new one would otherwise let a
            // replacement grow the store past `max_bytes` — replacing a
            // *zero-length* file in a *full* store is enough to do it.
            Some(index) => {
                let old_len = self.slots[index].len;
                (self.arena.len() - old_len + size > self.max_bytes)
                    .then_some(FsError::NoSpace)
            }
            // Inserting.
            None => {
                if self.slots.len() >= self.max_files {
                    return Some(FsError::TooManyFiles);
                }
                (self.arena.len() + size > self.max_bytes)
                    .then_some(FsError::NoSpace)
            }
        }
    }

    /// Writes a file, replacing any file with the same name.
    ///
    /// The replacement keeps the file's place in the listing: a bookshelf
    /// does not reorder itself because a book was updated.
    pub fn write(&mut self, name: &str, bytes: &[u8]) -> Result<(), FsError> {
        if let Some(error) = self.fit_error(name, bytes.len()) {
            return Err(error);
        }
        if let Some(index) = self.slots.iter().position(|s| s.name == name) {
            let old = self.slots[index].clone();
            self.arena.drain(old.offset..old.offset + old.len);
            for slot in &mut self.slots {
                if slot.offset > old.offset {
                    slot.offset -= old.len;
                }
            }
            self.arena.extend_from_slice(bytes);
            let new_offset = self.arena.len() - bytes.len();
            self.slots[index] = Slot {
                name: name.to_string(),
                offset: new_offset,
                len: bytes.len(),
            };
            return Ok(());
        }
        let offset = self.arena.len();
        self.arena.extend_from_slice(bytes);
        self.slots.push(Slot {
            name: name.to_string(),
            offset,
            len: bytes.len(),
        });
        Ok(())
    }

    /// The bytes of a file.
    pub fn read(&self, name: &str) -> Result<&[u8], FsError> {
        let slot = self
            .slots
            .iter()
            .find(|s| s.name == name)
            .ok_or(FsError::NotFound)?;
        Ok(&self.arena[slot.offset..slot.offset + slot.len])
    }

    /// Removes a file.
    pub fn remove(&mut self, name: &str) -> Result<(), FsError> {
        let index = self
            .slots
            .iter()
            .position(|s| s.name == name)
            .ok_or(FsError::NotFound)?;
        let slot = self.slots.remove(index);
        self.arena.drain(slot.offset..slot.offset + slot.len);
        for other in &mut self.slots {
            if other.offset > slot.offset {
                other.offset -= slot.len;
            }
        }
        Ok(())
    }

    /// Empties the store.
    pub fn clear(&mut self) {
        self.arena.clear();
        self.slots.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    fn store() -> FileSystem {
        FileSystem::new(1024, 4)
    }

    #[test]
    fn a_file_is_written_and_read_back() {
        let mut fs = store();
        fs.write("book.txt", b"hello")
            .expect("the write must succeed");
        assert_eq!(fs.read("book.txt").unwrap(), b"hello");
        assert_eq!(fs.len(), 1);
        assert_eq!(fs.used(), 5);
    }

    #[test]
    fn a_missing_file_is_not_found() {
        let fs = store();
        assert_eq!(fs.read("nothing"), Err(FsError::NotFound));
        assert!(fs.is_empty());
    }

    #[test]
    fn the_name_may_not_be_empty_or_too_long() {
        let mut fs = store();
        assert_eq!(fs.write("", b"x"), Err(FsError::BadName));
        let long = "x".repeat(MAX_NAME + 1);
        assert_eq!(fs.write(&long, b"x"), Err(FsError::BadName));
        let just_right = "x".repeat(MAX_NAME);
        assert!(fs.write(&just_right, b"x").is_ok());
    }

    #[test]
    fn the_number_of_files_is_bounded() {
        let mut fs = store();
        for i in 0..4 {
            fs.write(&alloc::format!("f{i}.txt"), b"x").unwrap();
        }
        assert_eq!(fs.write("f5.txt", b"x"), Err(FsError::TooManyFiles));
        assert_eq!(fs.len(), 4);
    }

    #[test]
    fn the_total_size_is_bounded() {
        // Enough files allowed, so the *space* is the limit that fires.
        let mut fs = FileSystem::new(1024, 16);
        // A file may be at most a quarter of the store.
        let quarter = 1024 / 4;
        assert_eq!(
            fs.write("big.bin", &vec![0u8; quarter + 1]),
            Err(FsError::FileTooLarge)
        );
        // Four of them fill the store exactly.
        for i in 0..4 {
            fs.write(&alloc::format!("f{i}.bin"), &vec![0u8; quarter])
                .unwrap();
        }
        assert_eq!(fs.used(), 1024);
        // And now there is no room for anything.
        assert_eq!(fs.write("more.bin", b"x"), Err(FsError::NoSpace));
    }

    #[test]
    fn writing_the_same_name_replaces_the_file() {
        let mut fs = store();
        fs.write("a.txt", b"first").unwrap();
        fs.write("b.txt", b"other").unwrap();
        fs.write("a.txt", b"second").unwrap();
        assert_eq!(fs.read("a.txt").unwrap(), b"second");
        assert_eq!(fs.read("b.txt").unwrap(), b"other");
        // And it keeps its place in the listing.
        let names: Vec<String> = fs.list().into_iter().map(|e| e.name).collect();
        assert_eq!(names, vec!["a.txt".to_string(), "b.txt".to_string()]);
    }

    #[test]
    fn a_replaced_file_frees_its_space() {
        let mut fs = store();
        fs.write("a.txt", b"0123456789").unwrap();
        let used = fs.used();
        fs.write("a.txt", b"0").unwrap();
        assert_eq!(fs.used(), used - 9);
    }

    #[test]
    fn a_replacement_cannot_grow_the_store_past_its_bound() {
        // The store is full, and the file being replaced is *empty* — so
        // freeing it releases nothing, and the replacement has to be
        // measured against the store's total limit, not just its own.
        let mut fs = FileSystem::new(1024, 16);
        let quarter = 1024 / 4;
        fs.write("empty.bin", b"").unwrap();
        for i in 0..3 {
            fs.write(&alloc::format!("f{i}.bin"), &vec![0u8; quarter])
                .unwrap();
        }
        assert_eq!(fs.used(), 3 * quarter);
        // One more quarter-sized file would fit exactly...
        assert!(fs.write("last.bin", &vec![0u8; quarter]).is_ok());
        assert_eq!(fs.used(), 1024);
        // ...and now the store is full, so the *replacement* of the empty
        // file must be refused rather than quietly overfilling the arena.
        assert_eq!(
            fs.write("empty.bin", &vec![0u8; quarter]),
            Err(FsError::NoSpace)
        );
        assert_eq!(fs.used(), 1024);
        // And the store still reads back what it holds.
        assert_eq!(fs.read("last.bin").unwrap().len(), quarter);
    }

    #[test]
    fn removing_a_file_frees_its_space_and_keeps_the_rest_readable() {
        let mut fs = store();
        fs.write("a.txt", b"aaaa").unwrap();
        fs.write("b.txt", b"bbbbbb").unwrap();
        fs.write("c.txt", b"cc").unwrap();
        assert!(fs.remove("b.txt").is_ok());
        assert_eq!(fs.read("b.txt"), Err(FsError::NotFound));
        // The others survived the arena being drained.
        assert_eq!(fs.read("a.txt").unwrap(), b"aaaa");
        assert_eq!(fs.read("c.txt").unwrap(), b"cc");
        assert_eq!(fs.used(), 6);
    }

    #[test]
    fn removing_a_missing_file_is_not_found() {
        let mut fs = store();
        assert_eq!(fs.remove("nothing"), Err(FsError::NotFound));
    }

    #[test]
    fn the_store_can_be_emptied() {
        let mut fs = store();
        fs.write("a.txt", b"aaaa").unwrap();
        fs.clear();
        assert!(fs.is_empty());
        assert_eq!(fs.used(), 0);
    }

    #[test]
    fn names_are_case_sensitive() {
        // A Russian book may be "Книга.txt" and "книга.txt" — the store
        // keeps them apart, as the filesystem they came from does.
        let mut fs = store();
        fs.write("Книга.txt", b"upper").unwrap();
        fs.write("книга.txt", b"lower").unwrap();
        assert_eq!(fs.read("Книга.txt").unwrap(), b"upper");
        assert_eq!(fs.read("книга.txt").unwrap(), b"lower");
        assert_eq!(fs.len(), 2);
    }

    #[test]
    fn fits_predicts_what_the_store_will_take() {
        let mut fs = FileSystem::new(1024, 16);
        let quarter = 1024 / 4;
        // The per-file limit, exactly and one over.
        assert!(fs.fits("a.bin", quarter));
        assert!(!fs.fits("a.bin", quarter + 1));
        fs.write("a.bin", &vec![0u8; quarter]).unwrap();
        // The room left, exactly and one over.
        assert!(fs.fits("b.bin", quarter));
        assert!(!fs.fits("b.bin", quarter + 1));
        fs.write("b.bin", &vec![0u8; quarter]).unwrap();
        // Fill the store to the byte.
        fs.write("c.bin", &vec![0u8; quarter]).unwrap();
        fs.write("d.bin", &vec![0u8; quarter]).unwrap();
        assert_eq!(fs.used(), 1024);
        // The store is full: nothing new fits...
        assert!(!fs.fits("e.bin", 1));
        // ...but a same-size replacement does, because the old file's space
        // is freed first.
        assert!(fs.fits("a.bin", quarter));
        assert!(!fs.fits("a.bin", quarter + 1));
        // And the write agrees with the prediction.
        assert_eq!(fs.write("e.bin", b"x"), Err(FsError::NoSpace));
        assert_eq!(fs.write("a.bin", &vec![0u8; quarter]), Ok(()));
    }

    #[test]
    fn the_listing_reports_the_sizes() {
        let mut fs = store();
        fs.write("a.txt", b"12345").unwrap();
        fs.write("b.txt", b"1").unwrap();
        let list = fs.list();
        assert_eq!(list[0].size, 5);
        assert_eq!(list[1].size, 1);
        assert!(fs.contains("a.txt"));
        assert!(!fs.contains("c.txt"));
    }
}
