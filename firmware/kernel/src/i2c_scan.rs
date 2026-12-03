//! The I²C **bus scan**: four controllers, one question each.
//!
//! # The question
//!
//! Our VCOM probe's transaction **hangs** on the board: the controller says
//! *busy*, the **NACK** bit is clear and **no event** ever arrives
//! (`st=0x01`, `ev=0x00`, `E-309`). A chip that is there and refuses would
//! say **NACK** — a chip that is not in a state to answer says exactly what
//! the board said. One probe cannot tell those apart, because one probe asks
//! one question.
//!
//! The scan asks **each controller** the question, with three things the
//! single probe could not separate:
//!
//! * **the address phase alone** — a probe with **no data byte**
//!   (`S addr P`) writes nothing to any chip, so it is safe on any bus, and
//!   it says whether the controller can complete *a* phase at all;
//! * **a control address** — `0x7F` is in the reserved range, so nothing
//!   answers it. A **NACK** there is the proof that the controller works and
//!   that the bus reaches its wires; a **hang** there is the proof that the
//!   controller itself is the problem;
//! * **the live pad levels** (`EXT_PORT`) — whether SDA and SCL are actually
//!   high. A bus that is held low by a device cannot raise its clock, and no
//!   driver can fix that.
//!
//! # What it does **not** do
//!
//! * It writes **no register** of any chip: the probe is the address phase
//!   and a STOP, nothing else. The factory's own `/system/bin/i2c list` does
//!   the same thing on the same board.
//! * It does not **mux** a pad whose function is not known: `i2c-0`'s pads
//!   have no factory call site that names their function (`ADR-0009`), so
//!   they stay as they are.
//! * It does not **drive the panel**: the glass is not excited at all.
//!
//! ⚠ **The power edge resets the chip.** The scan's last step gives the
//! TPS65185 the factory's own power edge (GPIO 217 low → 110 ms → high), and
//! that **clears the chip's registers** — including the voltage the factory
//! last programmed into it. So the voltage must be **read first** (on the
//! factory's own system, with its own I²C tool), and only then may the scan
//! run.
//!
//! # The report
//!
//! Every line is **under 40 bytes** (`E-279`): the console adapter's reads are
//! ~40 bytes, so a longer line is cut at the boundary and the number it
//! carries is lost. The host tests check every line of the report, so a line
//! that grows past the limit fails the gate rather than the board.

use alloc::format;
use alloc::string::String;
#[cfg(feature = "i2c-scan")]
use alloc::vec::Vec;
use core::fmt::Write;

use texet_platform_rk29::i2c::{I2cError, I2cSnapshot};

/// The pads an I²C bus is on: the port, the two pins, and the function that
/// selects the controller on them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pads {
    /// The GPIO **port** the pads live on.
    pub port: u8,
    /// The **SDA** pad, as the pin number inside the port (0…31).
    pub sda: u8,
    /// The **SCL** pad, as the pin number inside the port (0…31).
    pub scl: u8,
    /// The function that selects the controller on those pads — `None` when
    /// the function is **not known**, and the pads are then **not** muxed.
    pub function: Option<u32>,
}

/// One I²C bus, as the board's live map has it (`E-184`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BusSpec {
    /// The adapter's number — the factory's own numbering.
    pub index: u8,
    /// The controller's physical base.
    pub base: u32,
    /// The CRU's clock-gate id for the controller's `"i2c"` clock.
    pub gate_id: u8,
    /// The pads the bus is on.
    pub pads: Option<Pads>,
    /// The devices that live on this bus: the address and what it is.
    pub devices: &'static [(u8, &'static str)],
}

/// The four buses, as the board's live map has them.
///
/// `VERIFIED` — the bases and the devices are the running kernel's own report
/// (`E-181`, `E-184`); the gate ids are the factory's clock templates
/// (`i2c0` 26, `i2c1` 76, `i2c2` 77, `i2c3` 78 — `E-322`); the pads and their
/// functions are the factory's own `rk29_i2c*_io_init` call sites
/// (`research/unknown-aspects-wave2/PIN-MUX.md` §4), except for `i2c-0`,
/// whose pads are named only by the public tree and whose function the
/// factory never programs (`ADR-0009`).
pub const BUSES: [BusSpec; 4] = [
    BusSpec {
        index: 0,
        base: 0x2002_C000,
        gate_id: 26,
        // GPIO2b6 / GPIO2b7 — the public tree's names. **No function**: the
        // factory has no `rk29_i2c0_io_init` call site, so the pads are left
        // as they are and the bus is probed as it is.
        pads: Some(Pads {
            port: 2,
            sda: 14,
            scl: 15,
            function: None,
        }),
        devices: &[(0x51, "rtc")],
    },
    BusSpec {
        index: 1,
        base: 0x2005_4000,
        gate_id: 76,
        // GPIO1a6 / GPIO1a7 — the factory's `rk29_i2c1_io_init` (kernel file
        // `0x40518`) selects function **1** on both.
        pads: Some(Pads {
            port: 1,
            sda: 6,
            scl: 7,
            function: Some(1),
        }),
        devices: &[(0x68, "tps65185"), (0x3D, "encrypt")],
    },
    BusSpec {
        index: 2,
        base: 0x2005_8000,
        gate_id: 77,
        // GPIO5d3 / GPIO5d4 — the factory's `rk29_i2c2_io_init` (kernel file
        // `0x404F8`) selects function **1** on both.
        pads: Some(Pads {
            port: 5,
            sda: 27,
            scl: 28,
            function: Some(1),
        }),
        devices: &[(0x71, "touch")],
    },
    BusSpec {
        index: 3,
        base: 0x2005_C000,
        gate_id: 78,
        // GPIO2b4 / GPIO2b5 — the factory's `rk29_i2c3_io_init` (kernel file
        // `0x404CC`) selects function **2** on both.
        pads: Some(Pads {
            port: 2,
            sda: 12,
            scl: 13,
            function: Some(2),
        }),
        devices: &[(0x5B, "act8931")],
    },
];

/// The address the **control** probe uses.
///
/// `0x7F` is in the reserved range of the 7-bit address space, so nothing on
/// the bus answers it. The answer is therefore the controller's own: a **NACK**
/// means the controller completed an address phase and reached the wires, and
/// a **hang** means it did not.
pub const CONTROL_ADDRESS: u8 = 0x7F;

