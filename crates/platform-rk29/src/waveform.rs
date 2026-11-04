//! Waveform-container parser (structure only).
//!
//! The container lives in the 1 MiB window at
//! [`crate::regs::WAVEFORM_WINDOW_BASE`], populated by the bootloader. The
//! format below is the recovered structure — see
//! `research/eink/EPD-ABI-AND-MODES.md` §7 for the per-claim evidence.
//!
//! What this parser can and cannot do:
//!
//! * ✅ validate the `rkf:v` magic (bytes 8–12, `epd_lut_from_spi_init`);
//! * ✅ enumerate the per-mode temperature-boundary tables (0-terminated
//!   byte lists at `0x91 + 0x40·k`) and the u32 offset tables that sit
//!   `0x1D` bytes below each of them (`epd_lut_data_get`);
//! * ✅ walk the waveform records (`{u32 size; u8 data[size]}`);
//! * ❌ decompress records — the vendor `zip_decode` algorithm is an open
//!   item (`research/eink/EPD-ABI-AND-MODES.md` §9). A record's decoded
//!   form (phases × 16 grey levels × u32) is known; its bytes are not.
//!
//! No field here is guessed: an offset that the disassembly did not show is
//! not in this module.

/// The magic bytes at header offsets 8..12 — `'r' 'k' 'f' ':' 'v'`.
pub const MAGIC: [u8; 5] = *b"rkf:v";

/// Where the magic sits in the header (the first 8 bytes are not consumed
/// by the recovered check sequence).
pub const MAGIC_OFFSET: usize = 8;

/// Temperature-table bases per mode path, verbatim from the
/// `epd_lut_data_get` disassembly. Modes 5/6 share the tables of 2/4, and
/// modes outside 1–6 use the default path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModePath {
    Mode1,
    Mode2,
    Mode3,
    Mode4,
    Default,
}

impl ModePath {
    /// The temperature-boundary table base for this path.
    pub const fn temp_base(self) -> usize {
        match self {
            ModePath::Mode1 => 0x91,
            ModePath::Mode2 => 0xD1,
            ModePath::Mode3 => 0x151,
            ModePath::Mode4 => 0x191,
            ModePath::Default => 0x111,
        }
    }

    /// The u32 offset-table base for this path (always `temp_base − 0x1D`
    /// in the recovered driver).
    pub const fn offset_base(self) -> usize {
        self.temp_base() - 0x1D
    }

    /// The path the driver takes for a refresh-mode id (0–12).
    pub const fn for_mode_id(id: u8) -> Self {
        match id {
            1 => ModePath::Mode1,
            2 => ModePath::Mode2,
            3 => ModePath::Mode3,
            4 => ModePath::Mode4,
            5 => ModePath::Mode2,
            6 => ModePath::Mode4,
            _ => ModePath::Default,
        }
    }
}

/// A parsed header: magic plus the three version bytes the checksum runs
/// over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WaveformHeader {
    /// Version byte A (header offset 13, weighted ×100 in the checksum).
    pub version_a: u8,
    /// Version byte B (header offset 15, weighted ×10 in the checksum).
    pub version_b: u8,
    /// Version byte C (header offset 17, weighted ×1 in the checksum).
    pub version_c: u8,
}

