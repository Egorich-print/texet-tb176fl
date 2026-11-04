//! Tauri v2 backend for the teXet TB-176FL desktop companion.
//!
//! Every command here is a thin adapter over the *same* domain crates the
//! firmware uses: `texet-document-formats`, `texet-text-layout`,
//! `texet-eink-core`, `texet-eink-compositor`, `texet-eink-simulator` and
//! `texet-diagnostics`. No rendering or scheduling logic is duplicated in
//! this crate — if the CLI and the companion ever disagree, one of them is
//! wrong and the fix belongs in the shared crate.
//!
//! The companion is a development console. It is never a dependency of the
//! firmware (ADR 0006).

use std::path::{Path, PathBuf};

use serde::Serialize;
use tauri::command;

use texet_common::Dimensions;
use texet_diagnostics::Milestone;
use texet_document_core::{Block, Document};
use texet_document_formats::{Format, parse};
use texet_eink_compositor::Compositor;
use texet_eink_core::{PixelFormat, RefreshIntent};
use texet_eink_raster::{frame_to_pgm, rasterize_page};
use texet_eink_simulator::SimulatedPanel;
use texet_text_layout::{LayoutConfig, Paginator, TextMeasurer};

// --- DTOs -------------------------------------------------------------------

#[derive(Serialize)]
pub struct Fact {
    pub key: String,
    pub value: String,
    pub confidence: String,
}

#[derive(Serialize)]
pub struct PanelPlacement {
    pub panel: String,
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
    /// "Partial" or "Whole" — whether the panel may be refreshed on its own.
    pub zone: String,
    /// Whether the user can touch it.
    pub touchable: bool,
}

#[derive(Serialize)]
pub struct ScreenLayout {
    pub screen: String,
    pub width: u32,
    pub height: u32,
    pub panels: Vec<PanelPlacement>,
}

#[derive(Serialize)]
pub struct DocumentSummary {
    pub title: String,
    pub author: Option<String>,
    pub language: Option<String>,
    pub block_count: usize,
    pub char_count: usize,
    pub blocks: Vec<BlockSummary>,
}

#[derive(Serialize)]
pub struct BlockSummary {
    pub kind: String,
    pub text: String,
}

#[derive(Serialize)]
pub struct PageSummary {
    pub index: u32,
    pub line_count: usize,
    pub lines: Vec<LineSummary>,
}

#[derive(Serialize)]
pub struct LineSummary {
    pub y: u32,
    pub height: u32,
    pub size_pt: u16,
    pub text: String,
}

#[derive(Serialize)]
pub struct RefreshReport {
    pub mode: String,
    pub waveform: String,
    pub region: String,
    pub changed_pixels: u64,
    pub driven_pixels: u64,
    pub estimated_ms: u32,
    pub escalated_to_full: bool,
    pub stats_refreshes: u32,
    pub stats_full_refreshes: u32,
    pub stats_partial_refreshes: u32,
}

#[derive(Serialize)]
pub struct MilestoneInfo {
    pub index: u16,
    pub name: String,
}

// --- Helpers ----------------------------------------------------------------

/// Repository root, derived from the crate location at compile time.
fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(|p| p.parent())
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| PathBuf::from("."))
}

fn format_from_str(s: &str) -> Format {
    match s {
        "md" | "markdown" => Format::Markdown,
        "json" => Format::Json,
        "epub" => Format::Epub,
        _ => Format::PlainText,
    }
}

fn intent_from_str(s: &str) -> RefreshIntent {
    match s {
        "interactive" => RefreshIntent::Interactive,
        "quality" => RefreshIntent::Quality,
        "full" => RefreshIntent::Full,
        _ => RefreshIntent::Fast,
    }
}

/// Resolves a document path: absolute paths are used as-is, relative paths
/// are resolved against `tests/fixtures/` inside the repository.
fn resolve_document(path: &str) -> PathBuf {
    let p = Path::new(path);
    if p.is_absolute() {
        return p.to_path_buf();
    }
    let direct = repo_root().join(p);
    if direct.exists() {
        return direct;
    }
    repo_root().join("tests/fixtures").join(p)
}

fn load_document_file(path: &str, format: &str) -> Result<Document, String> {
    let resolved = resolve_document(path);
    let bytes =
        std::fs::read(&resolved).map_err(|e| format!("cannot read {}: {e}", resolved.display()))?;
    let fmt = format_from_str(format);
    parse(&bytes, fmt).map_err(|e| format!("parse failed: {e}"))
}

/// The preview font metrics: a fixed advance, derived from the bitmap font.
struct PreviewMeasurer {
    scale: u32,
}

impl TextMeasurer for PreviewMeasurer {
    fn measure(&self, text: &str, _size_pt: u16) -> u32 {
        text.chars().count() as u32 * texet_eink_raster::font::ADVANCE * self.scale
    }
}

