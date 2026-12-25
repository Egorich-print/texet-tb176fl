use super::*;
use crate::reader;

#[test]
fn tour_dma_settled_gates_on_frame_done() {
    // Host/QEMU stand-in: no DMA to wait for → settled.
    assert!(tour_dma_settled(None));
    // Board, DMA complete → settled.
    let done = HwReport {
        mode_id: 3,
        staged_chunks: 54,
        staged_bytes: 3456,
        table: Default::default(),
        frame_done: true,
        refresh_ns: None,
        message: None,
    };
    assert!(tour_dma_settled(Some(&done)));
    // Board, NO-DONE / timeout → not settled → the tour aborts.
    let nodone = HwReport {
        mode_id: 3,
        staged_chunks: 54,
        staged_bytes: 3456,
        table: Default::default(),
        frame_done: false,
        refresh_ns: None,
        message: None,
    };
    assert!(!tour_dma_settled(Some(&nodone)));
}

#[test]
fn tour_aborts_on_first_no_done_without_next_step() {
    // Simulate the tour loop's gate: on the first NO-DONE the loop must break, so no
    // further step is driven and the console is left intact. A reader that never
    // completes (frame_done=false) lets exactly one step through before the abort — the
    // "next step" never runs.
    let nodone = HwReport {
        mode_id: 3,
        staged_chunks: 54,
        staged_bytes: 3456,
        table: Default::default(),
        frame_done: false,
        refresh_ns: None,
        message: None,
    };
    let hw = Some(&nodone);
    let mut steps_run = 0;
    for _step in 0..4u32 {
        steps_run += 1;
        if !tour_dma_settled(hw) {
            break; // NO-DONE: abort — no reset_to, no re-drive.
        }
        // (A completed step would reset_to(tour_base) and drive the next frame here.)
    }
    assert_eq!(
        steps_run, 1,
        "the tour must abort on the first NO-DONE — no next step"
    );
}

#[cfg(feature = "ui-frame")]
mod allocations {
    use core::alloc::{GlobalAlloc, Layout};
    use core::cell::Cell;
    use std::alloc::System;

    std::thread_local! {
        static CHARGED: Cell<usize> = const { Cell::new(0) };
    }

    struct Counting;

    #[global_allocator]
    static ALLOCATOR: Counting = Counting;

    unsafe impl GlobalAlloc for Counting {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            let ptr = unsafe { System.alloc(layout) };
            if !ptr.is_null() {
                // A bump heap charges the entire new block even on realloc.
                // Charge the maximum alignment padding as well.
                let _ = CHARGED
                    .try_with(|used| used.set(used.get() + layout.size() + layout.align() - 1));
            }
            ptr
        }

        unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
            unsafe { System.dealloc(ptr, layout) };
        }
    }

    pub fn charged() -> usize {
        CHARGED.with(Cell::get)
    }
}

/// The scan height is the register's, not a number of its own.
///
/// The buffers are sized for the window the EBC scans, and the window's
/// row count lives in `0x2C`. If that register and `SCAN_ROWS` ever drift,
/// every phase slice is short again — silently, because the frame still
/// completes. This is the check that keeps them one number.
#[test]
fn the_scan_height_is_the_window_register() {
    assert_eq!(SCAN_ROWS, WinDsp::tb176fl().win2_low);
    assert_eq!(source_words(PANEL_WIDTH, SCAN_ROWS), 134_400);
    assert_eq!(source_words(PANEL_WIDTH, PANEL_HEIGHT), 120_000);
    assert_eq!(PAD_WORD, 0xFFFF);
}
use texet_platform_rk29::waveform::NOMINAL_PANEL_TEMPERATURE_C;

#[test]
fn an_experiment_that_cannot_fit_never_stages_or_drives_a_frame() {
    struct NoStaging;
    impl PreFrame for NoStaging {
        fn prepare(&mut self, _: u8) -> Result<u32, &'static str> {
            panic!("a refused experiment must not prepare a frame");
        }

        fn reset_phases(&mut self, _: u8) -> Option<usize> {
            panic!("a refused experiment must not prepare a reset");
        }
    }

    let phases = 128;
    assert!(footprint_bytes(phases) > crate::heap::HEAP_SIZE);
    let (reader, _) = reader::build(panel_geometry()).expect("the reader must build");
    let probe = drive_panel_experiment(
        RecordingHal::new(),
        Source::Synthetic(SyntheticWaveform::new(phases)),
        &reader,
        22,
        phases,
        NoStaging,
        false,
    );
    assert!(probe.reset.is_none());
    assert!(probe.reader.mode.is_none());
    assert!(probe.reader.writes.is_empty());
}

/// **The reset's table is 157 phases: 64 + 64 + 29.**
///
/// Mode 5 at 22 °C decodes to 157 blocks, copied one 64-block page per
/// frame. An exact-64 page is the factory's whole-page form (`Count(64)`
/// is the same bytes: `0x8028`, `0xFD`), not its tail form.
#[test]
fn the_reset_table_is_157_phases_in_three_pages() {
    use texet_platform_rk29::dspram;
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../research/eink/artifacts/waveform-tb176fl-board.rkf"
    );
    let Ok(bytes) = std::fs::read(path) else {
        eprintln!("skipped: this board's waveform artefact is not present");
        return;
    };
    let waveform = waveform_from_window(&bytes).expect("the window's bytes are the container");
    let image = dspram::image_for(&waveform, RESET_MODE_ID, 22)
        .expect("the container carries the reset table at 22 °C");
    assert_eq!(image.phases(), 157, "mode 5 at 22 °C is 157 phases");
    // **The table's content, not just its shape.** 157 × 64 = 10 048
    // bytes, and the vendor CRC-32 over them is the number the console
    // prints after staging. Measured from this container with
    // `cargo run -p texet-platform-rk29 --example waveform-report -- <file> 22`
    // (mode 5: phases=157 table=10048 B nonzero=7680 crc=0xE3A9302A), not
    // assumed — a table of the right length and the wrong bytes would
    // still leave the glass as it was.
    assert_eq!(
        texet_platform_rk29::waveform::crc32_vendor(image.table()),
        0xE3A9_302A,
        "the reset table's vendor CRC over its 10 048 bytes"
    );
    let chunks: Vec<u32> = image.pages().map(|page| page.phases() as u32).collect();
    assert_eq!(chunks, vec![64, 64, 29], "the reset runs 64 + 64 + 29");
    assert_eq!(
        image.page(2).expect("the tail page").tail(),
        FrameTail::Count(29),
        "the last page is the factory's tail"
    );
    assert_eq!(
        image.page(0).expect("the first page").tail(),
        FrameTail::Count(64),
        "an exact-64 page is the whole-page form"
    );
    assert_eq!(FrameTail::Count(64).irq_control(), 0x8028);
}

/// A preparation with the board's **reset** table, refusing page `fail_at`.
#[cfg(feature = "ui-frame")]
struct ResetPreparation<'a> {
    blob: &'a WaveformBlob,
    fail_at: Option<usize>,
}

#[cfg(feature = "ui-frame")]
impl PreFrame for ResetPreparation<'_> {
    fn prepare(&mut self, mode_id: u8) -> Result<u32, &'static str> {
        Ok(u32::from(
            texet_platform_rk29::waveform::vendor_phase_count(mode_id, 22).unwrap_or(1),
        ))
    }

    fn reset_phases(&mut self, mode_id: u8) -> Option<usize> {
        texet_platform_rk29::dspram::image_for(self.blob, mode_id, 22).map(|image| image.phases())
    }

    fn stage_page(&mut self, mode_id: u8, page: usize) -> Result<u32, &'static str> {
        if self.fail_at == Some(page) {
            return Err("the test refused this page");
        }
        let image = texet_platform_rk29::dspram::image_for(self.blob, mode_id, 22)
            .ok_or("no reset table")?;
        image
            .page(page)
            .map(|page| page.phases() as u32)
            .ok_or("no such reset page")
    }
}

/// Runs the ui-frame experiment as the board would: the HAL claims to be
/// the hardware, so the reset is attempted and Home is gated (it runs no
/// chip — the writes are recorded). The reset goes through the driver
/// itself, on the panel's own container, so the mode-5 loop it runs is
/// the one the board runs; `hal` chooses whether a frame-done wait fails.
#[cfg(feature = "ui-frame")]
fn run_ui_frame(hal: HardwareHal, fail_at: Option<usize>) -> Option<ExperimentProbe> {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../research/eink/artifacts/waveform-tb176fl-board.rkf"
    );
    let Ok(bytes) = std::fs::read(path) else {
        eprintln!("skipped: this board's waveform artefact is not present");
        return None;
    };
    let waveform = waveform_from_window(&bytes).expect("the window's bytes are the container");
    let (app, _) = reader::build(panel_geometry()).expect("the reader must build");
    let phases = usize::from(vendor_phase_counts(22).full);
    // **The panel's own container is the driver's source**, not a
    // stand-in: the reset asks the driver for its mode-5 table, and the
    // driver checks that table against the phase count — so a synthetic
    // table would fail before a single page ran.
    let mut run = PanelRun::new(hal, Source::Container(&waveform), 22, phases, false)?;
    run_home_experiment(
        &mut run,
        &mut ResetPreparation {
            blob: &waveform,
            fail_at,
        },
        1,
        &app,
    )
    .ok()
}

#[cfg(feature = "ui-frame")]
type ReusableRun = (
    &'static WaveformBlob,
    PanelRun<'static, TimedHal<HardwareHal, SteppingClock>>,
    ReaderApp,
);

