//! The panel, driven over the **real** registers.
//!
//! Everything else in this kernel drives the EBC through a HAL that *records*
//! the register writes, so the sequence can be compared with the factory's
//! (`research/eink/EBC-REFRESH-SEQUENCE.md`). This module is the path that
//! writes to the chip:
//!
//! 1. the panel's **VCOM rail** comes up — the TPS65185 over I²C, the
//!    high-voltage bias the panel needs before it can move at all
//!    (`firmware/kernel/src/vcom_hw.rs`);
//! 2. the panel is brought up — the EBC's bus clock, the bus mux and the
//!    panel's power lines, in the factory's order (`E-241`,
//!    `crates/platform-rk29/src/bringup.rs`);
//! 3. the mode's **phase table** is staged into the EBC's own memory, the
//!    4 KiB aperture at `base + 0x1000` — the factory's own copy, word by
//!    word (`E-246`, `research/unknown-aspects-wave2/EBC-DSP-0x1000.md` §4);
//! 4. the frame's registers are written and the frame runs;
//! 5. the **VCOM rail** goes down — **before** the panel's power lines,
//!    which is the factory's order;
//! 6. the panel's power lines go down.
//!
//! # The order, and where it is enforced
//!
//! The order is enforced in **one** place:
//! [`crate::vcom_hw::drive_with_rail`]. It is the rail's own up/down around
//! the panel's own up/frame/down, so the two cannot drift apart, and it is
//! the code the host tests check
//! (`firmware/kernel/tests/vcom_hw.rs`).
//!
//! It is the **factory's** order, on both edges: the factory takes the rail
//! up first and down first as well
//! (`research/unknown-aspects-wave2/VCOM-ORDER.md` §2, `E-252`). The panel is
//! therefore never left with the high voltage applied while its own supply
//! is already off.
//!
//! # What is written, and where
//!
//! | address | what |
//! |---|---|
//! | `0x20000068` | the CRU's clock gate for the EBC's bus (`hclk_ebook`, **active low**) |
//! | `0x200080C0` | the GRF's bus mux for the panel |
//! | `0x20008048`..`0x20008074` | the GRF's pin-mux fields — the panel's twenty-eight pads on their EBC function |
//! | `0x2003C000` / `0x2008C000` / `0x2003E000` | GPIO 4 / 5 / 6 — the panel's power, CABC and VCOM lines |
//! | `0x10114000` | the EBC's register block, and at `+0x1000` its DSP RAM aperture |
//! | `0x20054000` | the I²C controller behind `i2c-1` — the rail's bus |
//!
//! All of them are the **physical** addresses of this board, taken from the
//! factory kernel's own iomap table (`rk29_io_desc`) and its disassembly.
//! This kernel runs without an MMU, so a physical address is the address to
//! write — the factory's `0xFED0_xxxx` are its *virtual* ones (`E-241`).
//!
//! The **frame's** address is physical too: the EBC reads the frame out of
//! System RAM by DMA, and the address the driver is given in `REG 0x24` is
//! that buffer's physical address — this kernel is linked at a physical
//! address, so the factory's own `+0xA0000000` conversion must **not** be
//! applied here (`E-239`, `research/eink/wave3/EBC-IMAGE-BUFFER.md` §0).
//!
//! # The module is only compiled for the board
//!
//! It is behind the `panel-hw` feature, which is **off** by default and must
//! never be on in the QEMU build: there the MMIO addresses are not mapped,
//! and a write to them would fault rather than reach a chip.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use texet_firmware_drivers::SyntheticWaveform;
use texet_platform_rk29::backend::{MmioBackend, MmioBus};
use texet_platform_rk29::bringup;
use texet_platform_rk29::dspram;
use texet_platform_rk29::frontlight;
use texet_platform_rk29::iomux;
use texet_platform_rk29::mmio::MmioWindow;
use texet_platform_rk29::regs;
use texet_platform_rk29::waveform::WaveformBlob;
use texet_reader_app::ReaderApp;

use crate::display::{
    self, ExperimentProbe, HwReport, PanelDrive, PanelProbe, PreFrame, Source, TimedHal,
};
use crate::vcom_hw::{self, DriveError, PowerPath, VcomHw};

/// The front light's brightness for **this image**, from
/// `TEXET_FRONTLIGHT` at compile time — `0..=255`, absent meaning **off**.
///
/// The value is checked while the crate compiles: a non-numeric or
/// out-of-range word fails the build, so an image can never carry a
/// brightness nobody chose. Off by default, because an image must not light
/// the panel unexpectedly (`docs/night-run-plan.md`, W1).
const FRONTLIGHT_INPUT: Option<&str> = option_env!("TEXET_FRONTLIGHT");
/// `None` = **off** — either the knob is absent, or it says `0`. A `Some`
/// is a brightness the sequence will really be programmed with.
const FRONTLIGHT_BRIGHTNESS: Option<u8> = match FRONTLIGHT_INPUT {
    None => None,
    Some(text) => match parse_brightness(text) {
        0 => None,
        brightness => Some(brightness),
    },
};

/// How many **complete reset→Home experiments** one boot drives, from
/// `TEXET_EXPERIMENTS` at compile time — `1..=4`, absent meaning **one**.
///
/// Two is the plan's first write: the same page, the same voltage, the same
/// layout, twice, with a cue and a photograph for each. That is the control
/// that separates a **repeat-frame defect** from a VCOM effect — a question
/// the twelve-pass repeat (`TEXET_REPEAT`) cannot answer, because those
/// passes never reset the pair between them.
const EXPERIMENTS_INPUT: Option<&str> = option_env!("TEXET_EXPERIMENTS");
const EXPERIMENTS_PER_BOOT: usize = match EXPERIMENTS_INPUT {
    None => 1,
    Some(text) => parse_experiments(text),
};
#[cfg(feature = "vcom-held")]
const _: () = assert!(
    EXPERIMENTS_PER_BOOT == 1,
    "vcom-held requires one reset-to-Home experiment"
);

