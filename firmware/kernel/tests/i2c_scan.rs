//! The I²C **bus scan**: the order it runs in, and the report it writes.
//!
//! These are **host** tests: the board is a fake that records what it was
//! asked to do, and nothing here touches MMIO — so nothing here can touch the
//! board.
//!
//! # How this file is compiled
//!
//! The file is a **module of the library**, not a standalone integration
//! test: `src/i2c_scan.rs` pulls it in with
//! `#[path = "../tests/i2c_scan.rs"]`, so `cargo test --lib` — the gate that
//! actually runs (`scripts/check-kernel-tests.sh`) — executes it.

use crate::i2c_scan::{
    BUSES, CONTROL_ADDRESS, Pads, SETTLE_LADDER_MS, ScanDelay, ScanError, ScanTarget, pad_name,
    scan, snapshot,
};
use texet_platform_rk29::i2c::{I2cError, I2cSnapshot};

use std::string::String;
use std::vec::Vec;

/// One thing the scan did.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Step {
    /// The bus's gate was read.
    GateRead(u8),
    /// The bus's gate was opened.
    GateOpened(u8),
    /// The bus's pads were muxed.
    Muxed(u8),
    /// The GPIO DR/DDR/EXT words were read.
    StateRead(u8),
    /// The controller was brought up on this bus.
    BroughtUp(u8),
    /// An address-only probe on this bus.
    Probed(u8, u8),
    /// The chip's power edge.
    Edge(u8),
}

/// A bus, as a fake.
#[derive(Debug)]
struct FakeTarget {
    /// The bus this fake is.
    index: u8,
    /// What the fake records.
    steps: Vec<Step>,
    /// The gate's state before the scan opens it.
    gate_open: bool,
    /// Whether the gate **opens** when the scan asks it to.
    gate_opens: bool,
    /// The answer the probe gives: `None` means "every address answers".
    answer: Option<Result<(), I2cError>>,
    /// The answer the **control** address gives.
    control_answer: Option<Result<(), I2cError>>,
    /// The controller's registers, as the fake reports them.
    registers: I2cSnapshot,
    /// Whether the pads are muxed.
    muxable: bool,
    /// The pads' live levels.
    levels: (bool, bool),
    /// The GPIO port's raw DR/DDR/EXT words.
    gpio_state: (u32, u32, u32),
    /// Whether the power edge works.
    edge_fails: bool,
}

impl FakeTarget {
    /// A bus whose gate is closed and whose chip answers.
    fn new(index: u8) -> Self {
        FakeTarget {
            index,
            steps: Vec::new(),
            gate_open: false,
            gate_opens: true,
            answer: None,
            control_answer: None,
            registers: I2cSnapshot::default(),
            muxable: true,
            levels: (true, true),
            gpio_state: (0, 0, 0xC0),
            edge_fails: false,
        }
    }
}

impl ScanTarget for FakeTarget {
    fn spec(&self) -> &'static crate::i2c_scan::BusSpec {
        &BUSES[self.index as usize]
    }

    fn gate_open(&mut self) -> bool {
        self.steps.push(Step::GateRead(self.index));
        self.gate_open
    }

    fn open_gate(&mut self) {
        self.steps.push(Step::GateOpened(self.index));
        self.gate_open = self.gate_opens;
    }

    fn mux_pads(&mut self) -> Option<(u32, u32, u32, u32)> {
        if !self.muxable {
            return None;
        }
        self.steps.push(Step::Muxed(self.index));
        Some((0, 0, 1, 1))
    }

    fn pull_bits(&mut self) -> Option<(bool, bool)> {
        Some((false, false))
    }

    fn live_levels(&mut self) -> Option<(bool, bool)> {
        Some(self.levels)
    }

    fn gpio_state(&mut self) -> Option<(u32, u32, u32)> {
        self.steps.push(Step::StateRead(self.index));
        Some(self.gpio_state)
    }

    fn bring_up(&mut self) -> Result<(), I2cError> {
        self.steps.push(Step::BroughtUp(self.index));
        Ok(())
    }

    fn probe(&mut self, addr: u8) -> Result<(), I2cError> {
        self.steps.push(Step::Probed(self.index, addr));
        if addr == CONTROL_ADDRESS {
            return self.control_answer.unwrap_or(Ok(()));
        }
        self.answer.unwrap_or(Ok(()))
    }

    fn registers(&mut self) -> I2cSnapshot {
        self.registers
    }

    fn power_edge(&mut self, delay: &mut dyn ScanDelay) -> Result<(), ScanError> {
        self.steps.push(Step::Edge(self.index));
        if self.edge_fails {
            return Err(ScanError::Gpio);
        }
        delay.wait_ms(110);
        Ok(())
    }
}