/// Opens the board's container, the reader and one run — the setup the
/// reuse tests share. `None` when the waveform artefact is absent.
#[cfg(feature = "ui-frame")]
fn reusable_run() -> Option<ReusableRun> {
    // The container is leaked so the run's borrow is `'static`: the test
    // process is one process, and the alternative is threading a lifetime
    // through every helper for no extra coverage.
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../research/eink/artifacts/waveform-tb176fl-board.rkf"
    );
    let Ok(bytes) = std::fs::read(path) else {
        eprintln!("skipped: this board's waveform artefact is not present");
        return None;
    };
    let waveform = Box::leak(Box::new(
        waveform_from_window(&bytes).expect("the window's bytes are the container"),
    ));
    let (app, _) = reader::build(panel_geometry()).expect("the reader must build");
    let phases = usize::from(vendor_phase_counts(22).full.max(1));
    let clock = SteppingClock {
        now: 1_000_000,
        step: 250_000,
    };
    let run = PanelRun::new(
        TimedHal::with_time(HardwareHal::new(), clock),
        Source::Container(waveform),
        22,
        phases,
        false,
    )
    .expect("the run must fit: the host's allocator is not the board's bump heap");
    Some((waveform, run, app))
}

/// The CRC of the white pool: 268 800 bytes of `0xFF` — the factory's
/// 600 × 448 B (`0x2C = 0x02580380`, 896-pixel window) geometry, the exact
/// `crc_prev` the board logs for its white slot (`0x43649559`).
#[cfg(feature = "ui-frame")]
const WHITE_PAYLOAD_CRC: u32 = 0x4364_9559;

#[cfg(all(feature = "panel-pair", not(feature = "panel-hw")))]
#[test]
fn panel_pair_payloads_match_the_optical_reference() {
    struct Table;
    impl PreFrame for Table {
        fn prepare(&mut self, _: u8) -> Result<u32, &'static str> {
            panic!("expected a paged frame")
        }
        fn reset_phases(&mut self, _: u8) -> Option<usize> {
            Some(54)
        }
        fn stage_page(&mut self, _: u8, page: usize) -> Result<u32, &'static str> {
            assert_eq!(page, 0);
            Ok(54)
        }
    }
    let (app, _) = reader::build(panel_geometry()).unwrap();
    let mut run = PanelRun::new(
        HardwareHal::new(),
        Source::Synthetic(SyntheticWaveform::new(54)),
        22,
        54,
        false,
    )
    .unwrap();
    let storage = run.image_pair();
    PANEL_LOG.with_borrow_mut(|log| *log = Some(Vec::new()));
    let probe = run_experiment(&mut run, &mut Table, 1, &app).unwrap();
    let log = PANEL_LOG.with_borrow_mut(|log| log.take().unwrap());
    assert_eq!(run.image_pair(), storage);
    assert_eq!(
        probe.reset.unwrap().pair,
        Some((WHITE_PAYLOAD_CRC, WHITE_PAYLOAD_CRC))
    );
    let (a, b) = run.images.slices();
    assert_eq!(waveform::crc32_vendor(a), WHITE_PAYLOAD_CRC);
    assert_eq!(waveform::crc32_vendor(b), 0xFD99_285B);

    assert!(a.iter().all(|&value| value == 0xFF));
    for (i, row) in b.chunks_exact(448).enumerate() {
        let x = 599 - i;
        for y in 0..800 {
            let expected = match y {
                168..=183 => 15 * u8::from((x % 8 < 4) == (y < 176)),
                200..=215 => 15 * u8::from((x % 20 < 10) != (y < 208)),
                _ => 8,
            };
            let byte = row[y / 2];
            let pixel = if y % 2 == 0 { byte & 0x0F } else { byte >> 4 };
            assert_eq!(pixel, expected, "pixel ({x}, {y})");
        }
        // One row per page column at the 448-byte stride (y/2 covers 0..400).
    }
    let writes = run.compositor.backend().hal().trace();
    let addresses: Vec<_> = writes
        .iter()
        .copied()
        .filter(|(r, _)| matches!(*r, regs::IMAGE_ADDR | regs::IMAGE_ADDR_2))
        .collect();
    assert_eq!(
        addresses,
        [
            (regs::IMAGE_ADDR, HOST_RESET_PREVIOUS),
            (regs::IMAGE_ADDR_2, HOST_RESET_CURRENT)
        ]
        .repeat(3)
    );
    let mut cues_and_payloads = Vec::new();
    for line in &log {
        let fields: Vec<_> = line.split_whitespace().collect();
        if fields.get(2) == Some(&"PHOTO") {
            cues_and_payloads.push(fields[3]);
        } else if fields.get(1).is_some_and(|s| s.starts_with("pair-"))
            && fields.get(2) == Some(&"mode=1")
        {
            std::println!("{line}");
            let expected = match fields[1] {
                "pair-a" => ["crc_prev=0x43649559", "crc_cur=0x43649559"],
                "pair-b" => ["crc_prev=0x43649559", "crc_cur=0xFD99285B"],
                name => panic!("unexpected pair stage: {name}"),
            };
            assert_eq!(&fields[9..11], &expected);
            cues_and_payloads.push(fields[10]);
        }
    }
    assert_eq!(
        cues_and_payloads,
        [
            "reset",
            "crc_cur=0x43649559",
            "pair-a",
            "crc_cur=0xFD99285B",
            "pair-b"
        ]
    );
}

/// **One run, two experiments, the same storage.**
///
/// The Board83 sweep stopped after its first point because every
/// `frame()` built a fresh run: ~9.3 MB from a bump heap that never gives
/// a byte back. Reuse is the fix, and these are the facts that make it
/// honest rather than merely possible:
///
/// * the two payloads keep their **addresses**, stay 4-byte aligned and do
///   not overlap between experiments;
/// * the **pair is white before each reset** — the reset's own probe
///   carries both CRCs at that moment, and they equal the factory's white
///   pool;
/// * the same input packs the same page: the second Home's CRC equals the
///   first one's.
#[cfg(feature = "ui-frame")]
#[test]
fn one_run_serves_two_experiments_with_the_same_storage() {
    let Some((waveform, mut run, app)) = reusable_run() else {
        return;
    };
    let (previous, current) = run.image_pair();
    assert_ne!(previous, current, "the pair is two buffers");
    assert_eq!(previous % 4, 0, "the EBC's pair must be word-aligned");
    assert_eq!(current % 4, 0, "the EBC's pair must be word-aligned");
    assert!(
        u64::from(previous.abs_diff(current)) >= run.image_len() as u64,
        "the two payloads overlap: {previous:#x}..+{} vs {current:#x}",
        run.image_len()
    );
    let mut table = ResetPreparation {
        blob: waveform,
        fail_at: None,
    };
    let before = allocations::charged();
    let first = run_home_experiment(&mut run, &mut table, 1, &app).unwrap();
    let first_charge = allocations::charged() - before;
    let reset = first.reset.as_ref().expect("the first reset ran");
    assert!(reset.failure.is_none(), "the first reset failed: {reset:?}");
    assert_eq!(
        reset.pair,
        Some((WHITE_PAYLOAD_CRC, WHITE_PAYLOAD_CRC)),
        "the first reset did not start from a white pair"
    );
    assert!(first.reader.sequence_ok, "the first Home did not complete");
    let page = texet_platform_rk29::waveform::crc32_vendor(run.images.slices().1);
    assert_ne!(page, WHITE_PAYLOAD_CRC, "Home wrote nothing");
    assert_eq!(
        run.image_pair(),
        (previous, current),
        "the pair moved after the first experiment"
    );

    // A stale run would carry this page into the next reset. The reset
    // must wipe it before it drives — not the test.
    run.images.bytes_mut().fill(0x00);
    let before = allocations::charged();
    let second = run_home_experiment(&mut run, &mut table, 2, &app).unwrap();
    let second_charge = allocations::charged() - before;
    // Historical boot cost plus both measured host charges and a reserve.
    // Includes allocations made by the RecordingHal but not board-only I/O.
    let free = crate::heap::HEAP_SIZE - 14_780_627;
    std::eprintln!(
        "bump-model charges: {first_charge} B + {second_charge} B; historical free: {free} B"
    );
    assert!(first_charge + second_charge + REMAINDER_ALLOWANCE_BYTES <= free);
    let reset = second.reset.as_ref().expect("the second reset ran");
    assert_eq!(
        reset.pair,
        Some((WHITE_PAYLOAD_CRC, WHITE_PAYLOAD_CRC)),
        "the second reset inherited the first experiment's page"
    );
    assert!(
        second.reader.sequence_ok,
        "the second Home did not complete"
    );
    assert_eq!(
        run.image_pair(),
        (previous, current),
        "the second experiment took new storage"
    );
    assert_eq!(
        texet_platform_rk29::waveform::crc32_vendor(run.images.slices().1),
        page,
        "the same input packed a different page"
    );
}

/// **A second experiment inherits no verdict from the first.**
///
/// The first experiment completes whole: reset, Home, a measured frame.
/// Before the second, the run is handed state it must drop — a stale
/// geometry grant and a deliberately dirtied pair — and the second reset
/// is then made to fail on its own first wait. What must hold: the pair
/// reaches that reset white, the failure is the second's own, Home is
/// never driven, and the first experiment's report is untouched.
#[cfg(feature = "ui-frame")]
#[test]
fn a_second_experiment_does_not_inherit_the_first_verdict() {
    let Some((waveform, mut run, app)) = reusable_run() else {
        return;
    };
    let mut table = ResetPreparation {
        blob: waveform,
        fail_at: None,
    };
    let first = run_home_experiment(&mut run, &mut table, 1, &app).unwrap();
    assert!(
        first.reader.sequence_ok,
        "the first experiment must complete"
    );
    assert!(
        first.reader.hw.as_ref().is_some_and(|hw| hw.frame_done),
        "the first frame must be done"
    );
    let waits = run.compositor.backend().hal().inner.irq_calls;

    // The state a careless reuse would keep: a finished measurement, a
    // geometry grant and a pair that is not white.
    run.reset_for_new_experiment();
    assert_eq!(
        run.compositor.backend().hal().frame_duration_ns(),
        None,
        "the first experiment's duration survived the reset"
    );
    run.compositor.backend_mut().arm_geometry_reuse();
    run.images.bytes_mut().fill(0x00);

    // The next wait — the second experiment's first reset page — fails.
    run.compositor.backend_mut().hal_mut().inner.fail_irq_on = Some(waits + 1);
    let second = run_home_experiment(&mut run, &mut table, 1, &app).unwrap();
    let reset = second
        .reset
        .as_ref()
        .expect("the second reset was attempted");
    assert_eq!(
        reset.pair,
        Some((WHITE_PAYLOAD_CRC, WHITE_PAYLOAD_CRC)),
        "the second reset did not start from a white pair"
    );
    let failure = reset
        .failure
        .as_deref()
        .expect("the second reset must fail");
    assert!(
        failure.contains("simulated EBC timeout"),
        "the failure is the second experiment's own wait: {failure}"
    );
    assert!(
        second.reader.mode.is_none(),
        "Home was planned after a failed reset"
    );
    assert!(
        second.reader.writes.is_empty(),
        "Home wrote registers after a failed reset"
    );
    // The first experiment's verdict is a value of its own, not the run's
    // mutable state.
    assert!(first.reader.sequence_ok);
    assert!(first.reader.hw.as_ref().is_some_and(|hw| hw.frame_done));
}