/// Parses `TEXET_EXPERIMENTS` in a const context: a whole number in 1..=4.
const fn parse_experiments(text: &str) -> usize {
    let bytes = text.as_bytes();
    if bytes.is_empty() {
        panic!("TEXET_EXPERIMENTS is empty: it must hold a number in 1..=4");
    }
    let mut value: usize = 0;
    let mut index = 0;
    while index < bytes.len() {
        let byte = bytes[index];
        if byte < b'0' || byte > b'9' {
            panic!("TEXET_EXPERIMENTS must be a whole number in 1..=4");
        }
        value = value * 10 + (byte - b'0') as usize;
        if value > 4 {
            panic!("TEXET_EXPERIMENTS is above 4");
        }
        index += 1;
    }
    if value == 0 {
        panic!("TEXET_EXPERIMENTS is zero: at least one experiment is required");
    }
    value
}

/// Parses `TEXET_FRONTLIGHT` in a const context.
const fn parse_brightness(text: &str) -> u8 {
    let bytes = text.as_bytes();
    if bytes.is_empty() {
        panic!("TEXET_FRONTLIGHT is empty: it must hold a brightness in 0..=255");
    }
    let mut value: u32 = 0;
    let mut index = 0;
    while index < bytes.len() {
        let byte = bytes[index];
        if byte < b'0' || byte > b'9' {
            panic!("TEXET_FRONTLIGHT must be a whole number in 0..=255");
        }
        value = value * 10 + (byte - b'0') as u32;
        if value > 255 {
            panic!("TEXET_FRONTLIGHT is above 255");
        }
        index += 1;
    }
    value as u8
}