/// A delay that records what it was asked to wait for, and waits for nothing
/// — the host has no tick to wait on.
#[derive(Debug, Default)]
struct FakeDelay {
    /// Every wait, in order.
    waits: Vec<u32>,
}

impl ScanDelay for FakeDelay {
    fn wait_ms(&mut self, ms: u32) {
        self.waits.push(ms);
    }
}

/// The four buses, as fakes.
fn targets() -> Vec<FakeTarget> {
    (0..BUSES.len() as u8).map(FakeTarget::new).collect()
}

/// The scan's report.
fn run(targets: &mut [FakeTarget]) -> (String, FakeDelay) {
    let mut out = String::new();
    let mut delay = FakeDelay::default();
    scan(targets, &mut out, &mut delay);
    (out, delay)
}

/// The bus table is the board's own live map (`E-181`, `E-184`) — the bases,
/// the gate ids and the devices.
#[test]
fn the_bus_table_is_the_board_s_own_map() {
    assert_eq!(BUSES.len(), 4);

    assert_eq!(BUSES[0].base, 0x2002_C000);
    assert_eq!(BUSES[0].gate_id, 26);
    assert_eq!(BUSES[0].devices, &[(0x51, "rtc")]);

    assert_eq!(BUSES[1].base, 0x2005_4000);
    assert_eq!(BUSES[1].gate_id, 76);
    assert_eq!(BUSES[1].devices, &[(0x68, "tps65185"), (0x3D, "encrypt")]);

    assert_eq!(BUSES[2].base, 0x2005_8000);
    assert_eq!(BUSES[2].gate_id, 77);
    assert_eq!(BUSES[2].devices, &[(0x71, "touch")]);

    assert_eq!(BUSES[3].base, 0x2005_C000);
    assert_eq!(BUSES[3].gate_id, 78);
    assert_eq!(BUSES[3].devices, &[(0x5B, "act8931")]);
}

/// The pads and their functions come from the factory's own board init
/// (`research/unknown-aspects-wave2/PIN-MUX.md` §4) — and `i2c-0` has no
/// factory call site at all, so its pads are **not** muxed (`ADR-0009`).
#[test]
fn the_pads_are_the_factory_s_own() {
    let i2c0 = BUSES[0].pads.expect("the pads");
    assert_eq!(i2c0.port, 2);
    assert_eq!(i2c0.sda, 14);
    assert_eq!(i2c0.scl, 15);
    assert_eq!(i2c0.function, None, "i2c-0's function is not known");

    let i2c1 = BUSES[1].pads.expect("the pads");
    assert_eq!(i2c1.port, 1);
    assert_eq!(i2c1.sda, 6);
    assert_eq!(i2c1.scl, 7);
    assert_eq!(i2c1.function, Some(1));

    let i2c2 = BUSES[2].pads.expect("the pads");
    assert_eq!(i2c2.port, 5);
    assert_eq!(i2c2.sda, 27);
    assert_eq!(i2c2.scl, 28);
    assert_eq!(i2c2.function, Some(1));

    let i2c3 = BUSES[3].pads.expect("the pads");
    assert_eq!(i2c3.port, 2);
    assert_eq!(i2c3.sda, 12);
    assert_eq!(i2c3.scl, 13);
    assert_eq!(i2c3.function, Some(2));
}

/// The pad's name is the factory's own: `GPIO<port><bank><pin>`, with the
/// bank letter `a`…`d` for the four groups of eight.
#[test]
fn the_pad_names_are_the_factory_s_convention() {
    assert_eq!(pad_name(1, 6), "1a6");
    assert_eq!(pad_name(1, 7), "1a7");
    assert_eq!(pad_name(2, 12), "2b4");
    assert_eq!(pad_name(2, 13), "2b5");
    assert_eq!(pad_name(2, 14), "2b6");
    assert_eq!(pad_name(2, 15), "2b7");
    assert_eq!(pad_name(5, 27), "5d3");
    assert_eq!(pad_name(5, 28), "5d4");
}

