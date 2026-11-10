//! The DSP RAM aperture: what the factory stages there, and where.
//!
//! The EBC reads the *pixels* from System RAM by DMA, but the **phase
//! table** — the waveform the panel is driven with — from its own memory,
//! the aperture at `base + 0x1000` (`0x1011_5000`). This test file checks
//! the staging this repository does for it: the split into the pages the
//! factory copies, the bytes themselves, and the write through the seam the
//! hardware uses.
//!
//! The vendor container is a **binary artefact and is not committed**; the
//! tests that need it skip, loudly, when it is absent — the same pattern as
//! `firmware/drivers/tests/panel_refresh.rs`.

use texet_platform_rk29::dspram::{
    APERTURE_BYTES, APERTURE_OFFSET, DSP_RAM_BASE, DspRamImage, DspRamPort, PAGE_BYTES,
    PHASE_BYTES, PHASES_PER_PAGE, container_crc_matches, image_for, image_for_phases,
    write_all_pages, write_page,
};
use texet_platform_rk29::waveform::{self, WaveformBlob};

/// Records every word written, in order — the host stand-in for the
/// aperture.
#[derive(Debug, Default)]
struct Recorder {
    words: Vec<(u16, u32)>,
}

impl DspRamPort for Recorder {
    type Error = core::convert::Infallible;

    fn write_word(&mut self, offset: u16, value: u32) -> Result<(), Self::Error> {
        self.words.push((offset, value));
        Ok(())
    }
}

/// This board's own container, recovered from the device's NAND on
/// 2026-11-09 (`E-209`). It is **not committed** — it is a vendor blob — so
/// the test reads it from `research/eink/artifacts/` (or the path in
/// `TEXET_WAVEFORM_BLOB`) and skips when it is absent.
fn board_blob() -> Option<Vec<u8>> {
    let path = std::env::var("TEXET_WAVEFORM_BLOB").unwrap_or_else(|_| {
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../research/eink/artifacts/waveform-tb176fl-board.rkf"
        )
        .to_string()
    });
    std::fs::read(path).ok()
}

/// A phase table of `phases` blocks, each block distinguishable.
fn table(phases: usize) -> Vec<u8> {
    let mut out = vec![0u8; phases * PHASE_BYTES];
    for phase in 0..phases {
        for byte in 0..PHASE_BYTES {
            out[phase * PHASE_BYTES + byte] = (phase as u8).wrapping_add(byte as u8);
        }
    }
    out
}

#[test]
fn the_aperture_is_the_four_kib_at_the_base_plus_1000() {
    // The EBC register block is 16 KiB; the aperture is its second 4 KiB,
    // and the factory never writes past base + 0x1FFC.
    assert_eq!(DSP_RAM_BASE, 0x1011_5000);
    assert_eq!(APERTURE_OFFSET, 0x1000);
    assert_eq!(APERTURE_BYTES, 4096);
    assert_eq!(PAGE_BYTES, 4096);
    assert_eq!(PHASE_BYTES, 64);
    assert_eq!(PHASES_PER_PAGE, 64);
}

#[test]
fn a_phase_table_splits_into_the_pages_the_factory_copies() {
    let raw = table(100);
    let image = DspRamImage::new(&raw).expect("the table is a whole number of phases");
    assert_eq!(image.phases(), 100);
    // 100 phases of 64 bytes: one full page and a 36-phase tail.
    assert_eq!(image.page_count(), 2);
    let layout = image.layout();
    assert_eq!(layout.aperture_base, DSP_RAM_BASE);
    assert_eq!(layout.aperture_offset, APERTURE_OFFSET);
    assert_eq!(layout.aperture_bytes, APERTURE_BYTES as u32);
    assert_eq!(layout.page_bytes, PAGE_BYTES as u32);
    assert_eq!(layout.phase_bytes, PHASE_BYTES as u32);
    assert_eq!(layout.phases, 100);
    assert_eq!(layout.pages, 2);

    // the pages are the table, verbatim, at the factory's offsets
    let first = image.page(0).expect("the first page");
    assert_eq!(first.index, 0);
    assert_eq!(first.source_offset, 0);
    assert_eq!(first.bytes.len(), PAGE_BYTES);
    assert_eq!(first.bytes, &raw[..PAGE_BYTES]);
    assert!(first.is_full());

    let second = image.page(1).expect("the second page");
    assert_eq!(second.index, 1);
    assert_eq!(second.source_offset, PAGE_BYTES);
    assert_eq!(second.bytes.len(), 36 * PHASE_BYTES);
    assert_eq!(second.bytes, &raw[PAGE_BYTES..]);
    assert!(!second.is_full());

    assert!(image.page(2).is_none());
}