/// The waits the scan makes **after** the chip's power edge, in milliseconds.
///
/// The chip's own data sheet asks for a settling time; the question the
/// ladder answers is whether this chip needs **more** than the factory's
/// 110 ms — and the waits are cumulative, so the report says how long the
/// chip has had.
pub const SETTLE_LADDER_MS: [u32; 4] = [0, 100, 300, 1000];

/// The millisecond wait the scan needs.
pub trait ScanDelay {
    /// Waits `ms` milliseconds.
    fn wait_ms(&mut self, ms: u32);
}

/// What can go wrong in the scan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanError {
    /// The controller's own error.
    Bus(I2cError),
    /// The rail's GPIO could not be driven.
    Gpio,
}

/// Everything the scan needs from the board.
///
/// The seam exists so that the **order** — the map, then the gate, then the
/// pads, then the probes, then the power edge and the ladder — is something
/// the host can check, and so that the report's lines are something the host
/// can read without a board.
pub trait ScanTarget {
    /// The bus this target is.
    fn spec(&self) -> &'static BusSpec;

    /// Whether the controller's clock gate is **open**.
    ///
    /// The gate is **active low**: open means the bit is **clear**.
    fn gate_open(&mut self) -> bool;

    /// Opens the controller's clock gate.
    fn open_gate(&mut self);

    /// The pads' function fields, **before** and **after** the mux:
    /// `(before_sda, before_scl, after_sda, after_scl)`.
    ///
    /// `None` for a bus whose pads are not muxed at all.
    fn mux_pads(&mut self) -> Option<(u32, u32, u32, u32)>;

    /// The pads' **pull** bits — `true` means the bit is **set**.
    ///
    /// ⚠ In the factory's own encoding a **set** bit is a pull-**down**
    /// (`rk29_gpiolib_PullUpDown`, file `0x1E4510` — `E-309(d)`), so the
    /// report says "set" and the meaning is in the documentation, not in the
    /// line. The board's **external** pull-ups are what hold the bus high.
    fn pull_bits(&mut self) -> Option<(bool, bool)>;

    /// The pads' **live** levels — `true` means **high**.
    ///
    /// This is the pad's own electrical state (`EXT_PORT`), not the value the
    /// GPIO block last wrote.
    fn live_levels(&mut self) -> Option<(bool, bool)>;

    /// The GPIO port's raw `SWPORT_DR`, `SWPORT_DDR` and `EXT_PORT` words.
    ///
    /// This is read after the known mux is selected but **before** the first
    /// controller transaction. The factory comparison (`E-359`) found the same
    /// mux/pulls and both pads as inputs with SDA/SCL high; these three words
    /// distinguish a GPIO output/latch difference from an externally held bus
    /// without forcing either line or changing its pull.
    fn gpio_state(&mut self) -> Option<(u32, u32, u32)>;

    /// Brings the controller up from its reset.
    fn bring_up(&mut self) -> Result<(), I2cError>;

    /// An **address-only** probe: the address phase and a STOP, no data.
    fn probe(&mut self, addr: u8) -> Result<(), I2cError>;

    /// The controller's own registers, read back.
    fn registers(&mut self) -> I2cSnapshot;

    /// The chip's **power edge** — the factory's own order.
    fn power_edge(&mut self, delay: &mut dyn ScanDelay) -> Result<(), ScanError>;
}

/// Runs the scan over every bus.
///
/// The order is the same for every bus, and it is the order the report reads
/// in: the **map** (what this bus is), the **gate** (is its clock running),
/// the **pads** (what they are muxed to, what they are pulled to, what they
/// are actually at), and then the **probes** — the devices of the bus, then
/// the control address.
pub fn scan<T: ScanTarget, W: Write, D: ScanDelay>(targets: &mut [T], out: &mut W, delay: &mut D) {
    for target in targets.iter_mut() {
        scan_bus(target, out, delay);
    }
}

/// Runs the scan over one bus.
fn scan_bus<T: ScanTarget, W: Write, D: ScanDelay>(target: &mut T, out: &mut W, delay: &mut D) {
    let spec = target.spec();
    let index = spec.index;
    let gate_offset = texet_platform_rk29::clock::gate_register_offset(spec.gate_id);
    // The gate's **bit number** — the mask itself is a number nobody can
    // place in a register by hand.
    let gate_bit = spec.gate_id & 0x1F;

    // 1. The map.
    let _ = writeln!(
        out,
        "scan: b{index} base={:08x} gate={:x}/{gate_bit}",
        spec.base, gate_offset
    );

    // 2. The gate: what it was, and what it is after this kernel opened it.
    let was_open = target.gate_open();
    target.open_gate();
    let is_open = target.gate_open();
    let _ = writeln!(
        out,
        "scan: b{index} gate open={}->{}",
        if was_open { "yes" } else { "no" },
        if is_open { "yes" } else { "no" }
    );
    if !is_open {
        // A closed gate means the controller's clock is not running: its
        // registers would not answer, so a probe here would say nothing about
        // the chip.
        let _ = writeln!(out, "scan: b{index} skipped: gate closed");
        return;
    }

    // 3. The pads: the function fields, the pull bits and the live levels.
    report_pads(target, out);

    // 4. The probes: the bus's own devices, then the control address.
    for (addr, name) in spec.devices {
        probe(target, *addr, name, out);
    }
    probe(target, CONTROL_ADDRESS, "control", out);

    // 5. The chip's power edge and the settle ladder — **only** on the bus
    //    the chip is on. The edge clears the chip's registers, so it comes
    //    after every read-only probe.
    if index == 1 {
        report_edge(target, out, delay);
        report_ladder(target, out, delay);
    }
}

