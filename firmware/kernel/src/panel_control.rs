//! Panel setup and shutdown shared by the board and the held-drive register test.
//! Read-back verifies register latches, not pad voltage or analogue PLL lock.

use alloc::format;
use texet_platform_rk29::bringup::{self, Block, Bus, EbookClock};
use texet_platform_rk29::clock;
use texet_platform_rk29::ebc::{EbcDriver, EbcHal};
use texet_platform_rk29::regs;

pub(crate) const MODE_READS: usize = 64;

fn lines_match(bus: &mut impl Bus, powered: bool, cabc: bool, vcom: Option<bool>) -> bool {
    use crate::vcom_hw::output_matches;
    output_matches(bus, bringup::PANEL_POWER_GPIO, !powered)
        && output_matches(bus, bringup::CABC_ENABLE_GPIO, cabc)
        && vcom.is_none_or(|level| output_matches(bus, bringup::VCOM_GPIO, level))
}

pub(crate) fn prepare(
    bus: &mut impl Bus,
    hal: Option<&mut impl EbcHal>,
    wait: impl FnOnce(u64) -> Option<crate::clock::Check>,
    mark: impl Fn(&str),
) -> Result<EbookClock, &'static str> {
    // establish() has already asserted GPIO186, but does not own GPIO209.
    let mux = bringup::EBC_MUX_MASK;
    if !lines_match(bus, true, false, None)
        || bus.read32(Block::Grf, bringup::GRF_EBC_MUX_OFFSET) & mux != mux
    {
        return Err("board establish read-back did not match");
    }
    let clock = bringup::prepare_ebc(bus);
    if bus.read32(Block::Cru, bringup::CRU_CLKGATE3_OFFSET) & bringup::EBOOK_CLOCK_GATE_BITS != 0
        || bus.read32(Block::Grf, bringup::GRF_EBC_MUX_OFFSET) & mux != mux
    {
        return Err("EBC clock gate or mux read-back did not match");
    }
    mark(&format!(
        "panel: ebc pin mux={} applied",
        bringup::EBC_PIN_MUX.len()
    ));
    // mode_after is the requested word, not a read-back. Wait for NORMAL
    // with an independent read budget, then keep the existing 2 ms dwell.
    if !(0..MODE_READS).any(|_| {
        let mode = bus.read32(Block::Cru, clock::CRU_MODE_CON_OFFSET);
        clock::field(mode, clock::MODE_GENERAL_MASK, clock::MODE_GENERAL_SHIFT)
            == clock::MODE_GENERAL_NORMAL
    }) {
        return Err("EBC GPLL mode timeout");
    }
    if clock.mode != clock.mode_after && wait(2).is_none() {
        return Err("EBC GPLL settle time unverified");
    }
    mark(&format!(
        "panel: ebc clock mode=0x{:08X}->0x{:08X} gpll=0x{:08X} cpll=0x{:08X} parent={} div={} dclk={} sel=0x{:08X}->0x{:08X}",
        clock.mode,
        clock.mode_after,
        clock.gpll_con,
        clock.cpll_con,
        clock.parent_hz,
        clock.div_field + 1,
        clock.rate_hz,
        clock.clksel_before,
        clock.clksel_after,
    ));

    let hal = hal.ok_or("the EBC HAL was already taken")?;
    EbcDriver::tb176fl()
        .program_scan_ctrl(hal)
        .map_err(|_| "EBC scan control write failed")?;
    let scan = hal
        .read_reg(regs::SCAN_CTRL)
        .map_err(|_| "EBC scan control read-back failed")?;
    mark(&format!("panel: pre-rail scan=0x{scan:08X}"));
    if scan != EbcDriver::tb176fl().scan_ctrl().bits() {
        return Err("EBC scan control read-back did not match");
    }
    Ok(clock)
}

#[cfg(any(feature = "ui-frame", test))]
pub(crate) fn verify_selector(
    bus: &mut impl Bus,
    programmed: u32,
    stage: &str,
    mark: impl Fn(&str),
) -> Result<(), &'static str> {
    let actual = bus.read32(Block::Cru, clock::EBOOK_CLKSEL_OFFSET);
    let mask = (clock::EBOOK_SOURCE_MASK << clock::EBOOK_SOURCE_SHIFT)
        | (clock::EBOOK_DIV_MASK << clock::EBOOK_DIV_SHIFT);
    mark(&format!(
        "panel: {stage} CLKSEL16 actual=0x{actual:08X} programmed=0x{programmed:08X} mask=0x{mask:08X}"
    ));
    ((actual ^ programmed) & mask == 0)
        .then_some(())
        .ok_or("EBC CLKSEL16 source/divider read-back did not match")
}

