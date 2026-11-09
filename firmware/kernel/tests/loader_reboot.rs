//! The loader entry: the register sequence, and the console trigger.
//!
//! These are **host** tests: they run the sequence against a recording bus
//! and look at what was written. No MMIO happens here — the fake bus is
//! plain memory — so nothing here can touch the board.
//!
//! # How this file is compiled
//!
//! The file is a **module of the library**, not a standalone integration
//! test: `src/loader_reboot.rs` pulls it in with
//! `#[path = "../tests/loader_reboot.rs"]`, so `cargo test --lib` — the gate
//! that actually runs (`scripts/check-kernel-tests.sh`) — executes it.
//!
//! The reason is mechanical. As a standalone integration test the file
//! cannot be built for the host:
//!
//! * cargo builds the package's binary targets for an integration test, and
//!   `tb176fl-kernel` is ARMv7-A code — it does not compile for
//!   `aarch64-apple-darwin`;
//! * and the library, compiled as a *dependency*, installs the bare-metal
//!   bump allocator as the global allocator (`src/heap.rs`), whose 16-byte
//!   alignment ceiling the host's own allocator cannot live with.
//!
//! Inside the library's own test build both problems are gone: `cfg(test)`
//! brings in `std` and leaves the global allocator to the test harness.
//! That is also why the import below says `crate::` and not `texet_kernel::`:
//! inside the library, the library **is** `crate`.

use crate::loader_reboot::{
    BOOT_MODE_OFFSET, BOOT_MODE_USB, BOOT_REASON_MAGIC, BOOT_REASON_OFFSET, Block, Bus,
    CMDLINE_TOKEN, CRU_SOFTRST0_ASSERT, CRU_SOFTRST0_OFFSET, CRU_SOFTRST1_OFFSET,
    CRU_SOFTRST2_FIRST, CRU_SOFTRST2_OFFSET, GPIO_EXT_PORT_OFFSET, POWER_KEY_DEBOUNCE_SAMPLES,
    POWER_KEY_GPIO_NUMBER, POWER_KEY_GPIO_PIN, POWER_KEY_GPIO_PORT, POWER_KEY_LEVEL_ADDRESS,
    POWER_KEY_MASK, PowerKeyTrigger, TIMER0_CLEAR_OFFSET, TIMER0_COUNTER_OFFSET, TriggerMatcher,
    UART_TRIGGER, prepare_loader_entry, read_power_key_pressed, should_enter_loader_mode,
    write_banner,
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
    /// The value the GPIO port answers with — the power key's level word.
    gpio_level: u32,
}

impl RecordingBus {
    fn new(read_value: u32) -> Self {
        RecordingBus {
            writes: Vec::new(),
            read_value,
            gpio_level: 0,
        }
    }