impl WaveformHeader {
    /// Parses the header from the start of a waveform blob.
    ///
    /// Returns `None` if the blob is too short or the `rkf:v` magic is
    /// missing.
    ///
    /// The checksum is *not* enforced here. The rule is
    /// `100·A + 10·B + (C − 0x14D0) == 0x65` (i.e. `100·A + 10·B + C == 5429`).
    /// The constant `0x14D0` was **re-derived from the raw instruction
    /// encodings** (`tools/kernel-recover/derive_lut_checksum.py`): the two
    /// `sub r3, r3, #imm` instructions in `epd_lut_from_spi_init` contribute
    /// `0x14C0` (`0x53 ROR 26`) and `0x10`.
    ///
    /// The rule was then **confirmed by disassembly** (2026-11-04,
    /// `tools/kernel-recover/verify_lut_paths.py`): the SPI path compares the
    /// header bytes 8..12 against `r`,`k`,`f`,`:`,`v` one by one, loads the
    /// checksum byte from offset `0x11` and the two version digits from
    /// `0x0D`/`0x0F`, and evaluates `100·A + 10·B + (C − 0x14D0) == 0x65`.
    ///
    /// **Provenance caveat that matters for this board.** That check lives in
    /// the *SPI-flash* initialiser only. This reader stores its flash in NAND,
    /// so the driver takes `epd_lut_from_nand_init`, which contains **no**
    /// checksum constant and never validates the decimal checksum — the shared
    /// `epd_lut_analying` only checks the `Einks`/`OED` magic at `+0x1C`, the
    /// LUT size (`<= 0x40000`) and inverts the 16-bit words. A checksum
    /// mismatch on a NAND-stored waveform is therefore **not** by itself proof
    /// of corruption, and this parser keeps the checksum informational rather
    /// than rejecting on it.
    ///
    /// What is still open is which *bytes* carry `A`, `B` and `C`: the rule
    /// has multiple byte solutions, and the loader's copy step is what maps
    /// the stack slots onto the file offsets. The waveform blob is not in the
    /// factory update image, so pinning that mapping needs the device
    /// (`research/eink/EPD-ABI-AND-MODES.md` §7.1a, §9).
    pub fn parse(blob: &[u8]) -> Option<Self> {
        if blob.len() < 0x12 {
            return None;
        }
        if blob[MAGIC_OFFSET..MAGIC_OFFSET + 5] != MAGIC {
            return None;
        }
        Some(WaveformHeader {
            version_a: blob[13],
            version_b: blob[15],
            version_c: blob[17],
        })
    }

    /// The recovered checksum rule, exposed for cross-checking a real blob
    /// once one is available. See the `parse` caveat.
    pub const fn checksum_matches(&self) -> bool {
        100 * self.version_a as u32 + 10 * self.version_b as u32 + self.version_c as u32 == 5429
    }
}

/// A mode's view of the blob: the temperature bands and where each band's
/// waveform record starts.
#[derive(Debug, Clone, Copy)]
pub struct ModeView<'a> {
    blob: &'a [u8],
    path: ModePath,
}

/// One waveform record: a compressed blob whose decoded form is
/// `size × 16 × u32` (phases × grey levels × per-level command word).
/// The record bytes are **not** decoded here (vendor `zip` compression,
/// open item).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecordRef {
    /// Offset of the record's `u32` size field within the blob.
    pub offset: usize,
    /// The record's declared compressed size in bytes (the low byte of the
    /// size word; the driver reads it with `ldrb`, so < 256).
    pub size: u8,
}

impl<'a> ModeView<'a> {
    /// Builds the view for a refresh-mode id (0–12).
    pub fn for_mode_id(blob: &'a [u8], id: u8) -> Self {
        ModeView {
            blob,
            path: ModePath::for_mode_id(id),
        }
    }