/// Reads every target's GPIO words **before any bus transaction**.
///
/// The scan's own pad report runs after the VCOM probe, so it cannot answer
/// the first question the queue asks: were SCL/SDA already in their observed
/// state before the kernel's first I²C1 access? This snapshot is that
/// question, and it is **read-only**: it deliberately does not call
/// `mux_pads`, because muxing the pads is itself a change, and it does not
/// bring a controller up or probe an address.
pub fn snapshot<T: ScanTarget, W: Write>(targets: &mut [T], out: &mut W) {
    let _ = writeln!(out, "snapshot: begin");
    for target in targets {
        let spec = target.spec();
        let index = spec.index;
        if let Some(pads) = spec.pads {
            let _ = writeln!(
                out,
                "scan: b{index} pads={}/{} fn=? before-mux",
                pad_name(pads.port, pads.sda),
                pad_name(pads.port, pads.scl),
            );
        }
        if let Some((dr, ddr, ext)) = target.gpio_state() {
            let _ = writeln!(out, "scan: b{index} dr={dr:08x} ddr={ddr:08x}");
            let _ = writeln!(out, "scan: b{index} ext={ext:08x}");
        }
        if let Some((sda, scl)) = target.pull_bits() {
            let _ = writeln!(
                out,
                "scan: b{index} pull set sda={} scl={}",
                if sda { 1 } else { 0 },
                if scl { 1 } else { 0 }
            );
        }
        if let Some((sda, scl)) = target.live_levels() {
            let _ = writeln!(
                out,
                "scan: b{index} lvl high sda={} scl={}",
                if sda { 1 } else { 0 },
                if scl { 1 } else { 0 }
            );
        }
    }
    let _ = writeln!(out, "snapshot: end");
}

/// Reports the pads: the function fields, the pull bits, the live levels.
fn report_pads<T: ScanTarget, W: Write>(target: &mut T, out: &mut W) {
    let spec = target.spec();
    let index = spec.index;
    let Some(pads) = spec.pads else {
        let _ = writeln!(out, "scan: b{index} pads=none");
        return;
    };

    match target.mux_pads() {
        Some((before_sda, before_scl, after_sda, after_scl)) => {
            let _ = writeln!(
                out,
                "scan: b{index} pads={}/{} fn {before_sda}/{before_scl}->{after_sda}/{after_scl}",
                pad_name(pads.port, pads.sda),
                pad_name(pads.port, pads.scl),
            );
        }
        None => {
            // The function is not known, so the pads are **not** muxed
            // (`ADR-0009`): the line says so, because a bus that is probed
            // with its pads still as GPIOs says nothing about its chip.
            let _ = writeln!(
                out,
                "scan: b{index} pads={}/{} fn=? no-mux",
                pad_name(pads.port, pads.sda),
                pad_name(pads.port, pads.scl),
            );
        }
    }

    // Read the complete GPIO words before any I²C transaction. Separate short
    // lines keep every digit intact across the UART adapter's ~40-byte reads.
    if let Some((dr, ddr, ext)) = target.gpio_state() {
        let _ = writeln!(out, "scan: b{index} dr={dr:08x} ddr={ddr:08x}");
        let _ = writeln!(out, "scan: b{index} ext={ext:08x}");
    }
    if let Some((sda, scl)) = target.pull_bits() {
        let _ = writeln!(
            out,
            "scan: b{index} pull set sda={} scl={}",
            if sda { 1 } else { 0 },
            if scl { 1 } else { 0 }
        );
    }
    if let Some((sda, scl)) = target.live_levels() {
        let _ = writeln!(
            out,
            "scan: b{index} lvl high sda={} scl={}",
            if sda { 1 } else { 0 },
            if scl { 1 } else { 0 }
        );
    }
}

/// Runs one address-only probe and reports it, with the controller's
/// registers right after it.
fn probe<T: ScanTarget, W: Write>(target: &mut T, addr: u8, name: &str, out: &mut W) {
    let index = target.spec().index;
    // The controller is brought up from its reset before every probe: a
    // probe that hung leaves the controller busy, and the next probe would
    // then fail at the *idle* wait instead of at the address phase — which
    // is a different fact.
    let brought_up = target.bring_up();
    let outcome = match brought_up {
        Ok(()) => target.probe(addr),
        Err(error) => Err(error),
    };
    let _ = writeln!(
        out,
        "scan: b{index} probe {addr:02x} {name} -> {}",
        outcome_text(&outcome)
    );
    report_registers(target, out);
}

/// Reports the controller's own registers.
fn report_registers<T: ScanTarget, W: Write>(target: &mut T, out: &mut W) {
    let index = target.spec().index;
    let registers = target.registers();
    let _ = writeln!(
        out,
        "scan: b{index} st={:x} ev={:x} cmd={:x} ctrl={:x}",
        registers.status, registers.events, registers.cmd, registers.ctrl
    );
}

/// Reports the chip's **power edge**: the factory's own order, GPIO 217 low
/// → 110 ms → high, then GPIO 209 high.
fn report_edge<T: ScanTarget, W: Write, D: ScanDelay>(target: &mut T, out: &mut W, delay: &mut D) {
    let index = target.spec().index;
    let power = texet_platform_rk29::vcom::PAPYRUS_PWR_GPIO;
    let control = texet_platform_rk29::vcom::PAPYRUS_VCOM_CTL_GPIO;
    let settle = texet_platform_rk29::vcom::PROBE_SETTLE_MS;
    let settle2 = texet_platform_rk29::vcom::PROBE_SETTLE2_MS;
    let outcome = target.power_edge(delay);
    let _ = writeln!(
        out,
        "scan: b{index} edge {power}:0 {settle}ms {power}:1 {control}:1"
    );
    if outcome.is_err() {
        let _ = writeln!(out, "scan: b{index} edge failed");
        return;
    }
    let _ = writeln!(out, "scan: b{index} edge wait {settle2}ms");
    delay.wait_ms(settle2);
    if let Some((sda, scl)) = target.live_levels() {
        let _ = writeln!(
            out,
            "scan: b{index} lvl high sda={} scl={}",
            if sda { 1 } else { 0 },
            if scl { 1 } else { 0 }
        );
    }
}

/// Reports the settle ladder: the same probe, again and again, with the chip
/// given more time each time.
fn report_ladder<T: ScanTarget, W: Write, D: ScanDelay>(
    target: &mut T,
    out: &mut W,
    delay: &mut D,
) {
    let index = target.spec().index;
    let mut waited = 0u32;
    for step in SETTLE_LADDER_MS {
        delay.wait_ms(step);
        waited += step;
        let brought_up = target.bring_up();
        let outcome = match brought_up {
            Ok(()) => target.probe(0x68),
            Err(error) => Err(error),
        };
        let _ = writeln!(
            out,
            "scan: b{index} settle={waited}ms -> {}",
            outcome_text(&outcome)
        );
        report_registers(target, out);
    }
}

/// The outcome of a probe, in the words the report uses.
fn outcome_text(outcome: &Result<(), I2cError>) -> &'static str {
    match outcome {
        Ok(()) => "ok",
        Err(I2cError::Nack) => "nack",
        Err(I2cError::Timeout) => "timeout",
        Err(I2cError::BusError) => "buserr",
        Err(I2cError::NoDivider) => "nodiv",
    }
}

