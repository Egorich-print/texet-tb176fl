use super::*;
use std::eprintln;
use std::vec;
use std::vec::Vec;

include!("../waveform_vectors.rs");

/// Builds a minimal blob with the recovered layout: header, one mode
/// path (mode 1: offsets at 0x74, temp table at 0x91), and one record.
fn sample_blob() -> Vec<u8> {
    let mut blob = vec![0u8; 0x200];
    blob[MAGIC_OFFSET..MAGIC_OFFSET + 5].copy_from_slice(&MAGIC);
    // version bytes such that the checksum rule holds: 53*100 + 12*10 + 9
    blob[13] = 53;
    blob[15] = 12;
    blob[17] = 9;
    // mode-1 offset table: the driver's word base is 0x74, so the u32
    // entries live at byte 0x1D0 — one entry pointing at 0x100
    blob[0x1D0..0x1D4].copy_from_slice(&0x100u32.to_le_bytes());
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
    // mode 5 is the one the driver sends to the Mode1 table (0x91)
    let view = ModeView::for_mode_id(&blob, 5);
    assert_eq!(view.temp_bands(), Some(&[20u8, 40][..]));
}

#[test]
fn record_selection_follows_the_boundary_scan() {
    let blob = sample_blob();
    // mode 5 is the one the driver sends to the Mode1 table (0x91)
    let view = ModeView::for_mode_id(&blob, 5);
    // temp 5 → below the first boundary → index 0 → offset 0x100
    let cold = view.record_for_temp(5).unwrap();
    assert_eq!(cold.offset, 0x100);
    assert_eq!(cold.size, 0x40);
    // temp 30 → above boundary[0] → index 1 → second offset word (0 here)
    let warm = view.record_for_temp(30).unwrap();
    assert_eq!(warm.offset, 0);
    // another mode uses a different path (Mode3, band table 0x151) —
    // untouched in this blob
    let m10 = ModeView::for_mode_id(&blob, 10);
    assert_eq!(m10.temp_bands(), Some(&[][..]));
}

#[test]
fn mode_paths_map_like_the_driver() {
    assert_eq!(ModePath::for_mode_id(5), ModePath::Mode1);
    assert_eq!(ModePath::for_mode_id(1), ModePath::Mode2);
    assert_eq!(ModePath::for_mode_id(10), ModePath::Mode3);
    assert_eq!(ModePath::for_mode_id(6), ModePath::Mode4);
    assert_eq!(ModePath::for_mode_id(9), ModePath::Mode2);
    assert_eq!(ModePath::for_mode_id(12), ModePath::Default);
    assert_eq!(ModePath::Mode1.offset_base(), 0x74);
    assert_eq!(ModePath::Mode2.offset_base(), 0xB4);
    assert_eq!(ModePath::Default.temp_base(), 0x111);
}

/// The factory dispatches each mode to one of **six** slots — and only
/// mode 5 uses the RST form. The map is the dispatch table at file
/// `0x19A1E4` (`ebc_register_update` @ `0xC05A2130`), read instruction by
/// instruction (`E-273`).
#[test]
fn the_slot_map_matches_the_factory() {
    assert_eq!(LutSlot::for_mode_id(0), LutSlot::Slot5);
    assert_eq!(LutSlot::for_mode_id(1), LutSlot::Slot2);
    assert_eq!(LutSlot::for_mode_id(2), LutSlot::Slot6);
    assert_eq!(LutSlot::for_mode_id(3), LutSlot::Slot2);
    assert_eq!(LutSlot::for_mode_id(4), LutSlot::Slot2);
    assert_eq!(LutSlot::for_mode_id(5), LutSlot::Slot1);
    assert_eq!(LutSlot::for_mode_id(6), LutSlot::Slot4);
    assert_eq!(LutSlot::for_mode_id(7), LutSlot::Slot2);
    assert_eq!(LutSlot::for_mode_id(8), LutSlot::Slot2);
    assert_eq!(LutSlot::for_mode_id(9), LutSlot::Slot2);
    assert_eq!(LutSlot::for_mode_id(10), LutSlot::Slot3);
    assert_eq!(LutSlot::for_mode_id(11), LutSlot::Slot2);
    assert_eq!(LutSlot::for_mode_id(12), LutSlot::Slot6);
}

/// The slot and the mode path are two readings of the same dispatch, and
/// they must agree on **which** temperature table the record comes from —
/// otherwise the record and its format would come from different places.
#[test]
fn the_slot_and_the_mode_path_agree() {
    for id in 0..=12u8 {
        assert_eq!(
            LutSlot::for_mode_id(id).temp_base(),
            ModePath::for_mode_id(id).temp_base(),
            "mode {id}"
        );
    }
}

/// The decode lengths the factory's own instructions prescribe.
#[test]
fn the_decode_lengths_match_the_factory() {
    // slot 1: (phases + 3) / 4 — `add r7, r6, #3` + `asr r7, r7, #2`
    assert_eq!(LutSlot::Slot1.decode_len(10), 3);
    assert_eq!(LutSlot::Slot1.decode_len(157), 40);
    // slot 4: phases * 8 — `lsl r7, r6, #3`
    assert_eq!(LutSlot::Slot4.decode_len(10), 80);
    // the direct slots: phases * 64 — `lsl r6, r6, #6`
    assert_eq!(LutSlot::Slot2.decode_len(10), 640);
    assert_eq!(LutSlot::Slot3.decode_len(10), 640);
    assert_eq!(LutSlot::Slot5.decode_len(10), 640);
    assert_eq!(LutSlot::Slot6.decode_len(10), 640);
}