#[test]
fn a_short_page_carries_only_its_own_bytes() {
    // The factory's tail path copies count * 64 bytes over the aperture's
    // head and leaves the rest of the aperture as it was.
    let raw = table(70);
    let image = DspRamImage::new(&raw).expect("the table is a whole number of phases");
    let tail = image.page(1).expect("the tail page");
    assert_eq!(tail.phases(), 6);
    assert_eq!(tail.bytes.len(), 6 * PHASE_BYTES);
    assert_eq!(tail.bytes, &raw[PAGE_BYTES..70 * PHASE_BYTES]);
}

#[test]
fn the_write_puts_the_words_where_the_factory_puts_them() {
    let raw = table(100);
    let image = DspRamImage::new(&raw).expect("the table is a whole number of phases");

    let mut recorder = Recorder::default();
    write_page(&mut recorder, &image.page(0).expect("the first page")).expect("the write");
    assert_eq!(recorder.words.len(), PAGE_BYTES / 4);
    // the offsets advance by four, from the aperture's first word
    assert_eq!(recorder.words[0].0, 0);
    assert_eq!(recorder.words[1].0, 4);
    assert_eq!(
        recorder.words[PAGE_BYTES / 4 - 1].0,
        (PAGE_BYTES - 4) as u16
    );
    // the words are the table's, little-endian
    assert_eq!(
        recorder.words[0].1,
        u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]])
    );
    assert_eq!(
        recorder.words[PAGE_BYTES / 4 - 1].1,
        u32::from_le_bytes([
            raw[PAGE_BYTES - 4],
            raw[PAGE_BYTES - 3],
            raw[PAGE_BYTES - 2],
            raw[PAGE_BYTES - 1]
        ])
    );
}

#[test]
fn the_tail_page_writes_only_its_own_words() {
    let raw = table(70);
    let image = DspRamImage::new(&raw).expect("the table is a whole number of phases");

    let mut recorder = Recorder::default();
    write_page(&mut recorder, &image.page(1).expect("the tail page")).expect("the write");
    // 6 phases of 64 bytes = 384 bytes = 96 words, and nothing beyond them
    assert_eq!(recorder.words.len(), 6 * PHASE_BYTES / 4);
    assert_eq!(recorder.words.last().map(|(o, _)| *o), Some(380));
}

#[test]
fn the_aperture_holds_one_page_at_a_time() {
    // The factory copies a page, lets the DSP consume it, and copies the
    // next one on the following call — every page lands at the aperture's
    // head, so the later page replaces the earlier one.
    let raw = table(100);
    let image = DspRamImage::new(&raw).expect("the table is a whole number of phases");
    let mut recorder = Recorder::default();
    let written = write_all_pages(&mut recorder, &image).expect("the writes");
    assert_eq!(written, 2);
    assert_eq!(recorder.words.len(), (PAGE_BYTES + 36 * PHASE_BYTES) / 4);
    // the second page starts again at the aperture's first word
    assert_eq!(recorder.words[PAGE_BYTES / 4].0, 0);
}

#[test]
fn a_container_with_a_broken_crc_is_refused() {
    let Some(blob) = board_blob() else {
        eprintln!("skipped: the vendor waveform artefact is not present");
        return;
    };
    assert!(
        container_crc_matches(&blob),
        "the board's own container must pass the vendor's CRC"
    );
    // one flipped byte in the payload breaks it
    let mut broken = blob.clone();
    let middle = broken.len() / 2;
    broken[middle] ^= 0x01;
    assert!(!container_crc_matches(&broken));
    // a truncated container is refused rather than read past its end
    assert!(!container_crc_matches(&blob[..16]));
}

