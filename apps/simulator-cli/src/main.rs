//! `tb176fl-sim` — the host-side E-Ink simulator and document reader.
//!
//! This is the tool that makes the firmware's rendering pipeline developable
//! without the device. It runs the *same* crates the firmware will use:
//!
//! ```text
//! file -> parser -> DocumentIR -> paginator -> rasteriser
//!      -> compositor -> refresh scheduler -> simulated panel
//! ```
//!
//! and reports what the scheduler decided (mode, region, cost) so the
//! refresh policy can be tuned and regression-tested.
//!
//! Usage:
//!   tb176fl-sim <file> [--format txt|md|json|csv|epub|fb2|docx|odt|html|rtf|png|jpg] [--page N]
//!               [--pgm out.pgm] [--ascii] [--size NAME] [--width W] [--height H]
//!               [--intent fast|interactive|quality|full] [--search TEXT]
//!
//! Exit codes: 0 = ok, 1 = usage error, 2 = input error.

use std::process::ExitCode;

use texet_common::{Dimensions, Gray, Rect};
use texet_document_core::DocumentModel;
use texet_document_core::reader::search;
use texet_document_formats::{Format, parse_model};
use texet_eink_compositor::{Compositor, PanelBackend};
use texet_eink_core::{Frame, PixelFormat, RefreshIntent, RefreshMode};
use texet_eink_raster::font;
use texet_eink_raster::{draw_page, frame_to_ascii};
use texet_eink_simulator::{
    GhostingModel, SimulatedPanel, drive_length_range, measured_residue, vendor_phase_counts,
};
use texet_text_layout::DocumentRenderer;
use texet_text_layout::settings::{ReaderSettings, TextSize};

/// A measurer that uses the real bitmap font metrics.
///
/// The **library's** measurer, not a copy of it: the copy that was here
/// scaled correctly while the library's did not, and the library's is the
/// one the firmware uses.
use texet_eink_raster::font::FontMeasurer;

struct Options {
    path: String,
    format: Option<Format>,
    page: usize,
    pgm: Option<String>,
    ascii: bool,
    /// The reader's text size — the **model's** names, not a raw scale.
    size: TextSize,
    /// The margin around the text, in pixels.
    ///
    /// **Our** reader's margin by default (`ReaderSettings::default`, 24 px):
    /// the simulator's job is to predict the book, and a preview margin of
    /// its own would make `pages` and `region` the preview's numbers instead
    /// of the book's. (The **factory** reader's own margin is 32 px —
    /// `research/simulator/factory-reader-resources.json` — and this preview
    /// follows *our* reader, which is the one the kernel draws with.)
    margin: u32,
    width: u32,
    height: u32,
    intent: RefreshIntent,
    temp: i32,
    /// A search string: the document is searched for it and the matches are
    /// reported.
    search: Option<String>,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            path: String::new(),
            format: None,
            page: 0,
            pgm: None,
            ascii: false,
            size: TextSize::Normal,
            // **Our** reader's own margin (24 px, `ReaderSettings`) — the
            // factory's reader uses 32 px
            // (`research/simulator/factory-reader-resources.json`), and this
            // preview follows *our* reader, which is the one the kernel
            // draws with.
            margin: ReaderSettings::default().margin,
            // The panel's real geometry (E-043b): 600x800 - portrait.
            width: 600,
            height: 800,
            intent: RefreshIntent::Fast,
            // The panel's nominal temperature — the same number the kernel
            // plans with (`NOMINAL_PANEL_TEMPERATURE_C`), so the model and the
            // device run the same phases.
            temp: texet_eink_simulator::NOMINAL_TEMPERATURE_C,
            search: None,
        }
    }
}