/// **The regression this change exists for.** The board's own record for
/// mode 2 at 22 °C — the default path, slot 6 — decodes into the
/// factory's 640-byte table, byte for byte.
///
/// The fixture is vendor-derived and pinned in `waveform_vectors.rs`; the
/// container itself is not committed.
#[test]
fn the_board_record_decodes_into_the_factorys_table() {
    let tree = crate::lutcodec::build_tree(&BOARD_MODE2_WEIGHTS);
    let mut out = Vec::new();
    crate::lutcodec::decode(
        &BOARD_MODE2_STREAM,
        &tree,
        LutSlot::Slot6.decode_len(10),
        &mut out,
    )
    .expect("the record decodes with the recovered codec");
    assert_eq!(out.len(), 640);
    assert_eq!(out.as_slice(), &BOARD_MODE2_TABLE[..]);
    // and it is not the zeros: 18 bytes carry a code
    assert_eq!(out.iter().filter(|&&b| b != 0).count(), 18);
}

/// Counts what a table drives: how many **distinct** of the sixteen grey
/// levels carry a code, and how the codes split between the two values
/// across the whole table.
fn shape_of(table: &[u8]) -> (usize, u16, u16) {
    let mut driven = [false; 16];
    let mut one = 0u16;
    let mut two = 0u16;
    for block in table.chunks(64) {
        for grey in 0..16usize {
            let word = u32::from_le_bytes([
                block[grey * 4],
                block[grey * 4 + 1],
                block[grey * 4 + 2],
                block[grey * 4 + 3],
            ]);
            if word == 0 {
                continue;
            }
            driven[grey] = true;
            for lane in 0..16 {
                match (word >> (2 * lane)) & 3 {
                    1 => one += 1,
                    2 => two += 1,
                    _ => {}
                }
            }
        }
    }
    (driven.iter().filter(|d| **d).count(), one, two)
}

/// The **balance** of a decoded table: for each target grey, the mask of
/// current tones whose drive cancels out (`E-282`).
///
/// The balance is the difference of the counts of the two polarities
/// across the whole waveform, and a pair balances when that difference
/// is zero.
fn balance_of(table: &[u8]) -> [u16; 16] {
    let mut still = [0u16; 16];
    for grey in 0..16usize {
        for lane in 0..16 {
            let mut one = 0i32;
            let mut two = 0i32;
            for block in table.chunks(64) {
                let word = u32::from_le_bytes([
                    block[grey * 4],
                    block[grey * 4 + 1],
                    block[grey * 4 + 2],
                    block[grey * 4 + 3],
                ]);
                match (word >> (2 * lane)) & 3 {
                    1 => one += 1,
                    2 => two += 1,
                    _ => {}
                }
            }
            if one == two {
                still[grey] |= 1 << lane;
            }
        }
    }
    still
}

/// The **signed** balance of a table — the drive length per pair, with
/// the sign of the direction the drive pushes.
///
/// The same counting as [`balance_of`], but the difference instead of the
/// equality: a positive balance pushes towards the lighter end of the
/// scale, a negative one towards the darker one.
fn signed_balance_of(table: &[u8]) -> [[i8; 16]; 16] {
    let mut out = [[0i8; 16]; 16];
    for (grey, row) in out.iter_mut().enumerate() {
        for (lane, cell) in row.iter_mut().enumerate() {
            let mut one = 0i32;
            let mut two = 0i32;
            for block in table.chunks(64) {
                let word = u32::from_le_bytes([
                    block[grey * 4],
                    block[grey * 4 + 1],
                    block[grey * 4 + 2],
                    block[grey * 4 + 3],
                ]);
                match (word >> (2 * lane)) & 3 {
                    1 => one += 1,
                    2 => two += 1,
                    _ => {}
                }
            }
            *cell = (one - two) as i8;
        }
    }
    out
}

/// **The board's own table for the default row is a two-level waveform.**
///
/// It is pinned in this file (`BOARD_MODE2_TABLE`), so the fact does not
/// need the vendor blob: of the sixteen grey levels, only **black and
/// white** carry a drive code (`E-280`).
///
/// This is the table `EPD_FULL_GC16` (mode 2) and `EPD_A2` (mode 12)
/// read — the fast monochrome waveform. It is **not** a greyscale
/// waveform, and it is not the one a full refresh may use.
#[test]
fn the_default_row_drives_two_levels_only() {
    let (levels, one, two) = shape_of(&BOARD_MODE2_TABLE);
    assert_eq!(levels, 2, "only black and white carry a code");
    assert_eq!((one, two), (9, 9), "nine phases drive each way");
}

/// **The consequence: a black pixel gets no drive code out of that
/// table.** The two-level table holds the black code in a single lane,
/// and under the driver's own lane array (the lane word the factory
/// derives — `E-143`) a black pixel is not in that lane — so the panel
/// is never told to darken it.
///
/// This is the reason the full refresh may not read the default row
/// (`E-280`): it is not a "cleaning greyscale update", it is a waveform
/// that does not darken.
#[test]
fn the_two_level_table_gives_a_black_pixel_no_drive_code() {
    let phases = 10usize;
    // one source word, four black pixels
    let source = [0u16; 1];
    // the lane array the driver builds today: all zeros
    let lanes = [0u16; 1];
    let mut codes = vec![0u8; source.len() * phases];
    assert!(apply_phase_table(
        &source,
        &lanes,
        &BOARD_MODE2_TABLE,
        phases,
        &mut codes
    ));
    for (phase, code) in codes.iter().enumerate() {
        assert_eq!(
            *code, 0,
            "phase {phase}: a black pixel must be driven, but the two-level table \
             gives it no code"
        );
    }
}