/// Drives one frame on the real hardware.
///
/// The order is the one [`vcom_hw::drive_with_rail`] enforces: the **VCOM
/// rail** first, then the panel's own power lines, then the frame; the
/// **rail goes down first** as well, and the panel's power lines after it.
///
/// The phase table can only be staged when the **board's own container** is
/// there: the vendor blob is a third-party binary and is not committed, and
/// the synthetic fallback table is not the panel's. So a build without the
/// container drives nothing and says so.
pub fn drive(
    reader: &ReaderApp,
    temperature_c: i32,
    waveform: Option<WaveformBlob>,
    phases: usize,
) -> ExperimentProbe {
    // SAFETY: the board build. The CRU, the GRF and the three GPIO ports are
    // mapped in this firmware's address space (no MMU), and the panel's
    // bring-up is what makes the EBC's own block reachable.
    let mut bus = unsafe { MmioBus::new() };
    use bringup::Bus as _;
    let initial_gates = bus.read32(bringup::Block::Cru, bringup::CRU_CLKGATE3_OFFSET);
    // The front light: an **additive** step, and the first one, so the lamp
    // is already running when the panel's rails come up. It is off unless
    // the image was built with `TEXET_FRONTLIGHT` (0…255): an image must
    // never light the panel unexpectedly (`docs/night-run-plan.md`, W1).
    //
    // It touches the PWM block, its CRU gate and the `GPIO1B5` pad only —
    // never GPIO 186, the panel's own power line, whose polarity is
    // contested (`research/unknown-aspects/FRONTLIGHT-DEEP.md` §6).
    if let Some(brightness) = FRONTLIGHT_BRIGHTNESS {
        let duty = frontlight::enable(&mut bus, brightness);
        // The read-back is the line that says whether the block received the
        // writes at all: a gated block reads as zeros. If these words are the
        // sequence's, the PWM is clocked and a dark panel is the LED rail's
        // business (GPIO 186); if they are zero, the gate or the pad is wrong.
        let (gate, ctrl, duty_back, period_back, mask_back) = frontlight::read_back(&mut bus);
        mark(&format!(
            "panel: frontlight brightness={brightness} duty={duty} regs gate=0x{gate:08X} ctl=0x{ctrl:08X} duty=0x{duty_back:08X} period=0x{period_back:08X} mask=0x{mask_back:08X}"
        ));
    } else {
        mark("panel: frontlight=off");
    }
    // SAFETY: as above — the EBC's register block, 16 KiB at `0x10114000`,
    // whose offset `0x1000` is the DSP RAM aperture.
    let mut window = unsafe { MmioWindow::new(regs::EBC_BASE) };
    // SAFETY: as above, and the EBC's bus clock is opened by the preparation
    // below before a single register is written.
    //
    // The HAL is **wrapped**: the wrapper times the wait for the frame-done
    // bit, which is the panel's own refresh duration — the number the
    // simulator's timings are still a placeholder for (`E-295`).
    let mut ebc_backend = unsafe { MmioBackend::new(regs::EBC_BASE) };
    let poll_hz = crate::clock::measured_rate_hz().unwrap_or(36_000_000);
    ebc_backend.set_wait_clock(Some((
        crate::clock::installed_ticks as fn() -> u64,
        poll_hz,
    )));
    let hal = TimedHal::new(ebc_backend);

    // The VCOM rail: the controller behind `i2c-1` (physical `0x2005_4000`)
    // and the rail's own two pins on GPIO port 6.
    //
    // SAFETY: the board build — the controller's register block and GPIO
    // port 6 are mapped in this firmware's address space (no MMU).
    let mut rail = match unsafe { VcomHw::board(vcom_hw::i2c_source_hz()) } {
        Ok(rail) => rail,
        Err(error) => {
            // The rail fails closed: without the controller's `"i2c"` clock
            // the rail cannot be opened, and the panel must not be driven
            // without its bias.
            return failed(
                &format!("the VCOM rail did not come up: {error:?}"),
                waveform.is_some(),
            );
        }
    };

    let mut preparation = BoardPreparation {
        bus: &mut bus,
        #[cfg(feature = "ui-frame")]
        programmed_selector: 0,
        window: &mut window,
        hal: Some(hal),
        blob: waveform.as_ref(),
        reader,
        temperature_c,
        phases,
        fingerprint: None,
        probe: None,
        run: None,
    };

    // The order, in one place: the rail up, the panel's power lines up, the
    // frame, the rail down, the panel's power lines down — the factory's
    // order on both edges.
    //
    // The voltage is the one **this image was built with**
    // (`vcom_hw::VCOM_MV`): the **measured** voltage when the build was
    // given one — and the project's own **unconfirmed** default otherwise,
    // because the factory's is not a constant in its kernel and stays
    // UNKNOWN (`research/unknown-aspects-wave2/VCOM-ORDER.md` §5). A
    // panel-driving image cannot be built without a measured voltage at
    // all (`vcom_hw`'s own guard).
    //
    // The **drive marker** goes first: it opens the interval the host times,
    // so the whole hardware cycle — the rail, the bring-up, the frame and the
    // teardown — is measured rather than guessed.
    mark("panel: drive start");
    // The rate the panel path's writes go out at. The probe has always said
    // it; the drive path did not, so a failed wait could not rule the bus out
    // (`E-405`).
    if let Some((hz, divider)) = vcom_hw::bus_clock(&mut rail) {
        mark(&format!("panel: i2c scl={hz} Hz div=0x{divider:02X}"));
    }
    // **Which waveform** the frame will be driven with. The board's own
    // container and the synthetic stand-in are both accepted by the driver,
    // and only the container carries this panel's phase tables — so a run
    // whose glass did not move must be able to say which one it used. The
    // line is printed **before** the drive, because the drive can end in a
    // wait that never returns (`E-407`).
    mark(&format!(
        "panel: waveform={} phases={}",
        if preparation.blob.is_some() {
            "container"
        } else {
            "synthetic"
        },
        preparation.phases
    ));
    // The board's power state is a **step** of the drive: it comes before the
    // rail, and so before the chip — the factory's chip was in that state
    // when it answered (`E-309`).
    let mut state = vcom_hw::BoardPower;
    #[cfg(not(feature = "vcom-held"))]
    let outcome =
        vcom_hw::drive_with_rail(&mut rail, &mut state, &mut preparation, vcom_hw::VCOM_MV);
    #[cfg(feature = "vcom-held")]
    let outcome =
        vcom_hw::drive_with_held_rail(&mut rail, &mut state, &mut preparation, |panel, check| {
            panel.drive_frame(check)
        });

    // Observe the shared gates again after shutdown reporting, without retrying any write.
    let late_gates = preparation
        .bus
        .read32(bringup::Block::Cru, bringup::CRU_CLKGATE3_OFFSET);
    mark(&format!(
        "panel: CLKGATE3 initial=0x{initial_gates:08X} late=0x{late_gates:08X}"
    ));

    // A separate camera cue, not a verdict on either light or shutdown.
    #[cfg(all(
        feature = "ui-frame",
        feature = "vcom-held",
        not(feature = "panel-pair")
    ))]
    if preparation.probe.as_ref().is_some_and(|probe| {
        vcom_hw::frame_completed(probe.reader.hw.as_ref(), probe.reader.sequence_ok)
    }) {
        mark("panel: residue: RETAINED home after shutdown attempt; inspect glass if visible");
        if let Some(hw) = preparation
            .probe
            .as_ref()
            .and_then(|p| p.reader.hw.as_ref())
        {
            mark(&format!(
                "panel: completed Home sample wait_irq_ns={:?} chunks={}",
                hw.refresh_ns, hw.staged_chunks
            ));
        }
    }

    match outcome {
        Ok(()) => {
            #[cfg(not(feature = "vcom-held"))]
            report_vcom_ready(&rail);
            preparation
                .probe
                .take()
                .unwrap_or_else(|| failed("the frame was never driven", waveform.is_some()))
        }
        #[cfg(feature = "vcom-held")]
        Err(DriveError::Held(stage, error)) => failed(
            &format!("held VCOM check failed {stage}: {error:?}"),
            waveform.is_some(),
        ),
        Err(DriveError::Rail(error)) => {
            // A `VcomTimeout` on its own is a word, and Board44's word cost a
            // whole visit: it printed no sample at all (`E-404`). The wait
            // keeps them now, and they reach the console here.
            report_ready_watch(&rail);
            failed(
                &format!("the VCOM rail failed: {error:?}"),
                waveform.is_some(),
            )
        }
        Err(DriveError::Panel(message)) => {
            #[cfg(feature = "vcom-held")]
            if let Some(probe) = preparation.probe.take()
                && !vcom_hw::frame_completed(probe.reader.hw.as_ref(), probe.reader.sequence_ok)
            {
                // Keep frame diagnostics, but never mask a shutdown error
                // with a previously successful Home probe.
                return probe;
            }
            failed(message, waveform.is_some())
        }
        // The sweep's own guard stopped the series; the rail and the panel's
        // lines were taken down by `drive_with_rail` on the way out.
        Err(DriveError::Sweep(reason)) => failed(reason, waveform.is_some()),
    }
}