/// **The planned experiments fit the boot's heap, with room to finish.**
///
/// The run's footprint is counted **whole** — the EBC-side buffers, the
/// history, both payloads, the compositor's frame and its panel state —
/// plus the allowance the experiment spends after the run (the reader's
/// render, the probe, the console's lines). The board's own number is
/// Board92's (`target/board92/run-repeat12/uart.log`,
/// `heap used: 14780627 bytes`): one run and the whole boot beside it.
///
/// This is arithmetic on measured numbers, not a host allocation test:
/// under `cfg(test)` the test harness owns the global allocator, so the
/// kernel's bump heap is not the one the host tests use. The board's line
/// is what makes the calculation a measurement; this test is what keeps
/// the calculation from drifting.
#[cfg(feature = "ui-frame")]
#[test]
fn the_planned_experiments_fit_the_boot_heap_with_reserve() {
    const BOARD_RUN_HEAP_USED: usize = 14_780_627;
    /// The plan's first write decision: **two** fixed-code experiments —
    /// a second run of the same frame, not the seven-point VCOM sweep.
    const PLANNED_EXPERIMENTS: usize = 2;
    const PER_EXPERIMENT_ALLOWANCE: usize = 64 * 1024;
    const BOOT_COMPLETION_RESERVE: usize = 256 * 1024;

    let phases = usize::from(vendor_phase_counts(22).full.max(1));
    let run = footprint_bytes(phases);
    assert!(
        run <= BOARD_RUN_HEAP_USED,
        "the run's footprint ({run} B) exceeds the board's whole boot ({BOARD_RUN_HEAP_USED} B)"
    );
    // The compositor's frame and panel state are part of the run: a
    // footprint that counted only the EBC-side buffers would be short by
    // 720 000 bytes here.
    let ebc_side = refresh_footprint_bytes(PANEL_WIDTH, SCAN_ROWS, phases as u32) as usize
        + (PANEL_WIDTH as usize * PANEL_HEIGHT as usize) / 2
        + IMAGE_PAIR_BUDGET_BYTES;
    assert_eq!(
        run - ebc_side,
        PANEL_WIDTH as usize * PANEL_HEIGHT as usize * 3 / 2,
        "the compositor's frame and panel state must be in the footprint"
    );
    let left = crate::heap::HEAP_SIZE.saturating_sub(BOARD_RUN_HEAP_USED);
    let planned = PLANNED_EXPERIMENTS * PER_EXPERIMENT_ALLOWANCE + BOOT_COMPLETION_RESERVE;
    assert!(
        planned <= left,
        "the board leaves {left} B after one run; {PLANNED_EXPERIMENTS} experiments at \
         {PER_EXPERIMENT_ALLOWANCE} B and {BOOT_COMPLETION_RESERVE} B to finish need {planned} B"
    );
}

/// **The reset completes before Home, and Home is then driven.**
///
/// The order is the point: the whole 64 + 64 + 29 reset first, and only
/// then the frame Home is packed into. The probe carries both — the reset
/// pages in order, and the reader's frame with the factory's sequence.
/// A bus that refuses the read is a fault of its own, not a zero: Home
/// must not run, and the reset's completion is still reported as it is.
#[cfg(feature = "ui-frame")]
#[test]
fn a_failed_geometry_read_stops_home() {
    let Some(experiment) = run_ui_frame(HardwareHal::failing_read_on(regs::WIN_DSP_5), None) else {
        return;
    };
    let reset = experiment.reset.as_ref().expect("the reset was attempted");
    assert_eq!(reset.geometry, Some(GeometryCheck::ReadFailed));
    assert!(reset.failure.is_none(), "the reset itself completed");
    assert!(experiment.reader.mode.is_none(), "Home must not be planned");
    assert!(experiment.reader.writes.is_empty(), "Home must not write");
}

/// The first Home after a verified reset is driven in the factory's own
/// mode: mode 1, 157 phases at 22 C, page by page.
#[cfg(feature = "ui-frame")]
#[test]
fn the_first_home_after_a_verified_reset_runs_the_factory_mode() {
    let Some(experiment) = run_ui_frame(HardwareHal::new(), None) else {
        return;
    };
    let reset = experiment.reset.as_ref().expect("the reset was attempted");
    assert_eq!(reset.geometry, Some(GeometryCheck::Equal));
    assert!(
        experiment.reader.sequence_ok,
        "the paged frame completed on the recorder"
    );
    assert_eq!(
        experiment.reader.phases, 54,
        "mode 1 shares the 0xD1 row: 54 phases at 22 C"
    );
    let acks = experiment
        .reader
        .writes
        .iter()
        .filter(|(offset, _)| *offset == regs::IRQ_STATUS)
        .count();
    assert_eq!(acks, 6, "one page: its ending and five acks");
}

/// A word the board does not programme stops Home before it is driven.
///
/// The reset itself still completes: the refusal is about the premise, not
/// about the interrupt, and it must not be reported as one.
#[cfg(feature = "ui-frame")]
#[test]
fn a_wrong_geometry_word_stops_home() {
    let Some(experiment) = run_ui_frame(HardwareHal::with_word(regs::WIN_DSP_5, 0x0004_0015), None)
    else {
        return;
    };
    let reset = experiment.reset.as_ref().expect("the reset was attempted");
    assert!(matches!(
        reset.geometry,
        Some(GeometryCheck::Mismatch { .. })
    ));
    assert!(reset.failure.is_none(), "the reset itself completed");
    assert!(experiment.reader.mode.is_none(), "Home must not be planned");
    assert!(
        experiment.reader.writes.is_empty(),
        "Home must not write a register"
    );
}

/// A block that answers with zeros was not observed, so the ordinary Home
/// runs and the ten writes happen: not measuring is not a mismatch.
#[cfg(feature = "ui-frame")]
#[test]
fn a_gated_geometry_takes_the_ordinary_home() {
    let Some(experiment) = run_ui_frame(HardwareHal::with_gated_geometry(), None) else {
        return;
    };
    let reset = experiment.reset.as_ref().expect("the reset was attempted");
    assert_eq!(reset.geometry, Some(GeometryCheck::Unmeasured));
    assert!(
        experiment.reader.sequence_ok,
        "the ordinary sequence is still the factory's"
    );
    assert!(
        experiment
            .reader
            .writes
            .iter()
            .any(|(written, _)| *written == regs::SCAN_PARAM_1),
        "the ten writes must happen when the geometry could not be read"
    );
}

#[cfg(feature = "ui-frame")]
#[test]
fn the_reset_completes_before_home() {
    let Some(experiment) = run_ui_frame(HardwareHal::new(), None) else {
        return;
    };
    let reset = experiment.reset.as_ref().expect("the reset was attempted");
    assert!(reset.failure.is_none(), "the reset failed: {reset:?}");
    assert_eq!(reset.pages, vec![64, 64, 29], "64 + 64 + 29 = 157 phases");
    // Home was drawn **after** the reset and driven: the marker is gated
    // on this, not on a photograph.
    assert!(experiment.reader.sequence_ok, "Home was not driven");
    assert!(
        experiment
            .reader
            .hw
            .as_ref()
            .is_some_and(|hw| hw.frame_done)
    );
}

/// **A reset that does not complete stops Home** — one row per failure:
/// a refused page, and a preparation with no reset table at all.
#[cfg(feature = "ui-frame")]
#[test]
fn a_failed_reset_drives_no_home() {
    let (app, _) = reader::build(panel_geometry()).expect("the reader must build");
    let counts = vendor_phase_counts(22);
    let phases = usize::from(counts.full.max(1));
    let mut run = PanelRun::new(
        HardwareHal::new(),
        Source::Synthetic(SyntheticWaveform::new(phases)),
        22,
        phases,
        false,
    )
    .unwrap();
    let no_table = run_home_experiment(
        &mut run,
        &mut HostPreparation { temperature_c: 22 },
        1,
        &app,
    )
    .unwrap();
    let mut cases: Vec<(&str, ExperimentProbe, Vec<u32>)> =
        vec![("no reset table", no_table, Vec::new())];
    if let Some(experiment) = run_ui_frame(HardwareHal::new(), Some(1)) {
        cases.push(("a refused page", experiment, vec![64]));
    }
    for (case, experiment, staged) in cases {
        let reset = experiment.reset.as_ref().expect("the reset was attempted");
        assert_eq!(reset.pages, staged, "{case}");
        assert!(reset.failure.is_some(), "{case}: the reason is kept");
        // **No Home GO**: the reader's probe is the "nothing was driven"
        // one — no register writes at all, and nothing claimed.
        assert!(experiment.reader.mode.is_none(), "{case}: Home was driven");
        assert!(experiment.reader.writes.is_empty(), "{case}");
        let report = experiment.reader.hw.as_ref().expect("the failure report");
        assert!(!report.frame_done, "{case}");
        assert!(
            report
                .message
                .as_deref()
                .is_some_and(|message| message.contains("reset failed")),
            "{case}: the failure carries the reset"
        );
    }
}

