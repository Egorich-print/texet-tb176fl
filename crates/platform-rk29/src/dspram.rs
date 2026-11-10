//! The EBC's **DSP RAM aperture** — the panel's own memory for the phase
//! table.
//!
//! The EBC does not read the waveform out of System RAM the way it reads the
//! frame: the *pixels* come from the image buffer by DMA (`REG 0x24`/`0x28`,
//! `E-239`, `research/eink/wave3/EBC-IMAGE-BUFFER.md` §0), but the **phase
//! table** — the waveform the panel is driven with — is staged into the
//! controller's own memory, the aperture at `base + 0x1000`
//! (`0x1011_5000`). This module is that staging step, which the driver did
//! not do at all until now.
//!
//! # What the factory puts there (VERIFIED)
//!
//! `ebc_frame_start` (kernel file `0x0019AABC`…`0x0019AB90`) copies **one
//! 4 KiB page** of the phase table into the aperture, word by word, verbatim:
//!
//! ```text
//! c05a2abc  add   r2, r3, r2, lsl #12   ; source = lutBase + page * 0x1000
//! c05a2ac0  mov   r3, #0x1000           ; the aperture's offset
//! loop_full:
//! c05a2ad4  str   r0, [r1, r3]          ; aperture[base + offset] = source word
//! c05a2ad8  add   r3, r3, #4
//! c05a2adc  cmp   r3, #0x2000
//! c05a2ae0  bne   loop_full
//! ```
//!
//! * **Source** — `[ebc_info + 0x13C] + page * 0x1000`: the phase table
//!   ("DSP stream table") the driver keeps in System RAM.
//! * **Destination** — `base + 0x1000 … base + 0x1FFC`: **4 KiB, one page at
//!   a time**. The factory never writes past `base + 0x1FFC`; inside the
//!   16 KiB EBC register block (`0x1011_4000`–`0x1011_7FFF`) the only *data*
//!   window is the 4 KiB at `0x1011_5000`–`0x1011_5FFF`, and the
//!   `0x1011_6000`–`0x1011_7FFF` tail is never touched at all
//!   (`research/eink/wave3/EBC-IMAGE-BUFFER.md` §2).
//! * **Order** — the bytes are copied **verbatim**: no nibble permutation,
//!   no XOR, no length header (`research/unknown-aspects-wave2/EBC-DSP-0x1000.md`
//!   §4).
//!
//! ## ⚠ The aperture is 4 KiB, not 16 KiB
//!
//! The EBC's *register block* is 16 KiB (`regs::EBC_SIZE`), and the DSP RAM
//! sits at its offset `0x1000` — but the aperture the factory writes is the
//! **4 KiB** at `0x1011_5000`. A waveform with more phases therefore needs
//! **several page copies**, one per `ebc_frame_start` call, each replacing
//! the previous page in the same aperture. This module writes one page at a
//! time, exactly as the factory does; it does **not** spread the pages over
//! a 16 KiB window, because the factory's evidence says nothing is written
//! there (ADR 0009: no unverified MMIO writes).
//!
//! # What the content is
//!
//! The aperture receives the **phase table** — the buffer the waveform
//! container decodes into — and this repository produces that buffer the
//! way the factory does: the **slot** the mode dispatches to decides the
//! record's decode length and its expansion ([`crate::waveform::LutSlot`]).
//!
//! * `VERIFIED` — the RST form (slot 1, mode 5): [`crate::waveform::expand_rst`]
//!   is a port of the factory's `rst_format_change` and was checked against
//!   the kernel's own code (SHA-256 identical on a real 125-phase record,
//!   `E-119`).
//! * `VERIFIED` — the direct slots (2, 3, 5, 6 — modes 0, 1, 2, 3, 4, 7, 8, 9,
//!   11, 12): the decoded bytes **are** the table, byte for byte (`lsl r6, r6,
//!   #6` @ `0xC05A0DD8`; the board's own mode-2 record decodes into a 640-byte
//!   table with 18 non-zero bytes, `E-273`).
//! * `VERIFIED` — the gray-2 form (slot 4, mode 6): [`crate::waveform::expand_gray2`]
//!   is a port of `gray2_data_change` @ `0xC05A0768`.
//!
//! ⚠ **One rule does not serve every mode.** The factory has **six** record
//! formats. Using slot 1's rule for every mode staged an **all-zero** table
//! for the modes this board drives (2 and 12) — the reason the glass did not
//! move (`research/eink/EBC-PHASE-TABLE.md`, `E-273`).
//!
//! * `VERIFIED` — the aperture's address, size and the copy loop
//!   (`research/unknown-aspects-wave2/EBC-DSP-0x1000.md` §4, §6).
//! * `VERIFIED` — the phase table's bytes and their order (`E-119`, `E-273`).
//! * `INFERRED` — that the buffer the factory copies is the same buffer the
//!   host-side transform indexes (`ldr r8,[r3,#0x13c] ; add r5,r8,r5,lsl
//!   #6`, `0x199F00`/`0x199F08`) and that it is the one the container
//!   decodes into (`research/eink/wave3/EBC-IMAGE-BUFFER.md` §2).
//! * `INFERRED` — that the factory's chunk count (`ebc_info + 0x138` → `+0x04`)
//!   is the number of **phase blocks** the frame drives.
//! * `UNKNOWN` — how many phases a *given* frame pushes: the count is a
//!   runtime value, so the caller states it ([`DspRamImage::with_phases`]).
//!
//! # Where the container comes from, and its CRC
//!
//! `get_lut_position()` (kernel `0xC05A5500`) is a four-instruction stub
//! that returns **1**, so the probe always takes the RAM path:
//! `epd_lut_from_nand_init(ebc->ebc_buf)` — a **pure RAM parser** with no
//! flash access at all — and never `epd_lut_from_spi_init` (`E-118`,
//! `E-202`, `research/kernel/EBC-WINDOW-SOURCE.md`). The bytes it parses are
//! the container the **loader** staged in the 1 MiB window at `0x6BE00000`
//! (`E-210`), so the kernel needs no flash reader at all.
//!
//! The container carries a **trailing CRC-32** over its payload, computed
//! with the vendor's own table-driven CRC (`E-115`,
//! [`crate::waveform::crc32_vendor`]), and the factory refuses a container
//! whose CRC does not match (`epd_lut_analying`). [`WaveformBlob::parse`]
//! already enforces that, so a blob that parsed is a blob whose CRC is
//! good; [`container_crc_matches`] exposes the same check for a raw window.
//!
//! # What this module does **not** do
//!
//! * It does not touch `ebc_buf_init`'s pool — that is the **image** buffer
//!   queue (four 268 800-byte descriptors for the DMA'd drive codes,
//!   `research/eink/wave3/EBC-IMAGE-BUFFER.md` §2), not the phase table.
//! * It does not write the registers. The factory's heartbeat after the copy
//!   — `REG 0x3C`, `REG 0x08`, `REG 0x00`, `REG 0x50` — belongs to
//!   [`crate::ebc::EbcDriver`], and this module only says which form the
//!   factory uses (see [`PageTail`]).
//! * It does not resolve the layout *inside* the phase table. For the RST
//!   form `E-119` measures the buffer as `[group][level][phase]`, while the
//!   host-side transform's indexing (`base + phase * 64`, `base + grey * 4`)
//!   reads it as phase-major; the two readings disagree and the difference is
//!   `UNKNOWN`. It does not affect this module: the bytes staged here are
//!   the factory's own bytes, copied verbatim.

