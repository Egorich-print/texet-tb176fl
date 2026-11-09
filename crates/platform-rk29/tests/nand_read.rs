//! The NAND controller's read path, asserted against a fake controller.
//!
//! The controller is not an ordinary NAND controller: the **command byte
//! never reaches a register**. The factory's driver keeps it in its own
//! structure and hands the hardware a **flags word** at `NANDC+0x00C`
//! composed *from* that byte (`E-166`, `E-173`). So the observable of
//! "which command was issued" is the *flags word* plus the *order* of the
//! register traffic — and that is what this file pins down.
//!
//! The facts under test, and where each comes from:
//!
//! | fact | evidence |
//! |---|---|
//! | the command pair follows the chip's status word | loader file `0x212C`, `0x43BC`, `0x441C` (`E-167`) |
//! | the flags word's composition per command | loader file `0x20F0`…`0x21B4` |
//! | the row address is a 16-bit word in the `+0x150` latch | loader `FlashBoot` file `0x8554`, `0x8570` |
//! | the column address is `base | (column & 0xff) << 1` | loader `FlashBoot` file `0x85A0`, `0x85AC` |
//! | the column goes to `+0x130` only for a chip of status 3 | loader `FlashBoot` file `0x85B0`, `0x85B4` |
//! | the data burst is one page long | loader file `0x3C9C` (the copy-out) |
//!
//! The page that comes back is **raw**: the ECC step lives in the loadable
//! module `rk29xxnand_ko`, which we do not hold, so nothing here corrects
//! anything (`research/unknown-aspects-wave2/NAND-CONTROLLER.md` §6).

use std::collections::BTreeMap;

use texet_platform_rk29::nand_read::{
    CHIP_SELECT_0, COLUMN_FLAGS_BASE, ChipProfile, ChipType, FLAG_COLUMN, FLAG_ERASE, FLAG_ISSUE,
    FLAG_PHASE, NandCommand, NandHal, NandReader, PageAddress, RawPage, STATUS_DONE, STATUS_ERROR,
    regs,
};

/// A fake controller: a register file plus a record of everything that was
/// read, written and fetched.
#[derive(Debug, Default)]
struct FakeNand {
    writes: Vec<(u16, u32)>,
    reads: Vec<u16>,
    registers: BTreeMap<u16, u32>,
    data: Vec<u8>,
    data_requests: Vec<usize>,
}

impl FakeNand {
    /// A controller that serves `data` and reports `status`.
    ///
    /// The same status is served from **both** status registers, so the fake
    /// does not need to know which one the chip's type selects.
    fn with_page(data: Vec<u8>, status: u32) -> Self {
        let mut fake = Self {
            data,
            ..Self::default()
        };
        fake.registers.insert(regs::STATUS_TYPE3, status);
        fake.registers.insert(regs::STATUS_TYPE2, status);
        fake
    }

    /// Every value written to `offset`, in order.
    fn writes_to(&self, offset: u16) -> Vec<u32> {
        self.writes
            .iter()
            .filter(|(o, _)| *o == offset)
            .map(|(_, value)| *value)
            .collect()
    }

    /// The offsets written, in order.
    fn write_offsets(&self) -> Vec<u16> {
        self.writes.iter().map(|(offset, _)| *offset).collect()
    }

    /// The offsets read, in order.
    fn read_offsets(&self) -> Vec<u16> {
        self.reads.clone()
    }
}

impl NandHal for FakeNand {
    type Error = core::convert::Infallible;

    fn read_reg(&mut self, offset: u16) -> Result<u32, Self::Error> {
        self.reads.push(offset);
        Ok(self.registers.get(&offset).copied().unwrap_or(0))
    }

    fn write_reg(&mut self, offset: u16, value: u32) -> Result<(), Self::Error> {
        self.writes.push((offset, value));
        self.registers.insert(offset, value);
        Ok(())
    }

    fn read_data(&mut self, len: usize) -> Result<Vec<u8>, Self::Error> {
        self.data_requests.push(len);
        Ok((0..len)
            .map(|i| self.data.get(i).copied().unwrap_or(0))
            .collect())
    }
}

/// A synthetic page: every byte distinct from its neighbours.
fn synthetic_page(len: usize) -> Vec<u8> {
    (0..len).map(|i| (i % 251) as u8).collect()
}