/// Prints the moment a **successful** wait found the ready bit.
///
/// The wait's table is printed only when it gives up, so a run that worked
/// used to look like a run that never got there. This line is the success's
/// own evidence: the moment the bit was read, and which of the two programs
/// found it (`E-406`).
#[cfg(not(feature = "vcom-held"))]
fn report_vcom_ready(rail: &VcomHw) {
    use texet_platform_rk29::vcom::VcomRail;

    let Some(watch) = VcomRail::last_ready_watch(rail) else {
        return;
    };
    if let Some((retried, at)) = watch.ready_moment() {
        mark(&format!(
            "panel: vcom ready +{at}ms program={}",
            if retried { 2 } else { 1 }
        ));
    }
}

/// Prints what the readiness wait saw, moment by moment.
///
/// One line per moment, with the two registers that would say **why** the bit
/// did not come: `INT_STATUS1` and the power-good register. The panel path is
/// where a failed wait becomes a measurement instead of a silence (`E-404`).
///
/// Then the chip's own registers, before the program and after the wait — the
/// dump that says whether the writes that should have moved the bit ever
/// landed (`E-405`).
fn report_ready_watch(rail: &VcomHw) {
    use texet_platform_rk29::vcom::{INT_STATUS1_VCOM_READY, VcomRail};

    let Some(watch) = VcomRail::last_ready_watch(rail) else {
        return;
    };
    for &(at, status, power) in watch.taken() {
        mark(&format!(
            "panel: vcom wait +{at}ms int=0x{status:02X} pg=0x{power:02X} ready={}",
            u8::from(status & INT_STATUS1_VCOM_READY != 0)
        ));
    }
    if let Some(registers) = watch.before {
        report_registers("before", &registers);
    }
    for &(at, status, power) in watch.retried() {
        mark(&format!(
            "panel: vcom retry +{at}ms int=0x{status:02X} pg=0x{power:02X} ready={}",
            u8::from(status & INT_STATUS1_VCOM_READY != 0)
        ));
    }
    if let Some(registers) = watch.after {
        report_registers("after", &registers);
    }
}

/// One line: the chip's own registers, and what the factory's `power_ack`
/// rule would say about them (`(value & 0xFA) == 0xFA`, file `0x1A42BC`).
fn report_registers(when: &str, registers: &texet_platform_rk29::vcom::VcomRegisters) {
    mark(&format!(
        "panel: vcom regs {when} revid=0x{:02X} enable=0x{:02X} vcom1=0x{:02X} vcom2=0x{:02X} pg=0x{:02X} pg_ok={} update_bit={}",
        registers.revid,
        registers.enable,
        registers.vcom1,
        registers.vcom2,
        registers.power_good,
        u8::from(registers.power_is_good()),
        u8::from(registers.update_bit_set())
    ));
}

/// The board's preparation: the panel's power-up, its phase table and the
/// **one** working set this boot drives from.
struct BoardPreparation<'a> {
    /// The CRU, the GRF and the GPIO ports — the bring-up's bus.
    bus: &'a mut MmioBus,
    #[cfg(feature = "ui-frame")]
    programmed_selector: u32,
    /// The EBC's register block, whose offset `0x1000` is the aperture.
    window: &'a mut MmioWindow,
    /// The EBC's own registers, taken **once** by the run.
    ///
    /// The wrapper is what **measures** the refresh: it times the wait for
    /// the frame-done bit with the kernel's clock. After the first frame it
    /// belongs to the run; a second controller bring-up in the same boot
    /// therefore has no HAL and says so instead of resetting one the panel
    /// may already be using.
    hal: Option<TimedHal<MmioBackend>>,
    /// The board's own container, when the loader staged one.
    blob: Option<&'a WaveformBlob>,
    /// The reader — what the first frame is drawn from.
    reader: &'a ReaderApp,
    /// The panel's temperature — the container's tables are per temperature.
    temperature_c: i32,
    /// The number of phases the frame is driven with.
    phases: usize,
    /// The **content** of the phase table that was staged — what the console
    /// reports as `nz=` and `crc=`, so the log can tell the factory's table
    /// from a run of zeros (`E-273`).
    fingerprint: Option<texet_platform_rk29::waveform::TableFingerprint>,
    /// What the frames produced.
    probe: Option<ExperimentProbe>,
    /// **This boot's only working set**: the code buffer, the source window,
    /// the history, the lane array and the two 4-bpp payloads.
    ///
    /// It is created on the first frame and **reused** by every later frame
    /// in the same drive (`TEXET_VCOM_SWEEP` steps, a second fixed-code
    /// experiment). Building a second run would ask the bump heap for another
    /// 8.8 MB it does not have — and the heap never frees, so the refusal
    /// would arrive only after the first run had already taken its share
    /// (`docs/MISSION-STATE.md` §146).
    run: Option<display::PanelRun<'a, TimedHal<MmioBackend>>>,
}

/// The **phase-table half** of the preparation.
///
/// It borrows the aperture and copies the container's table into it; it owns
/// no storage of its own. Split out from [`BoardPreparation`] so that the
/// long-lived run and the per-frame staging can be borrowed at the same time
/// — the report after a frame is the fingerprint this wrote.
struct PhaseTable<'a, 'w> {
    #[cfg(feature = "ui-frame")]
    bus: &'w mut MmioBus,
    #[cfg(feature = "ui-frame")]
    programmed_selector: u32,
    #[cfg(feature = "vcom-held")]
    check: &'w mut dyn FnMut(&'static str) -> Result<(), &'static str>,
    blob: Option<&'a WaveformBlob>,
    window: &'w mut MmioWindow,
    temperature_c: i32,
    fingerprint: Option<texet_platform_rk29::waveform::TableFingerprint>,
}