    /// The temperature boundary table: a 0-terminated byte list, at most 50
    /// entries (`epd_lut_data_get` clamps temperature to 0..=49).
    ///
    /// Returns `None` if the table is missing its terminator within the
    /// verified span.
    pub fn temp_bands(&self) -> Option<&'a [u8]> {
        let base = self.path.temp_base();
        let span = self.blob.get(base..base + 50)?;
        let end = span.iter().position(|&b| b == 0)?;
        Some(&span[..end])
    }

    /// The record reference for a temperature (clamped to the table, as the
    /// driver clamps 0..=49). `None` if the tables or the record are not
    /// addressable.
    pub fn record_for_temp(&self, temp: i32) -> Option<RecordRef> {
        let bands = self.temp_bands()?;
        // Index = number of boundary bytes <= temp (the driver's scan loop
        // walks the boundary table while `temp >= table[i]`).
        let mut idx = 0usize;
        for (i, &b) in bands.iter().enumerate() {
            if (temp >= 0) && b as i32 <= temp {
                idx = i + 1;
            } else {
                idx = i;
                break;
            }
        }
        let ob = self.path.offset_base();
        let off_words = self.blob.get(ob..ob + (idx + 1) * 4)?;
        let record_off = u32::from_le_bytes([
            off_words[idx * 4],
            off_words[idx * 4 + 1],
            off_words[idx * 4 + 2],
            off_words[idx * 4 + 3],
        ]) as usize;
        let size_byte = *self.blob.get(record_off)?;
        Some(RecordRef {
            offset: record_off,
            size: size_byte,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec;
    use std::vec::Vec;

    /// Builds a minimal blob with the recovered layout: header, one mode
    /// path (mode 1: offsets at 0x74, temp table at 0x91), and one record.
    fn sample_blob() -> Vec<u8> {
        let mut blob = vec![0u8; 0x200];
        blob[MAGIC_OFFSET..MAGIC_OFFSET + 5].copy_from_slice(&MAGIC);
        // version bytes such that the checksum rule holds: 53*100 + 12*10 + 9
        blob[13] = 53;
        blob[15] = 12;
        blob[17] = 9;
        // mode-1 offset table at 0x74: single entry pointing at 0x100
        blob[0x74..0x78].copy_from_slice(&0x100u32.to_le_bytes());
        // mode-1 temp table at 0x91: boundaries [20, 40], 0-terminated
        blob[0x91] = 20;
        blob[0x92] = 40;
        blob[0x93] = 0;
        // record at 0x100: size byte 0x40, then compressed bytes
        blob[0x100] = 0x40;
        blob
    }

    #[test]
    fn header_magic_and_checksum_rule() {
        let blob = sample_blob();
        let header = WaveformHeader::parse(&blob).unwrap();
        assert!(header.checksum_matches());
        // non-matching version bytes
        let mut bad = blob.clone();
        bad[13] = 0;
        assert!(!WaveformHeader::parse(&bad).unwrap().checksum_matches());
        // missing magic
        let mut nomagic = blob;
        nomagic[MAGIC_OFFSET] = b'x';
        assert!(WaveformHeader::parse(&nomagic).is_none());
    }

    #[test]
    fn temp_bands_parse_until_terminator() {
        let blob = sample_blob();
        let view = ModeView::for_mode_id(&blob, 1);
        assert_eq!(view.temp_bands(), Some(&[20u8, 40][..]));
    }

    #[test]
    fn record_selection_follows_the_boundary_scan() {
        let blob = sample_blob();
        let view = ModeView::for_mode_id(&blob, 1);
        // temp 5 → below the first boundary → index 0 → offset 0x100
        let cold = view.record_for_temp(5).unwrap();
        assert_eq!(cold.offset, 0x100);
        assert_eq!(cold.size, 0x40);
        // temp 30 → above boundary[0] → index 1 → second offset word (0 here)
        let warm = view.record_for_temp(30).unwrap();
        assert_eq!(warm.offset, 0);
        // mode 3 uses its own path (0x134/0x151) — untouched in this blob
        let m3 = ModeView::for_mode_id(&blob, 3);
        assert_eq!(m3.temp_bands(), Some(&[][..]));
    }

    #[test]
    fn mode_paths_map_like_the_driver() {
        assert_eq!(ModePath::for_mode_id(1), ModePath::Mode1);
        assert_eq!(ModePath::for_mode_id(5), ModePath::Mode2);
        assert_eq!(ModePath::for_mode_id(6), ModePath::Mode4);
        assert_eq!(ModePath::for_mode_id(9), ModePath::Default);
        assert_eq!(ModePath::Mode1.offset_base(), 0x74);
        assert_eq!(ModePath::Mode2.offset_base(), 0xB4);
        assert_eq!(ModePath::Default.temp_base(), 0x111);
    }
}
