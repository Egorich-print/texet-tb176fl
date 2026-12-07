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
    /// A slot could not be read, so the card's answer is not trustworthy:
    /// writing over a slot that might hold a newer state would lose it.
    Unreadable,
    /// The generation the save would write has no number left: the newest
    /// slot sits at the counter's maximum, and reusing its number would
    /// hide the save behind what is already there.
    GenerationExhausted,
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
    // A slot the card did not answer for is not an empty slot: writing over
    // it could destroy a state newer than anything we can see. The save
    // stops before the first write.
    let (first, second) = match (
        read_slot_outcome(volume, SLOTS[0]),
        read_slot_outcome(volume, SLOTS[1]),
    ) {
        (SlotOutcome::Read(left), SlotOutcome::Read(right)) => (left, right),
        (SlotOutcome::Indeterminate, _) | (_, SlotOutcome::Indeterminate) => {
            return Err(PersistError::Unreadable);
        }
    };
    let (target, generation) = match (
        first.map(|slot| slot.generation),
        second.map(|slot| slot.generation),
    ) {
        // Both are good: the older slot is overwritten, and the generation
        // always comes from the **newest** — a number that could be older
        // than what the other slot holds would make the save invisible.
        (Some(left), Some(right)) if left >= right => (SLOTS[1], next_generation(left)?),
        (Some(_left), Some(right)) => (SLOTS[0], next_generation(right)?),
        // One is good: the other is the target.
        (Some(left), None) => (SLOTS[1], next_generation(left)?),
        (None, Some(right)) => (SLOTS[0], next_generation(right)?),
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
    match read_slot_outcome(volume, name) {
        SlotOutcome::Read(slot) => slot,
        SlotOutcome::Indeterminate => None,
    }
}

/// One slot's read, keeping the card's failure to answer distinct from its
/// emptiness: a slot the card did not answer for is not a slot that is empty.
enum SlotOutcome {
    /// Verified content, or nothing there, or content that does not verify.
    Read(Option<SlotState>),
    /// The device did not answer: the slot might hold a state we cannot see.
    Indeterminate,
}

fn read_slot_outcome<D: BlockDevice>(volume: &mut Fat32<D>, name: &str) -> SlotOutcome {
    match volume.read_path(name) {
        Ok(bytes) => SlotOutcome::Read(verify_slot(&bytes)),
        Err(texet_fat32::Error::Device) => SlotOutcome::Indeterminate,
        Err(_) => SlotOutcome::Read(None),
    }
}

/// The generation a save writes on top of the newest slot: one more, and
/// never a number that wraps or repeats — a reused number would let the
/// save hide behind what is already there.
fn next_generation(current: u32) -> Result<u32, PersistError> {
    current
        .checked_add(1)
        .ok_or(PersistError::GenerationExhausted)
}

