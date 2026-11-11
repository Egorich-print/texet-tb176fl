//! The GRF pin mux as an **external consumer** sees it.
//!
//! `crates/platform-rk29/src/iomux.rs` carries the map and its evidence;
//! this file checks it the way the hardware will see it — through the
//! [`GrfBus`] seam, on a fake GRF that records every read and write. No
//! memory is touched, no device is needed.
//!
//! What is checked:
//!
//! * the **addresses** — the *physical* GRF addresses of the iomux
//!   registers, and the fact that a pad with no function field has none;
//! * the **bit pattern** — the exact two bits a mux write touches, and that
//!   nothing else in the register moves;
//! * the **reset default** — that every function field comes out of reset
//!   holding the GPIO function.

use texet_platform_rk29::iomux::{
    FIELD_MASK, FUNCTION_GPIO, GRF_BASE, GRF_SIZE, MUX_BANKS, MUX_FIRST_OFFSET, RESET_VALUE,
    field_mask, field_shift, mux_bank, pull_offset, read_function, register_address,
    reset_function, set_function, set_pull_up,
};

/// A host-side GRF: a register file plus a log of every access.
#[derive(Debug)]
struct FakeGrf {
    regs: [u32; 64],
    writes: Vec<(u16, u32)>,
}

impl FakeGrf {
    fn new() -> Self {
        FakeGrf {
            regs: [0; 64],
            writes: Vec::new(),
        }
    }

    /// Puts a value into the fake register file before the write.
    fn seed(&mut self, offset: u16, value: u32) {
        self.regs[offset as usize / 4] = value;
    }

    /// Reads the fake register file afterwards.
    fn reg(&self, offset: u16) -> u32 {
        self.regs[offset as usize / 4]
    }

    /// The recorded writes, as `(offset, value)`.
    fn writes(&self) -> &[(u16, u32)] {
        &self.writes
    }
}

impl texet_platform_rk29::iomux::GrfBus for FakeGrf {
    fn read32(&mut self, offset: u16) -> u32 {
        self.reg(offset)
    }

    fn write32(&mut self, offset: u16, value: u32) {
        self.regs[offset as usize / 4] = value;
        self.writes.push((offset, value));
    }
}

/// The five pins this mission drives, as `(port, pin)`.
///
/// GPIO 186 — the panel's power line; GPIO 152 — CABC enable; GPIO 209 —
/// VCOM control; GPIO 217 — the VCOM rail's enable; GPIO 199 — the power
/// key.
const PANEL_PINS: [(u8, u8); 5] = [(5, 26), (4, 24), (6, 17), (6, 25), (6, 7)];

#[test]
fn the_iomux_registers_are_the_ones_the_factory_uses() {
    // The factory's mux table (file 0x4DF3D0) points at 0xFED08048 ..
    // 0xFED08074 — twelve registers, two per port for ports 0..=5.
    let offsets: Vec<u16> = MUX_BANKS.iter().map(|b| b.offset).collect();
    assert_eq!(
        offsets,
        vec![
            0x48, 0x4C, // GPIO0L, GPIO0H
            0x50, 0x54, // GPIO1L, GPIO1H
            0x58, 0x5C, // GPIO2L, GPIO2H
            0x60, 0x64, // GPIO3L, GPIO3H
            0x68, 0x6C, // GPIO4L, GPIO4H
            0x70, 0x74, // GPIO5L, GPIO5H
        ]
    );
    assert_eq!(MUX_FIRST_OFFSET, 0x48);
    assert_eq!(MUX_BANKS.len(), 12);

    // The physical GRF of this MMU-less firmware — not the factory's
    // virtual twin.
    assert_eq!(GRF_BASE, 0x2000_8000);
    assert_eq!(GRF_SIZE, 0x4000);
    assert_ne!(GRF_BASE, 0xFED0_8000);
}

#[test]
fn the_panel_pins_resolve_to_the_verified_grf_addresses() {
    // GPIO 186 — the panel's power line (port 5, pin 26) — is `GPIO5_D2`:
    // GRF + 0x74, field at bit 20.
    assert_eq!(register_address(5, 26), Some(0x2000_8074));
    assert_eq!(field_shift(26), 20);
    assert_eq!(field_mask(26), 0x0030_0000);

    // GPIO 152 — CABC enable (port 4, pin 24) — is `GPIO4_D0`: GRF + 0x6c,
    // field at bit 16.
    assert_eq!(register_address(4, 24), Some(0x2000_806C));
    assert_eq!(field_shift(24), 16);
    assert_eq!(field_mask(24), 0x0003_0000);

    // The three port-6 pads have **no** function field at all: port 6 has
    // no iomux register on this SoC.
    assert_eq!(register_address(6, 17), None); // GPIO 209 — VCOM control
    assert_eq!(register_address(6, 25), None); // GPIO 217 — VCOM rail
    assert_eq!(register_address(6, 7), None); // GPIO 199 — the power key
    assert_eq!(mux_bank(6, 0), None);
    assert_eq!(mux_bank(6, 31), None);

    // GPIO4_A0 — the loader's recovery key — is one of the flash-dedicated
    // pads of `GPIO4L`: no field, nothing to mux.
    assert_eq!(register_address(4, 0), None);
    assert_eq!(mux_bank(4, 0), None);
    assert!(mux_bank(4, 5).is_some()); // GPIO4_A5 does have one
}