/// The board's own tables have the shape we pinned (`E-280`).
///
/// The vendor container is third-party and not committed, so this test
/// **skips** when the artefact is absent — and the facts themselves are
/// pinned in [`BOARD_TABLE_SHAPES`].
#[test]
fn the_board_tables_have_the_shape_we_pinned() {
    let Some(blob) = board_blob() else {
        eprintln!("skipped: the vendor waveform artefact is not present");
        return;
    };
    let parsed = WaveformBlob::parse(&blob).expect("the board's container parses");
    for (mode, shape) in BOARD_TABLE_SHAPES {
        let Some(table) = parsed.phase_table(mode, 22) else {
            assert_eq!(shape.phases_at_22c, 0, "mode {mode}: no table");
            continue;
        };
        assert_eq!(
            table.len() / 64,
            usize::from(shape.phases_at_22c),
            "mode {mode}: phases"
        );
        let (levels, one, two) = shape_of(table);
        assert_eq!(
            levels,
            usize::from(shape.levels_driven),
            "mode {mode}: levels"
        );
        assert_eq!(one, shape.code_one, "mode {mode}: code 1");
        assert_eq!(two, shape.code_two, "mode {mode}: code 2");
    }
}

/// The **balance** of every mode's table — the pairs the waveform drives
/// to a standstill (`E-282`).
///
/// This is the fact the simulator's movement criterion rests on, so it is
/// re-measured from the board's own container whenever the artefact is
/// present.
#[test]
fn the_board_tables_balance_the_pairs_we_pinned() {
    let Some(blob) = board_blob() else {
        eprintln!("skipped: the vendor waveform artefact is not present");
        return;
    };
    let parsed = WaveformBlob::parse(&blob).expect("the board's container parses");
    for (mode, still) in BOARD_STILL_PAIRS {
        let Some(table) = parsed.phase_table(mode, 22) else {
            assert_eq!(still, [0xFFFF; 16], "mode {mode}: no table");
            continue;
        };
        assert_eq!(still, balance_of(table), "mode {mode}: balance");
    }
}

/// The **balance** the project pins must be the container's own.
///
/// The masks say which pairs a refresh does not move; the balance says
/// how long the drive is for every pair. Both are read out of the same
/// bytes, so a drift in either shows up here.
#[test]
fn the_balance_we_pinned_is_the_containers_own() {
    let Some(blob) = board_blob() else {
        eprintln!("skipped: the vendor waveform artefact is not present");
        return;
    };
    let parsed = WaveformBlob::parse(&blob).expect("the board's container parses");
    for (mode, pinned) in BOARD_BALANCE {
        let Some(table) = parsed.phase_table(mode, 22) else {
            panic!("mode {mode}: the container has no table at 22 C");
        };
        assert_eq!(
            pinned,
            signed_balance_of(table),
            "mode {mode}: the balance we pinned is not the container's"
        );
    }
}

/// The pinned balance must agree with the pinned masks — and with itself.
///
/// Three properties, all of them the container's own:
///
/// * the **zero** cells are exactly the pairs the mask calls "still" —
///   the two statements are the same fact, one as a number and one as a
///   bit, and they must not drift apart;
/// * the **sign** of every pair the waveform *does* move follows
///   `target − carried`: a drive pushes the pixel towards the tone it is
///   asked for. The pairs it does not move balance out — that is the
///   diagonal, plus the greys this waveform cannot tell apart;
/// * the matrix is **antisymmetric**: the drive for (a → b) is the mirror
///   of the drive for (b → a).
#[test]
fn the_pinned_balance_agrees_with_the_pinned_masks() {
    for (mode, matrix) in BOARD_BALANCE {
        let still = board_still_pairs(mode).expect("the mode has a mask");
        for (target, row) in matrix.iter().enumerate() {
            for (carried, cell) in row.iter().enumerate() {
                let value = i32::from(*cell);
                assert_eq!(
                    value == 0,
                    still[target] & (1 << carried) != 0,
                    "mode {mode}: target {target}, carried {carried} — the \
                     balance and the mask disagree about whether the \
                     waveform moves the pixel"
                );
                if value != 0 {
                    assert_eq!(
                        value.signum(),
                        (target as i32 - carried as i32).signum(),
                        "mode {mode}: target {target}, carried {carried} — \
                         the sign does not follow the target"
                    );
                }
                assert_eq!(
                    value,
                    -i32::from(matrix[carried][target]),
                    "mode {mode}: target {target}, carried {carried} — the \
                     matrix is not antisymmetric"
                );
            }
        }
    }
}

/// The fast monochrome pass drives **two** pairs and no others.
///
/// Its waveform is the two-level one (`E-280`): black out of white and
/// white out of black, with nine of the ten phases pushing one way. The
/// balance says the same thing as a number — every other pair is zero,
/// and the two that are driven are driven by nine pulses.
#[test]
fn the_fast_pass_drives_two_pairs_and_nine_pulses_each() {
    let matrix = board_balance(12).expect("the fast pass has a table");
    let mut driven = Vec::new();
    for (target, row) in matrix.iter().enumerate() {
        for (carried, cell) in row.iter().enumerate() {
            if *cell != 0 {
                driven.push((target, carried, *cell));
            }
        }
    }
    assert_eq!(driven, vec![(0, 15, -9), (15, 0, 9)]);
}