/// The name a pad has in the factory's own naming: `GPIO<port><bank><pin>`.
///
/// The bank letter is `a` for pins 0…7, `b` for 8…15, `c` for 16…23 and
/// `d` for 24…31 — the Rockchip RK29 convention (`gpio2b5_uart3rtsn_…`).
pub fn pad_name(port: u8, pin: u8) -> String {
    let bank = (b'a' + pin / 8) as char;
    format!("{port}{bank}{}", pin % 8)
}

/// The **board's** scan target: one controller, the CRU, the GRF and the
/// rail's own pins.
///
/// # Safety
///
/// The controller's register block, the CRU, the GRF and the GPIO ports must
/// be mapped in this firmware's address space — this kernel runs without an
/// MMU, so the addresses to use are the **physical** ones.
#[cfg(feature = "i2c-scan")]
#[derive(Debug)]
pub struct BoardTarget {
    spec: &'static BusSpec,
    controller: texet_platform_rk29::i2c::I2cController<texet_platform_rk29::mmio::MmioWindow>,
    /// The same controller window, opened **raw**: the observation probe has
    /// to write and read the registers directly, because the driver's seam is
    /// private and its idle wait is one of the things under test.
    raw: texet_platform_rk29::mmio::MmioWindow,
    /// The CRU — the clock gates.
    bus: texet_platform_rk29::backend::MmioBus,
    /// The GRF — the pad mux and the pull registers.
    grf: texet_platform_rk29::mmio::MmioWindow,
    /// The bus's own GPIO port — the pads' **live** levels. `None` for a port
    /// the platform's block map does not name.
    port: Option<texet_platform_rk29::mmio::MmioWindow>,
    /// The rail's two pins — the chip's power edge.
    gpio: crate::vcom_hw::RailGpio,
}

#[cfg(feature = "i2c-scan")]
impl BoardTarget {
    /// Opens the scan over every bus.
    ///
    /// # Safety
    ///
    /// The addresses must be mapped — see the type's own note.
    #[allow(unsafe_code)]
    pub unsafe fn all() -> Vec<Self> {
        BUSES
            .iter()
            .map(|spec| unsafe { Self::new(spec) })
            .collect()
    }

    /// Opens the scan over one bus.
    ///
    /// # Safety
    ///
    /// The addresses must be mapped — see the type's own note.
    #[allow(unsafe_code)]
    pub unsafe fn new(spec: &'static BusSpec) -> Self {
        use texet_platform_rk29::backend::MmioBus;
        use texet_platform_rk29::i2c::I2cController;
        use texet_platform_rk29::mmio::MmioWindow;

        // SAFETY: the caller upholds the mapping precondition above.
        let controller = unsafe { I2cController::mmio(spec.base) };
        // SAFETY: as above — the same controller window, for the raw register
        // accesses the observation probe needs.
        let raw =
            unsafe { MmioWindow::with_size(spec.base, texet_platform_rk29::i2c::I2C_BLOCK_SIZE) };
        // SAFETY: as above — the CRU is one of the board's own blocks.
        let bus = unsafe { MmioBus::new() };
        // SAFETY: as above — the GRF is one of the board's own blocks.
        let grf = unsafe {
            MmioWindow::with_size(
                texet_platform_rk29::iomux::GRF_BASE,
                texet_platform_rk29::iomux::GRF_SIZE,
            )
        };
        // SAFETY: as above — the port's own block.
        let port = spec
            .pads
            .and_then(|pads| port_block(pads.port))
            .map(|block| unsafe { MmioWindow::with_size(block.base(), block.size()) });
        // SAFETY: as above — GPIO port 6 holds the rail's two pins.
        let gpio = unsafe { crate::vcom_hw::RailGpio::new() };
        BoardTarget {
            spec,
            controller,
            raw,
            bus,
            grf,
            port,
            gpio,
        }
    }

    fn set_i2c1_mux(&mut self, function: u32) {
        use texet_platform_rk29::iomux;
        let _ = iomux::set_function(&mut self.grf, 1, crate::vcom_hw::I2C1_SDA_PIN, function);
        let _ = iomux::set_function(&mut self.grf, 1, crate::vcom_hw::I2C1_SCL_PIN, function);
    }

    fn close_gate(&mut self) {
        use texet_platform_rk29::bringup::{Block, Bus};
        let offset = texet_platform_rk29::clock::gate_register_offset(self.spec.gate_id);
        let bit = texet_platform_rk29::clock::gate_bit(self.spec.gate_id);
        let value = self.bus.read32(Block::Cru, offset);
        self.bus.write32(Block::Cru, offset, value | bit);
    }
}

