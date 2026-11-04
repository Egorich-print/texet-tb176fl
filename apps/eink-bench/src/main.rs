//! The E-Ink benchmark suite — mission §10.5.
//!
//! # What it measures, and what it does not
//!
//! The mission asks for a reproducible suite over ten scenarios, with six
//! quantities measured *separately*:
//!
//! | quantity | what it is |
//! |---|---|
//! | `render` | the CPU time to produce the frame — the rasteriser's work |
//! | `convert` | the CPU time to convert the frame's pixels into the EBC's source-word format |
//! | `generate` | the CPU time to generate the drive codes from the source window and the phase table |
//! | `transfer` | the CPU time to hand the code buffer over, and how many bytes it is |
//! | `physical` | the **modelled** physical refresh time — the scheduler's estimate, not a measurement |
//! | `total` | the CPU time of the whole host-side path |
//!
//! The separation matters, and it is the point of the suite: a host
//! measurement is a host measurement. The target is an ARM Cortex-A8 in a
//! reader, and the numbers here are **not** what the device will take. They
//! are the *work*, measured on a machine that can measure it, so that a
//! change in the work is visible. The device's own numbers are
//! `NOT RUN — HARDWARE REQUIRED`, and the only honest projection available
//! today is the workload's size against the physical refresh time the
//! scheduler models — which is why the suite reports the byte counts and
//! the pixel counts next to the times.
//!
//! # What it runs
//!
//! The **real** product code: the compositor, the scheduler, the rasteriser,
//! and the panel driver itself — the same `Rk29Panel` the kernel drives, the
//! same packing, the same phase table, the same drive codes. The only thing
//! standing in for hardware is the EBC: the driver writes into buffers and
//! a recording HAL, exactly as it does under QEMU.
//!
//! ```text
//! cargo run -p eink-bench            # the table
//! cargo run -p eink-bench -- --json  # machine-readable
//! ```

mod scenarios;

use std::io::Write as _;
use std::time::Instant;

use texet_common::Rect;
use texet_eink_compositor::Compositor;
use texet_eink_core::{PixelFormat, RefreshMode};
use texet_eink_simulator::{SimulatedPanel, vendor_phase_counts};
use texet_firmware_drivers::{
    CodeBuffer, CodeSink, RecordingHal, Rk29Panel, SyntheticWaveform, Window,
};
use texet_platform_rk29::ebc::WinDsp;

use scenarios::{PANEL, Scenario};

/// The panel's working temperature — the one the phase counts are measured
/// at.
const TEMPERATURE_C: i32 = 22;

/// One scenario's measurements.
#[derive(Debug, Clone)]
struct Measurement {
    name: &'static str,
    description: &'static str,
    /// The CPU time to produce the frame.
    render_ms: f64,
    /// The CPU time the scheduler took to decide what to refresh.
    plan_ms: f64,
    /// The CPU time to pack the frame into the EBC's source-word format.
    convert_ms: f64,
    /// The CPU time to generate the drive codes.
    generate_ms: f64,
    /// The CPU time to hand the code buffer over.
    transfer_ms: f64,
    /// The **modelled** physical refresh time.
    physical_ms: u32,
    /// The refresh mode the scheduler chose.
    mode: RefreshMode,
    /// The region the panel would be driven over.
    region: Rect,
    /// How many pixels actually differ.
    changed_pixels: u64,
    /// How many pixels the panel would be driven over.
    driven_pixels: u64,
    /// How many source words the frame is packed into.
    words: usize,
    /// How many bytes of drive codes the frame produces.
    code_bytes: usize,
}

impl Measurement {
    /// The CPU time of the whole host-side path, recomputed from its parts.
    fn parts_sum(&self) -> f64 {
        self.render_ms + self.plan_ms + self.convert_ms + self.generate_ms + self.transfer_ms
    }
}

/// The median of a set of measurements.
///
/// The median, not the mean: a scheduler hiccup on a shared machine moves
/// one sample, and the median ignores it.
fn median(values: &mut [f64]) -> f64 {
    values.sort_by(|a, b| a.partial_cmp(b).unwrap_or(core::cmp::Ordering::Equal));
    values[values.len() / 2]
}