/// The simulator's movement criterion must agree with **the bytes the
/// driver would actually send**.
///
/// `waveform_moves()` says a pair is moved when the table's imbalance is
/// not zero; the driver sends the codes `apply_phase_table` computes for
/// that pair. If the two disagreed, the model would move pixels the
/// board does not — and leave alone the ones it does.
#[test]
fn the_movement_criterion_agrees_with_the_codes_the_driver_sends() {
    let Some(blob) = board_blob() else {
        eprintln!("skipped: the vendor waveform artefact is not present");
        return;
    };
    let parsed = WaveformBlob::parse(&blob).expect("the board's container parses");
    for mode in [3u8, 7, 12] {
        let Some(table) = parsed.phase_table(mode, 22) else {
            continue;
        };
        let phases = table.len() / 64;
        for grey in 0..16u8 {
            for lane in 0..16u8 {
                // One pixel: its grey in the low nibble of the source
                // word, the carried tone in the low nibble of the lane
                // word — the positions `apply_phase_lut` reads.
                let source = [grey as u16];
                let lanes = [lane as u16];
                let mut out = vec![0u8; phases];
                assert!(
                    apply_phase_table(&source, &lanes, table, phases, &mut out),
                    "mode {mode}: the table does not apply"
                );
                let mut one = 0i32;
                let mut two = 0i32;
                for code in out.iter().map(|byte| byte & 3) {
                    match code {
                        1 => one += 1,
                        2 => two += 1,
                        _ => {}
                    }
                }
                assert_eq!(
                    one != two,
                    waveform_moves(mode, grey, lane),
                    "mode {mode} grey {grey} lane {lane}: {one} of one polarity against {two} of the other"
                );
            }
        }
    }
}

/// The greys of the GC16 row collapse into eleven distinguishable states,
/// and a pixel at its target is never moved (`E-282`).
#[test]
fn the_gc16_row_leaves_a_pixel_at_its_target_alone() {
    let (full, partial, fast) = compositor_still_pairs();
    for still in [full, partial] {
        for (grey, mask) in still.iter().enumerate() {
            assert_ne!(
                mask & (1 << grey),
                0,
                "grey {grey}: the pixel at its target must stay"
            );
        }
    }
    // And the two-level row moves exactly two pairs: black from white and
    // white from black.
    assert_eq!(fast[0], 0x7FFF, "black is moved only from white");
    assert_eq!(fast[15], 0xFFFE, "white is moved only from black");
    for (grey, mask) in fast.iter().enumerate().take(15).skip(1) {
        assert_eq!(*mask, 0xFFFF, "grey {grey} is never moved");
    }
}

/// The compositor's full and partial refreshes read the **same**
/// sixteen-level family; the fast monochrome pass reads the two-level
/// one (`E-280`).
#[test]
fn the_compositor_modes_read_the_families_they_should() {
    let (full, partial, fast) = compositor_table_shapes();
    assert_eq!(
        full.levels_driven, 16,
        "the full refresh drives all sixteen levels"
    );
    assert_eq!(
        partial.levels_driven, 16,
        "the partial refresh drives all sixteen levels"
    );
    assert_eq!(
        fast.levels_driven, 2,
        "the fast monochrome pass is the two-level waveform"
    );
    assert_eq!(
        full.phases_at_22c, partial.phases_at_22c,
        "the full and the partial refresh read the same row"
    );
}

/// The rule this driver used — slot 1's, applied to every mode — would
/// have staged **zeros** for this very record. The slot model is what
/// stops that from happening again.
#[test]
fn the_old_rule_would_have_staged_zeros() {
    let tree = crate::lutcodec::build_tree(&BOARD_MODE2_WEIGHTS);
    let mut out = Vec::new();
    crate::lutcodec::decode(
        &BOARD_MODE2_STREAM,
        &tree,
        LutSlot::Slot1.decode_len(10),
        &mut out,
    )
    .expect("the record decodes with the recovered codec");
    assert_eq!(out.len(), 3);
    let table = expand_rst(&out, 10).expect("the RST expansion");
    assert_eq!(table.len(), 640);
    assert!(
        table.iter().all(|&b| b == 0),
        "the old rule staged an all-zero table"
    );
    assert_ne!(table.as_slice(), &BOARD_MODE2_TABLE[..]);
}

/// The **fingerprint** the board's console reports after staging the
/// table must tell the factory's table from the zeros — otherwise the
/// log cannot say whether the fix is on the board, and 640 zero bytes and
/// 640 real bytes look the same from the outside.
#[test]
fn the_fingerprint_tells_the_real_table_from_the_zeros() {
    let real = fingerprint(&BOARD_MODE2_TABLE);
    assert_eq!(real.bytes, 640);
    assert_eq!(real.nonzero, 18, "the factory's table carries 18 codes");
    // The number the board's console prints — pinned, so the expected log
    // in `docs/flashing/RECOVERY-PLAN.md` is a number the code carries.
    assert_eq!(real.crc, 0x8a32_88db, "the vendor CRC-32 of the table");

    // the old rule's table, decoded the same way
    let tree = crate::lutcodec::build_tree(&BOARD_MODE2_WEIGHTS);
    let mut out = Vec::new();
    crate::lutcodec::decode(
        &BOARD_MODE2_STREAM,
        &tree,
        LutSlot::Slot1.decode_len(10),
        &mut out,
    )
    .expect("the record decodes with the recovered codec");
    let zeros = expand_rst(&out, 10).expect("the RST expansion");
    let old = fingerprint(&zeros);
    assert_eq!(old.bytes, 640, "the same length — that is the whole trap");
    assert_eq!(old.nonzero, 0, "the old rule staged zeros");
    // The vendor's CRC starts at zero and is not inverted, so a table of
    // zeros hashes to zero: `crc=0x00000000` in the log means "there was
    // no table there".
    assert_eq!(old.crc, 0);
    assert_ne!(old.crc, real.crc, "and the CRC tells them apart");
    assert_ne!(
        old, real,
        "the log must be able to tell the two tables apart"
    );
}

