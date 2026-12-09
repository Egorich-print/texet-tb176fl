//! The EBC bring-up as an **external consumer** sees it.
//!
//! `crates/platform-rk29/src/bringup.rs` carries the sequence and its
//! evidence; this file checks that sequence the way the hardware will see
//! it — through the [`Bus`] seam, on a fake bus that records every read and
//! write. No memory is touched, no device is needed.
//!
//! What is checked:
//!
//! * the **order** — clocks, then the bus mux, then the panel's power pins;
//! * the **values** — the active-low clock gate, the mux mask, and the level
//!   of each power pin;
//! * the **addresses** — the *physical* CRU/GRF/GPIO bases of this
//!   (MMU-less) firmware, not the factory kernel's virtual twins.

use texet_platform_rk29::bringup::{
    Block, Bus, CABC_ENABLE_GPIO, CRU_CLKGATE3_OFFSET, DCLK_EBOOK_GATE_BIT, EBC_MUX_MASK,
    EBC_PIN_MUX, GPIO_DDR_OFFSET, GPIO_DR_OFFSET, GRF_EBC_MUX_OFFSET, HCLK_EBOOK_GATE_BIT,
    PANEL_POWER_GPIO, VCOM_GPIO, boot_state_ops, bring_up, tear_down,
};
use texet_platform_rk29::clock;
use texet_platform_rk29::iomux;

/// A host-side bus: a register file per block plus a write log.
#[derive(Debug)]
struct FakeBus {
    // One register file per block. The array is indexed by the block's
    // discriminant, so it must have room for **every** block the enum names.
    regs: [[u32; 64]; 8],
    writes: Vec<(Block, u16, u32)>,
}

impl FakeBus {
    fn new() -> Self {
        FakeBus {
            regs: [[0; 64]; 8],
            writes: Vec::new(),
        }
    }

    /// Puts a value into the fake register file before the bring-up runs.
    fn seed(&mut self, block: Block, offset: u16, value: u32) {
        self.regs[block as usize][offset as usize / 4] = value;
    }

    /// Reads the fake register file after the bring-up ran.
    fn reg(&self, block: Block, offset: u16) -> u32 {
        self.regs[block as usize][offset as usize / 4]
    }

    /// The recorded writes, as `(block, offset, value)`.
    fn writes(&self) -> &[(Block, u16, u32)] {
        &self.writes
    }
}

impl Bus for FakeBus {
    fn read32(&mut self, block: Block, offset: u16) -> u32 {
        self.reg(block, offset)
    }

    fn write32(&mut self, block: Block, offset: u16, value: u32) {
        self.regs[block as usize][offset as usize / 4] = value;
        self.writes.push((block, offset, value));
    }
}

#[test]
fn the_bring_up_opens_the_clock_then_the_mux_then_the_power() {
    let mut bus = FakeBus::new();
    bring_up(&mut bus);

    // The blocks, in the order they are touched: CRU (the PLL's mode field,
    // then the pixel clock's selector, then the gates), the GRF (the bus mux
    // and then one field write per EBC pad), then the three GPIO ports of
    // the power pins.
    let mut expected_blocks = vec![
        Block::Cru, // MODE_CON — the general PLL leaves bypass
        Block::Cru, // CLKSEL16_CON — source and divider
        Block::Cru, // CLKGATE3_CON — the gates
        Block::Grf, // GRF[0xC0] — the bus mux
    ];
    let mut expected_registers = vec![
        (Block::Cru, clock::CRU_MODE_CON_OFFSET),
        (Block::Cru, clock::EBOOK_CLKSEL_OFFSET),
        (Block::Cru, CRU_CLKGATE3_OFFSET),
        (Block::Grf, GRF_EBC_MUX_OFFSET),
    ];
    // The pads' own function fields ride with the bus mux: one GRF write per
    // EBC pad, at the pad's register — the table is the expectation, so the
    // test cannot drift from `bringup::EBC_PIN_MUX` without failing.
    for &(port, pin) in EBC_PIN_MUX.iter() {
        expected_blocks.push(Block::Grf);
        expected_registers.push((
            Block::Grf,
            iomux::mux_offset(port, pin).expect("every EBC pad owns a function field"),
        ));
    }
    expected_blocks.extend_from_slice(&[
        Block::Gpio5, // GPIO 186 — the panel's power line
        Block::Gpio5,
        Block::Gpio4, // GPIO 152 — CABC enable
        Block::Gpio4,
        Block::Gpio6, // GPIO 209 — VCOM control
        Block::Gpio6,
    ]);
    // ...and each pin's direction register followed by its data register.
    expected_registers.extend_from_slice(&[
        (Block::Gpio5, GPIO_DDR_OFFSET),
        (Block::Gpio5, GPIO_DR_OFFSET),
        (Block::Gpio4, GPIO_DDR_OFFSET),
        (Block::Gpio4, GPIO_DR_OFFSET),
        (Block::Gpio6, GPIO_DDR_OFFSET),
        (Block::Gpio6, GPIO_DR_OFFSET),
    ]);

    let blocks: Vec<Block> = bus.writes().iter().map(|(b, _, _)| *b).collect();
    let registers: Vec<(Block, u16)> = bus.writes().iter().map(|(b, o, _)| (*b, *o)).collect();
    assert_eq!(blocks, expected_blocks);
    assert_eq!(registers, expected_registers);
}