pub(crate) fn power_up(bus: &mut impl Bus) -> Result<(), &'static str> {
    bringup::power_up_panel(bus);
    lines_match(bus, true, true, Some(true))
        .then_some(())
        .ok_or("panel power-up read-back did not match")
}

pub(crate) fn power_down(bus: &mut impl Bus) -> Result<(), &'static str> {
    #[cfg(feature = "panel-hw")]
    let mut uart = crate::uart::Rk2918Uart::console();
    #[cfg(feature = "panel-hw")]
    let mut report = crate::uart::UartWriter::new(&mut uart);
    #[cfg(not(feature = "panel-hw"))]
    let mut report = alloc::string::String::new();
    power_down_report(bus, &mut report)
}

fn power_down_report(
    bus: &mut impl Bus,
    report: &mut impl core::fmt::Write,
) -> Result<(), &'static str> {
    // Finish every teardown write, then snapshot every latch before logging.
    bringup::tear_down(bus);
    let lines = [
        (bringup::PANEL_POWER_GPIO, !bringup::PANEL_POWER_ON_LEVEL),
        (
            bringup::CABC_ENABLE_GPIO,
            !bringup::CABC_ENABLE_POWER_ON_LEVEL,
        ),
        (bringup::VCOM_GPIO, !bringup::VCOM_POWER_ON_LEVEL),
    ]
    .map(|(pin, high)| {
        let ddr = bus.read32(pin.block, bringup::GPIO_DDR_OFFSET);
        let dr = bus.read32(pin.block, bringup::GPIO_DR_OFFSET);
        (pin.number, 1u32 << pin.pin, high, ddr, dr)
    });
    let mux = bus.read32(Block::Grf, bringup::GRF_EBC_MUX_OFFSET);
    let gates = bus.read32(Block::Cru, bringup::CRU_CLKGATE3_OFFSET);

    let mut ok = true;
    let mut check = |field: core::fmt::Arguments<'_>, mask, expected, actual: u32| {
        let actual = actual & mask;
        if actual != expected {
            ok = false;
            let _ = writeln!(
                report,
                "panel: teardown {field} mask=0x{mask:08X} expected=0x{expected:08X} actual=0x{actual:08X}"
            );
        }
    };
    for (gpio, mask, high, ddr, dr) in lines {
        check(format_args!("GPIO{gpio} DDR"), mask, mask, ddr);
        check(
            format_args!("GPIO{gpio} DR"),
            mask,
            if high { mask } else { 0 },
            dr,
        );
    }
    check(format_args!("GRF EBC mux"), bringup::EBC_MUX_MASK, 0, mux);
    let gate_mask = bringup::EBOOK_CLOCK_GATE_BITS;
    check(format_args!("CRU CLKGATE3"), gate_mask, gate_mask, gates);

    ok.then_some(())
        .ok_or("panel teardown read-back did not match")
}

#[cfg(test)]
mod tests {
    use super::*;

    // In teardown write order: (block, offset, diagnostic, mask, expected).
    const REGISTERS: [(Block, u16, &str, u32, u32); 8] = [
        (Block::Gpio5, 0x04, "GPIO186 DDR", 1 << 26, 1 << 26),
        (Block::Gpio5, 0x00, "GPIO186 DR", 1 << 26, 1 << 26),
        (Block::Grf, 0xC0, "GRF EBC mux", 0x00C0_0000, 0),
        (Block::Gpio4, 0x04, "GPIO152 DDR", 1 << 24, 1 << 24),
        (Block::Gpio4, 0x00, "GPIO152 DR", 1 << 24, 0),
        (Block::Gpio6, 0x04, "GPIO209 DDR", 1 << 17, 1 << 17),
        (Block::Gpio6, 0x00, "GPIO209 DR", 1 << 17, 0),
        (Block::Cru, 0x68, "CRU CLKGATE3", 0x0020_03C7, 0x0020_03C7),
    ];
    const UNRELATED: u32 = 1 << 31;

    struct TeardownBus {
        words: [u32; 8],
        reads: [usize; 8],
        writes: usize,
        stuck: u8,
    }

    impl Bus for TeardownBus {
        fn read32(&mut self, block: Block, offset: u16) -> u32 {
            let i = REGISTERS
                .iter()
                .position(|r| (r.0, r.1) == (block, offset))
                .unwrap();
            // Until the last write, only that write's RMW read is allowed.
            assert!(self.writes == REGISTERS.len() || (i == self.writes && self.reads[i] == 0));
            self.reads[i] += 1;
            self.words[i]
        }

        fn write32(&mut self, block: Block, offset: u16, value: u32) {
            let i = self.writes;
            let (want_block, want_offset, _, mask, expected) = REGISTERS[i];
            assert_eq!(
                (block, offset, value),
                (want_block, want_offset, expected | UNRELATED)
            );
            assert_eq!(self.reads[i], 1);
            self.writes += 1;
            // One stuck bit suffices even in the multi-bit GRF and CRU fields.
            let stuck_bit = if self.stuck & (1 << i) != 0 {
                1 << mask.trailing_zeros()
            } else {
                0
            };
            self.words[i] = (value & !stuck_bit) | (self.words[i] & stuck_bit);
        }
    }