use crate::mmio::MmioWindow;
use crate::waveform::{self, WaveformBlob};

/// The aperture's base address — `0x1011_5000` (`base + 0x1000`).
///
/// `VERIFIED`: the factory's copy loop writes at `base + 0x1000`
/// (`research/unknown-aspects-wave2/EBC-DSP-0x1000.md` §4).
pub const DSP_RAM_BASE: u32 = crate::regs::REG_EBC_DSP_RAM_BASE;

/// The aperture's offset inside the EBC register block — `0x1000`.
///
/// `VERIFIED`: same copy loop; the aperture is the register block's second
/// 4 KiB.
pub const APERTURE_OFFSET: u16 = 0x1000;

/// The aperture's size — **4 KiB** (`0x1011_5000`–`0x1011_5FFF`).
///
/// `VERIFIED`: the factory's copy loop ends at `base + 0x1FFC`
/// (`cmp r3, #0x2000`) and never writes past it
/// (`research/eink/wave3/EBC-IMAGE-BUFFER.md` §2).
pub const APERTURE_BYTES: usize = 0x1000;

/// One DSP RAM page — **4 KiB**, the factory's copy granularity.
///
/// `VERIFIED`: the full-page path copies exactly 1024 words
/// (`research/unknown-aspects-wave2/EBC-DSP-0x1000.md` §4).
pub const PAGE_BYTES: usize = 0x1000;

