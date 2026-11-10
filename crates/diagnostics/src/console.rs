//! Reading a console capture back.
//!
//! The watcher writes **two** things into one file: the console's own bytes
//! and its own `[HH:MM:SS] N bytes (total N)` notes. The notes land between
//! the data chunks, and a chunk that did not end on a newline puts a note in
//! the middle of a kernel line — that is what shredded the first captures:
//! the boot sentinel arrived as `TB176FL_BOO` and `T_OK`, on two lines, an
//! hour apart.
//!
//! Since the notes are written whole — one `write()` per note — they can be
//! removed again, exactly, leaving the console bytes as they arrived. That
//! is the difference between a readable boot log and a pile of shards, and
//! it is why this lives next to the protocol that wrote the log: the reader
//! and the writer must agree about the format, or the console shows the
//! reader's own idea of it.
//!
//! The same de-shuffling is done by `scripts/uart-console-reconstruct.py`;
//! this is the same rule in Rust, so the console does not have to shell out
//! to Python to show a capture.

use alloc::string::{String, ToString};
use alloc::vec::Vec;

use crate::Milestone;

/// The sentinel a **completed** boot ends with.
///
/// Everything before it is a report; this is the verdict. It lives here, in
/// the protocol crate, because the kernel writes it and the console reads
/// it, and two copies of a sentinel are two chances to disagree about
/// whether a boot finished.
pub const BOOT_OK: &str = "TB176FL_BOOT_OK";

/// The sentinel a boot that **failed** ends with.
pub const BOOT_FAIL: &str = "TB176FL_BOOT_FAIL";

/// Whether a capture note starts at `index`: `[HH:MM:SS]`.
///
/// The note is the watcher's own — `[16:04:55] 32 bytes (total 734)` and
/// friends — and it is written whole, in one `write()` call.
fn is_note_at(bytes: &[u8], index: usize) -> bool {
    if bytes.get(index) != Some(&b'[') {
        return false;
    }
    let Some(window) = bytes.get(index + 1..index + 9) else {
        return false;
    };
    window.len() == 8
        && window[2] == b':'
        && window[5] == b':'
        && window[..2].iter().all(u8::is_ascii_digit)
        && window[3..5].iter().all(u8::is_ascii_digit)
        && window[6..8].iter().all(u8::is_ascii_digit)
}

/// Removes the watcher's notes and keeps the console's bytes.
///
/// A note runs from its `[HH:MM:SS]` to the **end of its line, the newline
/// included** — the note was written as a whole line of its own, and the
/// console chunk before it did not end on a newline. Eating the newline with
/// the note is what puts the kernel's line back together: the boot sentinel
/// arrives as `TB176FL_BOO` and `T_OK`, and comes out whole.
///
/// The console's own bytes are otherwise left exactly as they arrived,
/// including the lines the two UART writers duplicated (the factory's
/// `earlycon0` and `ttyS1` both print every kernel line, `E-180`).
pub fn strip_capture_notes(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut index = 0;
    while index < bytes.len() {
        if is_note_at(bytes, index) {
            // The note, and the newline that ends it.
            while index < bytes.len() && bytes[index] != b'\n' {
                index += 1;
            }
            if index < bytes.len() {
                index += 1;
            }
            continue;
        }
        let ch = text[index..].chars().next().unwrap_or('\0');
        out.push(ch);
        index += ch.len_utf8();
    }
    out
}

/// Cuts the text into per-boot segments.
///
/// The loader's banner opens every boot, so it is the segment boundary: a
/// capture that spans two power cycles yields one segment per boot. A text
/// without the banner is one segment.
pub fn split_boots(text: &str) -> Vec<String> {
    let mut segments = Vec::new();
    let mut current = String::new();
    for line in text.split_inclusive('\n') {
        if line.contains("Loader DDR Init Version") && !current.is_empty() {
            segments.push(core::mem::take(&mut current));
        }
        current.push_str(line);
    }
    if !current.is_empty() {
        segments.push(current);
    }
    if segments.is_empty() {
        segments.push(String::new());
    }
    segments
}

/// The milestone a line names, if it names one.
///
/// The protocol's line is `[NN] NAME detail` — the index in brackets, the
/// milestone's stable name, and the detail after it. The name is checked
/// against the canonical list, so a line that merely looks like one is not
/// mistaken for a milestone.
fn milestone_of(line: &str) -> Option<(Milestone, &str)> {
    let rest = line.strip_prefix('[')?;
    let (index, rest) = rest.split_once(']')?;
    if index.len() != 2 || !index.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let rest = rest.trim_start();
    for milestone in Milestone::ALL {
        let name = milestone.name();
        if rest.len() >= name.len() && rest[..name.len()].eq_ignore_ascii_case(name) {
            let detail = rest[name.len()..].trim();
            return Some((milestone, detail));
        }
    }
    None
}

/// One milestone, read back out of a console log.
///
/// This is not the protocol's own [`MilestoneRecord`](crate::MilestoneRecord):
/// that one carries a `&'static str`, because the kernel writes it before the
/// heap exists. A log read on the host owns its detail instead.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedMilestone {
    pub milestone: Milestone,
    /// The detail the log carried, if any.
    pub detail: Option<String>,
}

/// The milestone records a console log carries.
///
/// The records are returned in the order they appear. A log that the two
/// UART writers duplicated carries each milestone twice — the reader does
/// not try to de-duplicate them, because the duplication *is* a fact about
/// the board's console.
pub fn parse_milestones(text: &str) -> Vec<ParsedMilestone> {
    let mut out = Vec::new();
    for line in text.lines() {
        let Some((milestone, detail)) = milestone_of(line) else {
            continue;
        };
        out.push(ParsedMilestone {
            milestone,
            detail: if detail.is_empty() {
                None
            } else {
                Some(detail.to_string())
            },
        });
    }
    out
}