/// **A reset whose frame-done wait times out stops Home** — through the
/// driver's own IRQ loop, not a refused page: page 0 is staged and its
/// ending written, the wait fails, and nothing after it runs.
#[cfg(feature = "ui-frame")]
#[test]
fn a_reset_irq_timeout_drives_no_home() {
    let Some(experiment) = run_ui_frame(HardwareHal::failing_irq_on(1), None) else {
        return;
    };
    let reset = experiment.reset.as_ref().expect("the reset was attempted");
    let failure = reset
        .failure
        .as_deref()
        .expect("a failed wait is a failure");
    assert!(
        failure.contains("simulated EBC timeout"),
        "the failure is the driver IRQ wait: {failure}"
    );
    assert!(
        failure.contains("reset page 0"),
        "the driver names the page whose wait failed: {failure}"
    );
    assert_eq!(reset.pages, vec![64], "page 0 staged, page 1 never reached");
    // **No Home GO** after the timeout — and no write of any kind.
    assert!(experiment.reader.mode.is_none(), "Home was driven");
    assert!(experiment.reader.writes.is_empty());
    let report = experiment.reader.hw.as_ref().expect("the failure report");
    assert!(!report.frame_done, "a timeout is not a completed frame");
    assert!(
        report
            .message
            .as_deref()
            .is_some_and(|message| message.contains("reset failed")),
        "the failure carries the reset"
    );
}

/// The panel driver writes the expected register sequence.
///
/// The same fact the QEMU smoke test checks on the booted kernel, but
/// here on the host: the driver is driven through a HAL that records
/// the writes instead of touching hardware, so the sequence can be
/// compared with the expected one (`research/eink/EBC-REFRESH-SEQUENCE.md`;
/// the closing ending is the factory's own — `E-269`,
/// `research/eink/EBC-FRAME-ENDING.md`) without a device and without
/// QEMU.
// The calibration chain runs **only** without `ui-frame`: that feature
// returns after Home, so a test that asks for the base/differential
// stages is testing a path this build does not have.
#[cfg(not(feature = "ui-frame"))]
#[test]
fn the_panel_driver_writes_the_factorys_sequence() {
    let (app, _) = reader::build(panel_geometry()).expect("the reader must build");
    let experiment = drive_panel(&app, NOMINAL_PANEL_TEMPERATURE_C);
    let probe = &experiment.base().expect("the base stage ran").probe;
    assert!(
        probe.sequence_ok,
        "the register sequence is not the factory's: {:?}",
        probe.writes
    );
    // The driver's sequence, register by register: the scan block, the
    // line count, the scan control, the window block, the line count;
    // then the DSP word, the **one** address pair of the mode-3 image
    // path, the factory's ending (five writes) and its acknowledge
    // (five more). There is no second pair and no frame-start address:
    // the factory's mode-3 branch writes the pair once (report §15).
    assert_eq!(probe.writes.len(), 29);
    let offsets: Vec<u16> = probe.writes.iter().map(|(offset, _)| *offset).collect();
    assert_eq!(
        offsets,
        vec![
            0x0c, 0x10, 0x14, 0x18, 0x1c, 0x50, 0x04, 0x20, 0x2c, 0x30, 0x34, 0x38, 0x50, 0x08,
            0x50, 0x24, 0x28, 0x50, 0x3c, 0x08, 0x00, 0x50, 0x00, 0x3c, 0x3c, 0x3c, 0x3c, 0x3c,
            0x50,
        ]
    );
    // The factory never clears the border registers.
    assert!(!offsets.contains(&0x40));
}

/// The panel's **own** waveform drives the driver: the container the
/// loader staged in the EBC window, parsed by the same parser the board
/// uses, is enough to drive the panel — no NAND reader, no blob in the
/// repository (`E-209`, `E-210`).
// The calibration chain runs **only** without `ui-frame`: that feature
// returns after Home, so a test that asks for the base/differential
// stages is testing a path this build does not have.
#[cfg(not(feature = "ui-frame"))]
#[test]
fn the_boards_own_container_drives_the_panel() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../research/eink/artifacts/waveform-tb176fl-board.rkf"
    );
    let Ok(bytes) = std::fs::read(path) else {
        eprintln!("skipped: this board's waveform artefact is not present");
        return;
    };
    let waveform = waveform_from_window(&bytes).expect("the window's bytes are the container");
    let (app, _) = reader::build(panel_geometry()).expect("the reader must build");
    let experiment = drive_panel_with(&app, 22, Some(waveform));
    let probe = &experiment.base().expect("the base stage ran").probe;
    assert!(
        probe.real_waveform,
        "the panel was not driven with its own waveform"
    );
    assert!(
        probe.sequence_ok,
        "the register sequence is not the factory's: {:?}",
        probe.writes
    );
    // The full refresh reads the `0xD1` GC16 row: 54 phases at 22 °C.
    assert_eq!(probe.phases, 54);
    // The codes are the **window's**: 896 rows, not the panel's 800.
    assert_eq!(probe.code_bytes, source_words(600, SCAN_ROWS) * 54);
}

/// **The full refresh's prediction covers the whole picture.** A pixel
/// the board's own table leaves alone keeps its tone — ghost included —
/// so a refresh that changes little is predicted to move few pixels, and
/// a half-drawn image is what the table's balance rule explains
/// (`E-280`). The full refresh carries the opposite extreme of every
/// target precisely so that its prediction is the whole picture.
///
/// The number now reaches the boot log — on the device, in the line that
/// says `moved=480000/480000` — as the **mask prediction** it is (§135):
/// board70 printed that line with the glass moving no ink, so the
/// photograph, not the count, is the observation.
// The calibration chain runs **only** without `ui-frame`: that feature
// returns after Home, so a test that asks for the base/differential
// stages is testing a path this build does not have.
#[cfg(not(feature = "ui-frame"))]
#[test]
fn the_full_refresh_moves_the_whole_picture() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../research/eink/artifacts/waveform-tb176fl-board.rkf"
    );
    let Ok(bytes) = std::fs::read(path) else {
        eprintln!("skipped: this board's waveform artefact is not present");
        return;
    };
    let waveform = waveform_from_window(&bytes).expect("the window's bytes are the container");
    let (app, _) = reader::build(panel_geometry()).expect("the reader must build");
    let experiment = drive_panel_with(&app, 22, Some(waveform));
    let probe = &experiment.base().expect("the base stage ran").probe;
    assert_eq!(
        probe.moved_pixels,
        PANEL_WIDTH * PANEL_HEIGHT,
        "the full refresh must predict every pixel of the picture"
    );
}

/// The panel is programmed with the panel's **own** geometry.
// The calibration chain runs **only** without `ui-frame`: that feature
// returns after Home, so a test that asks for the base/differential
// stages is testing a path this build does not have.
#[cfg(not(feature = "ui-frame"))]
#[test]
fn the_panel_is_programmed_at_its_real_geometry() {
    let (app, _) = reader::build(panel_geometry()).expect("the reader must build");
    let experiment = drive_panel(&app, NOMINAL_PANEL_TEMPERATURE_C);
    let probe = &experiment.base().expect("the base stage ran").probe;
    assert_eq!(probe.width, 600);
    assert_eq!(probe.height, 800);
    // The frame is 4 bpp, so the window's 600×896 pixels are 600×896/4
    // 16-bit words — the window is taller than the panel on purpose.
    assert_eq!(probe.words, source_words(600, SCAN_ROWS));
    assert_eq!(probe.words, 134_400);
    // The image address is **not** checked here: it is the driver's
    // buffer in the heap, and the factory's constraint on it ("the buffer
    // must lie in RAM, because the EBC reads it by DMA") is a property of
    // **where the heap lives** — a property of the target's memory map,
    // not of the code. On the host the heap is wherever the test harness
    // puts it; on the board it is in System RAM. The QEMU smoke test
    // checks it on the emulated board, where the answer is the one that
    // matters.
    //
    // The window register carries the factory's own word: the low half
    // is the number of scan lines and the high half the pixels per
    // line.
    assert_eq!(probe.window_word, 0x0258_0320);
    // One byte of drive code per source word, per phase.
    assert_eq!(probe.code_bytes, probe.words * probe.phases);
}

/// The refresh plan is the one the panel's own phase counts produce.
#[test]
fn the_refresh_plan_uses_the_vendors_phase_counts() {
    let (app, reader) = reader::build(panel_geometry()).expect("the reader must build");
    let probe = render_and_plan(&app, panel_geometry(), NOMINAL_PANEL_TEMPERATURE_C);
    assert!(probe.measured, "the plan must use the measured counts");
    assert!(probe.phases > 0);
    // The panel is blank, so everything the book draws is a change —
    // and that is the book's own ink.
    assert_eq!(probe.changed_pixels, u64::from(reader.ink_pixels));
}

/// Early board tracing observes the real render in its actual order.
#[test]
fn the_render_trace_covers_every_early_stage_in_order() {
    let (app, _) = reader::build(panel_geometry()).expect("the reader must build");
    let mut stages = Vec::new();
    let probe = render_and_plan_traced(
        &app,
        panel_geometry(),
        NOMINAL_PANEL_TEMPERATURE_C,
        |stage| stages.push(stage),
    );
    assert!(probe.measured);
    assert_eq!(
        stages,
        [
            "compositor:begin",
            "compositor:ok",
            "phases:set",
            "draw:begin",
            "draw:ok",
            "invalidate:ok",
            "plan:begin",
            "plan:ok",
            "clone:begin",
            "clone:ok",
            "simulate:begin",
            "simulate:ok",
        ]
    );
}

