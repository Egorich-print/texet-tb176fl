//! The reader's memory, on the card.
//!
//! Two files, `STATE.0` and `STATE.1`, written **alternately**: a save goes
//! to the slot the reader is not using, so a cut between two saves leaves the
//! other slot whole. Each slot carries its generation and a checksum of its
//! payload, and the newest slot that verifies wins — a torn or stale slot is
//! ignored rather than believed.
//!
//! This is the storage half of ADR-0019; the text itself is
//! `texet_reader_state`'s own format, so the file on the card is the same
//! text the host writes and reads.

use alloc::format;

use texet_fat32::{BlockDevice, Fat32, WritableBlockDevice};
use texet_reader_state::ReaderState;

/// The two slots the state is written to, alternately.
pub const SLOTS: [&str; 2] = ["STATE.0", "STATE.1"];

/// What the first line of a slot begins with.
const MAGIC: &str = "TEXET-STATE";
/// The container's version, so an older reader can refuse a newer file.
const VERSION: &str = "1";

/// Why a save failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PersistError {
    /// The card refused the write: no room, no free slot, or a device error.
    Card,
}

/// A slot that verified: the generation it was written at and its state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlotState {
    /// The generation, counted from one.
    pub generation: u32,
    /// The state the slot holds.
    pub state: ReaderState,
}

/// Saves the state into the slot the reader is not using.
///
/// It returns the generation written, so a caller can report it and a test
/// can assert the ladder.
pub fn save<D: WritableBlockDevice>(
    volume: &mut Fat32<D>,
    state: &ReaderState,
) -> Result<u32, PersistError> {
    let first = read_slot(volume, SLOTS[0]).map(|slot| slot.generation);
    let second = read_slot(volume, SLOTS[1]).map(|slot| slot.generation);
    let (target, generation) = match (first, second) {
        // Both are good: the older slot is overwritten, and the generation
        // always comes from the **newest** — a number that could be older
        // than what the other slot holds would make the save invisible.
        (Some(left), Some(right)) if left >= right => (SLOTS[1], left.saturating_add(1)),
        (Some(_left), Some(right)) => (SLOTS[0], right.saturating_add(1)),
        // One is good: the other is the target.
        (Some(left), None) => (SLOTS[1], left.saturating_add(1)),
        (None, Some(right)) => (SLOTS[0], right.saturating_add(1)),
        (None, None) => (SLOTS[1], 1),
    };
    let payload = state.to_text();
    let body = format!(
        "{MAGIC} {VERSION} gen={generation} len={} sum={:016x}\n{payload}",
        payload.len(),
        fnv1a64(payload.as_bytes())
    );
    volume
        .write_file(target, body.as_bytes())
        .map_err(|_| PersistError::Card)?;
    Ok(generation)
}

/// Reads the newest slot that verifies, if the card holds one.
pub fn load<D: BlockDevice>(volume: &mut Fat32<D>) -> Option<SlotState> {
    match (read_slot(volume, SLOTS[0]), read_slot(volume, SLOTS[1])) {
        (Some(left), Some(right)) => Some(if left.generation >= right.generation {
            left
        } else {
            right
        }),
        (Some(slot), None) | (None, Some(slot)) => Some(slot),
        (None, None) => None,
    }
}

/// Reads one slot, refusing anything that does not verify.
fn read_slot<D: BlockDevice>(volume: &mut Fat32<D>, name: &str) -> Option<SlotState> {
    let bytes = volume.read_path(name).ok()?;
    let text = core::str::from_utf8(&bytes).ok()?;
    let (header, payload) = text.split_once('\n')?;
    let mut parts = header.split(' ');
    if parts.next()? != MAGIC || parts.next()? != VERSION {
        return None;
    }
    let generation = parts.next()?.strip_prefix("gen=")?.parse::<u32>().ok()?;
    let len = parts.next()?.strip_prefix("len=")?.parse::<usize>().ok()?;
    let sum = u64::from_str_radix(parts.next()?.strip_prefix("sum=")?, 16).ok()?;
    if payload.len() != len || fnv1a64(payload.as_bytes()) != sum {
        return None;
    }
    Some(SlotState {
        generation,
        state: ReaderState::from_text(payload),
    })
}