    fn assert_teardown(stuck: u8) {
        let mut bus = TeardownBus {
            words: REGISTERS.map(|(_, _, _, mask, expected)| mask ^ expected ^ UNRELATED),
            reads: [0; 8],
            writes: 0,
            stuck,
        };
        let mut report = alloc::string::String::new();
        let result = power_down_report(&mut bus, &mut report);
        assert_eq!(bus.writes, REGISTERS.len());
        assert_eq!(bus.reads, [2; 8]);
        assert_eq!(report.lines().count(), stuck.count_ones() as usize);
        for (i, (_, _, name, mask, expected)) in REGISTERS.into_iter().enumerate() {
            if stuck & (1 << i) != 0 {
                let actual = expected ^ (1 << mask.trailing_zeros());
                let line = format!(
                    "panel: teardown {name} mask=0x{mask:08X} expected=0x{expected:08X} actual=0x{actual:08X}"
                );
                assert!(report.lines().any(|entry| entry == line), "{report}");
            }
        }
        if stuck == 0 {
            assert_eq!(result, Ok(()));
        } else {
            assert_eq!(result, Err("panel teardown read-back did not match"));
        }
    }

    /// The silicon's observed behaviour since v6, runs without GO included:
    /// the tear-down's `SetBits` reaches the other seven gates, but bit 21
    /// (`hclk_cpu_display`) never latches — the read-back is `0x000003C7`, not
    /// `0x002003C7`. The factory kernel never reads this register back from
    /// hardware: `gate_mode` (file `0x34930`) reads `CLKGATE3_CON` through the
    /// RAM mirror at `0xC092047C` (`cru_clkgate3_con_mirror`, `E-125`), so its own
    /// expectation was never tested against silicon either. The check must
    /// keep naming the exact differing word — the error is neither hidden
    /// behind the mask nor rounded.
    #[test]
    fn teardown_reports_bit21_exactly_when_the_gate_never_latches() {
        struct BitIgnoredBus {
            words: [u32; 8],
            writes: usize,
            last_cru_write: u32,
        }

        impl Bus for BitIgnoredBus {
            fn read32(&mut self, block: Block, offset: u16) -> u32 {
                let i = REGISTERS
                    .iter()
                    .position(|r| (r.0, r.1) == (block, offset))
                    .unwrap();
                self.words[i]
            }

            fn write32(&mut self, block: Block, offset: u16, value: u32) {
                let i = self.writes;
                let (want_block, want_offset, _, _, _) = REGISTERS[i];
                assert_eq!((block, offset), (want_block, want_offset));
                self.writes += 1;
                if (block, offset) == (Block::Cru, 0x68) {
                    self.last_cru_write = value;
                    // The silicon keeps the old value in the ignored bit.
                    const IGNORED: u32 = 1 << 21;
                    self.words[i] = (value & !IGNORED) | (self.words[i] & IGNORED);
                } else {
                    self.words[i] = value;
                }
            }
        }

        let mut bus = BitIgnoredBus {
            words: REGISTERS.map(|(_, _, _, mask, expected)| mask ^ expected ^ UNRELATED),
            writes: 0,
            last_cru_write: 0,
        };
        let mut report = alloc::string::String::new();
        let result = power_down_report(&mut bus, &mut report);

        // All eight tear-down writes were issued, and the CRU write carried
        // the full mask — bit 21 was requested, not skipped.
        assert_eq!(bus.writes, REGISTERS.len());
        assert_eq!(
            bus.last_cru_write & bringup::EBOOK_CLOCK_GATE_BITS,
            bringup::EBOOK_CLOCK_GATE_BITS
        );
        // The silicon answered with the observed word, and the report names
        // exactly that difference — one line, no rounding, no mask change.
        assert_eq!(result, Err("panel teardown read-back did not match"));
        assert_eq!(report.lines().count(), 1, "{report}");
        assert!(
            report.lines().any(|line| line
                == "panel: teardown CRU CLKGATE3 mask=0x002003C7 expected=0x002003C7 actual=0x000003C7"),
            "{report}"
        );
    }

    #[test]
    fn healthy_teardown_reads_every_latch_and_ignores_unrelated_bits() {
        assert_teardown(0);
    }

    #[test]
    fn teardown_reports_each_single_stuck_latch() {
        for i in 0..REGISTERS.len() {
            assert_teardown(1 << i);
        }
    }

    #[test]
    fn teardown_reports_all_simultaneous_stuck_latches() {
        assert_teardown(u8::MAX);
    }
}