impl PreFrame for PhaseTable<'_, '_> {
    #[cfg(feature = "ui-frame")]
    fn before_go(&mut self, stage: &'static str, first: bool) -> Result<(), &'static str> {
        #[cfg(feature = "vcom-held")]
        if first {
            (self.check)(stage)?;
        }
        let _ = first;
        crate::panel_control::verify_selector(self.bus, self.programmed_selector, stage, mark)?;
        #[cfg(target_arch = "arm")]
        {
            let sctlr: u32;
            // SAFETY: privileged read of the same SCTLR sampled at boot.
            unsafe { core::arch::asm!("mrc p15, 0, {0}, c1, c0, 0", out(reg) sctlr) };
            mark(&format!("panel: DMA {stage} sctlr=0x{sctlr:08X}"));
            // SAFETY: order the payload and LUT stores before GO. This is
            // not a cache clean and does not change any control register.
            unsafe { core::arch::asm!("dsb sy", options(nostack, preserves_flags)) };
        }
        Ok(())
    }

    fn wait_photo_ms(&mut self, _stage: &str, ms: u64) -> bool {
        #[cfg(feature = "vcom-held")]
        return crate::clock::self_check(ms).is_some();
        #[cfg(not(feature = "vcom-held"))]
        crate::clock::wait_about_ms(ms)
    }

    /// Stages the mode's phase table.
    ///
    /// Returns the number of 64-byte phase chunks that went in — the
    /// factory's *count*, which decides which ending the frame gets
    /// (`crates/platform-rk29/src/ebc.rs`, `FrameTail`).
    fn prepare(&mut self, mode_id: u8) -> Result<u32, &'static str> {
        // The mode's phase table into the EBC's own memory. The factory
        // copies a whole 4 KiB page when the table is longer than 64 chunks
        // and a short tail otherwise
        // (`research/unknown-aspects-wave2/EBC-DSP-0x1000.md` §4–§5).
        let Some(blob) = self.blob else {
            return Err("no waveform container: the panel has no phase table");
        };
        let Some(image) = dspram::image_for(blob, mode_id, self.temperature_c) else {
            return Err("the container carries no phase table for this mode and temperature");
        };
        let Some(page) = image.page(0) else {
            return Err("the phase table has no page to stage");
        };
        let chunks = page.phases() as u32;
        // What went in, measured: the table's own content. The count says how
        // much; this says what — and it is the difference between the
        // factory's table and the run of zeros the old rule produced
        // (`E-273`).
        self.fingerprint = Some(texet_platform_rk29::waveform::fingerprint(image.table()));
        // The window's error type is `Infallible`: the write cannot fail.
        dspram::write_page(self.window, &page).unwrap_or(());
        Ok(chunks)
    }

    /// The number of phases the **reset** table holds at this run's own
    /// temperature — the container's decode of mode 5 (`0x91`, the RST form).
    ///
    /// `None` when there is no container, or it carries no table for the mode
    /// at this temperature: the reset then cannot be staged, and the caller
    /// must not drive Home over it.
    fn reset_phases(&mut self, mode_id: u8) -> Option<usize> {
        let blob = self.blob?;
        dspram::image_for(blob, mode_id, self.temperature_c).map(|image| image.phases())
    }

    /// Stages **one page** of the reset table into the EBC's aperture.
    ///
    /// The table is decoded at the run's **actual** temperature (`self.temperature_c`)
    /// — the container's tables are per band, and a page staged from another
    /// band's table is not the waveform the factory would drive. The page
    /// replaces the aperture's content, exactly as the factory's own copy
    /// does (a short tail page leaves the rest as it was), and its chunk
    /// count is what the page's ending is built from.
    fn stage_page(&mut self, mode_id: u8, page: usize) -> Result<u32, &'static str> {
        let Some(blob) = self.blob else {
            return Err("no waveform container: the reset has no phase table");
        };
        let Some(image) = dspram::image_for(blob, mode_id, self.temperature_c) else {
            return Err("the container carries no reset phase table at this temperature");
        };
        let Some(page) = image.page(page) else {
            return Err("the reset table has no such page");
        };
        let chunks = page.phases() as u32;
        // What went into the aperture, measured — the same fingerprint the
        // mode-3 path reports, so the reset's table is checkable too.
        self.fingerprint = Some(texet_platform_rk29::waveform::fingerprint(image.table()));
        dspram::write_page(self.window, &page).unwrap_or(());
        Ok(chunks)
    }
}