fn layout_config(scale: u32) -> LayoutConfig {
    let gh = texet_eink_raster::font::GLYPH_HEIGHT;
    LayoutConfig {
        body_size_pt: scale as u16,
        heading_size_pt: (scale * 2) as u16,
        line_height: gh * scale + 4,
        heading_line_height: gh * scale * 2 + 6,
        margin_left: 8,
        margin_right: 8,
        margin_top: 8,
        margin_bottom: 12,
        paragraph_spacing: 4,
    }
}

fn block_kind(b: &Block) -> &'static str {
    match b {
        Block::Heading { .. } => "heading",
        Block::Paragraph { .. } => "paragraph",
        Block::List { .. } => "list",
        Block::Quote { .. } => "quote",
        Block::Code { .. } => "code",
        Block::Table { .. } => "table",
        Block::Image { .. } => "image",
        Block::HorizontalRule => "rule",
    }
}

fn block_text(b: &Block) -> String {
    match b {
        Block::Heading { spans, .. } | Block::Paragraph { spans } | Block::Quote { spans } => {
            spans.iter().map(|s| s.text.as_str()).collect()
        }
        Block::List { items, .. } => items
            .iter()
            .map(|i| {
                i.iter()
                    .map(|s| s.text.as_str())
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect::<Vec<_>>()
            .join("\n"),
        Block::Code { text, .. } => text.clone(),
        Block::Table { rows, .. } => rows
            .iter()
            .map(|r| {
                r.iter()
                    .map(|c| {
                        c.spans
                            .iter()
                            .map(|s| s.text.as_str())
                            .collect::<Vec<_>>()
                            .join("")
                    })
                    .collect::<Vec<_>>()
                    .join(" | ")
            })
            .collect::<Vec<_>>()
            .join("\n"),
        Block::Image { alt, .. } => alt.clone(),
        Block::HorizontalRule => "---".into(),
    }
}

// --- Commands ---------------------------------------------------------------

#[command]
fn list_fixtures() -> Vec<String> {
    let dir = repo_root().join("tests/fixtures");
    let mut out = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with('.') {
                continue;
            }
            out.push(name);
        }
    }
    out.sort();
    out
}

#[command]
fn load_document(path: String, format: String) -> Result<DocumentSummary, String> {
    let doc = load_document_file(&path, &format)?;
    Ok(DocumentSummary {
        title: doc.title.clone(),
        author: doc.author.clone(),
        language: doc.language.clone(),
        block_count: doc.block_count(),
        char_count: doc.char_count(),
        blocks: doc
            .blocks
            .iter()
            .map(|b| BlockSummary {
                kind: block_kind(b).into(),
                text: block_text(b),
            })
            .collect(),
    })
}

#[command]
fn paginate(
    path: String,
    format: String,
    width: u32,
    height: u32,
    scale: u32,
) -> Result<Vec<PageSummary>, String> {
    let doc = load_document_file(&path, &format)?;
    let dims = Dimensions::new(width, height);
    let paginator = Paginator::new(layout_config(scale));
    let pages = paginator.paginate(
        &texet_document_core::DocumentModel::Reflowable(doc),
        dims,
        &PreviewMeasurer { scale },
    );
    Ok(pages
        .iter()
        .map(|p| PageSummary {
            index: p.index,
            line_count: p.lines.len(),
            lines: p
                .lines
                .iter()
                .map(|l| LineSummary {
                    y: l.y,
                    height: l.height,
                    size_pt: l.size_pt,
                    text: l.spans.iter().map(|s| s.text.as_str()).collect(),
                })
                .collect(),
        })
        .collect())
}

/// Renders one page and returns it as a base64-encoded binary PGM.
#[command]
fn render_page_pgm(
    path: String,
    format: String,
    page: u32,
    width: u32,
    height: u32,
    scale: u32,
) -> Result<String, String> {
    let doc = load_document_file(&path, &format)?;
    let dims = Dimensions::new(width, height);
    let paginator = Paginator::new(layout_config(scale));
    let pages = paginator.paginate(
        &texet_document_core::DocumentModel::Reflowable(doc),
        dims,
        &PreviewMeasurer { scale },
    );
    let p = pages
        .get(page as usize)
        .ok_or_else(|| format!("page {page} out of range ({} pages)", pages.len()))?;
    let raster = rasterize_page(p, dims, scale);
    Ok(base64_encode(&frame_to_pgm(&raster.frame)))
}