/// FNV-1a 64, the same change detector the interface corpus uses.
fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ReaderApp, Screen};
    use alloc::string::String;
    use texet_common::Dimensions;
    use texet_fat32::RamDevice;
    use texet_ram_fs::FileSystem;

    /// The card the kernel reads: a real volume, not a synthetic one.
    const CARD: &[u8] = include_bytes!("../../../assets/card.img");

    fn volume() -> Fat32<RamDevice> {
        Fat32::mount(RamDevice::new(CARD.to_vec())).expect("the card image mounts")
    }

    fn state_at(page: u32) -> ReaderState {
        let mut state = ReaderState::new();
        state.open("book.md", page);
        state.add_bookmark("book.md", 1, "the mark");
        state
    }

    #[test]
    fn the_state_survives_a_remount() {
        let mut card = volume();
        let state = state_at(3);
        assert_eq!(save(&mut card, &state).expect("the state writes"), 1);
        let bytes = card.device().clone().into_bytes();
        drop(card);
        let mut after = Fat32::mount(RamDevice::new(bytes)).expect("the image mounts");
        let slot = load(&mut after).expect("the state reads back");
        assert_eq!(slot.generation, 1);
        assert_eq!(slot.state, state);
    }

    #[test]
    fn the_next_save_goes_to_the_other_slot() {
        let mut card = volume();
        save(&mut card, &state_at(1)).expect("the first state writes");
        let second = state_at(2);
        assert_eq!(save(&mut card, &second).expect("the second writes"), 2);
        assert_eq!(load(&mut card).expect("reads").state, second);
        // The first save went to the second slot and the second save to the
        // first: the older generation is the one that survives a cut, so it
        // is the one left alone.
        let first = read_slot(&mut card, SLOTS[1]).expect("the first slot reads");
        assert_eq!(first.generation, 1);
        assert_eq!(first.state, state_at(1));
        let second_slot = read_slot(&mut card, SLOTS[0]).expect("the other slot reads");
        assert_eq!(second_slot.generation, 2);
        // A third save: the generation comes from the newest, not from the
        // slot it overwrites — otherwise it could hide behind what is there.
        let third = state_at(3);
        assert_eq!(save(&mut card, &third).expect("the third writes"), 3);
        assert_eq!(load(&mut card).expect("reads").state, third);
        assert_eq!(read_slot(&mut card, SLOTS[1]).expect("reads").generation, 3);
    }

    #[test]
    fn a_cut_between_two_saves_keeps_the_first() {
        let mut card = volume();
        save(&mut card, &state_at(1)).expect("the first state writes");
        let cut = card.device().clone().into_bytes();
        save(&mut card, &state_at(2)).expect("the second state writes");
        drop(card);
        let mut after_cut = Fat32::mount(RamDevice::new(cut)).expect("the image mounts");
        let slot = load(&mut after_cut).expect("the cut state reads");
        assert_eq!(slot.generation, 1);
        assert_eq!(slot.state, state_at(1));
    }

    #[test]
    fn a_slot_whose_checksum_is_wrong_is_ignored() {
        let mut card = volume();
        card.write_file(
            "STATE.0",
            b"TEXET-STATE 1 gen=9 len=3 sum=0000000000000000\nabc",
        )
        .expect("the corrupt slot writes");
        assert!(read_slot(&mut card, SLOTS[0]).is_none());
        // A save must not trust the corrupt generation: it is slot one's
        // first honest generation.
        assert_eq!(save(&mut card, &state_at(4)).expect("writes"), 1);
        assert_eq!(load(&mut card).expect("reads").state, state_at(4));
    }

    #[test]
    fn the_application_remembers_where_it_was() {
        let mut text = String::new();
        for line in 0..200 {
            text.push_str("# Chapter\n\nLine one of the page.\n\n");
            text.push_str(&format!("Paragraph {line} of the fixture book.\n\n"));
        }
        let mut app = ReaderApp::new(FileSystem::new(256 * 1024, 8), Dimensions::new(600, 800));
        app.add_book("book.md", text.as_bytes())
            .expect("the fixture book fits");
        app.open("book.md").expect("the book opens");
        assert!(app.page_count() > 1, "the fixture needs more than one page");
        assert!(app.go_to_page(1));
        assert!(app.bookmark("p.2"), "the bookmark is taken");
        let mut card = volume();
        app.save_state(&mut card).expect("the state writes");
        let bytes = card.device().clone().into_bytes();

        let mut fresh = ReaderApp::new(FileSystem::new(256 * 1024, 8), Dimensions::new(600, 800));
        fresh
            .add_book("book.md", text.as_bytes())
            .expect("the fixture book fits");
        let mut card = Fat32::mount(RamDevice::new(bytes)).expect("the image mounts");
        assert!(fresh.load_state(&mut card));
        assert_eq!(fresh.state().position("book.md"), Some(1));
        let marks = fresh.state().bookmarks("book.md");
        assert_eq!(marks.len(), 1, "the bookmark came back with the state");
        assert_eq!(marks[0].page, 1);
        assert!(fresh.go_to_screen(Screen::Library));
    }
    fn long_book() -> String {
        let mut text = String::new();
        for line in 0..200 {
            text.push_str("# Chapter\n\nLine one of the page.\n\n");
            text.push_str(&format!("Paragraph {line} of the fixture book.\n\n"));
        }
        text
    }

    #[test]
    fn a_change_marks_the_memory_dirty_and_a_save_clears_it() {
        let mut app = ReaderApp::new(FileSystem::new(256 * 1024, 8), Dimensions::new(600, 800));
        let text = long_book();
        app.add_book("book.md", text.as_bytes()).expect("fits");
        let mut card = volume();
        assert!(!app.dirty(), "an untouched reader has nothing to save");
        assert_eq!(app.autosave(&mut card), None, "and writes nothing");
        assert!(
            app.go_to_screen(Screen::Library),
            "moving between screens is not a change"
        );
        assert!(!app.dirty());

        app.open("book.md").expect("the book opens");
        assert!(app.dirty(), "opening a book is a change");
        assert_eq!(app.autosave(&mut card), Some(1));
        assert!(!app.dirty(), "the save cleared the flag");
        assert_eq!(
            app.autosave(&mut card),
            None,
            "a second save without a change writes nothing"
        );

        assert!(app.next_page(), "the book has another page");
        assert!(app.dirty());
        assert_eq!(app.autosave(&mut card), Some(2));
    }

    #[test]
    fn a_cut_after_an_autosave_keeps_the_page_it_saved() {
        let mut app = ReaderApp::new(FileSystem::new(256 * 1024, 8), Dimensions::new(600, 800));
        let text = long_book();
        app.add_book("book.md", text.as_bytes()).expect("fits");
        app.open("book.md").expect("the book opens");
        assert!(app.go_to_page(1));
        let mut card = volume();
        assert_eq!(app.autosave(&mut card), Some(1));
        let cut = card.device().clone().into_bytes();
        // The reader reads on, and the power goes before the next save.
        assert!(app.next_page());
        drop(card);

        let mut fresh = ReaderApp::new(FileSystem::new(256 * 1024, 8), Dimensions::new(600, 800));
        fresh.add_book("book.md", text.as_bytes()).expect("fits");
        let mut card = Fat32::mount(RamDevice::new(cut)).expect("the image mounts");
        assert!(fresh.load_state(&mut card));
        assert_eq!(fresh.state().position("book.md"), Some(1));
    }
}