fn parse_args() -> Result<Options, String> {
    let mut o = Options::default();
    let mut args = std::env::args().skip(1);
    // `--help` has to be recognised *before* the positional file name: the
    // usage is `tb176fl-sim <file> [options]`, so a bare `tb176fl-sim --help`
    // used to be swallowed as the file path and die with "cannot read --help".
    let Some(first) = args.next() else {
        return Err("missing <file>".into());
    };
    if first == "-h" || first == "--help" {
        print_usage();
        std::process::exit(0);
    }
    o.path = first;
    while let Some(a) = args.next() {
        match a.as_str() {
            "--format" => {
                let v = args.next().ok_or("--format needs a value")?;
                let f = Format::from_name(&v);
                if f == Format::Unknown {
                    return Err(format!("unknown format: {v}"));
                }
                o.format = Some(f);
            }
            "--search" => {
                o.search = Some(args.next().ok_or("--search needs a value")?);
            }
            "--page" => {
                let v = args.next().ok_or("--page needs a value")?;
                o.page = v.parse().map_err(|_| "--page needs a number".to_string())?;
            }
            "--pgm" => o.pgm = Some(args.next().ok_or("--pgm needs a path")?),
            "--ascii" => o.ascii = true,
            "--size" => {
                let v = args.next().ok_or("--size needs a value")?;
                o.size = TextSize::from_name(&v)
                    .ok_or_else(|| format!("unknown size: {v} (small, normal, large, huge)"))?;
            }
            "--margin" => {
                let v = args.next().ok_or("--margin needs a value")?;
                o.margin = v
                    .parse()
                    .map_err(|_| "--margin needs a number".to_string())?;
            }
            "--width" => {
                let v = args.next().ok_or("--width needs a value")?;
                o.width = v
                    .parse()
                    .map_err(|_| "--width needs a number".to_string())?;
            }
            "--height" => {
                let v = args.next().ok_or("--height needs a value")?;
                o.height = v
                    .parse()
                    .map_err(|_| "--height needs a number".to_string())?;
            }
            "--temp" => {
                let v = args.next().ok_or("--temp needs a value")?;
                o.temp = v.parse().map_err(|_| "--temp needs a number".to_string())?;
            }
            "--intent" => {
                let v = args.next().ok_or("--intent needs a value")?;
                o.intent = match v.as_str() {
                    "fast" => RefreshIntent::Fast,
                    "interactive" => RefreshIntent::Interactive,
                    "quality" => RefreshIntent::Quality,
                    "full" => RefreshIntent::Full,
                    other => return Err(format!("unknown intent: {other}")),
                };
            }
            "-h" | "--help" => {
                print_usage();
                std::process::exit(0);
            }
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    Ok(o)
}

/// The one-line usage the CLI prints for `-h` / `--help`.
fn print_usage() {
    println!(
        "tb176fl-sim <file> [--format txt|md|json|csv|epub|fb2|docx|odt|html|rtf|png|jpg] \
         [--page N] [--pgm out.pgm] [--ascii] [--size NAME] [--margin PX] \
         [--width W] [--height H] [--intent fast|interactive|quality|full] \
         [--temp C] [--search TEXT]\n\n     The format is taken from the file's extension when \
         --format is not given.\n     The margin is our reader's own (24 px; the factory's \
         reader uses 32 px) unless --margin says otherwise.\n     --page counts from **zero**: --page 0 is the first page, and a \
         number past the end is held at the last page."
    );
}

/// How many pixels of `shown` differ from `target`.
///
/// The residual image the model leaves: the glass is not quite what the
/// page asked for. The **plan** does not see it — the device refreshes the
/// framebuffer's changed region and cannot read the glass back — but the
/// picture does, and this is the number that says how much of it.
fn differing_pixels(shown: &Frame, target: &Frame) -> u64 {
    let dims = target.dims();
    let mut count = 0u64;
    for y in 0..dims.height {
        for x in 0..dims.width {
            let p = texet_common::Point::new(x, y);
            if shown.get(p) != target.get(p) {
                count += 1;
            }
        }
    }
    count
}

/// Detects the format from the file extension when it was not given.
fn detect_format(path: &str) -> Format {
    let ext = path.rsplit('.').next().unwrap_or("");
    Format::from_extension(ext)
}

fn main() -> ExitCode {
    let options = match parse_args() {
        Ok(o) => o,
        Err(e) => {
            eprintln!("tb176fl-sim: {e}");
            return ExitCode::from(1);
        }
    };

    let bytes = match std::fs::read(&options.path) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("tb176fl-sim: cannot read {}: {e}", options.path);
            return ExitCode::from(2);
        }
    };

    let format = options
        .format
        .unwrap_or_else(|| detect_format(&options.path));
    if format == Format::Unknown {
        eprintln!(
            "tb176fl-sim: cannot tell the format of {} - pass --format",
            options.path
        );
        return ExitCode::from(2);
    }
    // `parse_model`, not `parse`: a picture is a fixed-layout document, and
    // the format list has to come from one place or the tool and the
    // companion drift apart.
    let model = match parse_model(&bytes, format) {
        Ok(m) => m,
        Err(e) => {
            eprintln!("tb176fl-sim: parse failed: {e}");
            return ExitCode::from(2);
        }
    };

    let dims = Dimensions::new(options.width, options.height);
    // The book is laid out in the reader screen's **page panel** — the same
    // rectangle the device lays it out in. It used to be laid out over the
    // whole panel, which is 16 px wider and 64 px taller than the page
    // panel: the lines broke differently, a page held fewer lines, and
    // "page 3" of the preview was not "page 3" of the book. The rectangle
    // comes from the interface's own model, so the preview and the device
    // cannot drift apart (E-348).
    let page_rect = texet_ui_model::layout(texet_ui_model::Screen::Reader, dims)
        .panels
        .iter()
        .find(|p| p.panel == texet_ui_model::Panel::Page)
        .map(|p| p.rect)
        .unwrap_or(Rect::new(0, 0, dims.width, dims.height));
    let page_dims = Dimensions::new(page_rect.width, page_rect.height);
    // The layout comes from the **model's** settings, so the preview shows
    // the book at the size the device shows it at — and the margin is the
    // **device's** own reader margin, so `pages` and `region` are the book's
    // numbers and not a preview's.  `--margin` tightens it when a denser
    // preview is wanted.
    let settings = ReaderSettings {
        size: options.size,
        margin: options.margin,
        leading: ReaderSettings::default().leading,
    };
    let config = settings.to_layout_config(font::GLYPH_HEIGHT);

    // The same path the firmware takes: the renderer turns the document into
    // drawable pages, the executor draws them into the frame. The host and
    // the device must not drift apart.
    let renderer = DocumentRenderer::with_measurer(config, &FontMeasurer);
    // The pages and the contents come from the same pagination, so they
    // cannot disagree about where a chapter starts.
    let (pages, toc) = match renderer.render_with_toc(&model, page_dims) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("tb176fl-sim: render failed: {e}");
            return ExitCode::from(2);
        }
    };

    println!("file        : {}", options.path);
    println!("format      : {format:?}");
    println!("panel size  : {}x{}", dims.width, dims.height);
    println!(
        "page area   : {}x{} at ({},{})",
        page_rect.width, page_rect.height, page_rect.x, page_rect.y
    );
    println!(
        "text size   : {} ({}x)",
        options.size.title(),
        options.size.body_scale()
    );
    println!("margin      : {} px", options.margin);
    println!("pages       : {}", pages.len());
    // What this preview is, and what it is not: the **page**, drawn by the
    // same renderer the device draws it with, and then pushed through the
    // panel model — so the ghost and the refresh plan below are the ones the
    // glass would show. The reader's **screen** (the system header and the
    // panels around the page) is a different picture, and the desktop
    // companion renders that one.
    println!(
        "preview     : the page through the panel model — the reader's screen is the desktop companion's view"
    );

    // The search runs on the *reflowable* document, which is where the text
    // lives. A picture has nothing to search.
    if let (Some(needle), DocumentModel::Reflowable(document)) = (&options.search, &model) {
        let matches = search(document, needle);
        println!("search      : {needle:?} -> {} match(es)", matches.len());
        for m in &matches {
            println!("  block {} at +{} : {:?}", m.block, m.offset, m.text);
        }
    }
    if !toc.is_empty() {
        println!("contents    :");
        for entry in &toc.entries {
            let page = match entry.page {
                Some(page) => format!("page {}", page + 1),
                None => "page ?".to_string(),
            };
            println!(
                "  {:<4} {} — {}",
                format!("L{}", entry.level),
                entry.text,
                page
            );
        }
    }

    if pages.is_empty() {
        return ExitCode::SUCCESS;
    }

    let index = options.page.min(pages.len() - 1);
    let page = &pages[index];
    // The page is drawn into a frame of its own — the layout's coordinates
    // are relative to the page, not to the screen — and then blitted into
    // the panel's rectangle, the way the device places it.
    let mut page_frame = Frame::new(page_dims, PixelFormat::Gray4);
    page_frame.fill(Gray::WHITE);
    draw_page(&mut page_frame, page);
    let mut frame = Frame::new(dims, PixelFormat::Gray4);
    frame.fill(Gray::WHITE);
    frame.blit(&page_frame, page_rect.x as i64, page_rect.y as i64);

    // Run the real compositor + scheduler against the simulated panel so the
    // refresh decision is measured rather than asserted.
    //
    // The scheduler's policy carries the **measured** price of a phase when
    // the panel has been measured, the panel's **declared** rate when it has
    // not, and the project's own placeholder when neither is known. The line
    // below says which of the three the duration it prints is — a number
    // without that is a guess.
    let (measured_phase_ms, provenance) = texet_eink_simulator::measured_phase();
    let (declared_refresh_hz, declared_provenance) = texet_eink_simulator::declared_refresh();
    let policy = texet_eink_core::SchedulerPolicy {
        measured_phase_ms,
        declared_refresh_hz,
        ..texet_eink_core::SchedulerPolicy::default()
    };
    let panel = SimulatedPanel::new(dims);
    let mut compositor = Compositor::with_policy(panel, dims, PixelFormat::Gray4, policy);
    // Plan against the panel's *real* phase counts: the vendor waveform
    // carries them, and they change with the panel temperature.
    {
        let counts = vendor_phase_counts(options.temp);
        compositor.panel_mut().set_conditions(true, options.temp);
        compositor.set_phase_counts(counts);
    }
    compositor.draw(&texet_eink_compositor::Surface {
        rect: Rect::new(0, 0, dims.width, dims.height),
        content: frame.clone(),
    });
    let plan = match compositor.refresh(options.intent) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("tb176fl-sim: refresh failed: {e}");
            return ExitCode::from(2);
        }
    };

    println!("--- page {} of {} ---", index + 1, pages.len());
    println!("refresh mode   : {:?}", plan.mode);
    println!("waveform       : {:?}", plan.waveform);
    println!("region         : {}", plan.region);
    println!("changed pixels : {}", plan.changed_pixels);
    println!("driven pixels  : {}", plan.driven_pixels);
    println!(
        "estimated time : {} ms ({})",
        plan.estimated_ms,
        match measured_phase_ms {
            Some(per_phase) => format!(
                "measured on the board — {} phases x {per_phase} ms per full-panel pass, over the driven area; {provenance}",
                plan.mechanism.phases
            ),
            None => match declared_refresh_hz {
                Some(hz) => format!(
                    "a prediction from the panel's declared {hz} Hz — {} phases over the driven area; {declared_provenance}",
                    plan.mechanism.phases
                ),
                None => format!("a placeholder, not a measurement — {provenance}"),
            },
        }
    );
    println!(
        "phases         : {} (the board's own vendor waveform, at {} °C)",
        plan.mechanism.phases, options.temp
    );
    println!("escalated      : {}", plan.escalated_to_full);
    // How much of the glass the panel's **own table** moved. The plan's
    // "driven pixels" is the region the driver addressed; the board's
    // tables decide which of those pixels are actually moved — where the
    // waveform's drive balances out, the pixel stays where it is
    // (`E-282`).
    let last = compositor.backend().history.last();
    let moved = last.map(|record| record.moved_pixels).unwrap_or(0);
    println!(
        "moved pixels   : {moved} (the board's own table decides — a pixel the \
         waveform leaves alone keeps its tone)"
    );

    // The **ghost**: the fraction of the old tone each refresh mode leaves
    // behind. It is this film's own property, and the model uses one number
    // per mode — the project's own calibration until a photograph of this
    // glass says what it is. So every line says which kind of claim it is.
    println!();
    println!("--- the ghost (the residue each refresh mode leaves) ---");
    let ghosting = GhostingModel::default();
    for mode in [
        RefreshMode::Full,
        RefreshMode::Partial,
        RefreshMode::FastMono,
    ] {
        let (measured, provenance) = measured_residue(mode);
        let residue = ghosting.residue_for_mode(mode);
        let kind = match measured {
            Some(value) => format!("measured ({value:.4}) — {provenance}"),
            None => format!("the project's own calibration, not a measurement — {provenance}"),
        };
        println!("{mode:?} residue : {residue:.4} ({kind})");
        // The **drive** the board's own table gives each pair of that mode:
        // how short and how long the push is. It is the context the residue
        // is read in — the model's one constant per mode stands against a
        // drive whose length differs across the pairs it pushes (`E-307`).
        if let Some((shortest, longest)) = drive_length_range(mode) {
            println!(
                "{mode:?} drive   : {shortest}…{longest} pulses — the board's own \
                 table (E-307), the length of the push, not its amplitude"
            );
        }
    }

    // What the refresh costs **in memory** on the device: the EBC's
    // drive-code buffer (one byte per source word, per phase), the source
    // window and the lane array. The kernel allocates all three **before** it
    // drives the panel and refuses the refresh when they do not fit in the
    // heap — so this is the number that refusal is built on, not an estimate
    // of it. The size does not shrink for a smaller region: the driver
    // always stages the whole page.
    if let Some(cost) = last.map(|record| record.cost) {
        println!(
            "data volume   : {} B of drive codes ({} phases × {} words) + {} B of \
             window and lanes = {} B",
            cost.code_bytes,
            cost.phases,
            cost.source_words,
            cost.source_window_bytes + cost.lane_array_bytes,
            cost.total_bytes
        );
    }

    // How much of the glass still differs from the target: the residual
    // image the model leaves. The **plan** does not see it — the device
    // refreshes the framebuffer's changed region and cannot read the glass
    // back — but the picture does, and this is the number that says so.
    let ghost = compositor
        .backend()
        .visible_content()
        .map(|shown| differing_pixels(shown, &frame))
        .unwrap_or(0);
    println!("ghost pixels   : {ghost} (the glass differs from the target — model)");

    if options.ascii {
        print!("{}", frame_to_ascii(&frame));
    }

    if let Some(path) = &options.pgm {
        let pgm = compositor.backend().to_pgm();
        match std::fs::write(path, &pgm) {
            Ok(()) => println!(
                "pgm written    : {path} ({} bytes) — panel space, portrait; the device's own \
                 framebuffer is landscape (fb0 is U:800x600p-0)",
                pgm.len()
            ),
            Err(e) => {
                eprintln!("tb176fl-sim: cannot write {path}: {e}");
                return ExitCode::from(2);
            }
        }
    }

    ExitCode::SUCCESS
}