/// The scan asks **every** bus, and it asks the bus's own devices **and** the
/// control address — the control is what says whether the controller itself
/// works.
#[test]
fn every_bus_is_probed_at_its_devices_and_at_the_control() {
    let mut targets = targets();
    let (out, _) = run(&mut targets);

    for (index, spec) in BUSES.iter().enumerate() {
        for (addr, _) in spec.devices {
            assert!(
                out.contains(&format!("scan: b{index} probe {addr:02x} ")),
                "bus {index} was not probed at {addr:02x}"
            );
        }
        assert!(
            out.contains(&format!(
                "scan: b{index} probe {CONTROL_ADDRESS:02x} control"
            )),
            "bus {index} was not probed at the control address"
        );
    }
}

/// The order is the one the report reads in: the map, the gate, the pads,
/// then the probes — and the controller is brought up **before every probe**,
/// because a probe that hung leaves the controller busy.
#[test]
fn the_controller_is_brought_up_before_every_probe() {
    let mut targets = targets();
    run(&mut targets);

    let steps = &targets[1].steps;
    let mut brought_up = 0;
    for step in steps {
        match step {
            Step::BroughtUp(_) => brought_up += 1,
            Step::Probed(_, _) => {
                assert!(brought_up > 0, "a probe ran before the controller was up");
                brought_up -= 1;
            }
            _ => {}
        }
    }
    assert_eq!(brought_up, 0, "every bring-up was followed by a probe");
}

/// The gate is opened **before** anything is asked of the controller, and a
/// gate that could not be opened stops the bus there.
#[test]
fn a_closed_gate_stops_the_bus() {
    let mut targets = targets();
    // The gate refuses to open on bus 0.
    targets[0].gate_opens = false;
    let (out, _) = run(&mut targets);

    assert!(out.contains("scan: b0 gate open=no->no"));
    assert!(out.contains("scan: b0 skipped: gate closed"));
    assert!(
        !out.contains("scan: b0 probe"),
        "a bus with a closed gate is not probed"
    );
    // The other buses are not touched by it.
    assert!(out.contains("scan: b1 probe"));
}

/// The report's lines stay **under 40 bytes** — the console adapter's reads
/// are ~40 bytes, and a longer line loses its tail at the boundary (`E-279`).
#[test]
fn every_line_of_the_report_is_under_forty_bytes() {
    let mut targets = targets();
    let (out, _) = run(&mut targets);

    for line in out.lines() {
        assert!(
            line.len() < 40,
            "the line is {} bytes long: {line:?}",
            line.len()
        );
    }
}

/// The report says **what** the probe answered — and a hang and a refusal are
/// different words, because they are different facts (`E-309`).
#[test]
fn the_report_names_the_answer() {
    let mut targets = targets();
    targets[1].answer = Some(Err(I2cError::Timeout));
    targets[1].control_answer = Some(Err(I2cError::Nack));
    targets[2].answer = Some(Err(I2cError::Nack));
    let (out, _) = run(&mut targets);

    assert!(out.contains("scan: b1 probe 68 tps65185 -> timeout"));
    assert!(out.contains("scan: b1 probe 7f control -> nack"));
    assert!(out.contains("scan: b2 probe 71 touch -> nack"));
}

/// The controller's own registers follow every probe — they are what tells a
/// **hung** phase (busy, no NACK, no event) from a **refused** one.
#[test]
fn the_registers_follow_every_probe() {
    let mut targets = targets();
    targets[1].registers = I2cSnapshot {
        enable: 0x0000_0021,
        status: 0x0000_0001,
        events: 0x0000_0000,
        cmd: 0x0000_0005,
        ctrl: 0x0000_000C,
    };
    let (out, _) = run(&mut targets);

    assert!(out.contains("scan: b1 st=1 ev=0 cmd=5 ctrl=c"));
}