/// The gray-2 form (slot 4, mode 6) is a port of
/// `gray2_data_change` @ `0xC05A0768`: two u32 words per phase in,
/// sixteen u32 words out.
#[test]
fn the_gray2_expansion_follows_the_factory() {
    // one phase, two words: 0x0000_0003 and 0x0000_0000
    let intermediate = [3u8, 0, 0, 0, 0, 0, 0, 0];
    let table = expand_gray2(&intermediate, 1).expect("the expansion");
    assert_eq!(table.len(), 64);
    // lane 0 takes the low pair of the first word and the high pair of
    // the second; lane 1 takes the next pair of the first word
    assert_eq!(
        u32::from_le_bytes([table[0], table[1], table[2], table[3]]),
        3
    );
    assert_eq!(
        u32::from_le_bytes([table[4], table[5], table[6], table[7]]),
        0
    );
    // the second word's field lands in the top pair of lane 0
    let mut high = [0u8; 8];
    high[4] = 2;
    let table = expand_gray2(&high, 1).expect("the expansion");
    assert_eq!(
        u32::from_le_bytes([table[0], table[1], table[2], table[3]]),
        2 << 30
    );
    // a record that is too short is refused rather than read past
    assert!(expand_gray2(&[0u8; 4], 1).is_none());
}

/// Slot 5's second stage: the factory's merge (`0xC05A0CF8`–`0xC05A0D44`).
///
/// The word's **bottom pair** (bits 0-1) and its **top pair** (bits 30-31)
/// are replaced; bits 2-29 survive.
#[test]
fn the_merge_replaces_the_two_pairs_of_every_word() {
    // a table of 64 bytes whose words have both pairs set
    let mut table = vec![0xFFu8; 64];
    // one phase of the second record: w0 = 3 (pair 0), w1 = 2 (pair 0)
    let intermediate = [3u8, 0, 0, 0, 2, 0, 0, 0];
    assert!(merge_gray2(&mut table, &intermediate, 1));
    let word = |lane: usize| {
        u32::from_le_bytes([
            table[lane * 4],
            table[lane * 4 + 1],
            table[lane * 4 + 2],
            table[lane * 4 + 3],
        ])
    };
    // lane 0: bits 0-1 = 3, bits 30-31 = 2, bits 2-29 survive
    assert_eq!(word(0), 0xBFFF_FFFF);
    // lane 1: its pair comes from the shifted words — zero
    assert_eq!(word(1), 0x3FFF_FFFC);
    // a short intermediate or a short table is refused, not read past
    assert!(!merge_gray2(&mut table, &[0u8; 4], 1));
    assert!(!merge_gray2(&mut [0u8; 32], &intermediate, 1));
}

/// This board's **own** container, recovered from the device's NAND on
/// 2026-11-09 (`E-209`).
///
/// It is **not committed** — it is a vendor blob — so the test reads it
/// from `research/eink/artifacts/waveform-tb176fl-board.rkf` (or the path
/// in `TEXET_WAVEFORM_BLOB`) and skips when it is absent.
fn board_blob() -> Option<Vec<u8>> {
    let path = std::env::var("TEXET_WAVEFORM_BLOB").unwrap_or_else(|_| {
        std::string::ToString::to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../research/eink/artifacts/waveform-tb176fl-board.rkf"
        ))
    });
    std::fs::read(path).ok()
}

/// Rockchip's RK2906 **OEM packet** reference file — a *different* panel
/// (`ED060XC5`, 1024×758; `E-204`), kept as the codec's second example.
fn oem_blob() -> Option<Vec<u8>> {
    let path = std::env::var("TEXET_WAVEFORM_OEM_BLOB").unwrap_or_else(|_| {
        std::string::ToString::to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../research/eink/artifacts/waveform-rk2906-oem.rkf"
        ))
    });
    std::fs::read(path).ok()
}

/// Whatever real container is at hand: this board's first, the OEM
/// reference second.
fn real_blob() -> Option<Vec<u8>> {
    board_blob().or_else(oem_blob)
}

#[test]
fn the_real_blob_matches_the_recovered_layout() {
    let Some(blob) = real_blob() else {
        eprintln!("skipped: the vendor waveform artefact is not present");
        return;
    };
    assert_eq!(&blob[MAGIC_OFFSET..MAGIC_OFFSET + 5], b"rkf:v");
    assert_eq!(magic(&blob), Some(Magic::Einks));
    // the size field is the payload length; the CRC-32 follows the payload
    let size = u32::from_le_bytes([blob[0], blob[1], blob[2], blob[3]]) as usize;
    assert_eq!(blob.len(), size + 4);

    // every mode path carries the same 13 temperature boundaries
    let expected = [3u8, 6, 9, 12, 15, 18, 21, 24, 27, 30, 33, 38, 43];
    for id in [0u8, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12] {
        let view = ModeView::for_mode_id(&blob, id);
        assert_eq!(view.temp_bands(), Some(&expected[..]), "mode {id}");
    }

    // the weights de-obfuscate into sane frequencies
    let (weights, tag) = weights(&blob).unwrap();
    assert_eq!(tag, Magic::Einks);
    assert!(weights.iter().all(|&w| w < (1 << 20)));
    assert!(weights.iter().sum::<u32>() > 1000);
}

/// **This board's own** container: its identity, its size, and the one
/// thing it says that no other artefact says — the panel code.
#[test]
fn the_board_container_names_this_boards_panel() {
    let Some(blob) = board_blob() else {
        eprintln!("skipped: this board's waveform artefact is not present");
        return;
    };
    assert_eq!(blob.len(), BOARD_CONTAINER_SIZE + 4);
    assert_eq!(
        u32::from_le_bytes([blob[0], blob[1], blob[2], blob[3]]) as usize,
        BOARD_CONTAINER_SIZE
    );
    // the panel code, ASCII at +0x2C, terminated by 0x1F
    let raw = &blob[0x2C..0x2C + PANEL_CODE.len()];
    assert_eq!(raw, PANEL_CODE.as_bytes());
    assert_eq!(blob[0x2C + PANEL_CODE.len()], 0x1F);
    // the version string at +0x0C
    let version = &blob[0x0C..0x0C + BOARD_CONTAINER_VERSION.len()];
    assert_eq!(version, BOARD_CONTAINER_VERSION.as_bytes());
    // the kernel's own validation accepts it
    assert!(WaveformBlob::parse(&blob).is_some());
}