/// Tries only documented I²C1/GPIO mux states and address-only transactions.
/// It never writes a device register or drives the panel.
#[cfg(feature = "i2c-scan")]
pub fn sweep_i2c1<W: Write>(target: &mut BoardTarget, out: &mut W) {
    use texet_platform_rk29::bringup::{GPIO_DDR_OFFSET, GPIO_EXT_PORT_OFFSET};
    use texet_platform_rk29::iomux;
    use texet_platform_rk29::touch::I2cHal;

    const SDA: u8 = crate::vcom_hw::I2C1_SDA_PIN;
    const SCL: u8 = crate::vcom_hw::I2C1_SCL_PIN;

    let _ = writeln!(out, "sw: begin addr=7f");
    // Disconnect a controller that may have timed out before touching its
    // state. Leave both pads as inputs so the external pull-ups own the wires.
    target.set_i2c1_mux(iomux::FUNCTION_GPIO);
    let pin_mask = (1 << SDA) | (1 << SCL);
    let Some(gpio) = target.port.as_mut() else {
        let _ = writeln!(out, "sw gpio port missing");
        target.set_i2c1_mux(crate::vcom_hw::I2C1_FUNCTION);
        return;
    };
    let ddr = gpio.read32(GPIO_DDR_OFFSET);
    gpio.write32(GPIO_DDR_OFFSET, ddr & !pin_mask);
    crate::clock::sleep_ms(2);
    let levels = gpio.read32(GPIO_EXT_PORT_OFFSET);
    let _ = writeln!(
        out,
        "sw gpio sda={} scl={}",
        u8::from(levels & (1 << SDA) != 0),
        u8::from(levels & (1 << SCL) != 0),
    );
    target.controller.disable_run();
    target.controller.assert_reset();
    crate::clock::sleep_ms(crate::vcom_hw::I2C_RESET_SETTLE_MS as u64);
    target.controller.release_reset();
    let clean = target.controller.snapshot();
    let _ = writeln!(
        out,
        "sw gpio-reset st={:02x} ev={:02x} en={:02x}",
        clean.status, clean.events, clean.enable
    );
    if let Some(levels) = target
        .port
        .as_ref()
        .map(|gpio| gpio.read32(GPIO_EXT_PORT_OFFSET))
    {
        let _ = writeln!(out, "sw gpio-reset-ext={levels:08x}");
    }

    // The reserved address must NACK on a working controller. Each case
    // starts from a GPIO-isolated, RUN-cleared reset so the previous timeout
    // cannot hold SCL low and contaminate the next result.
    let cases: [(&str, u32, bool, bool); 6] = [
        ("mux-r100", 100_000, true, false),
        ("r-mux100", 100_000, false, false),
        ("mux-r50", 50_000, true, false),
        ("r-mux50", 50_000, false, false),
        ("gate-mux", 100_000, true, true),
        ("gate-r-mux", 100_000, false, true),
    ];
    for (name, rate, mux_before_release, gate_cycle) in cases {
        target.set_i2c1_mux(iomux::FUNCTION_GPIO);
        if let Some(gpio) = target.port.as_mut() {
            let ddr = gpio.read32(GPIO_DDR_OFFSET);
            gpio.write32(GPIO_DDR_OFFSET, ddr & !pin_mask);
        }
        target.controller.disable_run();
        target.controller.assert_reset();
        crate::clock::sleep_ms(crate::vcom_hw::I2C_RESET_SETTLE_MS as u64);
        if gate_cycle {
            target.close_gate();
            crate::clock::sleep_ms(2);
            target.open_gate();
        }
        if mux_before_release {
            target.set_i2c1_mux(crate::vcom_hw::I2C1_FUNCTION);
            if let Some(levels) = target
                .port
                .as_ref()
                .map(|gpio| gpio.read32(GPIO_EXT_PORT_OFFSET))
            {
                let _ = writeln!(out, "sw mux-reset ext={levels:08x}");
            }
        }
        target.controller.release_reset();
        let released = target.controller.snapshot();
        let _ = writeln!(
            out,
            "sw release st={:02x} ev={:02x} en={:02x}",
            released.status, released.events, released.enable
        );
        if let Some(levels) = target
            .port
            .as_ref()
            .map(|gpio| gpio.read32(GPIO_EXT_PORT_OFFSET))
        {
            let _ = writeln!(out, "sw release-ext={levels:08x}");
        }
        if !mux_before_release {
            target.set_i2c1_mux(crate::vcom_hw::I2C1_FUNCTION);
            if let Some(levels) = target
                .port
                .as_ref()
                .map(|gpio| gpio.read32(GPIO_EXT_PORT_OFFSET))
            {
                let _ = writeln!(out, "sw mux-release ext={levels:08x}");
            }
        }
        let started = target
            .controller
            .start(crate::vcom_hw::i2c_source_hz(), rate);
        let before = target.controller.snapshot();
        let _ = writeln!(
            out,
            "sw pre st={:02x} ev={:02x}",
            before.status, before.events
        );
        if let Some(levels) = target
            .port
            .as_ref()
            .map(|gpio| gpio.read32(GPIO_EXT_PORT_OFFSET))
        {
            let _ = writeln!(out, "sw preext={levels:08x}");
        }
        let result = match started {
            Ok(()) => target.controller.write(CONTROL_ADDRESS, &[]),
            Err(error) => Err(error),
        };
        let snapshot = target.controller.snapshot();
        let _ = writeln!(out, "sw {name} -> {}", outcome_text(&result));
        let _ = writeln!(
            out,
            "sw st={:02x} ev={:02x} en={:02x}",
            snapshot.status, snapshot.events, snapshot.enable
        );
        let levels = target
            .port
            .as_ref()
            .map(|gpio| gpio.read32(GPIO_EXT_PORT_OFFSET));
        if let Some(levels) = levels {
            let _ = writeln!(out, "sw ext={levels:08x}");
        }
    }
    target.set_i2c1_mux(crate::vcom_hw::I2C1_FUNCTION);
    let _ = writeln!(out, "sw: end mux=1");
}

/// The bus's **live pad word** — `GPIO_EXT_PORT` of its own port, `0` when
/// the platform map names no port for it.
#[cfg(feature = "i2c-scan")]
fn observed_levels(target: &BoardTarget) -> u32 {
    use texet_platform_rk29::bringup::GPIO_EXT_PORT_OFFSET;
    target
        .port
        .as_ref()
        .map(|port| port.read32(GPIO_EXT_PORT_OFFSET))
        .unwrap_or(0)
}

/// Reads one of the controller's raw registers.
#[cfg(feature = "i2c-scan")]
fn raw_read(target: &BoardTarget, offset: u16) -> u32 {
    target.raw.read32(offset)
}

/// Writes one of the controller's raw registers.
#[cfg(feature = "i2c-scan")]
fn raw_write(target: &mut BoardTarget, offset: u16, value: u32) {
    target.raw.write32(offset, value);
}

