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
//!   tb176fl-sim <file> [--format txt|md|json] [--page N] [--pgm out.pgm]
//!               [--ascii] [--scale N] [--width W] [--height H]
//!               [--intent fast|interactive|quality|full]
//!
//! Exit codes: 0 = ok, 1 = usage error, 2 = input error.

use std::process::ExitCode;

use texet_common::{Dimensions, Gray, Rect};
use texet_document_core::DocumentModel;
use texet_document_formats::{Format, parse};
use texet_eink_compositor::Compositor;
use texet_eink_core::{Frame, PixelFormat, RefreshIntent};
use texet_eink_raster::font;
use texet_eink_raster::{draw_page, frame_to_ascii};
use texet_eink_simulator::{SimulatedPanel, vendor_phase_counts};
use texet_text_layout::{DocumentRenderer, LayoutConfig, TextMeasurer};

/// A measurer that uses the real bitmap font metrics.
struct FontMeasurer;

impl TextMeasurer for FontMeasurer {
    fn measure(&self, text: &str, size_pt: u16) -> u32 {
        // `size_pt` is interpreted as a pixel scale factor for the preview.
        let scale = (size_pt as u32).max(1);
        font::text_width(text, scale)
    }
}

struct Options {
    path: String,
    format: Option<Format>,
    page: usize,
    pgm: Option<String>,
    ascii: bool,
    scale: u32,
    width: u32,
    height: u32,
    intent: RefreshIntent,
    temp: i32,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            path: String::new(),
            format: None,
            page: 0,
            pgm: None,
            ascii: false,
            scale: 2,
            // The panel's real geometry (E-043b): 600x800 - portrait.
            width: 600,
            height: 800,
            intent: RefreshIntent::Fast,
            temp: 20,
        }
    }
}

fn parse_args() -> Result<Options, String> {
    let mut o = Options::default();
    let mut args = std::env::args().skip(1);
    let Some(path) = args.next() else {
        return Err("missing <file>".into());
    };
    o.path = path;
    while let Some(a) = args.next() {
        match a.as_str() {
            "--format" => {
                let v = args.next().ok_or("--format needs a value")?;
                o.format = Some(match v.as_str() {
                    "txt" | "text" => Format::PlainText,
                    "md" | "markdown" => Format::Markdown,
                    "json" => Format::Json,
                    "epub" => Format::Epub,
                    other => return Err(format!("unknown format: {other}")),
                });
            }
            "--page" => {
                let v = args.next().ok_or("--page needs a value")?;
                o.page = v.parse().map_err(|_| "--page needs a number".to_string())?;
            }
            "--pgm" => o.pgm = Some(args.next().ok_or("--pgm needs a path")?),
            "--ascii" => o.ascii = true,
            "--scale" => {
                let v = args.next().ok_or("--scale needs a value")?;
                o.scale = v
                    .parse()
                    .map_err(|_| "--scale needs a number".to_string())?;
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
                println!(
                    "tb176fl-sim <file> [--format txt|md|json|epub] [--page N] \
                     [--pgm out.pgm] [--ascii] [--scale N] [--width W] [--height H] \
                     [--intent fast|interactive|quality|full] [--temp C]"
                );
                std::process::exit(0);
            }
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    Ok(o)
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
    let document = match parse(&bytes, format) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("tb176fl-sim: parse failed: {e}");
            return ExitCode::from(2);
        }
    };

    let dims = Dimensions::new(options.width, options.height);
    let config = LayoutConfig {
        body_size_pt: options.scale as u16,
        heading_size_pt: (options.scale * 2) as u16,
        line_height: (font::GLYPH_HEIGHT * options.scale) + 4,
        heading_line_height: (font::GLYPH_HEIGHT * options.scale * 2) + 6,
        margin_left: 8,
        margin_right: 8,
        margin_top: 8,
        margin_bottom: 12,
        paragraph_spacing: 4,
    };

    // The same path the firmware takes: the renderer turns the document into
    // drawable pages, the executor draws them into the frame. The host and
    // the device must not drift apart.
    let renderer = DocumentRenderer::with_measurer(config, &FontMeasurer);
    // The pages and the contents come from the same pagination, so they
    // cannot disagree about where a chapter starts.
    let (pages, toc) = match renderer.render_with_toc(&DocumentModel::Reflowable(document), dims) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("tb176fl-sim: render failed: {e}");
            return ExitCode::from(2);
        }
    };

    println!("file        : {}", options.path);
    println!("format      : {format:?}");
    println!("page size   : {}x{}", dims.width, dims.height);
    println!("pages       : {}", pages.len());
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
    let mut frame = Frame::new(dims, PixelFormat::Gray4);
    frame.fill(Gray::WHITE);
    draw_page(&mut frame, page);

    // Run the real compositor + scheduler against the simulated panel so the
    // refresh decision is measured rather than asserted.
    let panel = SimulatedPanel::new(dims);
    let mut compositor = Compositor::new(panel, dims, PixelFormat::Gray4);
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
    println!("estimated time : {} ms (model)", plan.estimated_ms);
    println!(
        "phases         : {} (vendor count at {} °C)",
        plan.mechanism.phases, options.temp
    );
    println!("escalated      : {}", plan.escalated_to_full);

    if options.ascii {
        print!("{}", frame_to_ascii(&frame));
    }

    if let Some(path) = &options.pgm {
        let pgm = compositor.backend().to_pgm();
        match std::fs::write(path, &pgm) {
            Ok(()) => println!("pgm written    : {path} ({} bytes)", pgm.len()),
            Err(e) => {
                eprintln!("tb176fl-sim: cannot write {path}: {e}");
                return ExitCode::from(2);
            }
        }
    }

    ExitCode::SUCCESS
}