/// The bytes at the **EBC window's** base *are* the container: the loader
/// stages it there before it hands over to the kernel (`E-210`), so a
/// kernel parses the waveform in place — no NAND reader, no FTL.
#[test]
fn the_window_bytes_are_the_container() {
    let Some(blob) = board_blob() else {
        eprintln!("skipped: this board's waveform artefact is not present");
        return;
    };
    let parsed = parse_window(&blob).expect("the window bytes parse as a container");
    // mode 5 at 20 °C: the board's own table — 157 phases
    assert_eq!(parsed.phase_table(5, 20).unwrap().len(), 157 * 64);
    // mode 10 reads the empty Mode3 path — there is no waveform there
    assert!(parsed.phase_table(10, 0).is_none());
    // a window that is not a container is refused
    assert!(parse_window(&[]).is_none());
    assert!(parse_window(b"not a container").is_none());
}

/// The board's container has **no** `Mode3` waveform: the path's records
/// are a zeroed region, so the mode that reads it (`EPD_PART_GLD16`)
/// would find no phases at all.
#[test]
fn the_board_container_has_no_mode3_waveform() {
    let Some(blob) = board_blob() else {
        eprintln!("skipped: this board's waveform artefact is not present");
        return;
    };
    for temp in 0..=49i32 {
        let view = ModeView::for_mode_id(&blob, 10);
        let rec = view
            .record_for_temp(temp)
            .expect("the record offset exists");
        assert_eq!(rec.size, 0, "mode 10 at {temp} °C must be empty");
        assert_eq!(vendor_phase_count(10, temp), Some(0));
    }
    // the other paths are populated
    let view = ModeView::for_mode_id(&blob, 5);
    assert!(view.record_for_temp(0).unwrap().size > 0);
}

/// The RK2906 OEM reference file — a *different* panel — still pins the
/// layout the codec was written against.
#[test]
fn the_oem_reference_blob_matches_the_recovered_layout() {
    let Some(blob) = oem_blob() else {
        eprintln!("skipped: the RK2906 OEM reference artefact is not present");
        return;
    };
    assert_eq!(blob.len(), 0x11334);
    assert_eq!(
        u32::from_le_bytes([blob[0], blob[1], blob[2], blob[3]]),
        0x11330
    );
    // the first record of the Mode1 table sits at 0xAD0 and declares 101
    // phases; mode 5 is the one the driver sends there
    let view = ModeView::for_mode_id(&blob, 5);
    let rec = view.record_for_temp(0).unwrap();
    assert_eq!(rec.offset, 0xAD0);
    assert_eq!(rec.size, 101);
    assert_eq!(rec.decoded_len(LutSlot::Slot1), 26);
}

#[test]
fn the_real_blob_decodes_with_the_vendor_codec() {
    let Some(blob) = board_blob() else {
        eprintln!("skipped: this board's waveform artefact is not present");
        return;
    };
    let (weights, _) = weights(&blob).unwrap();
    let tree = crate::lutcodec::build_tree(&weights);
    let view = ModeView::for_mode_id(&blob, 5);
    let rec = view.record_for_temp(0).unwrap();
    let mut out = Vec::new();
    crate::lutcodec::decode(
        rec.stream(&blob).unwrap(),
        &tree,
        rec.decoded_len(LutSlot::Slot1),
        &mut out,
    )
    .expect("the record decodes with the recovered codec");
    // mode 5 at 0 °C: 119 phases -> (119 + 3) / 4 = 30 decoded bytes
    assert_eq!(out.len(), 30);
}

/// The host-side pixel transformation, checked against a hand-computed
/// case that follows the factory's instruction sequence
/// (`full_win_mode_data_change` @`0xC05A1EA8`).
///
/// The factory's arithmetic, read off the disassembly:
///
/// * the **grey** picks the word — `ldr r7, [r5, r7, lsl #2]`;
/// * the **lane** picks the 2-bit field — the shift is `2 × lane`, built
///   as `(word >> 7) & 0x1e` for A, `(word >> 3) & 0x1e` for B,
///   `(word >> 11) & 0x1e` for C and `word & 0xf` for D;
/// * the four codes are packed **in the source's own pixel order** —
///   D, B, A, C from the low bits up:
///   `orr r6, r7, r2, lsl #6` (`0xC05A1FAC`).
#[test]
fn the_pixel_transformation_packs_four_drive_codes() {
    // level L -> a word whose lane j carries the code (L + j) & 3
    let mut table = [0u8; 64];
    for level in 0..16usize {
        let mut word = 0u32;
        for lane in 0..16usize {
            word |= (((level + lane) & 3) as u32) << (2 * lane);
        }
        table[level * 4..level * 4 + 4].copy_from_slice(&word.to_le_bytes());
    }
    // greys: A=0 (bits 8..11), B=1 (4..7), C=2 (12..15), D=3 (0..3)
    let source = [0x2013u16];
    // lanes at the *same* nibble positions: A=1 (8..11), B=2 (4..7),
    // C=3 (12..15), D=0 (0..3) -> 0x3120
    let lanes = [0x3120u16];
    let mut out = [0u8; 1];
    assert!(apply_phase_lut(&source, &lanes, &table, &mut out));
    // level words: 0 -> 0xE4E4E4E4, 1 -> 0x39393939, 2 -> 0x4E4E4E4E,
    // 3 -> 0x93939393. The codes come out
    //   D: 0x93939393 >> 0  & 3 = 3
    //   B: 0x39393939 >> 4  & 3 = 3
    //   A: 0xE4E4E4E4 >> 2  & 3 = 1
    //   C: 0x4E4E4E4E >> 6  & 3 = 1
    // packed D | B<<2 | A<<4 | C<<6:
    //   lsl r8, r8, #4          -> 1 << 4
    //   orr sl, r8, sl, lsl #2  -> | 3 << 2
    //   orr r7, sl, r7          -> | 3
    //   orr r6, r7, r2, lsl #6  -> | 1 << 6
    assert_eq!(out[0], 0x5F);
}

