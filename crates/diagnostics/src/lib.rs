//! The boot milestone protocol.
//!
//! On a device with no working OS, "the system hung" is the most common
//! failure report and the least useful. The milestone protocol turns boot
//! into an ordered list of named checkpoints that are emitted **before** any
//! dependency they might need exists.
//!
//! Rules that make the protocol worth having:
//!
//! 1. A milestone must never depend on the heap, a file system, or graphics.
//!    The log sink is a trait; the firmware implements it over UART, the host
//!    simulator implements it over a buffer.
//! 2. A milestone is emitted exactly once, in order. The sequence number in
//!    the record makes gaps detectable, which is what tells you *where* boot
//!    stopped.
//! 3. The milestone list is fixed at compile time, so a missing milestone is
//!    unambiguous.
//!
//! The design follows the same idea as the early-boot diagnostics used in the
//! Nyrix project, generalised into a reusable protocol.

#![cfg_attr(not(feature = "std"), no_std)]
#![forbid(unsafe_code)]

extern crate alloc;

use core::fmt::{self};

pub mod console;

/// The canonical milestone sequence.
///
/// The order is the boot order. Nothing after a milestone may be emitted
/// before it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Milestone {
    /// Reset vector reached; only the stack is known good.
    BootEnter,
    /// Stack pointer established and the exception table installed.
    StackReady,
    /// `.bss` zeroed and `.data` copied from flash.
    BssReady,
    /// Exception vectors are live and the handler table is populated.
    ExceptionsReady,
    /// MMIO mapping/access helpers are validated.
    MmioReady,
    /// The generic timer is running and the tick counter advances.
    TimerReady,
    /// A memory allocator (if any) is initialised and self-tested.
    MemoryReady,
    /// The block/flash storage device answered an identity probe.
    StorageProbe,
    /// The E-Ink panel answered a command probe.
    DisplayProbe,
    /// The touch controller answered a probe.
    InputProbe,
    /// The network device answered a probe.
    NetworkProbe,
    /// The user interface is ready to accept input.
    UiReady,
}

impl Milestone {
    /// The canonical index of this milestone in the boot sequence.
    pub const fn index(self) -> u16 {
        match self {
            Milestone::BootEnter => 0,
            Milestone::StackReady => 1,
            Milestone::BssReady => 2,
            Milestone::ExceptionsReady => 3,
            Milestone::MmioReady => 4,
            Milestone::TimerReady => 5,
            Milestone::MemoryReady => 6,
            Milestone::StorageProbe => 7,
            Milestone::DisplayProbe => 8,
            Milestone::InputProbe => 9,
            Milestone::NetworkProbe => 10,
            Milestone::UiReady => 11,
        }
    }

    /// The stable name of the milestone.
    pub const fn name(self) -> &'static str {
        match self {
            Milestone::BootEnter => "BOOT_ENTER",
            Milestone::StackReady => "STACK_READY",
            Milestone::BssReady => "BSS_READY",
            Milestone::ExceptionsReady => "EXCEPTIONS_READY",
            Milestone::MmioReady => "MMIO_READY",
            Milestone::TimerReady => "TIMER_READY",
            Milestone::MemoryReady => "MEMORY_READY",
            Milestone::StorageProbe => "STORAGE_PROBE",
            Milestone::DisplayProbe => "DISPLAY_PROBE",
            Milestone::InputProbe => "INPUT_PROBE",
            Milestone::NetworkProbe => "NETWORK_PROBE",
            Milestone::UiReady => "UI_READY",
        }
    }

    /// Every milestone, in order.
    pub const ALL: [Milestone; 12] = [
        Milestone::BootEnter,
        Milestone::StackReady,
        Milestone::BssReady,
        Milestone::ExceptionsReady,
        Milestone::MmioReady,
        Milestone::TimerReady,
        Milestone::MemoryReady,
        Milestone::StorageProbe,
        Milestone::DisplayProbe,
        Milestone::InputProbe,
        Milestone::NetworkProbe,
        Milestone::UiReady,
    ];
}

impl fmt::Display for Milestone {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// One recorded milestone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MilestoneRecord {
    pub milestone: Milestone,
    /// Free-form detail, e.g. "uart=115200" or "probe=ok".
    ///
    /// Deliberately `&'static str` and not `String`: the boot log is emitted
    /// before the heap exists, so it must never allocate.
    pub detail: Option<&'static str>,
}

impl fmt::Display for MilestoneRecord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "[{:02}] {}",
            self.milestone.index(),
            self.milestone.name()
        )?;
        if let Some(d) = &self.detail {
            write!(f, " {d}")?;
        }
        Ok(())
    }
}

/// Where milestone records are written.
///
/// Implementations must not allocate: this trait is called before the
/// allocator exists.
pub trait MilestoneSink {
    /// Writes a milestone record.
    fn emit(&mut self, record: &MilestoneRecord);
}

/// Maximum number of records a [`CollectingSink`] keeps.
pub const MAX_RECORDS: usize = 16;