/// One phase's block — **64 bytes** (sixteen `u32`, one per grey level).
///
/// `VERIFIED`: the phase table is `phases × 16 levels × 4 bytes`
/// (`research/eink/EBC-REFRESH-SEQUENCE.md` §3a), and the factory's chunk
/// unit is 64 bytes (`count << 6` bytes, `count << 4` words —
/// `research/unknown-aspects-wave2/EBC-DSP-0x1000.md` §5).
pub const PHASE_BYTES: usize = 64;

/// The number of phase blocks in a full page — **64**.
///
/// `VERIFIED`: the factory's full-page path consumes exactly 64 chunks
/// (`sub r2, r2, #0x40`, `research/unknown-aspects-wave2/EBC-DSP-0x1000.md`
/// §4).
pub const PHASES_PER_PAGE: usize = PAGE_BYTES / PHASE_BYTES;

/// The seam the writer needs: one 32-bit word at an offset from the
/// aperture's first word.
///
/// The real implementation is [`MmioWindow`]; the trait exists so that the
/// write path can be checked on the host without touching memory — the same
/// pattern as [`crate::ebc::EbcHal`].
pub trait DspRamPort {
    /// The error the port reports.
    type Error;

    /// Writes the 32-bit word at `offset` bytes from the aperture's first
    /// word.
    ///
    /// The factory copies **words**, little-endian, and this is the same
    /// granularity (`str r0, [r1, r3]` with `r3` advancing by 4).
    fn write_word(&mut self, offset: u16, value: u32) -> Result<(), Self::Error>;
}

/// The real hardware: the EBC's register block, whose offset `0x1000` is the
/// aperture.
///
/// The window must be the **EBC register block** (`MmioWindow::new(regs::
/// EBC_BASE)`, 16 KiB) — the aperture's place inside that block is a
/// verified fact, and fixing it here means a caller cannot aim the write at
/// a register by mistake. A window over the aperture alone would make
/// [`MmioWindow::write32`]'s bounds check fire instead.
impl DspRamPort for MmioWindow {
    type Error = core::convert::Infallible;

    fn write_word(&mut self, offset: u16, value: u32) -> Result<(), Self::Error> {
        self.write32(APERTURE_OFFSET + offset, value);
        Ok(())
    }
}

/// The shape of one waveform's DSP RAM content: where it goes, how long it
/// is, and how many pages it takes.
///
/// `VERIFIED` for the addresses and sizes (the factory's copy loop);
/// `INFERRED` for the phase count's meaning.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DspRamLayout {
    /// The aperture's base address (`0x1011_5000`).
    pub aperture_base: u32,
    /// The aperture's offset inside the EBC register block (`0x1000`).
    pub aperture_offset: u16,
    /// The aperture's size in bytes (`4096`).
    pub aperture_bytes: u32,
    /// One page's size in bytes (`4096`).
    pub page_bytes: u32,
    /// One phase block's size in bytes (`64`).
    pub phase_bytes: u32,
    /// The number of phase blocks staged.
    pub phases: usize,
    /// The number of pages those phases need.
    pub pages: usize,
}

impl DspRamLayout {
    /// The layout of a waveform of `phases` phases.
    ///
    /// The page count is the factory's: a full page carries 64 phase blocks,
    /// and a shorter last page is the factory's **tail** copy.
    pub const fn for_phases(phases: usize) -> Self {
        DspRamLayout {
            aperture_base: DSP_RAM_BASE,
            aperture_offset: APERTURE_OFFSET,
            aperture_bytes: APERTURE_BYTES as u32,
            page_bytes: PAGE_BYTES as u32,
            phase_bytes: PHASE_BYTES as u32,
            phases,
            pages: phases.div_ceil(PHASES_PER_PAGE),
        }
    }

    /// The byte offset of a page inside the phase table.
    ///
    /// `VERIFIED`: the factory's source is `lutBase + page * 0x1000`
    /// (`add r2, r3, r2, lsl #12`).
    pub const fn page_source_offset(&self, page: usize) -> usize {
        page * self.page_bytes as usize
    }
}