#[test]
fn the_ebook_clock_is_pointed_at_the_general_pll_and_divided_to_eighty() {
    let mut bus = FakeBus::new();
    // The loader's tree, as the board's own timer measurement sees it:
    // GPLL = 24 MHz × 100 / 2 = 1.2 GHz, general mode = normal.
    let gpll = (99 << clock::PLL_FBDIV_SHIFT) | (1 << clock::PLL_POSTDIV_SHIFT);
    bus.seed(
        Block::Cru,
        clock::CRU_MODE_CON_OFFSET,
        clock::MODE_GENERAL_NORMAL << clock::MODE_GENERAL_SHIFT,
    );
    bus.seed(Block::Cru, clock::CRU_GPLL_CON_OFFSET, gpll);
    // Board68's own selector word: source 0 (codec_pll), divider 14 (÷15).
    bus.seed(Block::Cru, clock::EBOOK_CLKSEL_OFFSET, 0x0231_C01C);

    let report = bring_up(&mut bus);

    assert!(report.general_normal);
    assert_eq!(report.parent_hz, 1_200_000_000);
    assert_eq!(report.div_field, 14);
    assert_eq!(report.rate_hz, 80_000_000);
    // Only the source moved, 0 → 2 (general_pll); the divider was already
    // the one 80 MHz needs.
    assert_eq!(report.clksel_before, 0x0231_C01C);
    assert_eq!(report.clksel_after, 0x0231_D01C);
    assert_eq!(bus.reg(Block::Cru, clock::EBOOK_CLKSEL_OFFSET), 0x0231_D01C);
    // And no other field of the register moved.
    let others = !((clock::EBOOK_SOURCE_MASK << clock::EBOOK_SOURCE_SHIFT)
        | (clock::EBOOK_DIV_MASK << clock::EBOOK_DIV_SHIFT));
    assert_eq!(report.clksel_after & others, 0x0231_C01C & others);
}

#[test]
fn a_slower_general_pll_gets_a_smaller_divider() {
    let mut bus = FakeBus::new();
    // GPLL = 24 MHz × 100 / 2 / 2 = 600 MHz: ÷8 = 75 MHz is the first
    // divider that fits under 80, so the field is 7.
    let gpll = (99 << clock::PLL_FBDIV_SHIFT)
        | (1 << clock::PLL_POSTDIV_SHIFT)
        | (1 << clock::PLL_OD_SHIFT);
    bus.seed(
        Block::Cru,
        clock::CRU_MODE_CON_OFFSET,
        clock::MODE_GENERAL_NORMAL << clock::MODE_GENERAL_SHIFT,
    );
    bus.seed(Block::Cru, clock::CRU_GPLL_CON_OFFSET, gpll);

    let report = bring_up(&mut bus);

    assert_eq!(report.parent_hz, 600_000_000);
    assert_eq!(report.div_field, 7);
    assert_eq!(report.rate_hz, 75_000_000);
    assert_eq!(
        (report.clksel_after >> clock::EBOOK_DIV_SHIFT) & clock::EBOOK_DIV_MASK,
        7
    );
}

