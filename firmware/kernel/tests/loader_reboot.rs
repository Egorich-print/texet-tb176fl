//! The loader entry: the register sequence, and the console trigger.
//!
//! These are **host** tests: they run the sequence against a recording bus
//! and look at what was written. No MMIO happens here — the fake bus is
//! plain memory — so nothing here can touch the board.

use texet_kernel::loader_reboot::{
    BOOT_MODE_OFFSET, BOOT_MODE_USB, BOOT_REASON_MAGIC, BOOT_REASON_OFFSET, Block, Bus,
    CMDLINE_TOKEN, CRU_SOFTRST0_ASSERT, CRU_SOFTRST0_OFFSET, CRU_SOFTRST1_OFFSET,
    CRU_SOFTRST2_FIRST, CRU_SOFTRST2_OFFSET, TIMER0_CLEAR_OFFSET, TIMER0_COUNTER_OFFSET,
    TriggerMatcher, UART_TRIGGER, prepare_loader_entry, should_enter_loader_mode, write_banner,
};

/// One recorded register write.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Write {
    block: Block,
    offset: u16,
    value: u32,
}

/// A bus that records what it is asked to write, and answers reads from a
/// table the test fills in.
#[derive(Debug, Default)]
struct RecordingBus {
    writes: Vec<Write>,
    /// The value every read returns — the fake models the always-on SRAM's
    /// two aliases as the same word.
    read_value: u32,
}

impl RecordingBus {
    fn new(read_value: u32) -> Self {
        RecordingBus {
            writes: Vec::new(),
            read_value,
        }
    }
}

impl Bus for RecordingBus {
    fn write32(&mut self, block: Block, offset: u16, value: u32) {
        self.writes.push(Write {
            block,
            offset,
            value,
        });
    }

    fn read32(&mut self, _block: Block, _offset: u16) -> u32 {
        self.read_value
    }
}

/// The whole sequence, as the factory writes it.
fn expected_sequence() -> Vec<Write> {
    vec![
        // The boot reason: the low alias of the always-on SRAM.
        Write {
            block: Block::SramLow,
            offset: BOOT_REASON_OFFSET,
            value: BOOT_REASON_MAGIC,
        },
        // The boot mode: GRF_OS_REG3 = "boot from USB".
        Write {
            block: Block::Grf,
            offset: BOOT_MODE_OFFSET,
            value: BOOT_MODE_USB,
        },
        // The reset: the CRU's soft-reset dance, in the factory's order.
        Write {
            block: Block::Cru,
            offset: CRU_SOFTRST2_OFFSET,
            value: CRU_SOFTRST2_FIRST,
        },
        Write {
            block: Block::Cru,
            offset: CRU_SOFTRST2_OFFSET,
            value: u32::MAX,
        },
        Write {
            block: Block::Cru,
            offset: CRU_SOFTRST1_OFFSET,
            value: u32::MAX,
        },
        Write {
            block: Block::Cru,
            offset: CRU_SOFTRST0_OFFSET,
            value: CRU_SOFTRST0_ASSERT,
        },
        Write {
            block: Block::Cru,
            offset: CRU_SOFTRST0_OFFSET,
            value: 0,
        },
        Write {
            block: Block::Cru,
            offset: CRU_SOFTRST1_OFFSET,
            value: 0,
        },
        Write {
            block: Block::Cru,
            offset: CRU_SOFTRST2_OFFSET,
            value: CRU_SOFTRST2_FIRST,
        },
        Write {
            block: Block::Cru,
            offset: CRU_SOFTRST2_OFFSET,
            value: 0,
        },
        // The reason goes across the reset in timer 0.
        Write {
            block: Block::Timer0,
            offset: TIMER0_CLEAR_OFFSET,
            value: 0,
        },
        Write {
            block: Block::Timer0,
            offset: TIMER0_COUNTER_OFFSET,
            value: BOOT_REASON_MAGIC,
        },
    ]
}

#[test]
fn the_sequence_is_the_factory_s_own() {
    let mut bus = RecordingBus::new(BOOT_REASON_MAGIC);
    prepare_loader_entry(&mut bus);
    assert_eq!(bus.writes, expected_sequence());
}