/// What a console log says about the boot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConsoleSummary {
    /// The milestone records the log carries, in the order they appear.
    pub milestones: Vec<ParsedMilestone>,
    /// The **highest** milestone index the log shows.
    pub reached: u16,
    /// The first canonical milestone the log does **not** show — where the
    /// boot stopped.
    pub stopped_at: Option<Milestone>,
    /// Whether the boot's verdict is in the log.
    ///
    /// `Some(BOOT_OK)` for a boot that completed, `Some(BOOT_FAIL)` for one
    /// that did not, `None` when the log says nothing either way — which is
    /// the case of a capture that was cut short.
    pub verdict: Option<&'static str>,
}

impl ConsoleSummary {
    /// Whether the boot **completed** — the sentinel says so, and nothing
    /// else does.
    pub fn completed(&self) -> bool {
        self.verdict == Some(BOOT_OK)
    }
}

/// Reads a console log and says what it shows.
///
/// The log is the **evidence** of a boot: which milestones it reached, where
/// it stopped and whether it finished. Reading it here — in the crate that
/// wrote it — is what keeps the console and the kernel from disagreeing
/// about the format.
pub fn summarise(text: &str) -> ConsoleSummary {
    let milestones = parse_milestones(text);
    let reached = milestones
        .iter()
        .map(|record| record.milestone.index())
        .max()
        .unwrap_or(0);
    let stopped_at = Milestone::ALL.iter().copied().find(|m| m.index() > reached);
    let verdict = if text.contains(BOOT_OK) {
        Some(BOOT_OK)
    } else if text.contains(BOOT_FAIL) {
        Some(BOOT_FAIL)
    } else {
        None
    };
    ConsoleSummary {
        milestones,
        reached,
        stopped_at,
        verdict,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The notes are the watcher's, and they are whole lines of their own.
    #[test]
    fn the_watchers_notes_are_removed_and_the_console_bytes_stay() {
        let capture = "panel: geometry=600x800\n[16:04:55] 32 bytes (total 734)\nTB176FL_BOOT_OK\n[16:04:56] 14 bytes (total 748)\n";
        let clean = strip_capture_notes(capture);
        assert!(!clean.contains("bytes (total"), "a note survived");
        assert!(clean.contains("panel: geometry=600x800"));
        assert!(clean.contains("TB176FL_BOOT_OK"));
    }

    /// The note lands **inside** a kernel line when a chunk did not end on a
    /// newline — that is what shredded the first captures.
    #[test]
    fn a_line_shredded_by_a_note_is_put_back_together() {
        let capture = "TB176FL_BOO[16:04:55] 32 bytes (total 3908)\nT_OK\n";
        let clean = strip_capture_notes(capture);
        assert!(
            clean.contains("TB176FL_BOOT_OK"),
            "the sentinel must reassemble, got {:?}",
            clean
        );
    }

    /// The milestones come back with their index, their name and their
    /// detail.
    #[test]
    fn the_milestones_are_read_back() {
        let text = "[00] BOOT_ENTER qemu:realview-pb-a8\n[01] STACK_READY sp=__stack_top\n[08] DISPLAY_PROBE plan=measured\n";
        let records = parse_milestones(text);
        assert_eq!(records.len(), 3);
        assert_eq!(records[0].milestone, Milestone::BootEnter);
        assert_eq!(records[1].milestone, Milestone::StackReady);
        assert_eq!(records[2].milestone, Milestone::DisplayProbe);
        assert_eq!(records[2].detail.as_deref(), Some("plan=measured"));
    }

    /// A line that only *looks* like a milestone is not one.
    #[test]
    fn a_line_that_is_not_a_milestone_is_not_one() {
        let records = parse_milestones("[00] NOT_A_MILESTIC something\n[xx] BOOT_ENTER x\n");
        assert!(records.is_empty(), "got {:?}", records);
    }

    /// The summary says where the boot stopped and whether it finished.
    #[test]
    fn the_summary_says_where_the_boot_stopped() {
        let text = "[00] BOOT_ENTER qemu:realview-pb-a8\n[01] STACK_READY sp=__stack_top\n";
        let summary = summarise(text);
        assert_eq!(summary.reached, 1);
        assert_eq!(summary.stopped_at, Some(Milestone::BssReady));
        assert!(!summary.completed());
        assert_eq!(summary.verdict, None);
    }

    /// And a boot that finished says so.
    #[test]
    fn a_finished_boot_is_recognised() {
        let text =
            "[00] BOOT_ENTER qemu:realview-pb-a8\n[11] UI_READY boot-complete\nTB176FL_BOOT_OK\n";
        let summary = summarise(text);
        assert_eq!(summary.reached, 11);
        assert_eq!(summary.stopped_at, None);
        assert!(summary.completed());
        assert_eq!(summary.verdict, Some(BOOT_OK));
    }

    /// A capture that spans two power cycles yields one segment per boot.
    #[test]
    fn a_capture_is_split_into_boots() {
        let text = "Loader DDR Init Version 2.06\nfirst\nLoader DDR Init Version 2.06\nsecond\n";
        let segments = split_boots(text);
        assert_eq!(segments.len(), 2);
        assert!(segments[0].contains("first"));
        assert!(segments[1].contains("second"));
        assert!(!segments[1].contains("first"));
    }
}