#[test]
fn the_command_pair_follows_the_chips_status_word() {
    // A chip of status 2 is the "type 2" class: row 0x0E, column 0x08, and
    // its status comes from +0x0D0 instead of +0x020.
    let type2 = ChipProfile::new(2);
    assert_eq!(type2.chip_type(), ChipType::Type2);
    assert_eq!(type2.row_command(), NandCommand::RowType2);
    assert_eq!(type2.row_command().code(), 0x0E);
    assert_eq!(type2.column_command(), NandCommand::ColumnType2);
    assert_eq!(type2.column_command().code(), 0x08);
    assert_eq!(type2.status_reg(), regs::STATUS_TYPE2);
    assert_eq!(type2.status_reg(), 0x0D0);

    // Everything else is the default class: row 0x18, column 0x10, status
    // from +0x020. Which class the fitted Micron part belongs to is
    // UNKNOWN (E-168) — the driver picks it at run time.
    for status in [0, 1, 3, 4, 6] {
        let chip = ChipProfile::new(status);
        assert_eq!(chip.chip_type(), ChipType::Default, "status {status}");
        assert_eq!(chip.row_command().code(), 0x18, "status {status}");
        assert_eq!(chip.column_command().code(), 0x10, "status {status}");
        assert_eq!(chip.status_reg(), regs::STATUS_TYPE3, "status {status}");
        assert_eq!(chip.status_reg(), 0x020, "status {status}");
    }
}

#[test]
fn the_flags_word_carries_the_command_not_the_command_byte() {
    let reader = NandReader::new(ChipProfile::new(3));

    // The phase bit: set for the row command, cleared for the column one.
    assert_eq!(
        reader.compose_flags(0, NandCommand::Row),
        FLAG_ISSUE | FLAG_PHASE
    );
    assert_eq!(
        reader.compose_flags(0, NandCommand::Column),
        FLAG_ISSUE,
        "the column command clears the phase bit"
    );

    // The erase bit (18) rides along with the two erase commands.
    assert_eq!(
        reader.compose_flags(0, NandCommand::ErasePhase1),
        FLAG_ISSUE | FLAG_ERASE
    );
    assert_eq!(
        reader.compose_flags(0, NandCommand::ErasePhase2),
        FLAG_ISSUE | FLAG_ERASE | FLAG_PHASE
    );

    // A command the factory does not compose for leaves the phase bit alone.
    assert_eq!(reader.compose_flags(0, NandCommand::Default), FLAG_ISSUE);
    assert_eq!(
        reader.compose_flags(FLAG_PHASE, NandCommand::Default),
        FLAG_ISSUE | FLAG_PHASE,
        "an untouched phase bit inherits the register's value"
    );
    assert_eq!(
        reader.compose_flags(FLAG_PHASE, NandCommand::ColumnType2),
        FLAG_ISSUE | FLAG_PHASE
    );

    // The erase bit is cleared again for any other command.
    assert_eq!(
        reader.compose_flags(FLAG_ERASE, NandCommand::Row),
        FLAG_ISSUE | FLAG_PHASE
    );
}

#[test]
fn a_type_two_chip_only_ever_touches_bit_thirteen() {
    let reader = NandReader::new(ChipProfile::new(2));

    // The type-2 column command clears bit 13; every other command sets it.
    assert_eq!(
        reader.compose_flags(0, NandCommand::ColumnType2),
        FLAG_ISSUE,
        "bit 13 is cleared for the type-2 column command"
    );
    assert_eq!(
        reader.compose_flags(0, NandCommand::RowType2),
        FLAG_ISSUE | FLAG_COLUMN
    );
    assert_eq!(
        reader.compose_flags(0, NandCommand::Row),
        FLAG_ISSUE | FLAG_COLUMN
    );

    // The type-2 branch never touches the phase bit or the erase bit.
    assert_eq!(
        reader.compose_flags(FLAG_PHASE | FLAG_ERASE, NandCommand::RowType2),
        FLAG_ISSUE | FLAG_COLUMN | FLAG_PHASE | FLAG_ERASE
    );
}

#[test]
fn a_chip_below_status_two_gets_the_flags_word_back_untouched() {
    // The factory's dispatch skips the whole composition for such a chip
    // and writes the word back exactly as it read it — bit 0 included.
    let reader = NandReader::new(ChipProfile::new(1));
    assert!(!reader.chip_profile().composes_flags());
    assert_eq!(reader.compose_flags(0x1234, NandCommand::Row), 0x1234);
    assert_eq!(
        reader.compose_flags(0x1234, NandCommand::ErasePhase2),
        0x1234
    );
}