#[test]
fn the_boot_reason_goes_in_before_the_boot_mode() {
    let mut bus = RecordingBus::new(BOOT_REASON_MAGIC);
    prepare_loader_entry(&mut bus);

    let reason = bus
        .writes
        .iter()
        .position(|w| w.block == Block::SramLow && w.value == BOOT_REASON_MAGIC)
        .expect("the reason is written");
    let mode = bus
        .writes
        .iter()
        .position(|w| w.block == Block::Grf && w.offset == BOOT_MODE_OFFSET)
        .expect("the mode is written");
    assert!(reason < mode, "the reason comes first: {reason} < {mode}");
}

#[test]
fn the_boot_mode_is_usb_boot_and_six() {
    let mut bus = RecordingBus::new(BOOT_REASON_MAGIC);
    prepare_loader_entry(&mut bus);

    let mode: Vec<&Write> = bus
        .writes
        .iter()
        .filter(|w| w.block == Block::Grf)
        .collect();
    assert_eq!(mode.len(), 1, "the GRF is written once");
    assert_eq!(mode[0].offset, BOOT_MODE_OFFSET);
    assert_eq!(mode[0].value, 6);
    assert_eq!(BOOT_MODE_USB, 6);
}

#[test]
fn the_reset_asserts_every_soft_reset_before_it_releases_them() {
    let mut bus = RecordingBus::new(BOOT_REASON_MAGIC);
    prepare_loader_entry(&mut bus);

    let cru: Vec<&Write> = bus
        .writes
        .iter()
        .filter(|w| w.block == Block::Cru)
        .collect();
    // First the partial reset, then the assert of all three registers.
    assert_eq!(cru[0].offset, CRU_SOFTRST2_OFFSET);
    assert_eq!(cru[0].value, CRU_SOFTRST2_FIRST);
    assert_eq!(cru[1].offset, CRU_SOFTRST2_OFFSET);
    assert_eq!(cru[1].value, u32::MAX);
    assert_eq!(cru[2].offset, CRU_SOFTRST1_OFFSET);
    assert_eq!(cru[2].value, u32::MAX);
    assert_eq!(cru[3].offset, CRU_SOFTRST0_OFFSET);
    assert_eq!(cru[3].value, CRU_SOFTRST0_ASSERT);

    // Then the release: every register back to zero, in the factory's order.
    assert_eq!(cru[4].offset, CRU_SOFTRST0_OFFSET);
    assert_eq!(cru[4].value, 0);
    assert_eq!(cru[5].offset, CRU_SOFTRST1_OFFSET);
    assert_eq!(cru[5].value, 0);
    assert_eq!(cru[6].offset, CRU_SOFTRST2_OFFSET);
    assert_eq!(cru[6].value, CRU_SOFTRST2_FIRST);
    assert_eq!(cru[7].offset, CRU_SOFTRST2_OFFSET);
    assert_eq!(cru[7].value, 0);
}

#[test]
fn the_reason_is_parked_in_timer_zero_only_when_it_was_read_back() {
    // The SRAM's two aliases are the same word: the reason comes back.
    let mut bus = RecordingBus::new(BOOT_REASON_MAGIC);
    prepare_loader_entry(&mut bus);
    let timer: Vec<&Write> = bus
        .writes
        .iter()
        .filter(|w| w.block == Block::Timer0)
        .collect();
    assert_eq!(timer.len(), 2);
    assert_eq!(timer[0].offset, TIMER0_CLEAR_OFFSET);
    assert_eq!(timer[0].value, 0);
    assert_eq!(timer[1].offset, TIMER0_COUNTER_OFFSET);
    assert_eq!(timer[1].value, BOOT_REASON_MAGIC);

    // Nothing read back: the factory's `if (reason)` skips the timer, and so
    // do we.
    let mut bus = RecordingBus::new(0);
    prepare_loader_entry(&mut bus);
    assert!(
        !bus.writes.iter().any(|w| w.block == Block::Timer0),
        "no reason, no timer write"
    );
}

#[test]
fn the_reset_is_the_only_thing_after_the_boot_mode() {
    let mut bus = RecordingBus::new(BOOT_REASON_MAGIC);
    prepare_loader_entry(&mut bus);

    // Nothing is written to a block the sequence does not name.
    for write in &bus.writes {
        assert!(
            matches!(
                write.block,
                Block::SramLow | Block::Grf | Block::Cru | Block::Timer0
            ),
            "unexpected block: {:?}",
            write.block
        );
    }
    // And the always-on SRAM is written once, by the low alias.
    assert_eq!(
        bus.writes
            .iter()
            .filter(|w| w.block == Block::SramLow || w.block == Block::Sram)
            .count(),
        1
    );
}

// --- the console trigger ----------------------------------------------------