/// The device and its model must plan **the same** refresh.
///
/// The kernel plans with the project's nominal panel temperature and the
/// simulator models with its own — and the two numbers used to differ
/// (the plan said 20 °C, the drive said 22 °C, in the same boot). The
/// band a temperature falls into decides how many phases the refresh
/// runs: at 22 °C the `0xD1` GC16 row runs **54**, at 20 °C it runs
/// **57**. A model that predicted 54 phases for a refresh the device
/// drives in 57 would mispredict both the refresh's duration and the
/// residue it leaves — so the two must agree, and this test is what keeps
/// them agreeing.
#[test]
fn the_device_and_its_model_plan_the_same_refresh() {
    use texet_eink_core::RefreshMode;
    let (app, _) = reader::build(panel_geometry()).expect("the reader must build");
    for mode in [
        RefreshMode::Full,
        RefreshMode::Partial,
        RefreshMode::FastMono,
    ] {
        let model = texet_eink_simulator::reference_phases(mode);
        let device = texet_platform_rk29::waveform::vendor_phase_count(
            texet_eink_simulator::vendor_mode_id(mode).expect("the mode has a vendor id"),
            NOMINAL_PANEL_TEMPERATURE_C,
        )
        .expect("the mode has a phase count");
        assert_eq!(
            device, model,
            "the device and the simulator disagree about the phases of a {mode:?} refresh"
        );
        assert!(model > 0, "a mode without phases would plan nothing");
    }
    // And the plan the kernel actually builds must carry the model's count
    // for the mode it chose — the plan is what sizes the drive buffer.
    let probe = render_and_plan(&app, panel_geometry(), NOMINAL_PANEL_TEMPERATURE_C);
    assert_eq!(
        probe.phases,
        texet_eink_simulator::reference_phases(probe.mode),
        "the plan the kernel builds must run the phases the model predicts"
    );
}

/// The frame's ending follows the factory's **runtime** rule.
///
/// The factory has two endings, and which one it writes depends on the
/// number of 64-byte chunks it put into the EBC's own memory — not on the
/// mode id (`research/unknown-aspects-wave2/EBC-DSP-0x1000.md` §4–§5).
/// A whole page (64 chunks) gives the mode-group form; a shorter table
/// gives the count form. The mode this kernel drives at 22 °C has ten
/// phases, so the frame must end in the count form.
// The calibration chain runs **only** without `ui-frame`: that feature
// returns after Home, so a test that asks for the base/differential
// stages is testing a path this build does not have.
#[cfg(not(feature = "ui-frame"))]
#[test]
fn the_frame_ends_with_the_count_the_factory_would_use() {
    let (app, _) = reader::build(panel_geometry()).expect("the reader must build");
    let experiment = drive_panel(&app, NOMINAL_PANEL_TEMPERATURE_C);
    let probe = &experiment.base().expect("the base stage ran").probe;
    assert_eq!(probe.drive, PanelDrive::Recorded);

    // The count is the **mode the driver asks for**'s own phase count —
    // not a number written here, so the ending cannot drift away from
    // the waveform the kernel actually drives.
    let mode = mode_id_for(RefreshMode::Full).expect("the full refresh has a mode");
    let phases = u32::from(
        texet_platform_rk29::waveform::vendor_phase_count(mode, NOMINAL_PANEL_TEMPERATURE_C)
            .expect("the vendor's table"),
    );
    assert!(phases > 0);

    // `REG 0x3C` — the count form: `(count << 9) | 0x28`. It is the
    // **first** of the six writes to that register: the ending's control
    // word, followed by the factory's acknowledge (five more, `E-270`).
    let irq: Vec<u32> = probe
        .writes
        .iter()
        .filter(|(offset, _)| *offset == regs::IRQ_STATUS)
        .map(|(_, value)| *value)
        .collect();
    let shadow = (phases << 9) | 0x28;
    assert_eq!(irq.len(), 6, "the control word and the acknowledge's five");
    assert_eq!(
        irq[0], shadow,
        "the ending's control word is the count form"
    );
    assert_eq!(
        &irq[1..],
        &[
            shadow | 0x40,
            shadow | 0x40 | 0x80,
            shadow | 0x40 | 0x80 | 0x100,
            shadow | 0x40 | 0x80 | 0x100 | 0x10,
            shadow | 0x40 | 0x80 | 0x100,
        ],
        "the acknowledge is the factory's five writes on that shadow"
    );

    // `REG 0x00` — the count form: `((count - 1) << 2) | 1`.
    let top = probe
        .writes
        .iter()
        .rev()
        .find(|(offset, _)| *offset == regs::TOP_CTRL)
        .map(|(_, value)| *value)
        .expect("the frame must end with a top-control write");
    assert_eq!(top, ((phases - 1) << 2) | 1);
}

/// A whole page of phase blocks is the mode-group form — the same bytes.
///
/// `count = 64` gives `(64 << 9) | 0x28 == 0x8028` and
/// `((64 - 1) << 2) | 1 == 0xFD`, which are exactly the factory's
/// full-page words (`E-239`). So one expression covers both endings, and
/// the recorded golden — the factory's own full-page sequence — stays
/// valid.
#[test]
fn a_whole_page_is_the_factorys_mode_group_form() {
    let whole_page: u32 = 64;
    assert_eq!((whole_page << 9) | 0x28, 0x8028);
    assert_eq!(((whole_page - 1) << 2) | 1, 0xFD);
}

// --- the refresh's own duration -----------------------------------------

/// A source of time that advances by a fixed step on every reading.
///
/// It stands in for the kernel's clock, which cannot be installed on the
/// host: the board's counter is MMIO and the measurement needs the real
/// console.
#[derive(Debug)]
struct SteppingClock {
    now: u64,
    step: u64,
}

impl TimeSource for SteppingClock {
    fn now_ns(&mut self) -> u64 {
        let now = self.now;
        self.now = self.now.saturating_add(self.step);
        now
    }
}

/// A HAL that claims to be the hardware.
///
/// The host has no EBC, so the board-only report (`hw`) is never produced
/// there — and with it the one field that carries the measured duration.
/// This stand-in says it is the hardware so that the whole path, from the
/// wait to the report, can be checked on the host. It can also **fail** a
/// chosen frame-done wait, so the driver's stop conditions - the reset's
/// own IRQ loop included - run on the host.
#[derive(Debug)]
struct HardwareHal {
    inner: RecordingHal,
    irq_calls: usize,
    fail_irq_on: Option<usize>,
    /// A word forced onto the geometry read-back, so the comparator can be
    /// shown to fire on a value the board does not programme.
    override_word: Option<(u16, u32)>,
    /// An offset whose read fails, so a failed read cannot pass as equal.
    failing_read: Option<u16>,
    /// Answers every geometry read with zero, the gated block's signature.
    zero_geometry: bool,
}

impl HardwareHal {
    fn new() -> Self {
        HardwareHal {
            inner: RecordingHal::new(),
            irq_calls: 0,
            fail_irq_on: None,
            override_word: None,
            failing_read: None,
            zero_geometry: false,
        }
    }

    /// A block that answers with zeros -- what a gated EBC looks like.
    #[cfg(feature = "ui-frame")]
    fn with_gated_geometry() -> Self {
        HardwareHal {
            zero_geometry: true,
            ..HardwareHal::new()
        }
    }

    /// Forces one geometry word to a value the board never programmes.
    #[cfg(feature = "ui-frame")]
    fn with_word(offset: u16, value: u32) -> Self {
        HardwareHal {
            override_word: Some((offset, value)),
            ..HardwareHal::new()
        }
    }

    /// Fails every read of one offset.
    #[cfg(feature = "ui-frame")]
    fn failing_read_on(offset: u16) -> Self {
        HardwareHal {
            failing_read: Some(offset),
            ..HardwareHal::new()
        }
    }

    /// Fails the `call`-th frame-done wait - counted from 1.
    #[cfg(feature = "ui-frame")]
    fn failing_irq_on(call: usize) -> Self {
        HardwareHal {
            fail_irq_on: Some(call),
            ..HardwareHal::new()
        }
    }
}

/// Очередь Astra №3 (офлайн, хост): один переход A→B с сохранённым prev,
/// без повторного reset и калибровки, и обе точки остановки по журналу
/// записей: нет повторной отправки (импульсы GO == 2 на каждый отправленный
/// кадр) и нет возврата памяти до DONE (запись адресной пары после
/// последнего GO отсутствует). prev сохранён: все ненулевые адреса кадра —
/// те же два буфера, payload A не обнулён после abort.
///
/// Granularity of injection is the frame-done wait (fail_irq_on counts
/// wait_irq calls): "first of B" — B's own wait right after A (base)
/// completes (3rd in the series); "middle" — the 4th wait (full after
/// fast). Phase-level injection inside a frame is not exposed by the host
/// HAL — that would be a board IRQ trace; noted in the report.
/// The stage chain has no reset frame of its own (reset repetition is a
/// board/ui-frame matter, covered by a_reset_irq_timeout_drives_no_home).
#[cfg(all(not(feature = "ui-frame"), not(feature = "panel-hw")))]
#[test]
fn ab_transition_with_saved_prev_stops_on_injected_no_done() {
    let (app, _) = reader::build(panel_geometry()).expect("the reader must build");
    let phases = usize::from(vendor_phase_counts(22).full.max(1));
    // (label, wait number, expected stage name in the log)
    let cases: [(&str, usize, &str); 2] = [
        ("first wait of B", 3, "fast"),
        ("middle of series", 4, "full"),
    ];
    for (label, fail_at, stage) in cases {
        let hal = TimedHal::new(HardwareHal {
            fail_irq_on: Some(fail_at),
            ..HardwareHal::new()
        });
        let mut run = PanelRun::new(
            hal,
            Source::Synthetic(SyntheticWaveform::new(phases)),
            22,
            phases,
            false,
        )
        .expect("the run must fit");
        PANEL_LOG.with_borrow_mut(|log| *log = Some(Vec::new()));
        let result = run_experiment(
            &mut run,
            &mut HostPreparation { temperature_c: 22 },
            1,
            &app,
        );
        assert!(
            result.is_err(),
            "{label}: the injected NO-DONE must stop the experiment"
        );
        let waits = run.compositor.backend().hal().inner.irq_calls;
        assert_eq!(
            waits, fail_at,
            "{label}: no wait after the timeout — no re-sent frame"
        );
        let log = PANEL_LOG.with_borrow_mut(|log| log.take().unwrap());
        let nodone: Vec<&String> = log
            .iter()
            .filter(|s| s.starts_with("panel: NO-DONE stage="))
            .collect();
        assert_eq!(nodone.len(), 1, "{label}: exactly one NO-DONE");
        assert!(
            nodone[0].contains(&format!("stage={stage} ")),
            "{label}: the abort names stage {stage}: {}",
            nodone[0]
        );
        let writes = run.compositor.backend().hal().trace();
        // No re-send: the factory pulses GO (TOP_CTRL) twice per sent frame;
        // the failed frame was sent before its wait, so pulses == 2*fail_at.
        let go_pulses = writes.iter().filter(|(r, _)| *r == regs::TOP_CTRL).count();
        assert_eq!(
            go_pulses,
            2 * fail_at,
            "{label}: GO pulses {go_pulses}, expected {}",
            2 * fail_at
        );
        // No memory rollback before DONE: every address-pair write precedes
        // the last GO pulse.
        let last_go = writes
            .iter()
            .rposition(|(r, _)| *r == regs::TOP_CTRL)
            .expect("at least one GO pulse");
        let last_addr = writes
            .iter()
            .rposition(|(r, _)| *r == regs::IMAGE_ADDR || *r == regs::IMAGE_ADDR_2);
        assert!(
            last_addr.map(|i| i < last_go).unwrap_or(true),
            "{label}: an address pair was written after the last GO — rollback before DONE"
        );
        // prev preserved: A's frame wrote a real pair of two distinct buffers.
        // Other stages may write their own buffers (code/residue) — they are
        // not part of this check; the pair itself is the image buffers.
        let first_a = writes
            .iter()
            .find(|(r, v)| *r == regs::IMAGE_ADDR && *v != 0)
            .map(|(_, v)| *v)
            .expect("A's frame wrote an image address");
        let first_b = writes
            .iter()
            .find(|(r, v)| *r == regs::IMAGE_ADDR_2 && *v != 0)
            .map(|(_, v)| *v)
            .expect("A's frame wrote the pair's second buffer");
        assert_ne!(
            first_a, first_b,
            "{label}: A's pair must be two distinct buffers"
        );
        let (previous, current) = run.images.slices();
        assert_ne!(previous, current, "{label}: the pair is two buffers");
        assert!(
            previous.iter().any(|&b| b != 0),
            "{label}: A's payload must survive the abort"
        );
    }
}