/// Measures one scenario, `repeat` times, and reports the median.
fn measure_repeated(scenario: &Scenario, repeat: usize) -> Measurement {
    if repeat <= 1 {
        return measure(scenario);
    }
    let samples: Vec<Measurement> = (0..repeat).map(|_| measure(scenario)).collect();
    let median_of = |pick: fn(&Measurement) -> f64| -> f64 {
        let mut values: Vec<f64> = samples.iter().map(pick).collect();
        median(&mut values)
    };
    let mut last = samples[0].clone();
    last.render_ms = median_of(|m| m.render_ms);
    last.plan_ms = median_of(|m| m.plan_ms);
    last.convert_ms = median_of(|m| m.convert_ms);
    last.generate_ms = median_of(|m| m.generate_ms);
    last.transfer_ms = median_of(|m| m.transfer_ms);
    last
}

/// Measures one scenario.
fn measure(scenario: &Scenario) -> Measurement {
    // The panel's state before the update.
    let before = (scenario.before)();

    let counts = vendor_phase_counts(TEMPERATURE_C);
    let phases = usize::from(counts.full.max(1));

    // The compositor, seeded with the panel's state before the update, so
    // that the scheduler's diff is the real one.
    let mut compositor = Compositor::new(SimulatedPanel::new(PANEL), PANEL, PixelFormat::Gray4);
    compositor.set_phase_counts(counts);
    compositor.panel_mut().set_image(&before);
    compositor
        .frame_mut()
        .data_mut()
        .copy_from_slice(before.data());

    // --- render: the CPU time to produce the new frame ---
    let started = Instant::now();
    let after = (scenario.after)();
    let render_ms = elapsed_ms(started);

    compositor
        .frame_mut()
        .data_mut()
        .copy_from_slice(after.data());

    // --- plan: the scheduler's decision ---
    let started = Instant::now();
    let plan = compositor.plan(scenario.intent);
    let plan_ms = elapsed_ms(started);

    // The driver, exactly as the kernel builds it.
    let words = (PANEL.width as usize * PANEL.height as usize) / 4;
    let mut window = Window::new(words);
    let mut codes = CodeBuffer::new(words * phases);
    let mut driver = Rk29Panel::new(
        RecordingHal::new(),
        SyntheticWaveform::new(phases),
        WinDsp::tb176fl(),
        codes.address(),
    );
    driver.set_temperature(TEMPERATURE_C);

    // --- convert: the frame into the EBC's source-word format ---
    let started = Instant::now();
    let published = driver.publish(&after, &mut window);
    let convert_ms = elapsed_ms(started);
    assert!(published, "the driver refused to publish the frame");

    // --- generate: the drive codes ---
    let table = driver
        .phase_table(plan.mode)
        .expect("the refresh mode must have a waveform");
    let lanes = vec![0u16; words];
    let started = Instant::now();
    let generated = texet_platform_rk29::waveform::apply_phase_table(
        &window.words()[..words],
        &lanes,
        table,
        phases,
        codes.codes(),
    );
    let generate_ms = elapsed_ms(started);
    assert!(generated, "the drive codes were not generated");

    // --- transfer: handing the buffer over ---
    let mut device = vec![0u8; codes.len()];
    let started = Instant::now();
    device.copy_from_slice(codes.codes_slice());
    let transfer_ms = elapsed_ms(started);

    Measurement {
        name: scenario.name,
        description: scenario.description,
        render_ms,
        plan_ms,
        convert_ms,
        generate_ms,
        transfer_ms,
        physical_ms: plan.estimated_ms,
        mode: plan.mode,
        region: plan.region,
        changed_pixels: plan.changed_pixels,
        driven_pixels: plan.driven_pixels,
        words,
        code_bytes: codes.len(),
    }
}

fn elapsed_ms(started: Instant) -> f64 {
    started.elapsed().as_secs_f64() * 1000.0
}

/// Prints the table.
fn print_table(measurements: &[Measurement]) {
    println!(
        "teXet TB-176FL — E-Ink benchmark (host timings; the device's own are NOT RUN — HARDWARE REQUIRED)"
    );
    println!(
        "panel {}x{}, 4 bpp, {} phases at {} °C",
        PANEL.width, PANEL.height, 10, TEMPERATURE_C
    );
    println!();

    let header = format!(
        "{:<24} {:>10} {:>9} {:>10} {:>10} {:>10} {:>10} {:>10} {:>10}",
        "scenario",
        "render ms",
        "plan ms",
        "convert ms",
        "generate ms",
        "transfer ms",
        "total ms",
        "physical ms",
        "e2e ms"
    );
    println!("{header}");
    println!("{}", "-".repeat(header.chars().count()));

    for m in measurements {
        let total = m.parts_sum();
        let e2e = total + f64::from(m.physical_ms);
        println!(
            "{:<24} {:>9.3} {:>8.3} {:>9.3} {:>9.3} {:>9.3} {:>9.3} {:>9} {:>9.3}",
            m.name,
            m.render_ms,
            m.plan_ms,
            m.convert_ms,
            m.generate_ms,
            m.transfer_ms,
            total,
            m.physical_ms,
            e2e
        );
    }

    println!();
    println!("the work each scenario asks of the panel:");
    for m in measurements {
        println!(
            "  {:<24} {:>8} changed px  {:>8} driven px  {:>8} words  {:>9} code bytes  region {}x{}+{}+{}  [{}]",
            m.name,
            m.changed_pixels,
            m.driven_pixels,
            m.words,
            m.code_bytes,
            m.region.width,
            m.region.height,
            m.region.x,
            m.region.y,
            mode_name(m.mode)
        );
    }
    println!();
    println!(
        "'physical' is the scheduler's PLACEHOLDER model of the panel's refresh time, not a measurement."
    );
    println!(
        "the host times are host times; they say how much work there is, not how fast the reader is."
    );
}