/// One page of the phase table — the bytes the factory copies into the
/// aperture in one go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DspRamPage<'a> {
    /// The page's index, 0-based — the factory's `ebc_info + 0x0C`.
    pub index: usize,
    /// The page's offset inside the phase table.
    pub source_offset: usize,
    /// The page's bytes: at most [`PAGE_BYTES`], always a whole number of
    /// 64-byte phase blocks.
    pub bytes: &'a [u8],
}

impl DspRamPage<'_> {
    /// The number of phase blocks this page carries.
    pub fn phases(&self) -> usize {
        self.bytes.len() / PHASE_BYTES
    }

    /// Whether this page is a **full** page — the factory's full-page path.
    ///
    /// A full page is the factory's `count > 0x40` branch
    /// (`research/unknown-aspects-wave2/EBC-DSP-0x1000.md` §4); a shorter
    /// page is its tail branch (§5), whose register signature differs.
    pub fn is_full(&self) -> bool {
        self.bytes.len() == PAGE_BYTES
    }

    /// The factory's register signature for this page.
    ///
    /// The factory re-arms the register bank right after the copy
    /// (`research/unknown-aspects-wave2/EBC-DSP-0x1000.md` §4 for the full
    /// page, §5 for the tail; the factory's own bytes, disassembled, in
    /// `research/eink/EBC-FRAME-ENDING.md`, `E-269`):
    ///
    /// | register | full page | tail |
    /// |---|---|---|
    /// | `REG 0x3C` | `0x8028` | `(count << 9) | 0x28` |
    /// | `REG 0x08` | the shadow with **bit 27 set** | the shadow with **bit 27 cleared** |
    /// | `REG 0x00` | `0xFC`, then `0xFD` | `((count - 1) << 2) & 0xFF`, then that word with bit 0 set |
    /// | `REG 0x50` | `0xFFFF` | `0xFFFF` |
    ///
    /// `count` is in 64-byte chunks — the number of phase blocks in the page.
    /// A full page is the `count == 64` case of the tail formula
    /// (`(64 << 9) | 0x28 == 0x8028`), so one form covers both, and
    /// [`crate::ebc::FrameTail::Count`] already encodes it.
    ///
    /// The `REG 0x08` bit-27 difference **is** in the crate's register
    /// model: [`crate::ebc::FrameTail::dsp_ctrl_word`] sets the bit on the
    /// whole-page form and clears it on the count form, and
    /// [`crate::ebc::EbcDriver::program_frame_go`] writes that word. What
    /// bit 27 *means* is still `UNKNOWN`
    /// (`research/unknown-aspects-wave2/EBC-DSP-0x1000.md` §7).
    pub fn tail(&self) -> crate::ebc::FrameTail {
        crate::ebc::FrameTail::Count(self.phases() as u32)
    }
}

/// One waveform's DSP RAM content: the phase table, split into the pages
/// the factory copies one after another.
///
/// The image **borrows** the phase table: no copy, no allocation — the bytes
/// staged are the container's own decoded bytes.
#[derive(Debug, Clone, Copy)]
pub struct DspRamImage<'a> {
    table: &'a [u8],
    phases: usize,
}

impl<'a> DspRamImage<'a> {
    /// Builds an image from a phase table, staging **all** of its phases.
    ///
    /// Returns `None` when the table is not a whole number of 64-byte phase
    /// blocks — such a table is not the factory's LUT buffer, and staging it
    /// would put bytes in the aperture the factory would never put there.
    pub fn new(table: &'a [u8]) -> Option<Self> {
        if table.is_empty() || !table.len().is_multiple_of(PHASE_BYTES) {
            return None;
        }
        Some(DspRamImage {
            table,
            phases: table.len() / PHASE_BYTES,
        })
    }

    /// Builds an image from a phase table, staging the first `phases` phase
    /// blocks.
    ///
    /// The factory pushes a **runtime** number of chunks per frame
    /// (`ebc_info + 0x138`), so the caller states how many phases the frame
    /// drives. `None` when the table holds fewer phases than that.
    pub fn with_phases(table: &'a [u8], phases: usize) -> Option<Self> {
        if table.is_empty() || !table.len().is_multiple_of(PHASE_BYTES) {
            return None;
        }
        if phases > table.len() / PHASE_BYTES {
            return None;
        }
        Some(DspRamImage { table, phases })
    }

    /// The layout this image occupies.
    pub fn layout(&self) -> DspRamLayout {
        DspRamLayout::for_phases(self.phases)
    }