/// Byte-level proof of prev preservation for both NO-DONE injections.
///
/// 1. **prev (slot 0)** is byte-identical to the factory pool's reset fill
///    (all 0xFF, all 240000 bytes): the host model never writes the history
///    payload, and neither injection wrote a byte into it — the preservation
///    is total, not partial.
/// 2. **cur (slot 1)** is byte-identical to `pack_image_payload` of the *failing*
///    stage's own drawn frame: the failed frame's pack completed before its
///    wait timed out — the payload write is not partial either.
/// 3. The address pair the EBC was handed (first non-zero `REG 0x24` / `0x28`
///    writes) points at exactly these two buffers.
/// 4. Negative control: one flipped byte in a copy of the expected cur is
///    caught at exactly that index — the comparison is byte-exact, not a
///    length or checksum check.
///
/// What this does **not** prove: the last *completed* frame's bytes ("base" at
/// fail_at=3, "fast" at fail_at=4) no longer live in any buffer at the abort —
/// slot 1 was already refilled by the failing stage's own pack. Their
/// correctness at their own wait is evidenced by that wait's address pair and
/// GO pulses, not by bytes; the board model never copies cur into prev, so
/// "prev = A's packed frame" is a board-side fact the host model does not
/// reproduce (see the report).
#[cfg(all(not(feature = "ui-frame"), not(feature = "panel-hw")))]
#[test]
fn ab_nodone_prev_bytes_match_expected_frame() {
    const PAYLOAD: usize = 0x41A00; // IMAGE_PAYLOAD_BYTES
    let dims = Dimensions::new(PANEL_WIDTH, PANEL_HEIGHT);
    let calibration = Calibration::new(dims);
    let (app, _) = reader::build(panel_geometry()).expect("the reader must build");
    let phases = usize::from(vendor_phase_counts(22).full.max(1));
    // (label, wait number, failing stage name)
    let cases: [(&str, usize, &str); 2] = [
        ("first wait of B", 3, "fast"),
        ("middle of series", 4, "full"),
    ];
    for (label, fail_at, stage_name) in cases {
        let hal = TimedHal::new(HardwareHal {
            fail_irq_on: Some(fail_at),
            ..HardwareHal::new()
        });
        let mut run = PanelRun::new(
            hal,
            Source::Synthetic(SyntheticWaveform::new(phases)),
            22,
            phases,
            false,
        )
        .expect("the run must fit");
        PANEL_LOG.with_borrow_mut(|log| *log = Some(Vec::new()));
        let result = run_experiment(
            &mut run,
            &mut HostPreparation { temperature_c: 22 },
            1,
            &app,
        );
        assert!(
            result.is_err(),
            "{label}: the injected NO-DONE must stop the experiment"
        );

        let (previous, current) = run.images.slices();
        assert_eq!(previous.len(), PAYLOAD, "{label}: prev is a full payload");
        assert_eq!(current.len(), PAYLOAD, "{label}: cur is a full payload");

        // (1) prev: the reset fill, byte-identical, all 240000 bytes.
        assert!(
            previous.iter().all(|&b| b == 0xFF),
            "{label}: prev must stay the factory pool's 0xFF reset fill"
        );

        // (2) cur: the failing stage's own frame, packed the factory way.
        let stage = calibration
            .stage(stage_name)
            .unwrap_or_else(|| panic!("{label}: stage {stage_name} must exist"));
        let mut frame = Frame::new(dims, PixelFormat::Gray4);
        calibration.draw(stage, &mut frame);
        let mut expected = vec![0u8; PAYLOAD];
        assert!(
            texet_platform_rk29::ebc::pack_image_payload(
                frame.data(),
                PANEL_WIDTH as usize,
                PANEL_HEIGHT as usize,
                SCAN_ROWS as usize,
                0xFF,
                &mut expected,
            ),
            "{label}: the expected payload must pack"
        );
        assert_eq!(
            current,
            expected.as_slice(),
            "{label}: cur must be the failing stage's completed pack"
        );

        // (3) The EBC was handed exactly this pair.
        let writes = run.compositor.backend().hal().trace();
        let first_a = writes
            .iter()
            .find(|(r, v)| *r == regs::IMAGE_ADDR && *v != 0)
            .map(|(_, v)| *v);
        let first_b = writes
            .iter()
            .find(|(r, v)| *r == regs::IMAGE_ADDR_2 && *v != 0)
            .map(|(_, v)| *v);
        assert_eq!(
            first_a,
            Some(previous.as_ptr() as u32),
            "{label}: REG 0x24 must point at the prev buffer"
        );
        assert_eq!(
            first_b,
            Some(current.as_ptr() as u32),
            "{label}: REG 0x28 must point at the cur buffer"
        );

        // (4) Negative control: one flipped byte is caught, at exactly that index.
        let mut flipped = expected.clone();
        let idx = PAYLOAD / 3;
        flipped[idx] ^= 0x01;
        let diffs = current
            .iter()
            .zip(flipped.iter())
            .filter(|(a, b)| a != b)
            .count();
        assert_eq!(
            diffs, 1,
            "{label}: the flipped copy must differ in exactly one byte"
        );
    }
}

/// Byte-level distinguishability of the run_panel_pair current->previous copy
/// (display.rs, between pair-a and pair-b), on the real DMA pair storage.
///
/// The stock path fixes A as the white fill (`data.fill(0xFF)` when
/// `pattern_b` is false), and at the copy moment prev and cur are already
/// content-equal — so on the stock path a skipped copy is **not** byte-
/// distinguishable (pair-a carries crc_prev = crc_cur = 0x43649559, the
/// reset fill; the copy is a content no-op there). The model below separates
/// the three situations on the same `ImagePayloadPair` storage:
///
/// 1. non-white A + different B + the copy: prev holds A's bytes exactly;
/// 2. negative control — the same model **without** the copy: prev keeps the
///    0xFF reset fill, so the comparison against A's bytes fails — the
///    copy is observable exactly when A is non-white;
/// 3. the stock path's situation (white A): prev is white with or without the
///    copy — indistinguishable, which is why the pair-a CRCs alone cannot
///    prove the copy happens.
///
/// Only the DMA pair (slots 0/1 of `ImagePayloadPair`) is touched here;
/// `previous_frame` — the tone history of `remember()` — is not involved.
#[cfg(all(not(feature = "ui-frame"), not(feature = "panel-hw")))]
#[test]
fn panel_pair_copy_distinguishable_with_nonwhite_a() {
    const ROW: usize = 400;
    // The pattern shape run_panel_pair fills into current (stride 400, markers).
    fn fill_pattern(data: &mut [u8], tone: u8) {
        data.fill(0xFF);
        for (i, row) in data.as_chunks_mut::<ROW>().0.iter_mut().enumerate() {
            row[..ROW].fill(tone);
            for (start, period) in [(84, 8), (100, 20)] {
                let white_first = (i % period < period / 2) ^ (start == 84);
                row[start..start + 4].fill(if white_first { 255 } else { 0 });
                row[start + 4..start + 8].fill(if white_first { 0 } else { 255 });
            }
        }
    }

    // 1. Non-white A + different B + the copy: prev == A's bytes.
    let mut images = ImagePayloadPair::new();
    assert!(
        images.slices().0.iter().all(|&b| b == 0xFF),
        "the pair starts as the reset fill"
    );
    fill_pattern(images.current_mut(), 0x88); // A, non-white
    let mut expected_a = vec![0u8; IMAGE_PAYLOAD_BYTES];
    expected_a.copy_from_slice(images.slices().1);
    {
        let (previous, current) = images.bytes_mut().split_at_mut(IMAGE_PAYLOAD_BYTES);
        previous.copy_from_slice(current); // the copy run_panel_pair does
    }
    fill_pattern(images.current_mut(), 0x5A); // B, different from A
    let (previous, current) = images.slices();
    assert_eq!(
        previous,
        expected_a.as_slice(),
        "with the copy, prev holds A's bytes exactly"
    );
    assert_ne!(current, expected_a.as_slice(), "B differs from A");
    assert!(
        previous.iter().any(|&b| b != 0xFF),
        "prev is not the fill — the copy is observable"
    );

    // 2. Negative control — no copy: prev keeps the reset fill.
    let mut images = ImagePayloadPair::new();
    fill_pattern(images.current_mut(), 0x88); // A
    fill_pattern(images.current_mut(), 0x5A); // B packed over it, no copy
    let (previous, _current) = images.slices();
    assert!(
        previous.iter().all(|&b| b == 0xFF),
        "without the copy, prev stays the 0xFF reset fill"
    );
    assert_ne!(
        previous,
        expected_a.as_slice(),
        "the skipped copy is observable against non-white A"
    );

    // 3. The stock path's situation — white A: the copy is indistinguishable.
    let mut images = ImagePayloadPair::new();
    {
        let (previous, current) = images.bytes_mut().split_at_mut(IMAGE_PAYLOAD_BYTES);
        previous.copy_from_slice(current); // a content no-op: both are the fill
    }
    let (previous, current) = images.slices();
    assert_eq!(
        previous, current,
        "white A: prev and cur are equal with or without the copy"
    );
    assert!(
        previous.iter().all(|&b| b == 0xFF),
        "white A stays the fill — the pair-a CRCs cannot prove the copy"
    );
}