#[test]
fn the_read_issues_the_row_command_then_the_column_command() {
    let page = synthetic_page(4096);
    let mut hal = FakeNand::with_page(page, STATUS_DONE);

    let reader = NandReader::new(ChipProfile::new(3));
    let read = reader
        .read_page(&mut hal, PageAddress::new(0x1234, 0x08), 4096)
        .expect("the read")
        .expect("no error in the status");

    assert_eq!(read.data.len(), 4096);

    // The exact traffic: the flags word and the issue register for the row
    // command, the row latch, the same pair for the column command, the
    // column latch — and the status read at the end.
    assert_eq!(
        hal.write_offsets(),
        vec![
            regs::FLAGS,
            regs::ISSUE,
            regs::ROW_LATCH,
            regs::FLAGS,
            regs::ISSUE,
            regs::COLUMN_LATCH,
        ]
    );
    assert_eq!(
        hal.read_offsets(),
        vec![regs::FLAGS, regs::FLAGS, regs::STATUS_TYPE3]
    );

    // The issue register is written with 1, twice.
    assert_eq!(hal.writes_to(regs::ISSUE), vec![1, 1]);

    // The two flags words: the row command sets the phase bit, the column
    // command clears it again.
    assert_eq!(
        hal.writes_to(regs::FLAGS),
        vec![FLAG_ISSUE | FLAG_PHASE, FLAG_ISSUE]
    );
}

#[test]
fn the_row_address_is_a_sixteen_bit_word_in_the_row_latch() {
    let mut hal = FakeNand::with_page(synthetic_page(4096), STATUS_DONE);
    let reader = NandReader::new(ChipProfile::new(3));

    reader
        .read_page(&mut hal, PageAddress::new(0xBEEF, 0x00), 4096)
        .expect("the read");

    // The row is written as it is — 16 bits, in the +0x150 latch.
    assert_eq!(hal.writes_to(regs::ROW_LATCH), vec![0xBEEF]);
    assert_eq!(regs::ROW_LATCH, 0x150);
}

#[test]
fn the_column_address_is_the_low_byte_shifted_left_into_the_flags_base() {
    let mut hal = FakeNand::with_page(synthetic_page(4096), STATUS_DONE);
    let reader = NandReader::new(ChipProfile::new(3));

    reader
        .read_page(&mut hal, PageAddress::new(0x0001, 0x42), 4096)
        .expect("the read");

    // The column is shifted left by one — it is an address, not a byte
    // count — and OR'd into the flags base.
    assert_eq!(
        hal.writes_to(regs::COLUMN_LATCH),
        vec![COLUMN_FLAGS_BASE | (0x42 << 1)]
    );
    assert_eq!(regs::COLUMN_LATCH, 0x130);

    // Only the low byte of the column reaches the controller.
    let mut hal = FakeNand::with_page(synthetic_page(4096), STATUS_DONE);
    reader
        .read_page(&mut hal, PageAddress::new(0x0001, 0xFF), 4096)
        .expect("the read");
    assert_eq!(
        hal.writes_to(regs::COLUMN_LATCH),
        vec![COLUMN_FLAGS_BASE | (0xFF << 1)]
    );
}

#[test]
fn only_a_chip_of_status_three_gets_the_dedicated_column_latch() {
    // For any other chip the column goes to the same latch as the row.
    for status in [0, 1, 2, 4, 6] {
        let mut hal = FakeNand::with_page(synthetic_page(4096), STATUS_DONE);
        let reader = NandReader::new(ChipProfile::new(status));

        reader
            .read_page(&mut hal, PageAddress::new(0x0001, 0x08), 4096)
            .expect("the read");

        assert_eq!(
            hal.writes_to(regs::ROW_LATCH),
            vec![0x0001, COLUMN_FLAGS_BASE | (0x08 << 1)],
            "status {status} writes both halves to the same latch"
        );
        assert!(
            hal.writes_to(regs::COLUMN_LATCH).is_empty(),
            "status {status} must not touch the column latch"
        );
    }
}

#[test]
fn the_data_burst_is_one_page_and_the_page_comes_back_verbatim() {
    let page = synthetic_page(4096);
    let mut hal = FakeNand::with_page(page.clone(), STATUS_DONE);
    let reader = NandReader::new(ChipProfile::new(3));

    let read = reader
        .read_page(&mut hal, PageAddress::new(0x0007, 0x00), 4096)
        .expect("the read")
        .expect("no error in the status");

    // The burst is exactly one page long ...
    assert_eq!(hal.data_requests, vec![4096]);
    // ... and what comes back is what the controller served, byte for byte.
    assert_eq!(read.data, page);
    assert_eq!(read.status, STATUS_DONE);
}