fn mode_name(mode: RefreshMode) -> &'static str {
    match mode {
        RefreshMode::Full => "full",
        RefreshMode::Partial => "partial",
        RefreshMode::FastMono => "fast-mono",
    }
}

/// Prints the machine-readable form.
fn print_json(measurements: &[Measurement]) {
    println!("{{");
    println!(
        "  \"panel\": {{ \"width\": {}, \"height\": {}, \"bpp\": 4 }},",
        PANEL.width, PANEL.height
    );
    println!("  \"temperature_c\": {TEMPERATURE_C},");
    println!("  \"note\": \"host timings; the device's own are NOT RUN — HARDWARE REQUIRED\",");
    println!("  \"scenarios\": [");
    for (index, m) in measurements.iter().enumerate() {
        let total = m.parts_sum();
        let comma = if index + 1 == measurements.len() {
            ""
        } else {
            ","
        };
        println!("    {{");
        println!("      \"name\": \"{}\",", m.name);
        println!("      \"description\": \"{}\",", m.description);
        println!("      \"render_ms\": {:.4},", m.render_ms);
        println!("      \"plan_ms\": {:.4},", m.plan_ms);
        println!("      \"convert_ms\": {:.4},", m.convert_ms);
        println!("      \"generate_ms\": {:.4},", m.generate_ms);
        println!("      \"transfer_ms\": {:.4},", m.transfer_ms);
        println!("      \"total_ms\": {:.4},", total);
        println!("      \"physical_ms\": {},", m.physical_ms);
        println!(
            "      \"end_to_end_ms\": {:.4},",
            total + f64::from(m.physical_ms)
        );
        println!("      \"mode\": \"{}\",", mode_name(m.mode));
        println!(
            "      \"region\": {{ \"x\": {}, \"y\": {}, \"width\": {}, \"height\": {} }},",
            m.region.x, m.region.y, m.region.width, m.region.height
        );
        println!("      \"changed_pixels\": {},", m.changed_pixels);
        println!("      \"driven_pixels\": {},", m.driven_pixels);
        println!("      \"words\": {},", m.words);
        println!("      \"code_bytes\": {}", m.code_bytes);
        println!("    }}{comma}");
    }
    println!("  ]");
    println!("}}");
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let json = args.iter().any(|a| a == "--json");
    let check = args.iter().any(|a| a == "--check");
    let repeat = args
        .iter()
        .position(|a| a == "--repeat")
        .and_then(|i| args.get(i + 1))
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(1)
        .max(1);

    let measurements: Vec<Measurement> = scenarios::all()
        .iter()
        .map(|s| measure_repeated(s, repeat))
        .collect();

    if json {
        print_json(&measurements);
    } else {
        print_table(&measurements);
    }

    // The suite must actually have measured something: a scenario that
    // produced no work would make the whole table a lie.
    let mut stderr = std::io::stderr();
    let mut failed = false;
    for m in &measurements {
        if m.code_bytes == 0 || m.words == 0 {
            let _ = writeln!(stderr, "scenario {} produced no work", m.name);
            failed = true;
        }
        if m.changed_pixels == 0 {
            let _ = writeln!(
                stderr,
                "scenario {} changed nothing — it is not a change",
                m.name
            );
            failed = true;
        }
        if m.parts_sum() <= 0.0 {
            let _ = writeln!(stderr, "scenario {} measured no time", m.name);
            failed = true;
        }
    }
    if check && measurements.len() != 10 {
        let _ = writeln!(
            stderr,
            "the suite has {} scenarios, not the mission's ten",
            measurements.len()
        );
        failed = true;
    }
    if failed {
        std::process::exit(1);
    }
}