/// The **observation probe** of Board27: the loader's state, each pad alone,
/// the controller's liveness, and the factory's own address phase.
///
/// Board26 left two facts that no transaction could separate: `STATUS` bit 0
/// reads *busy* **before** any transaction, and SCL falls the instant the pad
/// takes function 1 — even with the controller held in reset. This probe asks
/// the board directly, step by step:
///
/// 1. the **CRU** words and the pad's mux and pull words, raw;
/// 2. each pad **alone** in function 1, then every function value of each
///    pad, with the other pad left as a GPIO input;
/// 3. whether closing the controller's **clock gate** releases SCL — if it
///    does, the pad is driven by the controller, not by the board;
/// 4. whether the controller's registers **hold** what is written, and which
///    control word releases the pad;
/// 5. an **address phase** with no data byte, sent the way the factory sends
///    it: its idle wait gives up after 1000 polls and **carries on**, where
///    this project's driver reports a stuck bus and never sends the address.
///
/// It writes **no chip register**: the only byte on the wires is the reserved
/// address `0x7F`, and the panel is not touched.
#[cfg(feature = "i2c-scan")]
pub fn observe_i2c1<W: Write>(target: &mut BoardTarget, out: &mut W) {
    use texet_platform_rk29::bringup::{Block, Bus, GPIO_DDR_OFFSET};
    use texet_platform_rk29::i2c::{
        CTRL_ENABLE, CTRL_MODE, CTRL_STOP, ENABLE_RESET, ENABLE_RUN, REG_CTRL, REG_ENABLE,
        REG_STATUS,
    };
    use texet_platform_rk29::iomux;

    const PORT: u8 = 1;
    const SDA: u8 = crate::vcom_hw::I2C1_SDA_PIN;
    const SCL: u8 = crate::vcom_hw::I2C1_SCL_PIN;
    const PIN_MASK: u32 = (1 << SDA) | (1 << SCL);

    let _ = writeln!(out, "ob begin addr=7f");

    // 1. The CRU words, raw. `0x64` is the gate register; its neighbours are
    //    read too, so the whole block is on the record.
    let g0 = target.bus.read32(Block::Cru, 0x5C);
    let g1 = target.bus.read32(Block::Cru, 0x60);
    let g2 = target.bus.read32(Block::Cru, 0x64);
    let g3 = target.bus.read32(Block::Cru, 0x68);
    let _ = writeln!(out, "ob cru 5c={g0:08x} 60={g1:08x}");
    let _ = writeln!(out, "ob cru 64={g2:08x} 68={g3:08x}");
    let _ = writeln!(out, "ob gate 64/12 open={}", u8::from(g2 & 0x1000 == 0));
    // The `CLKSEL` block, once, because `pclk_periph`'s source select is the
    // one thing the gate does not settle (`VCOM-VOLTAGE-AND-I2C-CLOCK.md`
    // §8 item 5). This is that one read.
    for pair in 0..9u16 {
        let low = 0x14 + pair * 8;
        let high = low + 4;
        let _ = writeln!(
            out,
            "ob clk {low:02x}={:08x} {high:02x}={:08x}",
            target.bus.read32(Block::Cru, low),
            target.bus.read32(Block::Cru, high)
        );
    }

    // 2. The controller and the pads as the loader left them.
    let state = target.controller.snapshot();
    let _ = writeln!(
        out,
        "ob pre en={:02x} st={:02x}",
        state.enable, state.status
    );
    let _ = writeln!(
        out,
        "ob pre ev={:02x} cmd={:02x} ctrl={:02x}",
        state.events, state.cmd, state.ctrl
    );
    let mux = target.grf.read32(iomux::mux_offset(PORT, SDA).unwrap_or(0));
    let pull = target.grf.read32(iomux::pull_offset(PORT).unwrap_or(0));
    let _ = writeln!(out, "ob grf mux={mux:08x} pull={pull:08x}");
    let ddr = target
        .port
        .as_ref()
        .map(|port| port.read32(GPIO_DDR_OFFSET))
        .unwrap_or(0);
    let _ = writeln!(
        out,
        "ob gpio ddr={ddr:08x} ext={:08x}",
        observed_levels(target)
    );

    // 3. The pads, one at a time. Both are GPIO inputs first, so the board's
    //    own pull-ups own the wires.
    target.set_i2c1_mux(iomux::FUNCTION_GPIO);
    if let Some(gpio) = target.port.as_ref() {
        let ddr = gpio.read32(GPIO_DDR_OFFSET);
        gpio.write32(GPIO_DDR_OFFSET, ddr & !PIN_MASK);
    }
    crate::clock::sleep_ms(2);
    let _ = writeln!(out, "ob pad gpio ext={:08x}", observed_levels(target));

    iomux::set_function(&mut target.grf, PORT, SDA, 1);
    crate::clock::sleep_ms(1);
    let _ = writeln!(out, "ob pad sda1 ext={:08x}", observed_levels(target));

    iomux::set_function(&mut target.grf, PORT, SDA, iomux::FUNCTION_GPIO);
    iomux::set_function(&mut target.grf, PORT, SCL, 1);
    crate::clock::sleep_ms(1);
    let _ = writeln!(out, "ob pad scl1 ext={:08x}", observed_levels(target));

    iomux::set_function(&mut target.grf, PORT, SDA, 1);
    crate::clock::sleep_ms(1);
    let _ = writeln!(out, "ob pad both ext={:08x}", observed_levels(target));

    // 4. Is the low line the **controller's**? Close its clock gate and look.
    target.close_gate();
    crate::clock::sleep_ms(2);
    let _ = writeln!(out, "ob gate0 ext={:08x}", observed_levels(target));
    target.open_gate();
    crate::clock::sleep_ms(2);
    let _ = writeln!(out, "ob gate1 ext={:08x}", observed_levels(target));

    // 5. Every function value of each pad, the other pad a GPIO input. This
    //    says whether function 1 is special or the pad itself is.
    for function in 0..4u32 {
        iomux::set_function(&mut target.grf, PORT, SDA, iomux::FUNCTION_GPIO);
        iomux::set_function(&mut target.grf, PORT, SCL, function);
        crate::clock::sleep_ms(1);
        let _ = writeln!(
            out,
            "ob scl f{function} ext={:08x}",
            observed_levels(target)
        );
    }
    for function in 0..4u32 {
        iomux::set_function(&mut target.grf, PORT, SCL, iomux::FUNCTION_GPIO);
        iomux::set_function(&mut target.grf, PORT, SDA, function);
        crate::clock::sleep_ms(1);
        let _ = writeln!(
            out,
            "ob sda f{function} ext={:08x}",
            observed_levels(target)
        );
    }
    target.set_i2c1_mux(1);
    crate::clock::sleep_ms(1);

    // 6. The reset, and which control word releases the pad. The controller
    //    is out of reset and **not running** here.
    raw_write(
        target,
        REG_ENABLE,
        raw_read(target, REG_ENABLE) & !ENABLE_RUN,
    );
    raw_write(
        target,
        REG_ENABLE,
        raw_read(target, REG_ENABLE) | ENABLE_RESET,
    );
    crate::clock::sleep_ms(crate::vcom_hw::I2C_RESET_SETTLE_MS as u64);
    let _ = writeln!(out, "ob reset st={:02x}", raw_read(target, REG_STATUS));
    raw_write(
        target,
        REG_ENABLE,
        raw_read(target, REG_ENABLE) & !ENABLE_RESET,
    );
    crate::clock::sleep_ms(1);
    let _ = writeln!(out, "ob reset-rel st={:02x}", raw_read(target, REG_STATUS));

    for pattern in [
        0u32,
        CTRL_ENABLE,
        CTRL_ENABLE | CTRL_MODE,
        CTRL_ENABLE | CTRL_MODE | CTRL_STOP,
    ] {
        raw_write(target, REG_CTRL, pattern);
        crate::clock::sleep_ms(1);
        let _ = writeln!(
            out,
            "ob ctrl {pattern:02x} rb={:02x} ext={:08x}",
            raw_read(target, REG_CTRL),
            observed_levels(target)
        );
    }
    raw_write(target, REG_CTRL, 0);

    // 7. The factory's own address phase — no data byte ever follows it.
    raw_address_phase(target, out, "ob", CONTROL_ADDRESS);
    crate::clock::sleep_ms(1);
    let end = target.controller.snapshot();
    let _ = writeln!(out, "ob end en={:02x} st={:02x}", end.enable, end.status);
    let _ = writeln!(out, "ob end ext={:08x}", observed_levels(target));
}