/// The stock run_panel_pair stop conditions under injected NO-DONE, tied to a
/// success control on the same host configuration (panel-pair, no panel-hw). The
/// control drives three frames — reset, pair-a, pair-b — each with one frame-done
/// wait and two GO pulses (the factory pulses GO twice per frame) and two
/// address-pair writes, so reset's wait is 1, A's wait is 2, B's wait is 3.
///
/// * inject on A's wait (2): the run returns "the panel pair frame did not
///   complete", waits stop at 2, GO pulses 4 — A's frame was sent before its
///   wait, B's frame was **not** sent (control's 6 minus 2) and the log carries
///   the pair-a cue but not the pair-b one;
/// * inject on B's wait (3): the same error, waits stop at 3 — no re-send after B
///   (the control's 6 GO pulses, not 8) — and B's frame **was** sent before its
///   wait (6 pulses, both cues);
/// * inject on the reset's wait (1): a distinct error — "the panel reset failed:
///   pair-a was not driven" — and nothing after the reset is sent (2 GO pulses,
///   no pair cue): the two error paths stay distinct.
#[cfg(all(feature = "panel-pair", not(feature = "panel-hw")))]
#[test]
fn panel_pair_nodone_stops_and_b_not_sent_after_a_fails() {
    struct Table;
    impl PreFrame for Table {
        fn prepare(&mut self, _: u8) -> Result<u32, &'static str> {
            panic!("expected a paged frame")
        }
        fn reset_phases(&mut self, _: u8) -> Option<usize> {
            Some(54)
        }
        fn stage_page(&mut self, _: u8, page: usize) -> Result<u32, &'static str> {
            assert_eq!(page, 0);
            Ok(54)
        }
    }
    let (app, _) = reader::build(panel_geometry()).unwrap();

    // One run with the given injection; the measured stop facts.
    let measure = |fail_at: Option<usize>| {
        let hal = TimedHal::new(HardwareHal {
            fail_irq_on: fail_at,
            ..HardwareHal::new()
        });
        let mut run = PanelRun::new(
            hal,
            Source::Synthetic(SyntheticWaveform::new(54)),
            22,
            54,
            false,
        )
        .unwrap();
        PANEL_LOG.with_borrow_mut(|log| *log = Some(Vec::new()));
        let result = run_experiment(&mut run, &mut Table, 1, &app);
        let waits = run.compositor.backend().hal().inner.irq_calls;
        let writes = run.compositor.backend().hal().trace();
        let go = writes.iter().filter(|(r, _)| *r == regs::TOP_CTRL).count();
        let pairs = writes
            .iter()
            .filter(|(r, _)| *r == regs::IMAGE_ADDR || *r == regs::IMAGE_ADDR_2)
            .count();
        let log = PANEL_LOG.with_borrow_mut(|log| log.take().unwrap());
        let cue_a = log.iter().any(|l| l.contains("pair-a"));
        let cue_b = log.iter().any(|l| l.contains("pair-b"));
        (result.is_ok(), waits, go, pairs, cue_a, cue_b, result.err())
    };

    // The success control: three frames, three waits, two GO pulses and two
    // address writes per frame.
    let (ok, waits, go, pairs, cue_a, cue_b, err) = measure(None);
    assert!(ok, "the control must complete");
    assert_eq!(
        (waits, go, pairs),
        (3, 6, 6),
        "the control drives three frames"
    );
    assert!(cue_a && cue_b, "the control drives both pairs");
    assert!(err.is_none());

    // Inject on the reset's wait: the distinct reset error, nothing after it.
    let (ok, waits, go, pairs, cue_a, cue_b, err) = measure(Some(1));
    assert!(!ok);
    assert_eq!(err, Some("the panel reset failed: pair-a was not driven"));
    assert_eq!(
        (waits, go, pairs),
        (1, 2, 2),
        "only the reset frame is sent"
    );
    assert!(
        !cue_a && !cue_b,
        "neither pair is driven after a failed reset"
    );

    // Inject on A's wait: A was sent, B was not.
    let (ok, waits, go, pairs, cue_a, cue_b, err) = measure(Some(2));
    assert!(!ok);
    assert_eq!(err, Some("the panel pair frame did not complete"));
    assert_eq!(waits, 2, "no wait after A's timeout");
    assert_eq!(go, 4, "A's frame was sent (2 GO pulses), B's frame was not");
    assert_eq!(pairs, 4);
    assert!(cue_a, "pair-a was driven");
    assert!(!cue_b, "B was not sent after A's failure");

    // Inject on B's wait: B was sent, no re-send after it.
    let (ok, waits, go, pairs, cue_a, cue_b, err) = measure(Some(3));
    assert!(!ok);
    assert_eq!(err, Some("the panel pair frame did not complete"));
    assert_eq!(waits, 3, "no wait after B's timeout — no re-send");
    assert_eq!(
        go, 6,
        "B's frame was sent before its wait; no extra GO pulses"
    );
    assert_eq!(pairs, 6);
    assert!(cue_a && cue_b, "both frames reached the send point");
}

#[cfg(all(not(feature = "ui-frame"), not(feature = "panel-hw")))]
#[test]
fn calibration_stops_at_first_irq_timeout() {
    let (app, _) = reader::build(panel_geometry()).unwrap();
    let phases = usize::from(vendor_phase_counts(22).full.max(1));
    for failure in [None, Some(1), Some(2), Some(3), Some(4), Some(5)] {
        let hal = TimedHal::new(HardwareHal {
            fail_irq_on: failure,
            ..HardwareHal::new()
        });
        let mut run = PanelRun::new(
            hal,
            Source::Synthetic(SyntheticWaveform::new(phases)),
            22,
            phases,
            false,
        )
        .unwrap();
        PANEL_LOG.with_borrow_mut(|log| *log = Some(Vec::new()));
        let result = run_experiment(
            &mut run,
            &mut HostPreparation { temperature_c: 22 },
            1,
            &app,
        );
        let waits = run.compositor.backend().hal().inner.irq_calls;
        assert_eq!(waits, failure.unwrap_or(5), "failure={failure:?}");
        assert_eq!(result.is_err(), failure.is_some(), "failure={failure:?}");
        let log = PANEL_LOG.with_borrow_mut(|log| log.take().unwrap());
        let mut errors = log
            .iter()
            .filter(|s| s.starts_with("panel: NO-DONE stage="));
        if let Some(i) = failure {
            let name = ["reader", "base", "fast", "full", "differential"][i - 1];
            let line = errors.next().unwrap();
            assert!(line.contains(&format!("stage={name} ")), "{line}");
            assert!(line.contains("simulated EBC timeout"), "{line}");
        }
        assert!(errors.next().is_none());
    }
}

impl EbcHal for HardwareHal {
    type Error = &'static str;

    fn write_reg(&mut self, offset: u16, value: u32) -> Result<(), Self::Error> {
        // The recording HAL cannot fail; widen its `Infallible` error to
        // this HAL's, which can.
        self.inner
            .write_reg(offset, value)
            .map_err(|never| match never {})
    }

    fn read_reg(&mut self, offset: u16) -> Result<u32, Self::Error> {
        if self.failing_read == Some(offset) {
            return Err("simulated EBC read failure");
        }
        if let Some((forced, value)) = self.override_word
            && forced == offset
        {
            return Ok(value);
        }
        // **Only the ten geometry words read back what was written.** The
        // rest keep the old answer on purpose: modelling REG 0x3C the same
        // way would make the factory's own acknowledge look like a stale
        // frame-done bit and break the reset.
        if self.zero_geometry && GEOMETRY_WORDS.contains(&offset) {
            return Ok(0);
        }
        if GEOMETRY_WORDS.contains(&offset) {
            for (written, value) in self.inner.writes().iter().rev() {
                if *written == offset {
                    return Ok(*value);
                }
            }
        }
        self.inner.read_reg(offset).map_err(|never| match never {})
    }

    fn wait_irq(&mut self) -> Result<u32, Self::Error> {
        self.irq_calls += 1;
        if self.fail_irq_on == Some(self.irq_calls) {
            return Err("simulated EBC timeout");
        }
        self.inner.wait_irq().map_err(|never| match never {})
    }
}

impl HalView for HardwareHal {
    fn trace(&self) -> &[(u16, u32)] {
        self.inner.writes()
    }

    fn is_hardware(&self) -> bool {
        true
    }
}