#[test]
fn a_bypassed_general_clock_gets_its_field_set_and_is_divided() {
    let mut bus = FakeBus::new();
    // Board69's own read-back: MODE_CON = 0x41 — the loader left the
    // general PLL **bypassed** (field 0 = SLOW), so the divider saw the
    // 24 MHz oscillator and every waveform phase ran 3.3× too long.
    bus.seed(Block::Cru, clock::CRU_MODE_CON_OFFSET, 0x41);
    // The loader's own GPLL word, as board69 read it: FBDIV 47, POSTDIV 1,
    // OD 0 -> 24 MHz × 48 / 2 = 576 MHz.
    let gpll = (47 << clock::PLL_FBDIV_SHIFT) | (1 << clock::PLL_POSTDIV_SHIFT);
    bus.seed(Block::Cru, clock::CRU_GPLL_CON_OFFSET, gpll);

    let report = bring_up(&mut bus);

    // The field was set to NORMAL, the rest of the word untouched: board69
    // read 0x41 (CPU normal, codec slow), the general field moves to 1.
    assert_eq!(report.mode, 0x41);
    assert_eq!(report.mode_after, 0x45);
    assert_eq!(bus.reg(Block::Cru, clock::CRU_MODE_CON_OFFSET), 0x45);
    // Now the PLL's word is what the divider sees.
    assert!(report.general_normal);
    assert_eq!(report.parent_hz, 576_000_000);
    // 576 / 8 = 72 MHz is the first divider that fits under 80.
    assert_eq!(report.div_field, 7);
    assert_eq!(report.rate_hz, 72_000_000);
}

#[test]
fn a_zeroed_pll_word_is_divided_from_the_oscillator() {
    let mut bus = FakeBus::new();
    // The degenerate word: FBDIV 0, POSTDIV 0 -> 24 MHz × 1 / 1. The field
    // is set the same way; the rate is simply the oscillator's.
    bus.seed(Block::Cru, clock::CRU_MODE_CON_OFFSET, 0x41);
    bus.seed(Block::Cru, clock::CRU_GPLL_CON_OFFSET, 0);

    let report = bring_up(&mut bus);

    assert!(report.general_normal);
    assert_eq!(report.parent_hz, clock::XIN_HZ);
    assert_eq!(report.div_field, 0);
    assert_eq!(report.rate_hz, 24_000_000);
}

#[test]
fn the_clock_gate_is_cleared_because_the_gate_is_active_low() {
    let mut bus = FakeBus::new();
    // A register full of ones: only the gate bit may change.
    bus.seed(Block::Cru, CRU_CLKGATE3_OFFSET, 0xFFFF_FFFF);
    bring_up(&mut bus);

    // The factory's `gate_mode` clears a bit to *enable* a clock, so the
    // gates are active low: 0 = running. The bring-up clears **the factory's
    // own eight**: 0, 1, 2 (the LCDC pair and its AXI port), 6 and 7
    // (`hclk_ebook`, `dclk_ebook`), 8, 9 and 21 (the display matrix and the
    // CPU's display port). Board65 cleared bit 6 alone and its frame never
    // completed.
    assert_eq!(
        bus.reg(Block::Cru, CRU_CLKGATE3_OFFSET),
        0xFFDF_FC38,
        "the factory's eight gates must be cleared, and nothing else may change"
    );
    assert_eq!(HCLK_EBOOK_GATE_BIT, 0x40);
    assert_eq!(DCLK_EBOOK_GATE_BIT, 0x80);
}

#[test]
fn the_mux_sets_exactly_the_two_ebc_bits() {
    let mut bus = FakeBus::new();
    bus.seed(Block::Grf, GRF_EBC_MUX_OFFSET, 0x1234_5678);
    bring_up(&mut bus);

    // The factory does `GRF[0xC0] |= 0x00C00000` — and nothing else.
    assert_eq!(bus.reg(Block::Grf, GRF_EBC_MUX_OFFSET), 0x12F4_5678);
    assert_eq!(EBC_MUX_MASK, 0x00C0_0000);
}