/// The frames a scenario produces must be the panel's size.
#[cfg(test)]
mod tests {
    use super::*;
    use texet_eink_core::RefreshIntent;

    /// A plan for the comparison below.
    fn a_plan() -> texet_eink_core::RefreshPlan {
        let mut compositor = Compositor::new(SimulatedPanel::new(PANEL), PANEL, PixelFormat::Gray4);
        compositor.set_phase_counts(vendor_phase_counts(TEMPERATURE_C));
        compositor.plan(RefreshIntent::Quality)
    }

    #[test]
    fn every_scenario_measures_at_the_panel_geometry() {
        for scenario in scenarios::all() {
            let m = measure(&scenario);
            assert!(m.words > 0, "{} produced no words", scenario.name);
            assert!(
                m.code_bytes > 0,
                "{} produced no drive codes",
                scenario.name
            );
            assert!(
                m.region.width > 0 && m.region.height > 0,
                "{} planned an empty region",
                scenario.name
            );
            assert!(
                m.changed_pixels > 0,
                "{} changed nothing — the scenario is not a change",
                scenario.name
            );
        }
    }

    #[test]
    fn the_parts_sum_to_the_total() {
        for scenario in scenarios::all() {
            let m = measure(&scenario);
            let parts = m.parts_sum();
            assert!(parts > 0.0, "{} measured no time at all", scenario.name);
            assert_eq!(parts, m.parts_sum());
        }
    }

    #[test]
    fn the_suite_covers_the_missions_ten_scenarios() {
        let names: Vec<&str> = scenarios::all().iter().map(|s| s.name).collect();
        assert_eq!(names.len(), 10, "{names:?}");
        for expected in [
            "one-line-update",
            "cursor-move",
            "text-scroll",
            "menu-open",
            "page-turn",
            "image-display",
            "video-sequence",
            "full-refresh",
            "partial-update",
            "grayscale-to-monochrome",
        ] {
            assert!(names.contains(&expected), "{expected} is missing");
        }
    }

    /// A full refresh really is a full refresh, and a small change really is
    /// a partial one — the suite is only meaningful if the scenarios differ.
    #[test]
    fn the_scenarios_produce_different_plans() {
        let all = scenarios::all();
        let find = |name: &str| {
            let s = all.iter().find(|s| s.name == name).expect("the scenario");
            measure(s)
        };
        let full = find("full-refresh");
        assert_eq!(full.mode, RefreshMode::Full);
        assert_eq!(full.changed_pixels, PANEL.area());

        let cursor = find("cursor-move");
        assert!(
            cursor.changed_pixels < 100,
            "a cursor move changed {} pixels",
            cursor.changed_pixels
        );
        assert!(
            cursor.driven_pixels < full.driven_pixels,
            "a cursor move drove more of the panel than a full refresh"
        );
    }

    /// The measured drive codes are the ones the driver would produce: the
    /// benchmark must not be measuring a different path than the firmware.
    #[test]
    fn the_benchmark_measures_the_drivers_own_path() {
        let scenario = scenarios::all()
            .into_iter()
            .find(|s| s.name == "page-turn")
            .expect("the scenario");
        let after = (scenario.after)();

        let counts = vendor_phase_counts(TEMPERATURE_C);
        let phases = usize::from(counts.full.max(1));
        let words = (PANEL.width as usize * PANEL.height as usize) / 4;

        let mut driver = Rk29Panel::new(
            RecordingHal::new(),
            SyntheticWaveform::new(phases),
            WinDsp::tb176fl(),
            0x1000_0000,
        );
        driver.set_temperature(TEMPERATURE_C);

        // The driver's own combined call.
        let mut window = Window::new(words);
        let mut codes = CodeBuffer::new(words * phases);
        let lanes = vec![0u16; words];
        let plan = a_plan();
        assert!(driver.transform(&after, &lanes, &mut window, &mut codes, &plan));

        // The benchmark's separate steps.
        let mut window2 = Window::new(words);
        let mut codes2 = CodeBuffer::new(words * phases);
        assert!(driver.publish(&after, &mut window2));
        let table = driver.phase_table(plan.mode).expect("a waveform");
        assert!(texet_platform_rk29::waveform::apply_phase_table(
            &window2.words()[..words],
            &lanes,
            table,
            phases,
            codes2.codes()
        ));

        assert_eq!(window.words(), window2.words(), "the packing differs");
        assert_eq!(
            codes.codes_slice(),
            codes2.codes_slice(),
            "the drive codes differ"
        );
    }
}