/// The **power edge** and the settle ladder happen on the bus the chip is on
/// — and only there: the edge clears the chip's registers, so it comes after
/// every read-only probe.
#[test]
fn the_power_edge_and_the_ladder_are_on_the_chip_s_bus_only() {
    let mut targets = targets();
    let (out, delay) = run(&mut targets);

    // The edge is on bus 1 and nowhere else.
    assert!(targets[1].steps.contains(&Step::Edge(1)));
    assert!(!targets[0].steps.contains(&Step::Edge(0)));
    assert!(!targets[2].steps.contains(&Step::Edge(2)));
    assert!(!targets[3].steps.contains(&Step::Edge(3)));

    // The ladder's waits are the ones the module names.
    assert!(out.contains("scan: b1 settle=0ms -> ok"));
    assert!(out.contains("scan: b1 settle=100ms -> ok"));
    assert!(out.contains("scan: b1 settle=400ms -> ok"));
    assert!(out.contains("scan: b1 settle=1400ms -> ok"));

    // And the waits themselves are the ladder's.
    let ladder: Vec<u32> = delay
        .waits
        .iter()
        .copied()
        .filter(|ms| SETTLE_LADDER_MS.contains(ms))
        .collect();
    assert_eq!(ladder, SETTLE_LADDER_MS.to_vec());
}

/// The ladder's waits are **cumulative**: the report says how long the chip
/// has had, not how long the last step waited.
#[test]
fn the_ladder_reports_the_cumulative_wait() {
    let mut targets = targets();
    let (out, _) = run(&mut targets);

    let mut waited = 0;
    for step in SETTLE_LADDER_MS {
        waited += step;
        assert!(
            out.contains(&format!("scan: b1 settle={waited}ms -> ok")),
            "the ladder does not report the cumulative wait"
        );
    }
}

/// The **live** pad levels are in the report — they are what says whether the
/// bus is held down by a device.
#[test]
fn the_live_levels_are_in_the_report() {
    let mut targets = targets();
    targets[1].levels = (false, true);
    let (out, _) = run(&mut targets);

    assert!(out.contains("scan: b1 lvl high sda=0 scl=1"));
}

/// Board19 carries the missing factory comparison: the complete GPIO words are
/// visible, not only two decoded EXT_PORT bits (`E-359`).
#[test]
fn the_gpio_dr_ddr_and_ext_words_are_in_the_report() {
    let mut targets = targets();
    targets[1].gpio_state = (0x40, 0x80, 0x40);
    let (out, _) = run(&mut targets);

    assert!(out.contains("scan: b1 dr=00000040 ddr=00000080"));
    assert!(out.contains("scan: b1 ext=00000040"));
}

/// The snapshot is taken before the controller is reset or an address phase is
/// started. Otherwise the observation would not describe the bus's initial
/// state and could hide the cause of the first timeout.
#[test]
fn the_gpio_snapshot_precedes_every_controller_transaction() {
    let mut targets = targets();
    run(&mut targets);

    for target in targets {
        let state = target
            .steps
            .iter()
            .position(|step| *step == Step::StateRead(target.index))
            .expect("the GPIO state was read");
        let first_transaction = target
            .steps
            .iter()
            .position(|step| matches!(step, Step::BroughtUp(_) | Step::Probed(_, _)))
            .expect("the bus was probed");
        assert!(
            state < first_transaction,
            "bus {} was probed first",
            target.index
        );
    }
}

/// A bus whose pads are **not** muxed says so — a probe with the pads still
/// as GPIOs says nothing about the chip.
#[test]
fn a_bus_without_a_known_function_is_not_muxed() {
    let mut targets = targets();
    // Bus 0's pads have no known function.
    targets[0].muxable = false;
    let (out, _) = run(&mut targets);

    assert!(out.contains("scan: b0 pads=2b6/2b7 fn=? no-mux"));
    assert!(!out.contains("scan: b0 fn "));
    assert!(
        !targets[0].steps.contains(&Step::Muxed(0)),
        "the pads of a bus without a known function are left alone"
    );
    // The buses whose function **is** known are muxed.
    assert!(targets[1].steps.contains(&Step::Muxed(1)));
    assert!(out.contains("scan: b1 pads=1a6/1a7 fn 0/0->1/1"));
}