#[test]
fn a_status_error_stops_the_read_before_the_data_is_fetched() {
    let mut hal = FakeNand::with_page(synthetic_page(4096), STATUS_ERROR);
    let reader = NandReader::new(ChipProfile::new(3));

    let read = reader
        .read_page(&mut hal, PageAddress::new(0x0007, 0x00), 4096)
        .expect("the read");

    assert_eq!(read, None);
    assert!(
        hal.data_requests.is_empty(),
        "an errored transfer must not fetch the data"
    );
}

#[test]
fn the_status_bits_are_the_ones_the_factory_tests() {
    // Done is bit 0 and error is bit 2 (loader files 0x36E0 / 0x36E8).
    assert_eq!(STATUS_DONE, 0x1);
    assert_eq!(STATUS_ERROR, 0x4);
    assert_eq!(STATUS_DONE & STATUS_ERROR, 0);

    // A status that carries both is still an error.
    let mut hal = FakeNand::with_page(synthetic_page(4096), STATUS_DONE | STATUS_ERROR);
    let reader = NandReader::new(ChipProfile::new(3));
    assert_eq!(
        reader
            .read_page(&mut hal, PageAddress::new(0x0007, 0x00), 4096)
            .expect("the read"),
        None
    );
}

#[test]
fn a_read_never_raises_the_erase_bit() {
    // The erase codes are modelled, but no read may raise bit 18.
    let mut hal = FakeNand::with_page(synthetic_page(4096), STATUS_DONE);
    let reader = NandReader::new(ChipProfile::new(3));

    reader
        .read_page(&mut hal, PageAddress::new(0x0007, 0x00), 4096)
        .expect("the read");

    for flags in hal.writes_to(regs::FLAGS) {
        assert_eq!(flags & FLAG_ERASE, 0, "a read must not raise the erase bit");
    }
}

#[test]
fn the_access_time_follows_the_command_and_the_chip() {
    let default = ChipProfile::new(3);
    assert_eq!(default.access_time_ns(NandCommand::Default), 1028);
    assert_eq!(default.access_time_ns(NandCommand::ColumnType2), 1056);
    assert_eq!(default.access_time_ns(NandCommand::Column), 1056);
    assert_eq!(default.access_time_ns(NandCommand::Row), 1070);
    assert_eq!(default.access_time_ns(NandCommand::RowType2), 1070);
    assert_eq!(default.access_time_ns(NandCommand::ErasePhase1), 1098);
    assert_eq!(default.access_time_ns(NandCommand::ErasePhase2), 1133);

    // The two row commands are the only chip-dependent ones: a chip of type
    // 2 gets 1076 ns instead of 1070 ns.
    let type2 = ChipProfile::new(2);
    assert_eq!(type2.access_time_ns(NandCommand::Row), 1076);
    assert_eq!(type2.access_time_ns(NandCommand::RowType2), 1076);
    assert_eq!(type2.access_time_ns(NandCommand::Column), 1056);
}

#[test]
fn the_controller_window_is_the_one_the_kernel_maps() {
    // The offsets are the controller's own; the window they live in is the
    // board's iomap row 19 (physical 0x10500000, 16 KiB).
    assert_eq!(regs::CONTROL, 0x000);
    assert_eq!(regs::FMWAIT, 0x004);
    assert_eq!(regs::ISSUE, 0x008);
    assert_eq!(regs::FLAGS, 0x00C);
    assert_eq!(regs::STATUS_TYPE3, 0x020);
    assert_eq!(regs::STATUS_TYPE2, 0x0D0);
    assert_eq!(regs::COLUMN_LATCH, 0x130);
    assert_eq!(regs::ROW_LATCH, 0x150);
    assert_eq!(regs::VERSION, 0x160);

    // The board has one NAND chip, so the control word selects chip 0.
    assert_eq!(CHIP_SELECT_0, 1);
}

#[test]
fn a_raw_page_is_the_bytes_and_the_status() {
    let page = RawPage {
        data: vec![1, 2, 3],
        status: STATUS_DONE,
    };
    assert_eq!(page.data, vec![1, 2, 3]);
    assert_eq!(page.status, STATUS_DONE);
}