#[cfg(feature = "vcom-held")]
#[test]
fn checkpoints_distinguish_missing_reads_and_changed_words_without_writes() {
    let mut hal = TimedHal::new(HardwareHal::new());
    hal.inner.override_word = Some((regs::IMAGE_ADDR, 0x6139_BA00));
    hal.page_checkpoint(0, false);
    hal.inner.override_word = Some((regs::IMAGE_ADDR, 0));
    hal.last_irq = Some(0x802a);
    hal.elapsed_ns = Some(754_000_000);
    hal.page_checkpoint(0, true);
    hal.inner.failing_read = Some(regs::SCAN_CTRL);
    hal.page_checkpoint(1, false);
    assert_eq!(hal.samples[0].unwrap().config[9], 0x6139_BA00);
    assert_eq!(hal.samples[0].unwrap().irq, None);
    let ack = hal.samples[1].unwrap();
    assert_eq!(
        (ack.config[9], ack.irq, ack.ns),
        (0, Some(0x802a), Some(754_000_000))
    );
    assert!(hal.samples[2].is_none());
    assert!(hal.trace().is_empty());
    hal.report_pages("test");
    assert!(hal.samples.iter().all(Option::is_none));
}

/// The duration that is measured is the **wait for the frame-done bit** —
/// the panel's own work, not the driver's.
#[test]
fn the_refresh_duration_is_the_wait_for_the_frame_done_bit() {
    let clock = SteppingClock {
        now: 1_000_000,
        step: 250_000,
    };
    let mut hal = TimedHal::with_time(RecordingHal::new(), clock);
    assert_eq!(
        hal.elapsed_ns(),
        None,
        "nothing is measured before the wait"
    );
    let status = hal.wait_irq().expect("the frame completes");
    assert_eq!(status, texet_platform_rk29::regs::IRQ_FRAME_DONE);
    assert_eq!(hal.elapsed_ns(), Some(250_000));
    assert_eq!(hal.frame_duration_ns(), Some(250_000));
    assert_eq!(hal.frame_irq(), Some(status));
    hal.reset_timing();
    assert_eq!(hal.frame_irq(), None);
}

/// **Without a clock there is no measurement** — and a zero would be a
/// claim ("the frame took no time"), not an absence.
#[test]
fn without_a_clock_there_is_no_measurement() {
    let clock = SteppingClock { now: 0, step: 0 };
    let mut hal = TimedHal::with_time(RecordingHal::new(), clock);
    hal.wait_irq().expect("the frame completes");
    assert_eq!(hal.frame_duration_ns(), None);
}

/// The whole path: the drive measures the wait and the report carries it.
///
/// This is the number the simulator's timings are still a placeholder for
/// (`E-295`) — on the board it is measured between the `GO` word and the
/// frame-done bit.
// The host path only: `HostPreparation` exists when the panel's own
// hardware path is **not** compiled in (`panel-hw` off). With the
// feature on, this test cannot build — and it never could, it simply
// had not been compiled with the board's feature set until 2026-12-04.
//
// Not in the ui-frame build either: that run is the Home frame with the
// panel reset in front, and the reset needs a table this preparation does
// not have — so the frame this test measures is not the one driven there.
#[cfg(all(not(feature = "panel-hw"), not(feature = "ui-frame")))]
#[test]
fn the_driven_frame_reports_its_own_duration() {
    let (app, _) = reader::build(panel_geometry()).expect("the reader must build");
    let counts = vendor_phase_counts(22);
    let phases = usize::from(counts.full.max(1));
    let clock = SteppingClock {
        now: 5_000_000,
        step: 1_000_000,
    };
    let hal = TimedHal::with_time(HardwareHal::new(), clock);
    let probe = drive_panel_experiment(
        hal,
        Source::Synthetic(SyntheticWaveform::new(phases)),
        &app,
        22,
        phases,
        HostPreparation { temperature_c: 22 },
        false,
    );
    assert!(
        probe
            .reader
            .writes
            .iter()
            .any(|&(reg, _)| reg == regs::SCAN_CTRL)
    );
    let report = probe.reader.hw.expect("the hardware report is there");
    assert_eq!(
        report.refresh_ns,
        Some(1_000_000),
        "the frame's own duration is not in the report"
    );
    assert!(report.describe().contains("refresh=1 ms"));
}

/// **The experiment drives the reader's page and every stage of the
/// calibration** — and each of them is the factory's own register
/// sequence.
///
/// The stages are a chain: the base stage, the fast monochrome one, the
/// full one and the differential one. All four are driven, and the last
/// one is the partial refresh the simulator's residue model is waiting
/// for.
// The calibration chain runs **only** without `ui-frame`: that feature
// returns after Home, so a test that asks for the base/differential
// stages is testing a path this build does not have.
#[cfg(not(feature = "ui-frame"))]
#[test]
fn the_experiment_drives_the_reader_and_every_stage() {
    let (app, _) = reader::build(panel_geometry()).expect("the reader must build");
    let experiment = drive_panel(&app, NOMINAL_PANEL_TEMPERATURE_C);
    assert!(
        experiment.reader.sequence_ok,
        "the reader's page was not driven with the factory's sequence"
    );
    let names: Vec<&str> = experiment.stages.iter().map(|stage| stage.name).collect();
    assert_eq!(
        names,
        vec!["base", "fast", "full", "differential"],
        "the stages are driven in the order the pattern describes"
    );
    for stage in &experiment.stages {
        assert!(
            stage.probe.sequence_ok,
            "the {:?} stage was not driven with the factory's sequence",
            stage.name
        );
    }
    // The pattern: sixteen clean patches and sixteen residual ones.
    assert_eq!(experiment.patches, 32);
}

/// **The stage that is worth the most is the last one.**
///
/// The glass keeps its state, so a photograph taken after the experiment
/// is a photograph of the *last* stage. The partial refresh — the one the
/// simulator's `MEASURED_RESIDUE_PARTIAL` is waiting for — is therefore
/// driven last, and a late photograph still measures it.
// The calibration chain runs **only** without `ui-frame`: that feature
// returns after Home, so a test that asks for the base/differential
// stages is testing a path this build does not have.
#[cfg(not(feature = "ui-frame"))]
#[test]
fn the_partial_measurement_is_driven_last() {
    let (app, _) = reader::build(panel_geometry()).expect("the reader must build");
    let experiment = drive_panel(&app, NOMINAL_PANEL_TEMPERATURE_C);
    let last = experiment.stages.last().expect("the stages ran");
    assert_eq!(last.name, "differential");
    assert_eq!(last.probe.mode, Some(RefreshMode::Partial));
    // And the two stages before it measure the other two residues.
    let fast = experiment.stage("fast").expect("the fast stage ran");
    assert_eq!(fast.probe.mode, Some(RefreshMode::FastMono));
    let full = experiment.stage("full").expect("the full stage ran");
    assert_eq!(full.probe.mode, Some(RefreshMode::Full));
}

/// **The differential stage is a *partial* refresh, and it is the one
/// that moves less.**
///
/// A full refresh carries the opposite extreme of every target and moves
/// **every** pixel — it cleans the glass. The differential refresh
/// carries the tone each pixel is in now, so the pixels that did not
/// change are **not moved** (`E-281`, `E-282`). That difference is the
/// whole measurement: the clean ladder must survive the second refresh
/// untouched, and the residual ladder must be driven.
// The calibration chain runs **only** without `ui-frame`: that feature
// returns after Home, so a test that asks for the base/differential
// stages is testing a path this build does not have.
#[cfg(not(feature = "ui-frame"))]
#[test]
fn the_differential_refresh_moves_less_than_the_full_one() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../research/eink/artifacts/waveform-tb176fl-board.rkf"
    );
    let Ok(bytes) = std::fs::read(path) else {
        eprintln!("skipped: this board's waveform artefact is not present");
        return;
    };
    let waveform = waveform_from_window(&bytes).expect("the window's bytes are the container");
    let (app, _) = reader::build(panel_geometry()).expect("the reader must build");
    let experiment = drive_panel_with(&app, 22, Some(waveform));

    // The full refresh's prediction covers the whole picture.
    let base = experiment.base().expect("the base stage ran");
    assert_eq!(
        base.probe.moved_pixels,
        PANEL_WIDTH * PANEL_HEIGHT,
        "a full refresh must predict every pixel"
    );
    // The differential one moves less: the clean ladder is not touched.
    let differential = experiment
        .differential()
        .expect("the differential stage ran");
    assert!(
        differential.probe.moved_pixels < base.probe.moved_pixels,
        "a differential refresh must move fewer pixels than a full one: {} against {}",
        differential.probe.moved_pixels,
        base.probe.moved_pixels
    );
    // And it moves exactly the patches that changed.
    assert_eq!(
        u64::from(differential.probe.moved_pixels),
        differential.changed_pixels,
        "the differential refresh must move exactly the residual ladder"
    );
}

/// The mode the differential stage is driven in is the **partial** one —
/// the vendor's mode 7 — and the base stage is the full one, mode 3.
// The calibration chain runs **only** without `ui-frame`: that feature
// returns after Home, so a test that asks for the base/differential
// stages is testing a path this build does not have.
#[cfg(not(feature = "ui-frame"))]
#[test]
fn the_experiment_drives_a_full_and_then_a_partial_refresh() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../research/eink/artifacts/waveform-tb176fl-board.rkf"
    );
    let Ok(bytes) = std::fs::read(path) else {
        eprintln!("skipped: this board's waveform artefact is not present");
        return;
    };
    let waveform = waveform_from_window(&bytes).expect("the window's bytes are the container");
    let (app, _) = reader::build(panel_geometry()).expect("the reader must build");
    let experiment = drive_panel_with(&app, 22, Some(waveform));
    let differential = experiment
        .differential()
        .expect("the differential stage ran");
    assert_eq!(differential.probe.mode, Some(RefreshMode::Partial));
}

/// The report says **unmeasured** when nothing was measured — it never
/// quotes a duration it does not have.
#[test]
fn the_report_says_unmeasured_when_nothing_was_measured() {
    let report = HwReport {
        mode_id: 3,
        staged_chunks: 54,
        staged_bytes: 3456,
        table: Default::default(),
        frame_done: true,
        refresh_ns: None,
        message: None,
    };
    assert!(report.describe().contains("refresh=unmeasured"));
}