#[test]
fn the_power_lines_are_driven_to_the_factory_levels() {
    let mut bus = FakeBus::new();
    bring_up(&mut bus);

    // GPIO 186 — the panel's power line, active low: an output, driven low.
    let mask186 = 1u32 << PANEL_POWER_GPIO.pin;
    assert_eq!(bus.reg(Block::Gpio5, GPIO_DDR_OFFSET) & mask186, mask186);
    assert_eq!(bus.reg(Block::Gpio5, GPIO_DR_OFFSET) & mask186, 0);

    // GPIO 152 — CABC enable: an output, driven high (the factory's
    // `ebc_power_on`, kernel file 0x400DC).
    let mask152 = 1u32 << CABC_ENABLE_GPIO.pin;
    assert_eq!(bus.reg(Block::Gpio4, GPIO_DDR_OFFSET) & mask152, mask152);
    assert_eq!(bus.reg(Block::Gpio4, GPIO_DR_OFFSET) & mask152, mask152);

    // GPIO 209 — VCOM control: an output, driven high (file 0x40104).
    let mask209 = 1u32 << VCOM_GPIO.pin;
    assert_eq!(bus.reg(Block::Gpio6, GPIO_DDR_OFFSET) & mask209, mask209);
    assert_eq!(bus.reg(Block::Gpio6, GPIO_DR_OFFSET) & mask209, mask209);
}

#[test]
fn the_addresses_are_the_physical_ones_of_this_firmware() {
    // The factory kernel sees the CRU and the GRF through its MMU; this
    // firmware runs without one and must write the physical addresses.
    assert_eq!(Block::Cru.base(), 0x2000_0000);
    assert_eq!(Block::Grf.base(), 0x2000_8000);
    assert_eq!(Block::Cru.base() + CRU_CLKGATE3_OFFSET as u32, 0x2000_0068);
    assert_eq!(Block::Grf.base() + GRF_EBC_MUX_OFFSET as u32, 0x2000_80C0);

    // The factory's virtual twins — never written by this module.
    assert_ne!(Block::Cru.base(), 0xFED0_0000);
    assert_ne!(Block::Grf.base(), 0xFED0_8000);

    // The GPIO ports, from the factory's iomap rows.
    assert_eq!(Block::Gpio4.base(), 0x2003_C000);
    assert_eq!(Block::Gpio5.base(), 0x2008_C000);
    assert_eq!(Block::Gpio6.base(), 0x2003_E000);
}

#[test]
fn the_gpio_numbers_are_the_kernel_ones() {
    // The kernel numbers a pin `port * 32 + pin`; its own printk calls GPIO
    // 186 `RK29_PIN5_PD2` (port 5, bank D, pin 2 -> 5 * 32 + 26).
    assert_eq!(PANEL_POWER_GPIO.number, 186);
    assert_eq!(PANEL_POWER_GPIO.number, 5 * 32 + 26);
    assert_eq!(PANEL_POWER_GPIO.pin, 26);
    assert_eq!(PANEL_POWER_GPIO.block, Block::Gpio5);

    assert_eq!(CABC_ENABLE_GPIO.number, 152);
    assert_eq!(CABC_ENABLE_GPIO.number, 4 * 32 + 24);
    assert_eq!(CABC_ENABLE_GPIO.pin, 24);
    assert_eq!(CABC_ENABLE_GPIO.block, Block::Gpio4);

    assert_eq!(VCOM_GPIO.number, 209);
    assert_eq!(VCOM_GPIO.number, 6 * 32 + 17);
    assert_eq!(VCOM_GPIO.pin, 17);
    assert_eq!(VCOM_GPIO.block, Block::Gpio6);
}