impl PowerPath for BoardPreparation<'_> {
    type Error = &'static str;

    /// The factory's order: the pixel clock's source and rate, the clock
    /// gates and bus mux, then scan timing before the TPS65185 is enabled.
    ///
    /// The clock report is printed **before the frame** on purpose: it says
    /// which PLL `dclk_ebook` came from, what `GPLL_CON` held, and what the
    /// divider works out to. Board68 ran a 28.7-second frame because that
    /// line did not exist yet and the source was the codec PLL.
    fn prepare_controller(&mut self) -> Result<(), Self::Error> {
        let clock = crate::panel_control::prepare(
            self.bus,
            self.hal.as_mut(),
            crate::clock::self_check,
            mark,
        )?;
        #[cfg(feature = "ui-frame")]
        {
            self.programmed_selector = clock.clksel_after;
        }
        #[cfg(feature = "ui-frame")]
        if let Some(plan) = texet_platform_rk29::clock::selected_ebook_bus_plan() {
            use texet_platform_rk29::bringup::Bus as _;
            use texet_platform_rk29::clock as pclk;
            let cru_offset = pclk::EBOOK_CLKSEL_OFFSET;
            let dclk_mask = (pclk::EBOOK_SOURCE_MASK << pclk::EBOOK_SOURCE_SHIFT)
                | (pclk::EBOOK_DIV_MASK << pclk::EBOOK_DIV_SHIFT);
            let clksel_before = self.bus.read32(bringup::Block::Cru, cru_offset);
            let clksel_planned = plan.apply(clksel_before);
            if clksel_planned != clksel_before {
                self.bus
                    .write32(bringup::Block::Cru, cru_offset, clksel_planned);
                pclk::dsb_barrier();
            }
            let clksel_actual = self.bus.read32(bringup::Block::Cru, cru_offset);
            let mode_con = self
                .bus
                .read32(bringup::Block::Cru, pclk::CRU_MODE_CON_OFFSET);
            // DPLL_CON is CRU + 0x04 (same read-only offset as below).
            let dpll_con = self.bus.read32(bringup::Block::Cru, 0x04);
            // Factory ddr_pll mode field is bits [7:6], NORMAL = 1
            // (ddr_pll_recalc 0xC043D24C and SRAM 0xC091D0A4).
            let ddr_hz: u64 = if (mode_con >> 6) & 3 == 1 {
                pclk::pll_rate_hz(dpll_con)
            } else {
                pclk::XIN_HZ
            };
            let aclk_hz = plan.aclk_hz(ddr_hz);
            let hclk_hz = plan.hclk_ebook_hz(ddr_hz);
            mark(&format!(
                "panel: ebc bus clock plan={plan:?} clksel=0x{clksel_before:08X}->0x{clksel_actual:08X} planned=0x{clksel_planned:08X} dpll_con=0x{dpll_con:08X} ddr_hz={ddr_hz} aclk_hz={aclk_hz} hclk_ebook_hz={hclk_hz} dclk_hz={} sdclk_hz={}",
                clock.rate_hz,
                clock.rate_hz / 4,
            ));
            if ((clksel_actual ^ clksel_planned) & pclk::EBOOK_BUS_DIVIDER_MASK) != 0
                || ((clksel_actual ^ clksel_before) & dclk_mask) != 0
            {
                return Err("EBC bus divider read-back did not match");
            }
            self.programmed_selector = clksel_actual;
        }
        let _ = clock;
        Ok(())
    }

    fn power_up(&mut self) -> Result<(), Self::Error> {
        crate::panel_control::power_up(self.bus)
    }

    fn frame(&mut self) -> Result<(), Self::Error> {
        #[cfg(not(feature = "vcom-held"))]
        return self.drive_frame();
        #[cfg(feature = "vcom-held")]
        Err("held VCOM requires a pre-GO check")
    }

    /// The chip's own registers, read while its rails are up.
    ///
    /// One line: the revision (is a chip there at all), `ENABLE` (did the
    /// rails-on mask land), the two VCOM images and `power_good` (`0xFA` is
    /// the factory's "good", `0x00` the rails down). A rail that cannot read
    /// prints nothing — an absent number is not a zero.
    fn rail_ready<R: texet_platform_rk29::vcom::VcomRail>(&mut self, rail: &mut R, stage: &str) {
        // What the chip says **before** anything else is done to it.
        if let Some(r) = rail.registers() {
            mark(&format!(
                "panel: rail before[{stage}] revid=0x{:02X} enable=0x{:02X} vcom1=0x{:02X} vcom2=0x{:02X} power_good=0x{:02X}",
                r.revid, r.enable, r.vcom1, r.vcom2, r.power_good
            ));
        }
        // ...and what it says after the rail-on mask is written **again**, when
        // it reported the rails down. The mask that `power_on` writes can be
        // cleared by the part's own power edge (`E-291`); board57 measured
        // `enable=0x00` with the VCOM code still intact, so the drive asks the
        // chip once more and prints the answer instead of assuming.
        // ...and the part's own account of the sequence it ran: a rail fault,
        // a thermal event or a timeout is written here, and it is a different
        // fault from a mask that never landed.
        if let Some((one, two)) = rail.status() {
            mark(&format!(
                "panel: chip[{stage}] int1=0x{one:02X} int2=0x{two:02X}"
            ));
        }
        if let Some(r) = rail.ensure_rails_up() {
            mark(&format!(
                "panel: rail after [{stage}] revid=0x{:02X} enable=0x{:02X} vcom1=0x{:02X} vcom2=0x{:02X} power_good=0x{:02X}",
                r.revid, r.enable, r.vcom1, r.vcom2, r.power_good
            ));
        }
    }

    /// The panel's power lines go down — **after** the rail, which is the
    /// factory's order (see the module's header).
    fn power_down(&mut self) -> Result<(), Self::Error> {
        crate::panel_control::power_down(self.bus)
    }
}