/// The state a slot's bytes verify to, if they do.
fn verify_slot(bytes: &[u8]) -> Option<SlotState> {
    let text = core::str::from_utf8(bytes).ok()?;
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
    use texet_fat32::{BlockError, RamDevice};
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

    /// A card that can be told to stop answering reads for a while — the
    /// way a failing sector shows up at the volume's boundary — and counts
    /// what it receives. The control is shared so a test can flip the
    /// failure after the volume is mounted.
    #[derive(Default)]
    struct Control {
        read_failures: usize,
        reads: usize,
        writes: usize,
    }

    struct Flaky {
        inner: RamDevice,
        control: std::rc::Rc<std::cell::RefCell<Control>>,
    }

    impl BlockDevice for Flaky {
        fn read(&mut self, offset: u64, buf: &mut [u8]) -> Result<(), BlockError> {
            let mut control = self.control.borrow_mut();
            control.reads += 1;
            if control.read_failures > 0 {
                control.read_failures -= 1;
                return Err(BlockError::OutOfRange);
            }
            drop(control);
            self.inner.read(offset, buf)
        }
    }

    impl WritableBlockDevice for Flaky {
        fn write(&mut self, offset: u64, buf: &[u8]) -> Result<(), BlockError> {
            self.control.borrow_mut().writes += 1;
            self.inner.write(offset, buf)
        }

        fn flush(&mut self) -> Result<(), BlockError> {
            self.inner.flush()
        }
    }

    fn flaky_card(bytes: &[u8]) -> (Fat32<Flaky>, std::rc::Rc<std::cell::RefCell<Control>>) {
        let control = std::rc::Rc::new(std::cell::RefCell::new(Control::default()));
        let device = Flaky {
            inner: RamDevice::new(bytes.to_vec()),
            control: control.clone(),
        };
        let card = Fat32::mount(device).expect("the card mounts");
        (card, control)
    }

    /// A slot file at a chosen generation, valid in every other respect.
    fn slot_text(generation: u32, payload: &str) -> String {
        format!(
            "{MAGIC} {VERSION} gen={generation} len={} sum={:016x}\n{payload}",
            payload.len(),
            fnv1a64(payload.as_bytes())
        )
    }

    #[test]
    fn a_slot_that_cannot_be_read_stops_the_save_before_it_writes() {
        let (mut card, control) = flaky_card(CARD);
        // The card stops answering the first read: the save must not treat
        // that slot as empty and write over it.
        control.borrow_mut().read_failures = 1;
        let result = save(&mut card, &state_at(1));
        assert_eq!(
            result,
            Err(PersistError::Unreadable),
            "a save over a slot the card cannot answer must refuse"
        );
        assert_eq!(control.borrow().writes, 0, "nothing was written");
        // And the same save succeeds once the card answers again.
        assert_eq!(save(&mut card, &state_at(1)).expect("the retry writes"), 1);
    }

    #[test]
    fn the_generation_limit_refuses_without_writing() {
        let mut card = volume();
        let payload = state_at(1).to_text();
        card.write_file(SLOTS[0], slot_text(u32::MAX, &payload).as_bytes())
            .expect("slot zero writes");
        card.write_file(SLOTS[1], slot_text(u32::MAX, &payload).as_bytes())
            .expect("slot one writes");
        let before = card.device().clone().into_bytes();
        let result = save(&mut card, &state_at(2));
        assert_eq!(
            result,
            Err(PersistError::GenerationExhausted),
            "the maximum generation must refuse, not wrap or reuse"
        );
        assert_eq!(
            card.device().clone().into_bytes(),
            before,
            "the refusal wrote nothing"
        );
    }

    #[test]
    fn the_older_slot_is_the_one_overwritten_in_either_arrangement() {
        let payload_a = state_at(1).to_text();
        let payload_b = state_at(2).to_text();
        let saved = state_at(3);
        // STATE.0 older: the save overwrites it and takes 9 from the newer.
        let mut card = volume();
        card.write_file(SLOTS[0], slot_text(7, &payload_a).as_bytes())
            .expect("writes");
        card.write_file(SLOTS[1], slot_text(8, &payload_b).as_bytes())
            .expect("writes");
        assert_eq!(save(&mut card, &saved).expect("saves"), 9);
        assert_eq!(read_slot(&mut card, SLOTS[0]).expect("reads").generation, 9);
        // STATE.1 older: the save overwrites that one instead.
        let mut card = volume();
        card.write_file(SLOTS[0], slot_text(8, &payload_b).as_bytes())
            .expect("writes");
        card.write_file(SLOTS[1], slot_text(7, &payload_a).as_bytes())
            .expect("writes");
        assert_eq!(save(&mut card, &saved).expect("saves"), 9);
        assert_eq!(read_slot(&mut card, SLOTS[1]).expect("reads").generation, 9);
        // Equal generations: the save still produces a newer one, and the
        // load returns exactly what was saved.
        let mut card = volume();
        card.write_file(SLOTS[0], slot_text(7, &payload_a).as_bytes())
            .expect("writes");
        card.write_file(SLOTS[1], slot_text(7, &payload_b).as_bytes())
            .expect("writes");
        assert_eq!(save(&mut card, &saved).expect("saves"), 8);
        let slot = load(&mut card).expect("reads");
        assert_eq!(slot.generation, 8);
        assert_eq!(slot.state, saved);
    }

    #[test]
    fn a_corrupt_slot_is_not_the_source_of_the_next_generation() {
        let mut card = volume();
        let payload = state_at(1).to_text();
        // STATE.0 holds an old file with a wrong checksum and an enormous
        // generation; STATE.1 holds a valid one. The save must take its
        // generation from the valid slot, not from the corrupt one.
        card.write_file(
            SLOTS[0],
            format!(
                "{MAGIC} {VERSION} gen=999 len={} sum=0000000000000000\n{payload}",
                payload.len()
            )
            .as_bytes(),
        )
        .expect("writes");
        card.write_file(SLOTS[1], slot_text(3, &state_at(2).to_text()).as_bytes())
            .expect("writes");
        let saved = state_at(3);
        assert_eq!(save(&mut card, &saved).expect("saves"), 4);
        let slot = load(&mut card).expect("reads");
        assert_eq!(slot.generation, 4);
        assert_eq!(slot.state, saved);
    }

    #[test]
    fn every_successful_save_survives_a_remount() {
        let mut card = volume();
        for page in 1..=5u32 {
            let state = state_at(page);
            assert_eq!(save(&mut card, &state).expect("saves"), page);
            let bytes = card.device().clone().into_bytes();
            let mut after = Fat32::mount(RamDevice::new(bytes)).expect("the image mounts");
            let slot = load(&mut after).expect("reads back");
            assert_eq!(slot.generation, page);
            assert_eq!(slot.state, state);
        }
    }
}
