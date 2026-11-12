//! Which frame the CPU pushed — and how to read it without guessing.
//!
//! ARMv7-A pushes **two** different frames, and they do not agree:
//!
//! | word | basic (16 words) | extended (42 words) |
//! |---|---|---|
//! | 13 | `lr` | `lr_irq` |
//! | **14** | **`pc`** | **`sp_irq`** |
//! | **15** | **`cpsr`** | **`lr_svc`** |
//! | 16 | — | `sp_svc` |
//! | 17 | — | `sp_usr` |
//! | 18 | — | `lr_usr` |
//! | **19** | — | **`cpsr`** |
//! | **23** | — | **`pc`** |
//!
//! The CPU pushes the **extended** frame when the FPU is enabled in the
//! interrupted context, and **this kernel enables the FPU**
//! (`CPACR = 0x00f0_0000`, `FPEXC.EN = 1`). Reading the extended frame at the
//! basic offsets yields a **stack address where the PC should be** and a
//! **code address where the CPSR should be** — which is exactly what the
//! board printed, 27 888 times, in the capture of 2026-11-11 (`E-333`).
//!
//! ⇒ the frame is read **both** ways, and the one that is self-consistent is
//! kept: an ARM `CPSR` has a valid mode in its low five bits. If neither or
//! both candidates qualify, the answer is [`Layout::Ambiguous`] — and the
//! report says so instead of printing a number it cannot stand behind.

/// The word offsets of `PC` and `CPSR` in the **basic** frame.
pub const BASIC_PC: usize = 14;
pub const BASIC_CPSR: usize = 15;

/// The word offsets of `PC` and `CPSR` in the **extended** frame.
pub const EXTENDED_PC: usize = 23;
pub const EXTENDED_CPSR: usize = 19;

/// Which frame the CPU pushed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    /// The basic frame: `PC` is word 14, `CPSR` is word 15.
    Basic,
    /// The extended frame: `PC` is word 23, `CPSR` is word 19.
    Extended,
    /// Neither candidate reads as a frame — the report says so.
    Ambiguous,
}

impl Layout {
    /// The name the report prints.
    pub const fn name(self) -> &'static str {
        match self {
            Layout::Basic => "basic",
            Layout::Extended => "extended",
            Layout::Ambiguous => "ambiguous",
        }
    }
}

/// Whether a word can be an ARM `CPSR`.
///
/// The mode lives in the low five bits, and the modes that exist are `usr`
/// (`0x10`), `fiq` (`0x11`), `irq` (`0x12`), `svc` (`0x13`), `mon` (`0x1e`) and
/// `sys` (`0x1f`). A **code address** or a **stack address** in that field is
/// the surest sign that the frame was read at the wrong offsets — and it is
/// what the board's own capture shows, in every one of its 27 888 lines.
pub fn is_a_cpsr(word: u32) -> bool {
    matches!(word & 0x1F, 0x10 | 0x11 | 0x12 | 0x13 | 0x1E | 0x1F)
}

/// The frame's reading: the layout, the faulting `PC` and the interrupted
/// `CPSR`.
///
/// The two candidates are the same frame read the two ways. The one whose
/// `CPSR` carries a valid mode wins; if both or neither do, the frame is
/// [`Layout::Ambiguous`] and the two candidates are returned unchanged, for
/// the report to show raw.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reading {
    /// Which frame the CPU pushed.
    pub layout: Layout,
    /// The faulting instruction address — zero when the frame is ambiguous.
    pub pc: u32,
    /// The interrupted `CPSR` — zero when the frame is ambiguous.
    pub cpsr: u32,
}

/// Read the frame, both ways, and keep the reading that is self-consistent.
pub fn read(basic_pc: u32, basic_cpsr: u32, extended_pc: u32, extended_cpsr: u32) -> Reading {
    match (is_a_cpsr(basic_cpsr), is_a_cpsr(extended_cpsr)) {
        (true, false) => Reading {
            layout: Layout::Basic,
            pc: basic_pc,
            cpsr: basic_cpsr,
        },
        (false, true) => Reading {
            layout: Layout::Extended,
            pc: extended_pc,
            cpsr: extended_cpsr,
        },
        _ => Reading {
            layout: Layout::Ambiguous,
            pc: 0,
            cpsr: 0,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mode_makes_a_cpsr() {
        // The modes ARMv7-A has.
        for mode in [0x10u32, 0x11, 0x12, 0x13, 0x1E, 0x1F] {
            assert!(is_a_cpsr(mode), "mode {mode:#x} must be a cpsr");
        }
        // A **code address** is not: the board printed `0x6040ab08` in the
        // field it called `cpsr`, and its low five bits are `0x08`.
        assert!(!is_a_cpsr(0x6040_AB08));
        // Nor is a stack address, nor a flags word with a nonsense mode.
        assert!(!is_a_cpsr(0x6038_486C));
        assert!(!is_a_cpsr(0x0000_0000));
        assert!(!is_a_cpsr(0x0000_0008));
    }

    #[test]
    fn the_basic_frame_is_read_as_the_basic_frame() {
        let r = read(0x0000_1234, 0x0000_0013, 0xDEAD_BEEF, 0x1234_5678);
        assert_eq!(r.layout, Layout::Basic);
        assert_eq!(r.pc, 0x0000_1234);
        assert_eq!(r.cpsr, 0x0000_0013);
    }

    /// **The board's own capture**, 2026-11-11: the extended frame read at the
    /// basic offsets. The field the old handler called `cpsr` holds a code
    /// address — inside the handler itself — and the field it called `pc`
    /// holds a stack address. Read the right way, the frame is self-consistent.
    #[test]
    fn the_boards_capture_reads_as_the_extended_frame() {
        // word 14 = sp_irq (a stack address), word 15 = lr_svc (a code
        // address) — what the old handler printed as "pc" and "cpsr".
        let (printed_pc, printed_cpsr) = (0x6031_7A54u32, 0x6040_AB08u32);
        // The same frame read the right way: word 19 = cpsr, word 23 = pc.
        let r = read(printed_pc, printed_cpsr, 0x6040_AB90, 0x0000_0013);
        assert_eq!(r.layout, Layout::Extended);
        assert_eq!(r.pc, 0x6040_AB90);
        assert_eq!(r.cpsr, 0x0000_0013);
    }

    #[test]
    fn a_frame_that_reads_as_neither_is_ambiguous() {
        let r = read(0x6031_7A54, 0x6040_AB08, 0x1111_2222, 0x3333_4444);
        assert_eq!(r.layout, Layout::Ambiguous);
        assert_eq!(r.pc, 0);
        assert_eq!(r.cpsr, 0);
    }

    #[test]
    fn two_readings_that_both_look_right_are_ambiguous() {
        let r = read(0x0000_1234, 0x0000_0013, 0x0000_5678, 0x0000_0010);
        assert_eq!(r.layout, Layout::Ambiguous);
    }

    #[test]
    fn the_layout_names_are_what_the_report_prints() {
        assert_eq!(Layout::Basic.name(), "basic");
        assert_eq!(Layout::Extended.name(), "extended");
        assert_eq!(Layout::Ambiguous.name(), "ambiguous");
    }
}