impl BoardPreparation<'_> {
    /// The frame itself — the same call the host path makes, with the real
    /// registers behind it.
    fn drive_frame(
        &mut self,
        #[cfg(feature = "vcom-held")] check: &mut dyn FnMut(
            &'static str,
        ) -> Result<(), &'static str>,
    ) -> Result<(), &'static str> {
        // The frame's own **timing**. The kernel has no working timer
        // (`Milestone::TimerReady` is still pending), so the *host's* clock is
        // the one that measures: the capture tool timestamps every line it
        // writes, and these two markers bracket the frame exactly. What
        // comes out is a **measurement** of how long the panel actually took
        // — the one number the simulator's timings are still a placeholder
        // for (`docs/KNOWN-LIMITATIONS.md` §4).
        // The **analogue side**, read back before the frame. `frame=done`
        // proves the EBC sequenced its writes; it does not prove the panel
        // was allowed to move. Board51 completed the frame with the board's
        // own 54-phase table and the glass still did not change, so what is
        // left to look at is the pins: GPIO 186 is the panel's power line
        // (port 5, pin 26) and GPIO 209 the VCOM control (port 6, pin 17).
        // `EXT_PORT` is the pad's **live** level; `DR` is what the block last
        // wrote and `DDR` says whether the pin is an output at all.
        use texet_platform_rk29::bringup::Bus as _;
        // **The clock tree, read back.** The CRU's `CLKSEL` registers hold the
        // source and the divider of every clock the EBC and the panel depend
        // on, and this kernel has never programmed one of them: it opens gates
        // and stops there. The factory sets `dclk_ebook` to 80 MHz
        // (`research/eink/wave3/EBC-BRINGUP.md` §1), and the refresh measures
        // 45x slower than the panel's declared rate - which is what an
        // un-programmed divider looks like. Reading them is safe and answers
        // it: nothing here is written.
        {
            use texet_platform_rk29::clock::{CRU_CLKSEL_COUNT, CRU_CLKSEL0_OFFSET};
            // RK2918-PERIPHERAL-MAP: DPLL_CON is CRU + 0x04. Read only.
            let dpll = self.bus.read32(bringup::Block::Cru, 0x04);
            mark(&format!("panel: cru DPLL_CON=0x{dpll:08X}"));
            let mut line = alloc::string::String::from("panel: cru clksel");
            for index in 0..CRU_CLKSEL_COUNT {
                let value = self
                    .bus
                    .read32(bringup::Block::Cru, CRU_CLKSEL0_OFFSET + index * 4);
                line.push_str(&alloc::format!(" {index}=0x{value:08X}"));
                if index % 6 == 5 || index + 1 == CRU_CLKSEL_COUNT {
                    mark(&line);
                    line = alloc::string::String::from("panel: cru clksel");
                }
            }
        }
        // Port 0 is where the panel's **drive codes** leave the SoC: `GDOE`
        // is `GPIO0_B7`, `SDOE` is `GPIO0_D0`, and `GDCLK`, `GDSP`, `GDR1`,
        // `BORDER0`/`BORDER1`, `VCOM`, `SDSHR` and `SDCE0`–`SDCE2` are on the
        // same port — so its `DR`/`DDR`/`EXT_PORT` say whether those lines
        // exist at all and what they are doing during the frame. The port
        // also carries the NAND's chip selects, so its `DR`/`DDR` show flash
        // traffic as well. **Read only**: three reads, nothing is written.
        for (name, block) in [
            ("gpio5", bringup::Block::Gpio5),
            ("gpio6", bringup::Block::Gpio6),
            ("gpio0", bringup::Block::Gpio0),
        ] {
            let dr = self.bus.read32(block, bringup::GPIO_DR_OFFSET);
            let ddr = self.bus.read32(block, bringup::GPIO_DDR_OFFSET);
            let ext = self.bus.read32(block, bringup::GPIO_EXT_PORT_OFFSET);
            mark(&format!(
                "panel: {name} dr=0x{dr:08X} ddr=0x{ddr:08X} ext=0x{ext:08X}"
            ));
        }
        // SAFETY: this is the board GRF, already mapped by the bring-up.
        // Sample the individual pin fields without changing the mux.
        let mut grf = unsafe { MmioWindow::with_size(iomux::GRF_BASE, iomux::GRF_SIZE) };
        let gdoe = iomux::read_function(&mut grf, 0, 15); // gpio0b7
        let sdoe = iomux::read_function(&mut grf, 0, 24); // gpio0d0
        mark(&format!(
            "panel: iomux raw fields gdoe={gdoe:?} sdoe={sdoe:?}"
        ));
        let mut mismatch = 0u32;
        for (i, (port, pin)) in bringup::EBC_PIN_MUX.into_iter().enumerate() {
            if iomux::read_function(&mut grf, port, pin) != Some(bringup::EBC_PIN_MUX_FUNCTION) {
                mismatch |= 1 << i;
            }
        }
        mark(&format!(
            "panel: iomux EBC pads={} mismatch=0x{mismatch:08X}",
            bringup::EBC_PIN_MUX.len()
        ));
        mark("panel: frame start");
        // **One working set per boot.** The run is built on the first frame
        // and reused by every later one in this drive. Building a second run
        // would ask the bump heap for another ~8.8 MB after the first had
        // already taken its share — the heap never frees, so a multi-point
        // experiment would be refused after its first point, which is exactly
        // how the Board83 sweep stopped (§146).
        let Self {
            #[cfg(feature = "ui-frame")]
            bus,
            #[cfg(not(feature = "ui-frame"))]
                bus: _,
            #[cfg(feature = "ui-frame")]
            programmed_selector,
            window,
            hal,
            blob,
            reader,
            temperature_c,
            phases,
            fingerprint,
            probe: probe_slot,
            run,
        } = self;
        if run.is_none() {
            let Some(hal) = hal.take() else {
                // The panel path has one controller bring-up per boot. The
                // alternative — a second HAL over registers the panel may
                // still be using — is the state this error exists to refuse.
                mark("panel: the EBC's registers were already driven once");
                return Err("the EBC's registers were already driven once");
            };
            let source = match *blob {
                Some(container) => Source::Container(container),
                None => Source::Synthetic(SyntheticWaveform::new(*phases)),
            };
            // The power path already verified REG 0x04 before enabling the rail.
            match display::PanelRun::new(hal, source, *temperature_c, *phases, true) {
                Some(created) => *run = Some(created),
                None => {
                    // Refused **before** the pair is touched: the frame does
                    // not fit, and the boot says so instead of taking the
                    // kernel down with a failed allocation.
                    mark("panel: the frame did not fit in the heap");
                    return Err("the frame did not fit in the heap");
                }
            }
        }
        let Some(run) = run.as_mut() else {
            return Err("the frame's run was not built");
        };
        // The staging half is rebuilt for every frame because it borrows the
        // aperture; the run it stages into is the boot's one.
        let mut table = PhaseTable {
            #[cfg(feature = "ui-frame")]
            bus,
            #[cfg(feature = "ui-frame")]
            programmed_selector: *programmed_selector,
            #[cfg(feature = "vcom-held")]
            check,
            blob: *blob,
            window,
            temperature_c: *temperature_c,
            fingerprint: *fingerprint,
        };
        // **One boot, N complete experiments.** Each turn of the loop is a
        // whole reset→Home on the same run: the pair is white again, the
        // cues carry the experiment's suffix, and a failure stops the series
        // where it failed — the next experiment is never started over a bad
        // one.
        let experiments = EXPERIMENTS_PER_BOOT;
        let mut last = None;
        for experiment in 1..=experiments {
            if experiments > 1 {
                mark(&format!("panel: experiment {experiment} of {experiments}"));
            }
            let probe = display::run_experiment(run, &mut table, experiment, reader)?;
            *fingerprint = table.fingerprint;
            // **The reset's verdict travels the drive's own path.** A reset
            // that did not complete means Home was never driven: this is a
            // failure of the drive — the rail and the panel's power lines come
            // down through [`vcom_hw::drive_with_rail`] either way. The reason
            // itself is already on the console (the reset prints it).
            if probe
                .reset
                .as_ref()
                .is_some_and(|reset| reset.failure.is_some())
            {
                mark(&format!(
                    "panel: frame not driven: the reset did not complete in experiment {experiment}"
                ));
                #[cfg(feature = "vcom-held")]
                {
                    *probe_slot = Some(probe);
                }
                return Err("the panel reset failed: Home was not driven");
            }
            // The marker is the **frame's** own verdict, and the verdict is
            // the hardware's: `mode` is set when the refresh was *planned*, so
            // it says nothing about a Home whose frame-done bit never arrived.
            // Reading it as done is what printed `panel: frame done` over the
            // same run's `NO-DONE` (`docs/review.md` item 4).
            let planned = probe.reader.mode.is_some();
            if !vcom_hw::frame_completed(probe.reader.hw.as_ref(), probe.reader.sequence_ok) {
                // The reason the hardware gave — the driver's own error — goes
                // on the console. The failure itself travels the drive's own
                // path, so the rail and the panel's power lines still come down
                // through [`vcom_hw::drive_with_rail`], and **nothing** is marked
                // done.
                match (
                    planned,
                    probe
                        .reader
                        .hw
                        .as_ref()
                        .and_then(|hw| hw.message.as_deref()),
                ) {
                    (_, Some(reason)) => mark(&format!("panel: frame not driven: {reason}")),
                    (true, None) => mark("panel: frame not driven: the frame did not complete"),
                    (false, None) => mark("panel: frame not driven: the frame was never driven"),
                }
                #[cfg(feature = "vcom-held")]
                {
                    *probe_slot = Some(probe);
                }
                return Err(if planned {
                    "the frame did not complete"
                } else {
                    "the frame was never driven"
                });
            }
            mark("panel: frame done");
            last = Some(probe);
        }
        *probe_slot = last;
        Ok(())
    }
}