/// The **control**: the same raw address phase on a bus that is known to
/// work (I²C2, the touch controller). It proves the sequence itself — if this
/// bus completes the phase and the I²C1 one does not, the difference is the
/// bus, not the code.
#[cfg(feature = "i2c-scan")]
pub fn observe_control<W: Write>(target: &mut BoardTarget, out: &mut W) {
    use texet_platform_rk29::iomux;

    let Some(pads) = target.spec.pads else {
        let _ = writeln!(out, "ob2 pads=none");
        return;
    };
    let Some(function) = pads.function else {
        let _ = writeln!(out, "ob2 fn=none");
        return;
    };
    iomux::set_function(&mut target.grf, pads.port, pads.scl, function);
    iomux::set_function(&mut target.grf, pads.port, pads.sda, function);
    crate::clock::sleep_ms(1);
    let _ = writeln!(out, "ob2 mux ext={:08x}", observed_levels(target));
    raw_address_phase(target, out, "ob2", CONTROL_ADDRESS);
    let _ = writeln!(out, "ob2 end ext={:08x}", observed_levels(target));
}

/// One **address phase** on the raw registers, with the factory's semantics.
///
/// The sequence is the factory's own (`I2C-CONTROLLER.md` §4.1): the idle
/// wait (1000 polls, then **carry on**), the events cleared, the control
/// `|= 0x0C`, the address byte `addr << 1`, the STOP bit off, `CMD = 5`.
/// Then the phase is polled and **the pads are sampled on every poll**, so a
/// controller that is really clocking leaves SCL transitions in the count.
///
/// Nothing is written to any chip: this is the address phase alone, and the
/// caller's address is the reserved `0x7F`.
#[cfg(feature = "i2c-scan")]
fn raw_address_phase<W: Write>(target: &mut BoardTarget, out: &mut W, label: &str, addr: u8) {
    use texet_platform_rk29::i2c::{
        CMD_ADDRESS, CMD_DONE, CMD_STOP, CTRL_ENABLE, CTRL_MODE, CTRL_STOP, ENABLE_DIVIDER_MASK,
        ENABLE_RESET, ENABLE_RUN, REG_CMD, REG_CTRL, REG_DATA_OUT, REG_ENABLE, REG_EVENTS,
        REG_INT_EN, REG_STATUS, STATUS_BUSY, clock_divider,
    };

    let divider = clock_divider(crate::vcom_hw::i2c_source_hz(), 100_000).unwrap_or(0x3F);
    let mut enable = raw_read(target, REG_ENABLE);
    enable = (enable & !ENABLE_DIVIDER_MASK) | u32::from(divider);
    enable &= !ENABLE_RESET;
    enable |= ENABLE_RUN;
    raw_write(target, REG_ENABLE, enable);
    raw_write(target, REG_INT_EN, 0);
    raw_write(target, REG_CMD, 0);
    raw_write(target, REG_CMD, 0);
    let _ = writeln!(
        out,
        "{label} run en={:02x} st={:02x}",
        raw_read(target, REG_ENABLE),
        raw_read(target, REG_STATUS)
    );

    // The factory's idle wait: **1000** polls, and then it carries on
    // (file `0x28787C`). The project's driver gives up instead.
    let mut polls = 0u32;
    let mut idle = false;
    while polls < 1000 {
        if raw_read(target, REG_STATUS) & STATUS_BUSY == 0 {
            idle = true;
            break;
        }
        polls += 1;
    }
    let _ = writeln!(out, "{label} idle hit={} n={polls}", u8::from(idle));

    raw_write(target, REG_EVENTS, 0);
    let ctrl = (raw_read(target, REG_CTRL) | CTRL_ENABLE | CTRL_MODE) & !CTRL_STOP;
    raw_write(target, REG_CTRL, ctrl);
    raw_write(target, REG_DATA_OUT, u32::from(addr) << 1);
    raw_write(target, REG_CMD, CMD_ADDRESS);

    let scl = 1u32 << crate::vcom_hw::I2C1_SCL_PIN;
    let mut done = u32::MAX;
    let mut changes = 0u32;
    let mut high = 0u32;
    let mut last = observed_levels(target);
    let mut index = 0u32;
    while index < 200_000 {
        if raw_read(target, REG_CMD) & CMD_DONE != 0 {
            done = index;
            break;
        }
        let now = observed_levels(target);
        if now != last {
            changes += 1;
            last = now;
        }
        if now & scl != 0 {
            high += 1;
        }
        index += 1;
    }
    if done == u32::MAX {
        let _ = writeln!(out, "{label} addr done=none");
    } else {
        let _ = writeln!(out, "{label} addr done={done}");
    }
    let _ = writeln!(
        out,
        "{label} addr cmd={:02x} ev={:02x} st={:02x}",
        raw_read(target, REG_CMD),
        raw_read(target, REG_EVENTS),
        raw_read(target, REG_STATUS)
    );
    let _ = writeln!(out, "{label} addr chg={changes}");
    let _ = writeln!(out, "{label} addr sclhi={high}");
    let _ = writeln!(out, "{label} addr ext={last:08x}");

    raw_write(target, REG_CMD, CMD_STOP);
    let mut stopped = false;
    for _ in 0..100_000 {
        if raw_read(target, REG_CMD) & CMD_DONE != 0 {
            stopped = true;
            break;
        }
    }
    let _ = writeln!(out, "{label} stop done={}", u8::from(stopped));

    raw_write(target, REG_EVENTS, 0);
    raw_write(target, REG_INT_EN, 0);
    raw_write(target, REG_CTRL, 0);
    raw_write(
        target,
        REG_ENABLE,
        raw_read(target, REG_ENABLE) & !ENABLE_RUN,
    );
}