#[test]
fn the_tear_down_is_the_mirror_of_the_bring_up() {
    let mut bus = FakeBus::new();
    bus.seed(Block::Cru, CRU_CLKGATE3_OFFSET, 0xFFFF_FFFF);
    bus.seed(Block::Grf, GRF_EBC_MUX_OFFSET, 0x1234_5678);
    bring_up(&mut bus);
    bus.writes.clear();
    tear_down(&mut bus);

    let blocks: Vec<Block> = bus.writes().iter().map(|(b, _, _)| *b).collect();
    assert_eq!(
        blocks,
        vec![
            Block::Gpio5, // the panel is powered down first
            Block::Gpio5,
            Block::Grf, // then the mux goes away
            Block::Gpio4,
            Block::Gpio4,
            Block::Gpio6,
            Block::Gpio6,
            Block::Cru, // and the clock is closed last
        ]
    );

    // The panel's power line is active low: high = off.
    let mask186 = 1u32 << PANEL_POWER_GPIO.pin;
    assert_eq!(bus.reg(Block::Gpio5, GPIO_DR_OFFSET) & mask186, mask186);
    // The mux bits are cleared, the rest of the register is untouched.
    assert_eq!(bus.reg(Block::Grf, GRF_EBC_MUX_OFFSET), 0x1234_5678);
    // The clock gate is closed by setting its (active-low) bit.
    assert_eq!(bus.reg(Block::Cru, CRU_CLKGATE3_OFFSET), 0xFFFF_FFFF);
    // Both control lines are low again.
    assert_eq!(
        bus.reg(Block::Gpio4, GPIO_DR_OFFSET) & (1u32 << CABC_ENABLE_GPIO.pin),
        0
    );
    assert_eq!(
        bus.reg(Block::Gpio6, GPIO_DR_OFFSET) & (1u32 << VCOM_GPIO.pin),
        0
    );
}

#[test]
fn the_boot_state_is_the_state_the_factory_answers_the_chip_in() {
    // The factory's own boot log is the proof of the order: the panel's
    // power line goes low at 0.563 s (`rk29_backlight_io_init`, file
    // `0x404A8`), the EBC's bus mux is set at 0.895 s (`ebc_io_init`, file
    // `0x40078`), the CABC line is driven low at boot (`rk29_fb_io_init`,
    // file `0x402D4`) — and the TPS65185 answers at **1.105 s**.
    //
    // A probe that asks the chip without this state asks a chip that is not
    // in the state the factory's chip was in, and a chip whose supply is not
    // up does not answer at all: the controller starts the address phase,
    // the clock never rises, the phase never ends.
    let mut bus = FakeBus::new();
    for op in boot_state_ops() {
        op.apply(&mut bus);
    }

    // GPIO 186 — the panel's power line, active low: an output, driven low.
    // This is the line the probe was missing.
    let mask186 = 1u32 << PANEL_POWER_GPIO.pin;
    assert_eq!(bus.reg(Block::Gpio5, GPIO_DDR_OFFSET) & mask186, mask186);
    assert_eq!(
        bus.reg(Block::Gpio5, GPIO_DR_OFFSET) & mask186,
        0,
        "the panel's power line must be low — that is the factory's boot state"
    );

    // GPIO 152 — the CABC enable: an output, driven **low** (the factory's
    // boot state; `ebc_power_on` drives it high, and a probe does not power
    // the EBC up).
    let mask152 = 1u32 << CABC_ENABLE_GPIO.pin;
    assert_eq!(bus.reg(Block::Gpio4, GPIO_DDR_OFFSET) & mask152, mask152);
    assert_eq!(bus.reg(Block::Gpio4, GPIO_DR_OFFSET) & mask152, 0);

    // And the EBC's bus mux, exactly as `ebc_io_init` leaves it.
    assert_eq!(bus.reg(Block::Grf, GRF_EBC_MUX_OFFSET), EBC_MUX_MASK);

    // The EBC's **clock** is deliberately not opened: nothing the TPS65185
    // does depends on the EBC's bus clock, and the probe does not touch the
    // EBC at all.
    assert!(
        !bus.writes()
            .iter()
            .any(|(b, o, _)| *b == Block::Cru && *o == CRU_CLKGATE3_OFFSET),
        "the boot state must not touch the EBC's clock gate"
    );

    // And it does not drive the VCOM control line: the rail's own driver
    // does that, in the factory's order (the enable line, then the VCOM
    // line).
    assert!(
        !bus.writes()
            .iter()
            .any(|(b, o, _)| *b == Block::Gpio6 && *o == GPIO_DR_OFFSET),
        "the boot state must not drive the rail's own pins"
    );
}