    /// The number of pages the factory needs for these phases.
    pub fn page_count(&self) -> usize {
        self.phases.div_ceil(PHASES_PER_PAGE)
    }

    /// The number of phase blocks staged.
    pub fn phases(&self) -> usize {
        self.phases
    }

    /// The phase table this image stages.
    pub fn table(&self) -> &'a [u8] {
        &self.table[..self.phases * PHASE_BYTES]
    }

    /// One page of the phase table.
    ///
    /// The last page may be **short**: the factory's tail path copies
    /// `count * 64` bytes over the aperture's head and leaves the rest of
    /// the aperture as it was (`research/unknown-aspects-wave2/EBC-DSP-0x1000.md`
    /// §5) — this page carries exactly those bytes and nothing more.
    pub fn page(&self, index: usize) -> Option<DspRamPage<'a>> {
        if index >= self.page_count() {
            return None;
        }
        let start = index * PAGE_BYTES;
        let end = core::cmp::min(start + PAGE_BYTES, self.phases * PHASE_BYTES);
        Some(DspRamPage {
            index,
            source_offset: start,
            bytes: &self.table[start..end],
        })
    }

    /// The image's pages, in the order the factory copies them.
    pub fn pages(&self) -> DspRamPages<'a> {
        DspRamPages {
            image: *self,
            next: 0,
        }
    }

    /// Copies one page's bytes into `out` and returns how many bytes were
    /// written.
    ///
    /// `None` when the page does not exist or does not fit.
    pub fn copy_page_into(&self, index: usize, out: &mut [u8]) -> Option<usize> {
        let page = self.page(index)?;
        if out.len() < page.bytes.len() {
            return None;
        }
        out[..page.bytes.len()].copy_from_slice(page.bytes);
        Some(page.bytes.len())
    }
}

/// An iterator over an image's pages.
#[derive(Debug, Clone)]
pub struct DspRamPages<'a> {
    image: DspRamImage<'a>,
    next: usize,
}

impl<'a> Iterator for DspRamPages<'a> {
    type Item = DspRamPage<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        let page = self.image.page(self.next)?;
        self.next += 1;
        Some(page)
    }
}

/// Builds the DSP RAM content of a mode at a panel temperature from a parsed
/// vendor container.
///
/// The container's own checks have already run: [`WaveformBlob::parse`]
/// refuses a blob whose magic, size or **CRC-32** does not match the
/// kernel's own rules (`E-115`, `E-116`).
///
/// Returns `None` when the mode has no waveform at that temperature — the
/// driver must then refuse the update rather than stage an empty aperture.
pub fn image_for(blob: &WaveformBlob, mode_id: u8, temp_c: i32) -> Option<DspRamImage<'_>> {
    let table = blob.phase_table(mode_id, temp_c)?;
    DspRamImage::new(table)
}

/// Builds the DSP RAM content of a mode at a panel temperature, staging only
/// the first `phases` phase blocks.
///
/// The factory pushes a runtime chunk count per frame; this is the way to
/// state it.
pub fn image_for_phases(
    blob: &WaveformBlob,
    mode_id: u8,
    temp_c: i32,
    phases: usize,
) -> Option<DspRamImage<'_>> {
    let table = blob.phase_table(mode_id, temp_c)?;
    DspRamImage::with_phases(table, phases)
}

/// Whether a raw container's trailing **CRC-32** matches its payload.
///
/// The factory's `epd_lut_analying` refuses a container whose stored CRC
/// does not match the vendor's CRC over the first `size` bytes, where `size`
/// is the `u32` at offset `0` (`E-115`, `E-116`). This is the same check,
/// exposed for a window that has not been parsed yet.
pub fn container_crc_matches(blob: &[u8]) -> bool {
    if blob.len() < 4 {
        return false;
    }
    let size = u32::from_le_bytes([blob[0], blob[1], blob[2], blob[3]]) as usize;
    if size > waveform::MAX_SIZE || size + 4 > blob.len() {
        return false;
    }
    let stored = u32::from_le_bytes([blob[size], blob[size + 1], blob[size + 2], blob[size + 3]]);
    stored == waveform::crc32_vendor(&blob[..size])
}