/// The pull bits are reported **as they are** — this kernel does not write
/// the pull register: the factory does not write it for these pads, and its
/// encoding is the opposite of what the bit looks like (`E-309(d)`).
#[test]
fn the_pull_bits_are_read_and_not_written() {
    let mut targets = targets();
    let (out, _) = run(&mut targets);

    assert!(out.contains("scan: b1 pull set sda=0 scl=0"));
}

/// The scan's own map line says the base and the gate — the two numbers a
/// reader needs to place the bus in the SoC.
#[test]
fn the_map_line_names_the_base_and_the_gate() {
    let mut targets = targets();
    let (out, _) = run(&mut targets);

    assert!(out.contains("scan: b0 base=2002c000 gate=5c/26"));
    assert!(out.contains("scan: b1 base=20054000 gate=64/12"));
    assert!(out.contains("scan: b2 base=20058000 gate=64/13"));
    assert!(out.contains("scan: b3 base=2005c000 gate=64/14"));
}

/// The control address is in the **reserved** range, so nothing answers it —
/// which is the whole point of it.
#[test]
fn the_control_address_is_reserved() {
    // 0x7F is the top of the reserved 0x70..=0x7F window; the assertion is
    // on the constant because that is what the scan sends.
    assert_eq!(CONTROL_ADDRESS, 0x7F);
}

/// The scan's own table and the platform's must agree about the bases — one
/// place that names a controller's address, one fact.
#[test]
fn the_bases_are_the_platform_crate_s_own() {
    use texet_platform_rk29::i2c::{
        I2C0_PHYS_BASE, I2C1_PHYS_BASE, I2C2_PHYS_BASE, I2C3_PHYS_BASE,
    };
    assert_eq!(BUSES[0].base, I2C0_PHYS_BASE);
    assert_eq!(BUSES[1].base, I2C1_PHYS_BASE);
    assert_eq!(BUSES[2].base, I2C2_PHYS_BASE);
    assert_eq!(BUSES[3].base, I2C3_PHYS_BASE);
}

/// The gate ids are the ones the platform crate's own clock map computes the
/// register and the bit from.
#[test]
fn the_gate_ids_are_the_platform_crate_s_own() {
    use texet_platform_rk29::clock::{gate_bit, gate_register_offset};
    for spec in BUSES.iter() {
        assert_eq!(
            gate_register_offset(spec.gate_id),
            match spec.index {
                0 => 0x5C,
                1 => 0x64,
                2 => 0x64,
                3 => 0x64,
                _ => unreachable!(),
            }
        );
        assert_eq!(
            gate_bit(spec.gate_id),
            1 << match spec.index {
                0 => 26,
                1 => 12,
                2 => 13,
                3 => 14,
                _ => unreachable!(),
            }
        );
    }
}

/// The scan's own bus table and the pads it names must not drift apart: the
/// pads' function is `Some` **only** where the factory names one.
#[test]
fn only_the_buses_with_a_factory_function_are_muxed() {
    let muxed: Vec<u8> = BUSES
        .iter()
        .filter(|spec| {
            spec.pads
                .map(|pads: Pads| pads.function.is_some())
                .unwrap_or(false)
        })
        .map(|spec| spec.index)
        .collect();
    assert_eq!(muxed, vec![1, 2, 3]);
}

/// The early snapshot must be **read-only**: no mux, no gate, no probe.
#[test]
fn the_early_snapshot_reads_without_touching_the_bus() {
    let mut targets = [FakeTarget::new(1), FakeTarget::new(2)];
    targets[0].gpio_state = (0, 0x20, 0xfe7f205f);
    targets[0].levels = (false, false);
    let mut out = String::new();
    snapshot(&mut targets, &mut out);
    assert!(out.contains("snapshot: begin"));
    assert!(out.contains("snapshot: end"));
    assert!(out.contains("dr=00000000 ddr=00000020"));
    assert!(out.contains("ext=fe7f205f"));
    assert!(out.contains("lvl high sda=0 scl=0"));
    for target in &targets {
        assert_eq!(
            target.steps,
            vec![Step::StateRead(target.index)],
            "the snapshot touched the bus: {:?}",
            target.steps
        );
    }
}