/// A sink that collects records in a **fixed** buffer.
///
/// The buffer is deliberately a fixed-size array rather than a `Vec`: the
/// boot log is written before the heap exists, so it must not allocate. There
/// are exactly twelve milestones, so sixteen slots is enough and the
/// overflow case is observable rather than a silent heap allocation.
#[derive(Debug, Clone)]
pub struct CollectingSink {
    records: [Option<MilestoneRecord>; MAX_RECORDS],
    count: usize,
}

impl Default for CollectingSink {
    fn default() -> Self {
        CollectingSink {
            records: [None; MAX_RECORDS],
            count: 0,
        }
    }
}

impl CollectingSink {
    /// The number of records currently held.
    pub fn len(&self) -> usize {
        self.count.min(MAX_RECORDS)
    }

    /// True when nothing was recorded.
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// Iterates over the records collected so far, in order.
    pub fn iter(&self) -> impl Iterator<Item = &MilestoneRecord> {
        self.records
            .iter()
            .take(self.count)
            .filter_map(|r| r.as_ref())
    }

    /// How many records were dropped because the buffer was full.
    pub fn dropped(&self) -> usize {
        self.count.saturating_sub(MAX_RECORDS)
    }
}

impl MilestoneSink for CollectingSink {
    fn emit(&mut self, record: &MilestoneRecord) {
        if self.count < MAX_RECORDS {
            self.records[self.count] = Some(*record);
            self.count += 1;
        } else {
            // Keep counting so the overflow is visible.
            self.count += 1;
        }
    }
}

/// The boot milestone recorder.
///
/// It enforces ordering: a milestone can only be recorded after the previous
/// one. An out-of-order milestone is a bug, and the recorder reports it rather
/// than silently accepting it.
#[derive(Debug)]
pub struct BootLog<S: MilestoneSink> {
    sink: S,
    reached: u16,
    last_index: Option<u16>,
}

impl<S: MilestoneSink> BootLog<S> {
    pub fn new(sink: S) -> Self {
        BootLog {
            sink,
            reached: 0,
            last_index: None,
        }
    }

    /// Records a milestone.
    ///
    /// Returns `false` if the milestone was out of order, in which case the
    /// record is still emitted but the ordering violation is visible.
    pub fn mark(&mut self, milestone: Milestone, detail: Option<&'static str>) -> bool {
        let in_order = match self.last_index {
            None => milestone.index() == 0,
            Some(prev) => milestone.index() == prev + 1,
        };
        if in_order {
            self.last_index = Some(milestone.index());
            self.reached = self.reached.max(milestone.index());
        }
        let record = MilestoneRecord { milestone, detail };
        self.sink.emit(&record);
        in_order
    }

    /// The index of the last milestone reached.
    pub fn reached(&self) -> u16 {
        self.reached
    }

    /// The milestone that boot stopped at, if it did not complete.
    pub fn stopped_at(&self) -> Option<Milestone> {
        Milestone::ALL.get(self.reached as usize + 1).copied()
    }

    /// Whether boot reached the end of the sequence.
    pub fn completed(&self) -> bool {
        self.reached as usize == Milestone::ALL.len() - 1
    }

    pub fn sink(&self) -> &S {
        &self.sink
    }

    pub fn sink_mut(&mut self) -> &mut S {
        &mut self.sink
    }
}

/// Writes the milestone records as a human-readable boot trace.
///
/// The output buffer is supplied by the caller so that this crate never needs
/// an allocator: the firmware builds the trace straight into the UART.
pub fn render_trace(records: &[MilestoneRecord], out: &mut impl core::fmt::Write) {
    for r in records {
        let _ = writeln!(out, "{r}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn milestones_are_ordered() {
        let mut log = BootLog::new(CollectingSink::default());
        assert!(log.mark(Milestone::BootEnter, None));
        assert!(log.mark(Milestone::StackReady, Some("sp=0x8000_0000")));
        assert!(log.mark(Milestone::BssReady, None));
        assert_eq!(log.reached(), Milestone::BssReady.index());
        assert_eq!(log.sink().len(), 3);
    }

    #[test]
    fn out_of_order_is_reported() {
        let mut log = BootLog::new(CollectingSink::default());
        log.mark(Milestone::BootEnter, None);
        assert!(!log.mark(Milestone::TimerReady, None));
        // The record is still emitted so the trace shows the jump.
        assert_eq!(log.sink().len(), 2);
    }

    #[test]
    fn stopping_point_is_known() {
        let mut log = BootLog::new(CollectingSink::default());
        log.mark(Milestone::BootEnter, None);
        log.mark(Milestone::StackReady, None);
        assert_eq!(log.stopped_at(), Some(Milestone::BssReady));
        assert!(!log.completed());
    }

    #[test]
    fn all_milestones_have_unique_indices() {
        let mut seen = [false; 12];
        for m in Milestone::ALL {
            assert!(!seen[m.index() as usize]);
            seen[m.index() as usize] = true;
        }
    }
}