/// Writes one page into the aperture — the factory's copy, word by word.
///
/// The factory copies 1024 words from `lutBase + page * 0x1000` to
/// `base + 0x1000 … base + 0x1FFC` (`research/unknown-aspects-wave2/
/// EBC-DSP-0x1000.md` §4). This does the same with the page's bytes: the
/// offset advances by 4, the words are little-endian, and **only the page's
/// own bytes are written** — a short (tail) page leaves the rest of the
/// aperture as it was, exactly as the factory's tail path does.
///
/// The register heartbeat that follows the copy belongs to the caller: see
/// [`DspRamPage::tail`].
pub fn write_page<P: DspRamPort>(port: &mut P, page: &DspRamPage<'_>) -> Result<(), P::Error> {
    debug_assert!(page.bytes.len() <= PAGE_BYTES);
    debug_assert!(page.bytes.len().is_multiple_of(4));
    let (words, remainder) = page.bytes.as_chunks::<4>();
    debug_assert!(remainder.is_empty());
    for (index, word) in words.iter().enumerate() {
        let value = u32::from_le_bytes(*word);
        port.write_word((index as u16) * 4, value)?;
    }
    Ok(())
}

/// Writes every page of an image into the aperture, in order, and returns
/// how many pages were written.
///
/// **The aperture holds one page at a time.** Each page here replaces the
/// previous one, so this helper is the "stage the content" convenience, not
/// the factory's sequence: the factory copies a page, lets the DSP consume
/// it (with the register heartbeat in between), and copies the next one on
/// the following `ebc_frame_start` call. A caller that drives the panel
/// should write **one** page per frame and re-arm the registers in between
/// ([`DspRamPage::tail`]).
pub fn write_all_pages<P: DspRamPort>(
    port: &mut P,
    image: &DspRamImage<'_>,
) -> Result<usize, P::Error> {
    let mut written = 0usize;
    for page in image.pages() {
        write_page(port, &page)?;
        written += 1;
    }
    Ok(written)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The number of phases the test table holds.
    const TEST_PHASES: usize = 100;

    /// A phase table of [`TEST_PHASES`] blocks, each block distinguishable.
    fn table() -> [u8; TEST_PHASES * PHASE_BYTES] {
        let mut out = [0u8; TEST_PHASES * PHASE_BYTES];
        for phase in 0..TEST_PHASES {
            for byte in 0..PHASE_BYTES {
                out[phase * PHASE_BYTES + byte] = (phase as u8).wrapping_add(byte as u8);
            }
        }
        out
    }

    #[test]
    fn the_aperture_is_the_four_kib_the_factory_writes() {
        assert_eq!(DSP_RAM_BASE, 0x1011_5000);
        assert_eq!(APERTURE_OFFSET, 0x1000);
        assert_eq!(APERTURE_BYTES, 4096);
        assert_eq!(PAGE_BYTES, 4096);
        assert_eq!(PHASE_BYTES, 64);
        assert_eq!(PHASES_PER_PAGE, 64);
    }

    #[test]
    fn a_phase_table_splits_into_pages_of_sixty_four_phases() {
        let raw = table();
        let image = DspRamImage::new(&raw).unwrap();
        assert_eq!(image.phases(), 100);
        assert_eq!(image.page_count(), 2);
        assert_eq!(image.layout().pages, 2);
        // the first page is full, the second carries the remaining 36 phases
        assert_eq!(image.page(0).unwrap().bytes.len(), PAGE_BYTES);
        assert_eq!(image.page(1).unwrap().bytes.len(), 36 * PHASE_BYTES);
        assert!(image.page(0).unwrap().is_full());
        assert!(!image.page(1).unwrap().is_full());
        assert!(image.page(2).is_none());
    }

    #[test]
    fn the_pages_are_the_phase_table_verbatim() {
        let raw = table();
        let short = &raw[..70 * PHASE_BYTES];
        let image = DspRamImage::new(short).unwrap();
        let first = image.page(0).unwrap();
        assert_eq!(first.source_offset, 0);
        assert_eq!(first.bytes, &raw[..PAGE_BYTES]);
        let second = image.page(1).unwrap();
        assert_eq!(second.source_offset, PAGE_BYTES);
        assert_eq!(second.bytes, &raw[PAGE_BYTES..70 * PHASE_BYTES]);
    }

    #[test]
    fn a_table_that_is_not_a_whole_number_of_phases_is_refused() {
        let raw = table();
        assert!(DspRamImage::new(&raw[..63]).is_none());
        assert!(DspRamImage::new(&[]).is_none());
        assert!(DspRamImage::with_phases(&raw[..4 * PHASE_BYTES], 5).is_none());
    }
}