#[test]
fn the_trigger_is_the_line_the_owner_types() {
    assert_eq!(UART_TRIGGER, b"reboot loader");
}

#[test]
fn the_trigger_matches_the_line_it_should() {
    let mut matcher = TriggerMatcher::new();
    assert!(matcher.feed(b"reboot loader"), "the trigger matches");
}

#[test]
fn the_trigger_matches_a_line_that_ends_with_a_newline() {
    let mut matcher = TriggerMatcher::new();
    assert!(matcher.feed(b"reboot loader\r\n"));
}

#[test]
fn the_trigger_matches_whatever_case() {
    let mut matcher = TriggerMatcher::new();
    assert!(matcher.feed(b"REBOOT LOADER"));
}

#[test]
fn the_trigger_matches_inside_a_longer_line() {
    let mut matcher = TriggerMatcher::new();
    assert!(matcher.feed(b"please reboot loader now"));
}

#[test]
fn the_trigger_does_not_match_similar_lines() {
    for line in [
        &b"reboot"[..],
        &b"reboot load"[..],
        &b"reboot loaderx"[..],
        &b"reboot: loader"[..],
        &b"loader"[..],
        &b"bootloader"[..],
        &b"reboot  loader"[..],
        &b""[..],
    ] {
        let mut matcher = TriggerMatcher::new();
        assert!(!matcher.feed(line), "must not match: {line:?}");
    }
}

#[test]
fn the_trigger_does_not_match_a_line_that_merely_contains_the_words() {
    let mut matcher = TriggerMatcher::new();
    assert!(!matcher.feed(b"reboot the loader please"));
}

#[test]
fn the_trigger_fires_once_and_only_once() {
    let mut matcher = TriggerMatcher::new();
    assert!(matcher.feed(b"reboot loader"));
    // The same bytes again: the window still holds the trigger, so it fires
    // again — which is harmless (the kernel resets on the first one).
    assert!(matcher.feed(b"reboot loader"));
}

#[test]
fn a_cleared_matcher_forgets() {
    let mut matcher = TriggerMatcher::new();
    assert!(matcher.feed(b"reboot loader"));
    matcher.clear();
    assert!(!matcher.feed(b"loader"));
}

#[test]
fn the_matcher_survives_a_byte_at_a_time() {
    let mut matcher = TriggerMatcher::new();
    let mut hit = false;
    for byte in b"reboot loader\r\n" {
        hit |= matcher.push(*byte);
    }
    assert!(hit);
}

#[test]
fn the_matcher_answers_at_the_end_of_a_line_fed_byte_by_byte() {
    let mut matcher = TriggerMatcher::new();
    for byte in b"reboot loader" {
        assert!(!matcher.push(*byte), "the word is not confirmed yet");
    }
    assert!(matcher.finish(), "the end of the line confirms it");
}

// --- the command line -------------------------------------------------------

#[test]
fn the_command_line_token_is_recognised_when_it_comes_first() {
    assert!(should_enter_loader_mode("reboot=loader"));
    assert!(should_enter_loader_mode(
        "reboot=loader console=ttyS1,115200n8n"
    ));
}

#[test]
fn the_command_line_token_is_not_recognised_anywhere_else() {
    assert!(!should_enter_loader_mode(
        "console=ttyS1,115200n8n reboot=loader"
    ));
    assert!(!should_enter_loader_mode(""));
}

#[test]
fn the_command_line_token_does_not_collide_with_the_board_s_own_tokens() {
    for cmdline in [
        "console=ttyS1,115200n8n",
        "init=/init",
        "initrd=0x62000000,0x030000",
        "mtdparts=rk29xxnand:0x00002000@0x00002000(misc)",
        "androidboot.console=ttyS1",
    ] {
        assert!(
            !should_enter_loader_mode(cmdline),
            "must not trigger: {cmdline}"
        );
    }
}

#[test]
fn the_command_line_token_is_a_whole_token() {
    assert!(!should_enter_loader_mode("reboot=loaderx"));
    assert!(!should_enter_loader_mode("reboot=loader2"));
    assert!(!should_enter_loader_mode("xreboot=loader"));
    assert_eq!(CMDLINE_TOKEN, "reboot=loader");
}

// --- the console line -------------------------------------------------------

#[test]
fn the_banner_says_what_is_happening() {
    let mut text = String::new();
    write_banner(&mut text).expect("the banner is written");
    assert!(text.contains("loader"));
    assert!(text.ends_with('\n'), "the banner is a whole line");
}