/// The two arrays of the transformation agree pixel for pixel: the
/// factory reads the greys with `ubfx` at `0xC05A1F40`–`0xC05A1F4C` and
/// the lane fields with the `and`/`asr` pairs at `0xC05A1F54`–
/// `0xC05A1F8C`, and **both** address A at bits 8…11, B at 4…7,
/// C at 12…15 and D at 0…3. There is no permutation between them — an
/// earlier reading of this code claimed one, and it was wrong.
#[test]
fn the_two_arrays_agree_pixel_for_pixel() {
    // The same nibble positions in both arrays: greys A=0, B=1, C=4,
    // D=2 and lanes A=3, B=1, C=4, D=2.
    let source = [0x4012u16];
    let lanes = [0x4312u16];
    let mut table = [0u8; 64];
    for level in 0..16usize {
        let mut word = 0u32;
        for lane in 0..16usize {
            word |= (((level + lane) & 3) as u32) << (2 * lane);
        }
        table[level * 4..level * 4 + 4].copy_from_slice(&word.to_le_bytes());
    }
    let mut out = [0u8; 1];
    assert!(apply_phase_lut(&source, &lanes, &table, &mut out));
    // greys: A=0 (8..11), B=1 (4..7), C=4 (12..15), D=2 (0..3)
    // lanes: A=3 (8..11), B=1 (4..7), C=4 (12..15), D=2 (0..3)
    //   D: grey 2, lane 2 -> 0x4E4E4E4E >> 4  & 3 = 0
    //   B: grey 1, lane 1 -> 0x39393939 >> 2  & 3 = 2
    //   A: grey 0, lane 3 -> 0xE4E4E4E4 >> 6  & 3 = 3
    //   C: grey 4, lane 4 -> 0xE4E4E4E4 >> 8  & 3 = 0
    // packed D | B<<2 | A<<4 | C<<6 = 0 | 8 | 0x30 | 0 = 0x38
    assert_eq!(out[0], 0x38);
}

/// The mode → waveform-path mapping is a property of the *driver*, not of
/// the blob, so it is pinned here against the values replayed under
/// Unicorn from the two dispatch tables.
#[test]
fn the_mode_to_path_mapping_matches_the_driver() {
    let expected = [
        (0u8, ModePath::Mode2),  // EPD_AUTO
        (1, ModePath::Mode2),    // EPD_OVERLAY
        (2, ModePath::Default),  // EPD_FULL_GC16
        (3, ModePath::Mode2),    // EPD_FULL_GL16
        (4, ModePath::Mode2),    // EPD_FULL_GLR16
        (5, ModePath::Mode1),    // EPD_FULL_GLD16
        (6, ModePath::Mode4),    // EPD_FULL_GCC16
        (7, ModePath::Mode2),    // EPD_PART_GC16
        (8, ModePath::Mode2),    // EPD_PART_GL16
        (9, ModePath::Mode2),    // EPD_PART_GLR16
        (10, ModePath::Mode3),   // EPD_PART_GLD16
        (11, ModePath::Mode2),   // EPD_PART_GCC16
        (12, ModePath::Default), // EPD_A2
    ];
    for (mode, path) in expected {
        assert_eq!(ModePath::for_mode_id(mode), path, "mode {mode}");
    }
}

/// The container parser, checked against the real vendor blob.
#[test]
fn the_container_parses_into_phase_tables() {
    let Some(blob) = board_blob() else {
        eprintln!("skipped: this board's waveform artefact is not present");
        return;
    };
    // the CRC of this board's container, computed by the kernel's own rules
    assert_eq!(crc32_vendor(&blob[..BOARD_CONTAINER_SIZE]), 0x054A_B46B);

    let parsed = WaveformBlob::parse(&blob).expect("the blob passes the kernel's checks");
    // The mode → table mapping is the driver's: mode 1 reads the Mode2
    // table (119 phases at 0 °C), mode 2 reads the default table (10
    // phases at 43 °C) and mode 5 reads the Mode1 table (119 phases at
    // 0 °C).
    assert_eq!(parsed.phase_table(1, 0).unwrap().len(), 119 * 64);
    assert_eq!(parsed.phase_table(2, 43).unwrap().len(), 10 * 64);
    assert_eq!(parsed.phase_table(5, 0).unwrap().len(), 119 * 64);
    // mode 10 (EPD_PART_GLD16) reads the Mode3 table, which this board's
    // container leaves empty: there is no phase table at all.
    assert!(parsed.phase_table(10, 0).is_none());
    // a corrupted blob is refused
    let mut broken = blob.clone();
    broken[0x30] ^= 0xFF;
    assert!(WaveformBlob::parse(&broken).is_none());
}

#[test]
fn the_vendor_phase_table_matches_the_real_blob() {
    let Some(blob) = board_blob() else {
        eprintln!("skipped: this board's waveform artefact is not present");
        return;
    };
    // Every mode id, every temperature: the hardcoded table must equal
    // the phase count the blob itself carries in its records.
    for mode_id in 0..=12u8 {
        for temp in 0..=49i32 {
            let view = ModeView::for_mode_id(&blob, mode_id);
            let rec = view.record_for_temp(temp).expect("a record for every band");
            let expected = vendor_phase_count(mode_id, temp).expect("a phase count");
            assert_eq!(
                rec.size, expected,
                "mode {mode_id} at {temp} °C: table says {expected}, blob says {}",
                rec.size
            );
        }
    }
}