/// A marker on the board's console.
///
/// The console is the only clock this kernel has: `Milestone::TimerReady` is
/// still pending, so the kernel cannot time the frame itself — but the
/// **host** can, because the capture tool timestamps every line it writes.
/// Two markers around the frame turn "how long does a refresh take" from a
/// placeholder into a measurement.
///
/// The markers are written on the board's own console (UART1 — the same port
/// the loader and the factory kernel use, `E-223`) and the writes are
/// ignored: a console that refuses a byte must not stop a refresh.
fn mark(line: &str) {
    use core::fmt::Write;
    let mut console = crate::uart::Rk2918Uart::console();
    let mut writer = crate::uart::UartWriter::new(&mut console);
    let _ = writer.write_str(line);
    let _ = writer.write_str("\n");
}

/// The probe for frames that were never driven.
fn failed(message: &str, real_waveform: bool) -> ExperimentProbe {
    let dims = display::panel_geometry();
    // The **reason** rides on the reader's probe: it is the first frame the
    // experiment would have driven, and it is the one the console reports.
    let reader = PanelProbe {
        mode: None,
        writes: Vec::new(),
        status: 0,
        sequence_ok: false,
        words: 0,
        width: dims.width,
        height: dims.height,
        image_address_ok: false,
        code_bytes: 0,
        phases: 0,
        moved_pixels: 0,
        window_word: 0,
        real_waveform,
        drive: PanelDrive::Mmio,
        hw: Some(HwReport {
            mode_id: 0,
            staged_chunks: 0,
            staged_bytes: 0,
            table: Default::default(),
            frame_done: false,
            refresh_ns: None,
            message: Some(String::from(message)),
        }),
    };
    ExperimentProbe {
        reader,
        stages: Vec::new(),
        patches: 0,
        reset: None,
    }
}
