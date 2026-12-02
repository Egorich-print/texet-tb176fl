//! The boot trace: what the kernel says about itself.
//!
//! The trace is a **fact** about the boot: which milestones, in which
//! order, with which numbers. It used to be printed from the boot path
//! itself, so the only way to check it was to boot the kernel, read the
//! serial port, and parse the log — which needs QEMU, a machine with QEMU,
//! and a parser for the log.
//!
//! The trace is now a pure function over a [`Write`], so the host can
//! assert its exact shape — the order, the names, the numbers — with no
//! device, no QEMU and no log parser. The kernel prints exactly these
//! bytes; the QEMU smoke test then checks the same facts on the booted
//! kernel, so the two ends cannot disagree.

use core::fmt::Write;

use texet_diagnostics::{MilestoneRecord, render_trace};

use crate::display::DisplayProbe;
use crate::reader::ReaderProbe;

/// The sentinel the QEMU smoke test looks for.
///
/// It is the last line of a boot that completed: everything before it is a
/// report, and this is the verdict.
///
/// The **string** lives in the protocol crate, because the console reads it
/// back out of a captured log and the kernel writes it — and two copies of a
/// sentinel are two chances to disagree about whether a boot finished.
pub use texet_diagnostics::console::BOOT_OK;

/// Writes a number in decimal.
pub fn write_dec(w: &mut impl Write, value: u32) -> core::fmt::Result {
    write_number(w, value, 10)
}

/// Writes a number in hexadecimal, without a prefix.
pub fn write_hex(w: &mut impl Write, value: u32) -> core::fmt::Result {
    write_number(w, value, 16)
}

/// Writes a number in the given base.
fn write_number(w: &mut impl Write, mut value: u32, base: u32) -> core::fmt::Result {
    let digits = b"0123456789abcdef";
    if value == 0 {
        return w.write_str("0");
    }
    let mut buffer = [0u8; 8];
    let mut index = buffer.len();
    while value > 0 {
        index -= 1;
        buffer[index] = digits[(value % base) as usize];
        value /= base;
    }
    for byte in &buffer[index..] {
        w.write_char(*byte as char)?;
    }
    Ok(())
}

/// Writes the whole boot trace.
///
/// The order is the order the kernel boots in: the heap, the reader, the
/// display, then the milestones in the order they were reached, then the
/// verdict.
pub fn boot_trace(
    w: &mut impl Write,
    reader: &ReaderProbe,
    display: &DisplayProbe,
    heap_used: usize,
    records: &[MilestoneRecord],
) -> core::fmt::Result {
    writeln!(w, "--- tb176fl boot trace ---")?;
    writeln!(w, "heap used: {heap_used} bytes")?;
    writeln!(
        w,
        "reader: books={} card={} bytes={} pages={} page={} toc={} hits={} ink={} state={}/{} marks={}",
        reader.books,
        reader.from_card,
        reader.bytes,
        reader.pages,
        reader.page,
        reader.contents,
        reader.hits,
        reader.ink_pixels,
        reader.state_saved,
        reader.state_read_back,
        reader.marks_read_back
    )?;
    writeln!(
        w,
        "display: mode={:?} phases={} region={} changed={} measured={}",
        display.mode, display.phases, display.region, display.changed_pixels, display.measured
    )?;
    render_trace(records, w);
    writeln!(w, "{BOOT_OK}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::string::String;
    use alloc::vec::Vec;
    use texet_diagnostics::{BootLog, CollectingSink, Milestone};

    use crate::display::DisplayProbe;
    use crate::reader::ReaderProbe;

    fn probe() -> ReaderProbe {
        ReaderProbe {
            books: 3,
            from_card: 3,
            bytes: 2574,
            pages: 3,
            page: 0,
            contents: 4,
            ink_pixels: 68277,
            hits: 3,
            state_saved: 1,
            state_read_back: 1,
            marks_read_back: 1,
        }
    }

    fn display() -> DisplayProbe {
        DisplayProbe {
            mode: texet_eink_core::RefreshMode::Full,
            phases: 10,
            region: texet_common::Rect::new(0, 0, 600, 800),
            changed_pixels: 68277,
            measured: true,
        }
    }

    fn records() -> Vec<MilestoneRecord> {
        let mut boot = BootLog::new(CollectingSink::default());
        for milestone in Milestone::ALL {
            boot.mark(milestone, Some("x"));
        }
        boot.sink().iter().copied().collect()
    }

    fn trace() -> String {
        let mut out = String::new();
        boot_trace(&mut out, &probe(), &display(), 1234, &records()).expect("the trace writes");
        out
    }

    #[test]
    fn the_trace_has_the_shape_the_boot_promise() {
        let text = trace();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[0], "--- tb176fl boot trace ---");
        assert_eq!(lines[1], "heap used: 1234 bytes");
        assert_eq!(
            lines[2],
            "reader: books=3 card=3 bytes=2574 pages=3 page=0 toc=4 hits=3 ink=68277 state=1/1 marks=1"
        );
        assert!(lines[3].starts_with("display: mode=Full "));
        // The milestones, in order, and then the verdict.
        assert_eq!(lines[4], "[00] BOOT_ENTER x");
        assert_eq!(lines[4 + 11], "[11] UI_READY x");
        assert_eq!(*lines.last().unwrap(), BOOT_OK);
    }

    #[test]
    fn the_trace_ends_with_the_verdict() {
        let text = trace();
        assert!(text.ends_with("TB176FL_BOOT_OK\n"));
    }

    #[test]
    fn a_number_is_written_in_its_base() {
        let mut out = String::new();
        write_dec(&mut out, 0).unwrap();
        write_dec(&mut out, 42).unwrap();
        write_hex(&mut out, 0).unwrap();
        write_hex(&mut out, 0xDEAD_BEEF).unwrap();
        assert_eq!(out, "0420deadbeef");
    }
}