#[test]
fn the_real_container_gives_a_dsp_ram_image() {
    let Some(blob) = board_blob() else {
        eprintln!("skipped: the vendor waveform artefact is not present");
        return;
    };
    let parsed = WaveformBlob::parse(&blob).expect("the container passes the kernel's checks");

    // mode 2 (EPD_FULL_GC16) reads the default path: 10 phases at 22 °C on
    // this board (`VENDOR_PHASE_COUNTS`).
    let expected = waveform::vendor_phase_count(2, 22).expect("the mode is known");
    let image = image_for(&parsed, 2, 22).expect("the mode has a waveform at 22 °C");
    assert_eq!(image.phases(), expected as usize);
    assert_eq!(image.page_count(), 1);
    let table = parsed.phase_table(2, 22).expect("the phase table");
    assert_eq!(image.table(), table);
    assert_eq!(image.page(0).expect("the page").bytes, table);

    // The table is the **factory's** table, not the zeros this driver used
    // to stage: the mode-2 record is decoded directly (`lsl r6, r6, #6` @
    // `0xC05A0DD8`), and the board's own record carries 18 non-zero bytes
    // (`E-273`, `research/eink/EBC-PHASE-TABLE.md`).
    assert_eq!(table.len(), 10 * PHASE_BYTES);
    assert_eq!(
        table.iter().filter(|&&b| b != 0).count(),
        18,
        "the staged phase table must be the factory's table, not zeros"
    );

    // mode 7 (EPD_PART_GC16) reads the Mode2 path: 54 phases at 22 °C —
    // still one page, but a shorter one.
    let expected = waveform::vendor_phase_count(7, 22).expect("the mode is known");
    let image = image_for(&parsed, 7, 22).expect("the mode has a waveform at 22 °C");
    assert_eq!(image.phases(), expected as usize);
    assert_eq!(image.page_count(), 1);
    assert_eq!(
        image.page(0).expect("the page").bytes.len(),
        expected as usize * PHASE_BYTES
    );

    // a mode with no waveform at all has no image: the driver must refuse
    // the update rather than stage an empty aperture.
    assert!(image_for(&parsed, 10, 22).is_none());
}

#[test]
fn a_waveform_longer_than_one_page_needs_two_copies() {
    let Some(blob) = board_blob() else {
        eprintln!("skipped: the vendor waveform artefact is not present");
        return;
    };
    let parsed = WaveformBlob::parse(&blob).expect("the container passes the kernel's checks");

    // mode 7 (EPD_PART_GC16) at 3 °C reads the Mode2 path's coldest band:
    // 119 phases of 64 bytes = 7616 bytes, so a full page and a tail.
    let expected = waveform::vendor_phase_count(7, 3).expect("the mode is known");
    assert!(expected as usize * PHASE_BYTES > PAGE_BYTES);
    let image = image_for(&parsed, 7, 3).expect("the mode has a waveform at 3 °C");
    assert_eq!(image.phases(), expected as usize);
    assert_eq!(image.page_count(), 2);

    let table = parsed.phase_table(7, 3).expect("the phase table");
    let first = image.page(0).expect("the full page");
    assert_eq!(first.bytes, &table[..PAGE_BYTES]);
    assert!(first.is_full());
    let second = image.page(1).expect("the tail page");
    assert_eq!(second.bytes, &table[PAGE_BYTES..]);
    assert_eq!(second.phases(), expected as usize - PHASES_PER_PAGE);
    assert!(!second.is_full());
}

#[test]
fn only_the_phases_the_frame_drives_are_staged() {
    let Some(blob) = board_blob() else {
        eprintln!("skipped: the vendor waveform artefact is not present");
        return;
    };
    let parsed = WaveformBlob::parse(&blob).expect("the container passes the kernel's checks");
    let full = image_for(&parsed, 7, 22).expect("the mode has a waveform at 22 °C");
    let short = image_for_phases(&parsed, 7, 22, 8).expect("eight phases of a known waveform");
    assert_eq!(short.phases(), 8);
    assert_eq!(short.page_count(), 1);
    assert_eq!(
        short.page(0).expect("the page").bytes.len(),
        8 * PHASE_BYTES
    );
    // and the staged bytes are the first eight phases of the same table
    assert_eq!(short.table(), &full.table()[..8 * PHASE_BYTES]);
}