/// The block a GPIO port lives in, or `None` for a port the platform's block
/// map does not name.
#[cfg(feature = "i2c-scan")]
fn port_block(port: u8) -> Option<texet_platform_rk29::bringup::Block> {
    use texet_platform_rk29::bringup::Block;
    match port {
        1 => Some(Block::Gpio1),
        4 => Some(Block::Gpio4),
        5 => Some(Block::Gpio5),
        6 => Some(Block::Gpio6),
        _ => None,
    }
}

#[cfg(feature = "i2c-scan")]
impl ScanDelay for crate::vcom_hw::BoardDelay {
    fn wait_ms(&mut self, ms: u32) {
        crate::clock::sleep_ms(ms as u64);
    }
}

#[cfg(feature = "i2c-scan")]
impl ScanTarget for BoardTarget {
    fn spec(&self) -> &'static BusSpec {
        self.spec
    }

    fn gate_open(&mut self) -> bool {
        use texet_platform_rk29::bringup::{Block, Bus};
        let offset = texet_platform_rk29::clock::gate_register_offset(self.spec.gate_id);
        let bit = texet_platform_rk29::clock::gate_bit(self.spec.gate_id);
        // The gate is **active low**: open means the bit is clear.
        self.bus.read32(Block::Cru, offset) & bit == 0
    }

    fn open_gate(&mut self) {
        use texet_platform_rk29::bringup::{Block, Bus};
        let offset = texet_platform_rk29::clock::gate_register_offset(self.spec.gate_id);
        let bit = texet_platform_rk29::clock::gate_bit(self.spec.gate_id);
        // A read-modify-write: the register holds every gate the tree's
        // enum puts at ids 64…95, and a literal write would close all of
        // them.
        let value = self.bus.read32(Block::Cru, offset);
        self.bus.write32(Block::Cru, offset, value & !bit);
    }

    fn mux_pads(&mut self) -> Option<(u32, u32, u32, u32)> {
        use texet_platform_rk29::iomux;
        let pads = self.spec.pads?;
        let function = pads.function?;
        let before_sda = iomux::read_function(&mut self.grf, pads.port, pads.sda);
        let before_scl = iomux::read_function(&mut self.grf, pads.port, pads.scl);
        iomux::set_function(&mut self.grf, pads.port, pads.scl, function);
        iomux::set_function(&mut self.grf, pads.port, pads.sda, function);
        let after_sda = iomux::read_function(&mut self.grf, pads.port, pads.sda);
        let after_scl = iomux::read_function(&mut self.grf, pads.port, pads.scl);
        Some((before_sda?, before_scl?, after_sda?, after_scl?))
    }

    fn pull_bits(&mut self) -> Option<(bool, bool)> {
        use texet_platform_rk29::iomux;
        let pads = self.spec.pads?;
        let offset = iomux::pull_offset(pads.port)?;
        let value = self.grf.read32(offset);
        Some((value & (1 << pads.sda) != 0, value & (1 << pads.scl) != 0))
    }

    fn live_levels(&mut self) -> Option<(bool, bool)> {
        use texet_platform_rk29::bringup::GPIO_EXT_PORT_OFFSET;
        let pads = self.spec.pads?;
        let port = self.port.as_ref()?;
        let value = port.read32(GPIO_EXT_PORT_OFFSET);
        Some((value & (1 << pads.sda) != 0, value & (1 << pads.scl) != 0))
    }

    fn gpio_state(&mut self) -> Option<(u32, u32, u32)> {
        use texet_platform_rk29::bringup::{GPIO_DDR_OFFSET, GPIO_DR_OFFSET, GPIO_EXT_PORT_OFFSET};
        self.spec.pads?;
        let port = self.port.as_ref()?;
        // Read-only: no DR/DDR/pull value is "corrected" speculatively. The
        // factory's snapshot is the comparator, not a licence to force SCL.
        Some((
            port.read32(GPIO_DR_OFFSET),
            port.read32(GPIO_DDR_OFFSET),
            port.read32(GPIO_EXT_PORT_OFFSET),
        ))
    }

    fn bring_up(&mut self) -> Result<(), I2cError> {
        // The factory holds the controller in reset for ~17 ms before it
        // releases it (file `0x2873C8`), and the wait belongs to the caller.
        self.controller.assert_reset();
        crate::clock::sleep_ms(crate::vcom_hw::I2C_RESET_SETTLE_MS as u64);
        self.controller.release_reset();
        self.controller.start(
            crate::vcom_hw::i2c_source_hz(),
            crate::vcom_hw::I2C_TARGET_HZ,
        )
    }

    fn probe(&mut self, addr: u8) -> Result<(), I2cError> {
        use texet_platform_rk29::touch::I2cHal;
        // **No data byte**: the address phase and a STOP. Nothing is written
        // to the chip.
        self.controller.write(addr, &[])
    }

    fn registers(&mut self) -> I2cSnapshot {
        self.controller.snapshot()
    }

    fn power_edge(&mut self, delay: &mut dyn ScanDelay) -> Result<(), ScanError> {
        use texet_platform_rk29::vcom::{self, Gpio};
        let power = vcom::PAPYRUS_PWR_GPIO;
        let control = vcom::PAPYRUS_VCOM_CTL_GPIO;
        // The factory's order: the rail's enable line goes **low** first —
        // the low-to-high edge is the chip's power-on — and only then does
        // the control line go high (`E-291`).
        self.gpio
            .set_output(power, false)
            .map_err(|_| ScanError::Gpio)?;
        delay.wait_ms(vcom::PROBE_SETTLE_MS);
        self.gpio
            .set_output(power, true)
            .map_err(|_| ScanError::Gpio)?;
        self.gpio
            .set_output(control, true)
            .map_err(|_| ScanError::Gpio)?;
        Ok(())
    }
}

/// The host's tests of this module.
///
/// The test file lives in `tests/` — next to the crate's other integration
/// tests — and is pulled in here as a **module**, so the gate that actually
/// runs (`cargo test --lib`, `scripts/check-kernel-tests.sh`) executes it.
#[cfg(test)]
#[path = "../tests/i2c_scan.rs"]
mod i2c_scan_tests;