#[test]
fn a_mux_write_touches_exactly_the_two_bits_of_the_field() {
    let mut bus = FakeGrf::new();
    // A register full of ones: only the pin's own two bits may change.
    bus.seed(0x74, 0xFFFF_FFFF);

    // GPIO 186 -> function 1 (the factory's `GPIO5H_PWM1`): the two bits of
    // the field hold `01`, every other bit of the register stands still.
    assert!(set_function(&mut bus, 5, 26, 1));
    assert_eq!(bus.writes(), &[(0x74, 0xFFDF_FFFF)]);
    assert_eq!(bus.reg(0x74) & 0x0030_0000, 0x0010_0000);

    // ... and back to the GPIO function. The field now reads 0; the rest of
    // the register stands still.
    assert!(set_function(&mut bus, 5, 26, FUNCTION_GPIO));
    assert_eq!(bus.reg(0x74), 0xFFCF_FFFF);
    assert_eq!(read_function(&mut bus, 5, 26), Some(FUNCTION_GPIO));
}

#[test]
fn a_mux_write_keeps_the_neighbouring_fields_intact() {
    let mut bus = FakeGrf::new();
    // GPIO5_C1 (bit 2) and GPIO5_D2 (bit 20) live in the same register.
    bus.seed(0x74, 0);

    assert!(set_function(&mut bus, 5, 26, 2)); // UART1_SIR_IN
    assert_eq!(bus.reg(0x74), 0x0020_0000);

    // GPIO5_C1 is untouched.
    assert_eq!(read_function(&mut bus, 5, 17), Some(0));
    assert_eq!(read_function(&mut bus, 5, 26), Some(2));
}

#[test]
fn a_pad_without_a_function_field_is_never_written() {
    let mut bus = FakeGrf::new();

    // The three port-6 pads of the panel and the power key.
    for (port, pin) in PANEL_PINS.iter().filter(|(p, _)| *p == 6) {
        assert!(!set_function(&mut bus, *port, *pin, FUNCTION_GPIO));
    }
    // GPIO4_A0, the loader's recovery key.
    assert!(!set_function(&mut bus, 4, 0, FUNCTION_GPIO));

    assert!(bus.writes().is_empty(), "nothing may be written");
}

#[test]
fn a_function_that_does_not_fit_the_field_is_refused() {
    let mut bus = FakeGrf::new();
    assert!(!set_function(&mut bus, 5, 26, 4));
    assert!(bus.writes().is_empty());
}

#[test]
fn the_reset_default_of_every_field_is_the_gpio_function() {
    // Every pad that owns a function field comes out of reset holding
    // function 0, and function 0 is the GPIO.
    assert_eq!(RESET_VALUE, 0);
    assert_eq!(RESET_VALUE, FUNCTION_GPIO);

    for bank in MUX_BANKS {
        for pin in bank.first_pin..=bank.last_pin {
            assert_eq!(
                reset_function(bank.port, pin),
                Some(FUNCTION_GPIO),
                "{} pin {} must reset to GPIO",
                bank.name,
                pin
            );
        }
    }

    // The pads the panel cares about, one by one.
    assert_eq!(reset_function(5, 26), Some(FUNCTION_GPIO)); // GPIO 186
    assert_eq!(reset_function(4, 24), Some(FUNCTION_GPIO)); // GPIO 152
    assert_eq!(reset_function(6, 17), None); // GPIO 209 — no field at all
    assert_eq!(reset_function(6, 25), None); // GPIO 217 — no field at all
    assert_eq!(reset_function(6, 7), None); // GPIO 199 — no field at all
}

#[test]
fn the_field_is_two_bits_wide() {
    assert_eq!(FIELD_MASK, 0b11);
    assert_eq!(field_shift(0), 0);
    assert_eq!(field_shift(7), 14);
    assert_eq!(field_shift(8), 16);
    assert_eq!(field_shift(15), 30);
    assert_eq!(field_shift(16), 0);
    assert_eq!(field_shift(26), 20);
    assert_eq!(field_shift(31), 30);
}

#[test]
fn a_pull_up_clears_the_bit_the_way_the_factory_does() {
    // The factory's `rk29_gpiolib_PullUpDown` (file `0x1E4510`) branches on its
    // third argument: `set == 0` **sets** the bit, `set != 0` **clears** it.
    // The argument is the caller's request, and the factory's own touch
    // driver asks for a pull-up with the value 1 (`gpio_pull_updown(2, 1)`,
    // file `0x27EBE4`) — so a pull-up **clears** the bit.
    //
    // ⇒ a driver that *sets* the bit for a pull-up asks for a pull-**down**,
    // and a pull-down on SCL is a bus whose clock can never rise.
    let mut grf = FakeGrf::new();

    // The port's pull register is at `GRF + (port + 30) * 4` — port 1's is
    // at `+0x7C`.
    grf.seed(0x7C, 0xE0);

    set_pull_up(&mut grf, 1, 6, true);
    assert_eq!(
        grf.reg(0x7C),
        0xA0,
        "a pull-up must clear the bit, not set it"
    );

    // And a pull-down sets it.
    let mut grf = FakeGrf::new();
    grf.seed(0x7C, 0xA0);
    set_pull_up(&mut grf, 1, 6, false);
    assert_eq!(grf.reg(0x7C), 0xE0, "a pull-down must set the bit");

    // The register's address is the factory's: `GRF + 0x78` for port 0,
    // `+0x7C` for port 1.
    assert_eq!(pull_offset(0), Some(0x78));
    assert_eq!(pull_offset(1), Some(0x7C));
    assert_eq!(pull_offset(6), Some(0x90));
    assert_eq!(pull_offset(7), None);
}