#[test]
fn the_band_index_follows_the_driver() {
    // boundaries are 3 °C apart: 0..=2 → band 0, 3..=5 → band 1, …
    assert_eq!(band_index(-5), 0);
    assert_eq!(band_index(0), 0);
    assert_eq!(band_index(2), 0);
    assert_eq!(band_index(3), 1);
    assert_eq!(band_index(43), 13);
    assert_eq!(band_index(49), 13);
    // The counts are temperature-dependent, and different modes use
    // different waveform tables — so their phase budgets differ.
    //
    // Note what this does *not* say: which table is cheaper is a
    // property of the waveform *file*, not of the driver. The driver only
    // says which table a mode reads; what is in it is the OEM's choice.
    let cold = vendor_phase_count(5, 0).unwrap();
    let warm = vendor_phase_count(5, 45).unwrap();
    assert!(cold > warm, "cold {cold} vs warm {warm}");
    assert_ne!(
        vendor_phase_count(5, 20),
        vendor_phase_count(2, 20),
        "different waveform tables, different phase budgets"
    );
}

#[test]
fn the_real_blob_expands_into_a_phase_table() {
    let Some(blob) = oem_blob() else {
        eprintln!("skipped: the RK2906 OEM reference artefact is not present");
        return;
    };
    let (weights, _) = weights(&blob).unwrap();
    let tree = crate::lutcodec::build_tree(&weights);
    // mode 5 at 20 °C falls into band 6 (boundaries 3,6,…,18) → 125 phases
    let view = ModeView::for_mode_id(&blob, 5);
    let rec = view.record_for_temp(20).unwrap();
    assert_eq!(rec.phase_count(), 125);
    let mut intermediate = Vec::new();
    crate::lutcodec::decode(
        rec.stream(&blob).unwrap(),
        &tree,
        rec.decoded_len(LutSlot::Slot1),
        &mut intermediate,
    )
    .expect("the record decodes");
    let table = expand_rst(&intermediate, rec.phase_count()).unwrap();
    assert_eq!(table.len(), 125 * 64);
    // The words the kernel's own `rst_format_change` produces, measured by
    // emulating it (tools/kernel-recover/verify_rst_emulation.py) — our
    // expansion must agree with the driver byte for byte.
    const KERNEL_GROUP0: [u32; 16] = [0x5555_5555; 16];
    const KERNEL_GROUP1: [u32; 16] = [
        0x5555_5555,
        0x5555_5555,
        0x5555_5555,
        0x5555_5555,
        0x5555_5555,
        0x0000_0000,
        0x0000_0000,
        0x0000_0000,
        0x0000_0000,
        0x5555_5555,
        0x5555_5555,
        0x5555_5555,
        0x5555_5555,
        0x5555_5555,
        0x5555_5555,
        0xAAAA_AAAA,
    ];
    let word_at = |group: usize, level: usize, phase: usize| -> u32 {
        let off = group * 1024 + level * 64 + phase * 4;
        u32::from_le_bytes([table[off], table[off + 1], table[off + 2], table[off + 3]])
    };
    for (group, expected) in [(0usize, &KERNEL_GROUP0), (1, &KERNEL_GROUP1)] {
        for (level, want) in expected.iter().enumerate() {
            assert_eq!(
                word_at(group, level, 0),
                *want,
                "group {group} level {level}"
            );
        }
    }
    // every grey level's 16 phase-words in a group are identical, and the
    // word carries the same 2-bit value in all sixteen lanes
    for level in 0..16 {
        let first = word_at(0, level, 0);
        for phase in 0..16 {
            assert_eq!(
                word_at(0, level, phase),
                first,
                "level {level} phase {phase}"
            );
        }
        let v = first & 3;
        assert_eq!(
            first,
            v.wrapping_mul(0x5555_5555),
            "level {level}: all sixteen lanes must carry the same 2-bit value"
        );
    }
}

/// **This board's** container expands into a phase table with the same
/// shape as the reference file's — the codec is the codec, only the
/// numbers are this panel's.
#[test]
fn the_board_container_expands_into_a_phase_table() {
    let Some(blob) = board_blob() else {
        eprintln!("skipped: this board's waveform artefact is not present");
        return;
    };
    let (weights, _) = weights(&blob).unwrap();
    let tree = crate::lutcodec::build_tree(&weights);
    // mode 5 at 20 °C falls into band 6 (boundaries 3,6,…,18) → 157 phases
    let view = ModeView::for_mode_id(&blob, 5);
    let rec = view.record_for_temp(20).unwrap();
    assert_eq!(rec.phase_count(), 157);
    let mut intermediate = Vec::new();
    crate::lutcodec::decode(
        rec.stream(&blob).unwrap(),
        &tree,
        rec.decoded_len(LutSlot::Slot1),
        &mut intermediate,
    )
    .expect("the record decodes");
    let table = expand_rst(&intermediate, rec.phase_count()).unwrap();
    assert_eq!(table.len(), 157 * 64);
    let word_at = |group: usize, level: usize, phase: usize| -> u32 {
        let off = group * 1024 + level * 64 + phase * 4;
        u32::from_le_bytes([table[off], table[off + 1], table[off + 2], table[off + 3]])
    };
    // every grey level's 16 phase-words in a group are identical, and the
    // word carries the same 2-bit value in all sixteen lanes
    for level in 0..16 {
        let first = word_at(0, level, 0);
        for phase in 0..16 {
            assert_eq!(
                word_at(0, level, phase),
                first,
                "level {level} phase {phase}"
            );
        }
        let v = first & 3;
        assert_eq!(
            first,
            v.wrapping_mul(0x5555_5555),
            "level {level}: all sixteen lanes must carry the same 2-bit value"
        );
    }
}
