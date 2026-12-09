//! The buffers and the stand-ins the driver writes through.
//!
//! These live here rather than in the kernel because **two** callers need
//! them: the bare-metal kernel, which drives the panel through a recording
//! HAL under QEMU, and the host benchmark (`apps/eink-bench`), which has to
//! measure the *real* driver path — the real repacking, the real phase
//! table, the real drive codes. A benchmark that re-implements the driver's
//! work would measure the benchmark, not the firmware.
//!
//! Nothing here is a simulation of the *hardware*: the buffers are the
//! buffers the driver writes into, and the recording HAL records the
//! register writes it makes. What they stand in for is the EBC itself,
//! which is the one part that needs real silicon.

use alloc::vec;
use alloc::vec::Vec;

use texet_platform_rk29::ebc::EbcHal;
use texet_platform_rk29::regs;

use crate::{CodeSink, FrameSink, WaveformSource};

/// A HAL that records the register writes instead of touching hardware.
///
/// This is the QEMU stand-in for the EBC: there is no EBC in the emulator,
/// and the *sequence* is what can be verified without one. On the board the
/// same driver runs against an MMIO HAL over `regs::EBC_BASE`.
#[derive(Debug)]
pub struct RecordingHal {
    writes: Vec<(u16, u32)>,
}

/// How many register writes the recording HAL keeps.
///
/// One frame is **31 writes** (the factory's own sequence, `E-269`), and the
/// residue experiment drives **three** of them — so the buffer has to hold
/// more than one frame's worth, or the second frame's sequence would be
/// truncated at the first frame's length and the check would read the wrong
/// writes. The cap is a runaway guard, not a limit: a driver that wrote
/// thousands of registers would be a bug worth seeing.
const MAX_RECORDED_WRITES: usize = 256;

impl RecordingHal {
    pub fn new() -> Self {
        RecordingHal { writes: Vec::new() }
    }

    /// The register writes, in order.
    pub fn writes(&self) -> &[(u16, u32)] {
        &self.writes
    }
}

impl Default for RecordingHal {
    fn default() -> Self {
        Self::new()
    }
}

impl EbcHal for RecordingHal {
    type Error = core::convert::Infallible;

    fn write_reg(&mut self, offset: u16, value: u32) -> Result<(), Self::Error> {
        if self.writes.len() < MAX_RECORDED_WRITES {
            self.writes.push((offset, value));
        }
        Ok(())
    }

    fn read_reg(&mut self, _offset: u16) -> Result<u32, Self::Error> {
        Ok(0)
    }

    fn wait_irq(&mut self) -> Result<u32, Self::Error> {
        Ok(regs::IRQ_FRAME_DONE)
    }
}

/// The panel's framebuffer window.
#[derive(Debug)]
pub struct Window {
    words: Vec<u16>,
}

impl Window {
    pub fn new(words: usize) -> Self {
        Window {
            words: vec![0u16; words],
        }
    }

    /// The window's words.
    pub fn words(&self) -> &[u16] {
        &self.words
    }

    /// The window's words, mutably — what fills the rows a frame does not cover.
    pub fn words_mut(&mut self) -> &mut [u16] {
        &mut self.words
    }
}

impl FrameSink for Window {
    fn window(&mut self) -> &mut [u16] {
        &mut self.words
    }
}

/// The EBC's image buffer: one byte of drive codes per source word, per
/// phase.
#[derive(Debug)]
pub struct CodeBuffer {
    codes: Vec<u8>,
}

impl CodeBuffer {
    pub fn new(bytes: usize) -> Self {
        CodeBuffer {
            codes: vec![0u8; bytes],
        }
    }

    /// The address the EBC would read this buffer from.
    pub fn address(&self) -> u32 {
        self.codes.as_ptr() as u32
    }

    /// How many bytes of drive codes the buffer holds.
    pub fn len(&self) -> usize {
        self.codes.len()
    }

    /// Whether the buffer holds any drive codes at all.
    pub fn is_empty(&self) -> bool {
        self.codes.is_empty()
    }

    /// The drive codes themselves.
    pub fn codes_slice(&self) -> &[u8] {
        &self.codes
    }
}

impl CodeSink for CodeBuffer {
    fn codes(&mut self) -> &mut [u8] {
        &mut self.codes
    }
}

/// A waveform source that hands out a synthetic phase table.
///
/// The table has the shape the vendor's has — `phases` blocks of sixteen
/// u32 lane words, one per grey level — and carries the level in every
/// lane, so a transformed frame is easy to predict. Only the *presence* of a
/// table matters to the driver: the EBC's own DSP applies it to the pixels.
///
/// This is what the driver runs on when the vendor's container has not been
/// fetched: the container is a third-party binary that is **not** committed
/// (its SHA-256 and the fetch command are), so the table's *shape* has to be
/// reproducible from the repository alone. The drive codes it produces are
/// the codes of a broadcast table — every lane of a level carries the same
/// code (`E-141`) — which is what makes the substitution in
/// `check_auto_image_sARM` unable to change them (`E-143`).
#[derive(Debug)]
pub struct SyntheticWaveform {
    table: Vec<u8>,
}

impl SyntheticWaveform {
    pub fn new(phases: usize) -> Self {
        let mut table = Vec::with_capacity(phases * 64);
        for _ in 0..phases {
            for level in 0..16u32 {
                let word = level.wrapping_mul(0x1111_1111);
                table.extend_from_slice(&word.to_le_bytes());
            }
        }
        SyntheticWaveform { table }
    }

    /// The table's length in bytes.
    pub fn len(&self) -> usize {
        self.table.len()
    }

    /// Whether the table is empty.
    pub fn is_empty(&self) -> bool {
        self.table.is_empty()
    }
}

impl WaveformSource for SyntheticWaveform {
    fn phase_table(&self, _mode_id: u8, _temp_c: i32) -> Option<&[u8]> {
        Some(&self.table)
    }

    /// It is a stand-in: one table for every mode and every temperature, and
    /// not the board's own waveform — so the driver does not hold it to the
    /// plan's phase count.
    fn is_stand_in(&self) -> bool {
        true
    }
}