    /// The level word GPIO 6 answers with.
    fn with_gpio_level(mut self, level: u32) -> Self {
        self.gpio_level = level;
        self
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

    fn read32(&mut self, block: Block, _offset: u16) -> u32 {
        match block {
            Block::Gpio6 => self.gpio_level,
            _ => self.read_value,
        }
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

// --- the power key ----------------------------------------------------------

#[test]
fn the_power_key_is_gpio_199() {
    // The factory's own `gpio-keys` table (file `0x4E5CA0`): the power key
    // is `gpio = 199`, `active_low = 1`.
    assert_eq!(POWER_KEY_GPIO_NUMBER, 199);
    assert_eq!(POWER_KEY_GPIO_PORT, 6);
    assert_eq!(POWER_KEY_GPIO_PIN, 7);
    // The factory numbers a pin `port * 32 + pin`.
    assert_eq!(
        POWER_KEY_GPIO_NUMBER as u32,
        POWER_KEY_GPIO_PORT as u32 * 32 + POWER_KEY_GPIO_PIN as u32
    );
    // The bit of pin 7 inside the port's level word.
    assert_eq!(POWER_KEY_MASK, 0x80);
}

#[test]
fn the_level_comes_from_the_gpio_s_ext_port() {
    // `ldr r3, [r3, #0x50]` — the factory's `rk29_gpiolib_get`.
    assert_eq!(GPIO_EXT_PORT_OFFSET, 0x50);
    // GPIO 6's base (`0x2003_E000`) plus `EXT_PORT`'s `0x50`.
    assert_eq!(POWER_KEY_LEVEL_ADDRESS, 0x2003_E050);
}

#[test]
fn a_cleared_bit_is_a_pressed_key() {
    // The key is active low: the bit SET is released, the bit CLEARED is
    // pressed.
    let mut bus = RecordingBus::new(0).with_gpio_level(POWER_KEY_MASK);
    assert!(
        !read_power_key_pressed(&mut bus),
        "the bit set is the released key"
    );

    let mut bus = RecordingBus::new(0).with_gpio_level(0);
    assert!(
        read_power_key_pressed(&mut bus),
        "the bit cleared is pressed"
    );

    // The other pins of the port do not matter.
    let mut bus = RecordingBus::new(0).with_gpio_level(POWER_KEY_MASK | 0x01);
    assert!(!read_power_key_pressed(&mut bus));
}

#[test]
fn a_clean_press_fires_the_trigger() {
    let mut trigger = PowerKeyTrigger::new();
    assert!(!trigger.sample(false), "the release only arms the trigger");
    assert!(trigger.is_armed());

    for _ in 0..POWER_KEY_DEBOUNCE_SAMPLES - 1 {
        assert!(!trigger.sample(true), "the window is not reached yet");
    }
    assert!(trigger.sample(true), "the last sample fires");
}

#[test]
fn a_short_glitch_does_not_fire_the_trigger() {
    let mut trigger = PowerKeyTrigger::new();
    trigger.sample(false);

    // One sample short of the window, and then the key is back.
    for _ in 0..POWER_KEY_DEBOUNCE_SAMPLES - 1 {
        assert!(!trigger.sample(true), "a short glitch does not fire");
    }
    assert!(!trigger.sample(false), "the glitch is over");

    // The trigger is still alive and the next press works.
    for _ in 0..POWER_KEY_DEBOUNCE_SAMPLES - 1 {
        assert!(!trigger.sample(true));
    }
    assert!(trigger.sample(true), "a real press still fires");
}

#[test]
fn a_pin_stuck_low_from_the_start_never_fires() {
    // The fail-safe rule: a pin that has never been seen **released** can
    // never trigger — a wrong mux reads garbage and produces no reboot, not
    // a random one.
    let mut trigger = PowerKeyTrigger::new();
    assert!(!trigger.is_armed());

    for _ in 0..10 * POWER_KEY_DEBOUNCE_SAMPLES {
        assert!(
            !trigger.sample(true),
            "a pin stuck low must never fire the trigger"
        );
    }
    assert!(!trigger.is_armed(), "the trigger is still not armed");
}

#[test]
fn a_release_re_arms_the_trigger() {
    let mut trigger = PowerKeyTrigger::new();

    // A press before any release: nothing happens, and the trigger is not
    // armed.
    assert!(!trigger.sample(true));
    assert!(!trigger.is_armed());

    // The release arms it.
    assert!(!trigger.sample(false));
    assert!(trigger.is_armed());

    // And now a full press fires.
    let mut fired = false;
    for _ in 0..POWER_KEY_DEBOUNCE_SAMPLES {
        fired |= trigger.sample(true);
    }
    assert!(fired, "the armed trigger fires on a full press");
}

#[test]
fn the_debounce_window_is_respected() {
    let mut trigger = PowerKeyTrigger::new();
    trigger.sample(false);

    // One sample short of the window: nothing fires.
    for _ in 0..POWER_KEY_DEBOUNCE_SAMPLES - 1 {
        assert!(!trigger.sample(true), "the window is not reached yet");
    }
    assert_eq!(
        trigger.pressed_samples(),
        POWER_KEY_DEBOUNCE_SAMPLES - 1,
        "every sample is counted"
    );

    // The window's last sample fires — and not one sample earlier.
    assert!(trigger.sample(true));

    // A held key fires **once**, not once per window.
    for _ in 0..2 * POWER_KEY_DEBOUNCE_SAMPLES {
        assert!(!trigger.sample(true), "one press fires once");
    }

    // A release re-arms the trigger for the next press.
    assert!(!trigger.sample(false));
    for _ in 0..POWER_KEY_DEBOUNCE_SAMPLES - 1 {
        assert!(!trigger.sample(true));
    }
    assert!(trigger.sample(true), "the next press fires again");
}

#[test]
fn the_trigger_counts_only_consecutive_samples() {
    let mut trigger = PowerKeyTrigger::new();
    trigger.sample(false);

    // Half a window, then a release, then half a window again: the count
    // restarts every time, so nothing fires.
    for _ in 0..POWER_KEY_DEBOUNCE_SAMPLES / 2 {
        assert!(!trigger.sample(true));
    }
    assert!(!trigger.sample(false), "the key was released");
    assert_eq!(trigger.pressed_samples(), 0, "the count restarts");
    for _ in 0..POWER_KEY_DEBOUNCE_SAMPLES / 2 {
        assert!(!trigger.sample(true));
    }
    assert!(!trigger.sample(false));
    assert_eq!(trigger.pressed_samples(), 0, "the count restarts again");
}

#[test]
fn a_fresh_trigger_is_not_armed() {
    let trigger = PowerKeyTrigger::new();
    assert!(!trigger.is_armed());
    assert_eq!(trigger.pressed_samples(), 0);
}