/// Runs the real compositor and scheduler against a simulated panel and
/// reports what the scheduler decided.
#[command]
fn simulate_refresh(
    path: String,
    format: String,
    page: u32,
    width: u32,
    height: u32,
    scale: u32,
    intent: String,
) -> Result<RefreshReport, String> {
    let doc = load_document_file(&path, &format)?;
    let dims = Dimensions::new(width, height);
    let paginator = Paginator::new(layout_config(scale));
    let pages = paginator.paginate(
        &texet_document_core::DocumentModel::Reflowable(doc),
        dims,
        &PreviewMeasurer { scale },
    );
    let p = pages
        .get(page as usize)
        .ok_or_else(|| format!("page {page} out of range ({} pages)", pages.len()))?;
    let raster = rasterize_page(p, dims, scale);

    let panel = SimulatedPanel::new(dims);
    let mut compositor = Compositor::new(panel, dims, PixelFormat::Gray4);
    compositor.draw(&texet_eink_compositor::Surface {
        rect: texet_common::Rect::new(0, 0, dims.width, dims.height),
        content: raster.frame.clone(),
    });
    let plan = compositor
        .refresh(intent_from_str(&intent))
        .map_err(|e| e.to_string())?;
    let stats = compositor.stats();

    Ok(RefreshReport {
        mode: format!("{:?}", plan.mode),
        waveform: format!("{:?}", plan.waveform),
        region: plan.region.to_string(),
        changed_pixels: plan.changed_pixels,
        driven_pixels: plan.driven_pixels,
        estimated_ms: plan.estimated_ms,
        escalated_to_full: plan.escalated_to_full,
        stats_refreshes: stats.refreshes,
        stats_full_refreshes: stats.full_refreshes,
        stats_partial_refreshes: stats.partial_refreshes,
    })
}

/// The on-device interface's layout: the twelve screens and their panels.
///
/// The model is the crate the firmware would use, so the companion shows the
/// device's own interface rather than a drawing of it.
#[command]
fn read_ui_layout() -> Vec<ScreenLayout> {
    texet_ui_model::Screen::ALL
        .iter()
        .map(|screen| {
            let layout = texet_ui_model::panel_layout(*screen);
            ScreenLayout {
                screen: layout.screen.title().to_string(),
                width: layout.dims.width,
                height: layout.dims.height,
                panels: layout
                    .panels
                    .iter()
                    .map(|p| PanelPlacement {
                        panel: format!("{:?}", p.panel),
                        x: p.rect.x,
                        y: p.rect.y,
                        w: p.rect.width,
                        h: p.rect.height,
                        zone: format!("{:?}", p.zone),
                        touchable: p.touchable,
                    })
                    .collect(),
            }
        })
        .collect()
}

/// Reads the hardware facts out of the research documents, with the
/// confidence labels the research already assigned.
#[command]
fn read_hardware_facts() -> Vec<Fact> {
    let mut out = Vec::new();

    let param = repo_root().join("research/factory-firmware/extracted/parameter.txt");
    if let Ok(text) = std::fs::read_to_string(&param) {
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some((k, v)) = line.split_once('=') {
                out.push(Fact {
                    key: format!("firmware.{k}"),
                    value: v.to_string(),
                    confidence: "VERIFIED (factory image)".into(),
                });
            }
        }
    }

    // The partition table, straight out of the recovered mtdparts.
    let pm = repo_root().join("research/factory-firmware/extracted/PARTITION-MAP.md");
    if let Ok(text) = std::fs::read_to_string(&pm) {
        for line in text.lines() {
            let line = line.trim();
            if !(line.starts_with('|') && line.contains("(misc)")) {
                continue;
            }
            let cells: Vec<&str> = line.split('|').map(|c| c.trim()).collect();
            if let Some(size) = cells.get(2) {
                out.push(Fact {
                    key: "flash.partition.misc".into(),
                    value: size.to_string(),
                    confidence: "VERIFIED (mtdparts in factory image)".into(),
                });
            }
        }
    }

    // Facts the research established, with the confidence it assigned.
    for (k, v, c) in [
        (
            "soc",
            "Rockchip RK2918 (rk29sdk / machine 2929)",
            "CORROBORATED",
        ),
        ("cpu", "Single ARM Cortex-A8, ARMv7-A", "CORROBORATED"),
        ("ram", "128 MB @ 0x60000000", "CORROBORATED"),
        ("storage", "NAND flash, 10 mtdparts partitions", "VERIFIED"),
        ("console", "ttyS1, 115200 8N1", "VERIFIED"),
        ("wifi", "RTL8188EU (USB)", "CORROBORATED"),
        ("touch", "CYTTSP", "CORROBORATED"),
        ("pmic", "TPS65185", "CORROBORATED"),
        (
            "eink.iface",
            "/dev/graphics/fb0 + requestEpdMode ioctl",
            "VERIFIED",
        ),
        ("eink.controller", "not recovered", "UNKNOWN"),
        ("mmio.bases", "not recovered from the image", "UNKNOWN"),
        ("panel.waveform", "format not recovered", "UNKNOWN"),
    ] {
        out.push(Fact {
            key: k.into(),
            value: v.into(),
            confidence: c.into(),
        });
    }

    out
}

/// The boot milestone sequence, straight from the diagnostics crate.
#[command]
fn read_boot_milestones() -> Vec<MilestoneInfo> {
    Milestone::ALL
        .iter()
        .map(|m| MilestoneInfo {
            index: m.index(),
            name: m.name().to_string(),
        })
        .collect()
}

// --- base64 -----------------------------------------------------------------

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Minimal standard-alphabet base64 encoder.
fn base64_encode(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(B64[(n >> 18) as usize & 63] as char);
        out.push(B64[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            B64[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            B64[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            list_fixtures,
            load_document,
            paginate,
            render_page_pgm,
            simulate_refresh,
            read_hardware_facts,
            read_boot_milestones,
            read_ui_layout,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
