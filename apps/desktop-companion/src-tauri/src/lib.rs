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
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use tauri::command;

use texet_common::{Dimensions, Gray, Point, Rect};
use texet_diagnostics::Milestone;
use texet_document_core::reader::search;
use texet_document_core::{Block, DocumentModel};
use texet_document_formats::{Format, parse_model};
use texet_eink_compositor::{Compositor, PanelBackend};
use texet_eink_core::{Frame, PixelFormat, RefreshIntent, RefreshMode};
use texet_eink_raster::frame_to_pgm;
use texet_eink_simulator::{
    GhostingModel, NOMINAL_TEMPERATURE_C, SimulatedPanel, measured_phase, measured_residue,
    vendor_phase_counts,
};
use texet_platform_rk29::mode::{ModeId, ModeKind};
use texet_platform_rk29::waveform::{
    BOARD_CONTAINER_SIZE, BOARD_CONTAINER_VERSION, EBC_WINDOW_BASE, EBC_WINDOW_COPY, MAGIC,
    ModePath, PANEL_CODE, PANEL_MODEL, TEMPERATURE_BANDS, VENDOR_PHASE_COUNTS,
};
use texet_ram_fs::FileSystem;
use texet_reader_app::ReaderApp;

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

/// What an input means, in words.
#[derive(Serialize)]
pub struct NavigationOutcome {
    /// What the device would do: `goto`, `next-page`, `previous-page`,
    /// `activate`, `focus` or `none`.
    pub action: String,
    /// The screen the action leads to, when it leads to one.
    pub target: Option<String>,
    /// The panel under the point, when there is one.
    pub panel: Option<String>,
    /// The screen the navigation ended on.
    pub screen: String,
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

/// What the reader remembers about a document.
#[derive(Debug, Serialize)]
pub struct ReaderStateSummary {
    /// The page the reader left it on.
    pub page: u32,
    /// The bookmarks on it.
    pub bookmarks: Vec<ReaderBookmark>,
    /// The documents opened recently, newest first.
    pub history: Vec<String>,
    /// The reader's typographic settings.
    pub settings: ReaderSettingsSummary,
}

/// One bookmark.
#[derive(Debug, Serialize)]
pub struct ReaderBookmark {
    pub page: u32,
    pub label: String,
}

/// The reader's state file: where the reader remembers things between runs.
///
/// `TEXET_READER_STATE` overrides it, so a development console can be kept
/// apart from the real one.
fn reader_state_path() -> PathBuf {
    if let Ok(path) = std::env::var("TEXET_READER_STATE") {
        return PathBuf::from(path);
    }
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
    PathBuf::from(home).join(".texet").join("reader-state")
}

/// What the reader remembers about a document, read from the store at
/// `store`.
fn reader_state_at(store: &Path, path: &str) -> ReaderStateSummary {
    let mut state = texet_reader_state::host::load_file(store);
    // Opening a document puts it in the history and moves it to the front —
    // but it must keep the page it was left on.
    state.touch(path);
    let _ = texet_reader_state::host::save_file(store, &state);
    summary(&state, path)
}

/// Records the page the reader is on, in the store at `store`.
fn set_reader_position_at(store: &Path, path: &str, page: u32) -> ReaderStateSummary {
    let mut state = texet_reader_state::host::load_file(store);
    state.open(path, page);
    let _ = texet_reader_state::host::save_file(store, &state);
    summary(&state, path)
}

/// The summary of a document's state.
fn summary(state: &texet_reader_state::ReaderState, path: &str) -> ReaderStateSummary {
    ReaderStateSummary {
        page: state.position(path).unwrap_or(0),
        bookmarks: state
            .bookmarks(path)
            .iter()
            .map(|b| ReaderBookmark {
                page: b.page,
                label: b.label.clone(),
            })
            .collect(),
        history: state.history().to_vec(),
        settings: settings_summary(&state.settings),
    }
}

/// One entry of a document's table of contents.
#[derive(Debug, Serialize)]
pub struct TocEntrySummary {
    pub level: u8,
    pub text: String,
    /// The page the heading starts on.
    pub page: Option<u32>,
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
    /// The pixels the panel's **own table** actually moved.
    ///
    /// The plan's `driven_pixels` is the region the driver addressed; where
    /// the waveform's drive balances out, the pixel stays where it is and
    /// keeps its tone (`E-282`).
    pub moved_pixels: u64,
    /// How much of the glass still differs from the page.
    ///
    /// This is the residual image the model leaves: the device cannot read
    /// the glass back, so the scheduler never sees it — but the picture
    /// does, and this is the number that says how much of it there is.
    pub ghost_pixels: u64,
    /// How many refreshes the session has driven in all — the panel's own
    /// history, and what the scheduler escalates on.
    pub session_refreshes: u32,
    pub estimated_ms: u32,
    /// Whether the duration is a **measurement** or the model's placeholder.
    ///
    /// The number alone does not say: the placeholder is what the policy
    /// guesses — a full refresh's worth, shaped by the panel's own phase
    /// counts — and what a measured panel might also cost. The flag is what
    /// the console shows next to it (`E-295`, `E-303`).
    pub timing_measured: bool,
    /// The **residue** each refresh mode leaves behind — the fraction of the
    /// old tone that survives the drive — and whether it is a **measurement**
    /// or the project's own calibration.
    ///
    /// The ghost above is only as good as the number that produced it, and the
    /// number alone does not say: 0.10 is the project's own calibration and
    /// could also be a measurement. The flag is what the console shows next
    /// to it (`E-298`).
    pub residue: Vec<ResidueFact>,
    /// The refresh's cost **in memory** on the device: the drive codes the
    /// EBC reads, and the three buffers together.
    pub phases: u8,
    pub code_bytes: u32,
    pub total_bytes: u32,
    pub escalated_to_full: bool,
    pub stats_refreshes: u32,
    pub stats_full_refreshes: u32,
    pub stats_partial_refreshes: u32,
}

/// One refresh mode's residue, as the console shows it.
#[derive(Debug, Clone, Serialize)]
pub struct ResidueFact {
    /// The mode — `Full`, `Partial`, `FastMono`.
    pub mode: String,
    /// The residue the model uses: the fraction of the old tone that
    /// survives the drive.
    pub residue: f32,
    /// Whether it is a **measurement** or the project's own calibration.
    pub measured: bool,
    /// Where it came from — the artefact and its date, or why there is none.
    pub provenance: String,
}

/// One step of a refresh queue.
#[derive(Debug, Clone, Serialize)]
pub struct QueueStep {
    /// The refresh intent the step runs with.
    pub intent: String,
    /// What the step is for, in the console's own words.
    pub label: String,
}

/// The frames the console exported.
#[derive(Serialize)]
pub struct ExportedFrames {
    /// The glass — what the panel shows, the ghost included.
    pub glass: String,
    /// The target — what the page asked for.
    pub target: String,
    /// The directory they were written to.
    pub directory: String,
}

/// One hardware test, as the suite's manifest states it.
#[derive(Serialize)]
pub struct HardwareTest {
    pub id: String,
    pub category: String,
    pub title: String,
    /// `PASS`, `PARTIAL` or `NOT RUN — HARDWARE REQUIRED`.
    pub status: String,
    /// What the test probes.
    pub probes: String,
    /// How it is run — the procedure, in words.
    pub how: String,
    /// The open questions it would settle.
    pub settles: Vec<String>,
    /// The result, when the test has one.
    pub result: Option<String>,
}

/// The manifest, as it is on disk.
#[derive(Deserialize)]
struct TestManifest {
    tests: Vec<ManifestTest>,
}

/// One test in the manifest.
#[derive(Deserialize)]
struct ManifestTest {
    id: String,
    category: String,
    title: String,
    status: String,
    probes: String,
    how: String,
    #[serde(default)]
    settles: Vec<String>,
    #[serde(default)]
    result: Option<String>,
}

#[derive(Serialize)]
pub struct MilestoneInfo {
    pub index: u16,
    pub name: String,
}

// --- Helpers ----------------------------------------------------------------

/// Repository root, derived from the crate location at compile time.
///
/// The crate lives in `apps/desktop-companion/src-tauri`, so the root is
/// **three** levels up. Two levels lands in `apps/`, where there are no
/// fixtures and no research documents — which is exactly what the native
/// shell found before this was fixed: an empty document list and a blank
/// preview.
fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(|p| p.parent())
        .and_then(|p| p.parent())
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| PathBuf::from("."))
}

/// The format a name names.
///
/// The parsers own this list (`Format::from_name`); the console used to keep
/// its own, shorter copy — so it parsed a `.csv` as plain text and a `.fb2`
/// as plain text, while the parsers for both sat finished and unreachable.
fn format_from_str(s: &str) -> Format {
    match Format::from_name(s) {
        Format::Unknown => Format::PlainText,
        other => other,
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

fn load_document_file(path: &str, format: &str) -> Result<DocumentModel, String> {
    let resolved = resolve_document(path);
    let bytes =
        std::fs::read(&resolved).map_err(|e| format!("cannot read {}: {e}", resolved.display()))?;
    let fmt = format_from_str(format);
    parse_model(&bytes, fmt).map_err(|e| format!("parse failed: {e}"))
}

/// The blocks of a document, or none for a fixed-layout picture.
fn reflowable_blocks(model: &DocumentModel) -> &[Block] {
    match model {
        DocumentModel::Reflowable(doc) => &doc.blocks,
        DocumentModel::Fixed(_) => &[],
    }
}

/// The reader application over a document — the **same** application the
/// firmware uses.
///
/// The console used to paginate and raster the document itself, for the
/// whole panel. The device lays the book out for the **page panel** — the
/// rectangle the interface's model gives the page — and draws it there, so
/// the text column is narrower and the line breaks are different. The
/// console's preview was therefore not what the device shows.
///
/// Now the console asks the reader application, so the preview *is* the
/// device's screen: the same pagination, the same geometry, the same
/// rasteriser. The document's own contents are still available separately
/// (the blocks and the search), because those are about the document
/// rather than about the screen.
fn reader_app(path: &str, format: &str, dims: Dimensions) -> Result<ReaderApp, String> {
    let resolved = resolve_document(path);
    let bytes =
        std::fs::read(&resolved).map_err(|e| format!("cannot read {}: {e}", resolved.display()))?;
    let fmt = format_from_str(format);
    // The book's *name* carries the format's extension, because the
    // reader derives the format from the name — the same question a book
    // from the NAND would go through.
    let name = format!("book.{}", fmt.extension());
    let mut app = ReaderApp::new(FileSystem::new(256 * 1024, 8), dims);
    app.add_book(&name, &bytes)
        .map_err(|e| format!("the store refused the document: {}", e.as_str()))?;
    app.open(&name)
        .map_err(|e| format!("cannot open the document: {}", e.as_str()))?;
    // The stored settings are the reader's own, so the console shows the
    // book at the size the reader chose.
    app.set_settings(reader_settings());
    Ok(app)
}

/// The reader's typographic settings, as they are stored.
fn reader_settings() -> texet_text_layout::settings::ReaderSettings {
    texet_reader_state::host::load_file(&reader_state_path()).settings
}

/// Records the reader's typographic settings.
///
/// The size is the name of one of the four steps — SMALL, NORMAL, LARGE,
/// HUGE — because the text is a bitmap face and its size is a whole
/// number of times the face, not a smooth scale.
#[command]
fn set_reader_settings(size: String, margin: u32, leading: u32) -> ReaderStateSummary {
    let mut state = texet_reader_state::host::load_file(&reader_state_path());
    if let Some(size) = texet_text_layout::settings::TextSize::from_name(&size) {
        state.settings = texet_text_layout::settings::ReaderSettings {
            size,
            margin: margin.min(512),
            leading: leading.min(512),
        };
        let _ = texet_reader_state::host::save_file(&reader_state_path(), &state);
    }
    summary(&state, "")
}

/// The reader's settings, as the console shows them.
#[derive(Debug, Serialize)]
pub struct ReaderSettingsSummary {
    pub size: String,
    pub body_scale: u16,
    pub heading_scale: u16,
    pub margin: u32,
    pub leading: u32,
}

fn settings_summary(
    settings: &texet_text_layout::settings::ReaderSettings,
) -> ReaderSettingsSummary {
    ReaderSettingsSummary {
        size: settings.size.title().to_string(),
        body_scale: settings.body_scale(),
        heading_scale: settings.heading_scale(),
        margin: settings.margin,
        leading: settings.leading,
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

/// One fixture, with the format the **parsers** know it by.
#[derive(Debug, Serialize)]
pub struct FixtureSummary {
    pub name: String,
    /// The format name the frontend sends back.
    ///
    /// It comes from the parsers' own map (`Format::from_extension`), not
    /// from a second list in the frontend: the console used to re-derive it
    /// in TypeScript, and the two lists drifted — the dropdown offered a
    /// `.csv` and a `.png` that were then parsed as plain text.
    pub format: String,
}

/// The documents the repository holds, and the format each one is parsed as.
///
/// The **same** list the native shell serves and the browser's mock is
/// generated from: the browser has no backend, so it falls back to a dump of
/// this function — and the gate checks the dump against the directory, so the
/// two cannot drift (`E-336`).
pub fn fixtures() -> Vec<FixtureSummary> {
    let dir = repo_root().join("tests/fixtures");
    let mut out = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with('.') {
                continue;
            }
            let ext = name.rsplit('.').next().unwrap_or("");
            let format = match Format::from_extension(ext) {
                Format::Unknown => Format::PlainText,
                known => known,
            }
            .extension();
            out.push(FixtureSummary {
                name,
                format: format.to_string(),
            });
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// The command the frontend calls — the same list, from the same place.
#[command]
fn list_fixtures() -> Vec<FixtureSummary> {
    fixtures()
}

#[command]
fn load_document(path: String, format: String) -> Result<DocumentSummary, String> {
    let model = load_document_file(&path, &format)?;
    let blocks = reflowable_blocks(&model);
    let (title, author, language) = match &model {
        DocumentModel::Reflowable(doc) => {
            (doc.title.clone(), doc.author.clone(), doc.language.clone())
        }
        DocumentModel::Fixed(doc) => (doc.title.clone(), None, None),
    };
    Ok(DocumentSummary {
        title,
        author,
        language,
        block_count: blocks.len(),
        char_count: blocks.iter().map(|b| block_text(b).chars().count()).sum(),
        blocks: blocks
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
) -> Result<Vec<PageSummary>, String> {
    let dims = Dimensions::new(width, height);
    let app = reader_app(&path, &format, dims)?;
    Ok(app
        .pages()
        .iter()
        .map(|page| PageSummary {
            index: page.index,
            line_count: page.ops.len(),
            lines: page
                .ops
                .iter()
                .filter_map(|op| match op {
                    texet_document_core::DrawOp::Text {
                        rect,
                        spans,
                        size_pt,
                    } => Some(LineSummary {
                        y: rect.y,
                        height: rect.height,
                        size_pt: *size_pt,
                        text: spans.iter().map(|s| s.text.as_str()).collect(),
                    }),
                    _ => None,
                })
                .collect(),
        })
        .collect())
}

/// One match of a search.
#[derive(Debug, Serialize)]
pub struct SearchMatchSummary {
    /// The index of the block the match is in.
    pub block: usize,
    /// The **byte** offset of the match inside that block's text.
    pub offset: usize,
    /// The matched text.
    pub text: String,
}

/// Searches the document for `needle`.
///
/// The search is **character-exact and Cyrillic-aware**: it compares
/// characters, not bytes, so "память" is found in a Russian book and "Ё" is
/// found where the book writes "ё" only if the book writes "Ё".
///
/// A picture has no text, so it has no matches.
#[command]
fn search_document(
    path: String,
    format: String,
    needle: String,
) -> Result<Vec<SearchMatchSummary>, String> {
    let model = load_document_file(&path, &format)?;
    let DocumentModel::Reflowable(doc) = &model else {
        return Ok(Vec::new());
    };
    Ok(search(doc, &needle)
        .into_iter()
        .map(|m| SearchMatchSummary {
            block: m.block,
            offset: m.offset,
            text: m.text,
        })
        .collect())
}

/// What the reader remembers about a document: the page it was left on,
/// its bookmarks, and what was read recently.
///
/// The store is the reader's own — the same crate the firmware uses — and
/// it lives in the user's home directory so that it survives between runs.
#[command]
fn reader_state(path: String) -> ReaderStateSummary {
    reader_state_at(&reader_state_path(), &path)
}

/// Records the page the reader is on.
#[command]
fn set_reader_position(path: String, page: u32) -> ReaderStateSummary {
    set_reader_position_at(&reader_state_path(), &path, page)
}

/// The document's table of contents, with the page each chapter starts on.
///
/// The pages and the contents come from the same pagination, so they
/// cannot disagree about where a chapter begins.
#[command]
fn contents(
    path: String,
    format: String,
    width: u32,
    height: u32,
) -> Result<Vec<TocEntrySummary>, String> {
    let dims = Dimensions::new(width, height);
    let app = reader_app(&path, &format, dims)?;
    // The contents come from the reader's own pagination, so a chapter's
    // page number is the page it is really on — in the *device's* geometry.
    Ok(app
        .contents()
        .iter()
        .map(|entry| TocEntrySummary {
            level: entry.level,
            text: entry.text.clone(),
            page: entry.page,
        })
        .collect())
}

/// Renders one page and returns it as a base64-encoded binary PGM.
///
/// The image is the **device's screen**: the status bar, the panels and the
/// book's page, exactly as the kernel draws it — because the frame comes
/// from the reader application, which is what the kernel uses.
#[command]
fn render_page_pgm(
    path: String,
    format: String,
    page: u32,
    width: u32,
    height: u32,
) -> Result<String, String> {
    let dims = Dimensions::new(width, height);
    let mut app = reader_app(&path, &format, dims)?;
    if page as usize >= app.page_count() {
        return Err(format!(
            "page {page} out of range ({} pages)",
            app.page_count()
        ));
    }
    app.go_to_page(page as usize);
    let frame = app.render_to_frame();
    Ok(base64_encode(&frame_to_pgm(&frame)))
}

/// The companion's **session glass**: the panel that remembers.
///
/// The simulated panel is the glass: it keeps the tone a refresh left — the
/// ghost included — and the next refresh is planned against what the driver
/// last wrote. So the companion keeps **one** panel for the whole session
/// instead of building a fresh one per call: a preview that started from a
/// blank glass every time would never show a ghost at all, which is the one
/// thing the ghosting simulation exists to show.
///
/// The compositor is kept, not just the panel, because the compositor also
/// keeps the **panel state** — what the driver believes it last wrote. The
/// scheduler diffs that belief against the new frame, which is why a second
/// refresh plans a *partial* update while the glass still carries the first
/// one's ghost.
#[derive(Default)]
pub struct SessionPanel {
    /// The compositor — and with it the glass.
    compositor: Option<Compositor<SimulatedPanel>>,
    /// The geometry the compositor was built for.
    dims: Option<Dimensions>,
}

impl SessionPanel {
    /// The compositor for this geometry.
    ///
    /// A **new** one when the geometry changed: a different panel is a
    /// different glass, and the old one does not carry over.
    fn compositor(&mut self, dims: Dimensions) -> &mut Compositor<SimulatedPanel> {
        if self.dims != Some(dims) || self.compositor.is_none() {
            let panel = SimulatedPanel::new(dims);
            // The policy carries the **measured** price of a phase when the
            // panel has been measured, the panel's **declared** rate when it
            // has not, and the project's own placeholder when neither is
            // known. The companion and the CLI must not drift apart: both
            // show the same duration, and both say which kind it is.
            let (measured_phase_ms, _) = measured_phase();
            let (declared_refresh_hz, _) = texet_eink_simulator::declared_refresh();
            let policy = texet_eink_core::SchedulerPolicy {
                measured_phase_ms,
                declared_refresh_hz,
                ..texet_eink_core::SchedulerPolicy::default()
            };
            let mut compositor = Compositor::with_policy(panel, dims, PixelFormat::Gray4, policy);
            // The panel's own conditions and phase counts: the vendor
            // waveform carries the counts, and they decide how long the
            // update takes and how much memory it costs.
            compositor
                .panel_mut()
                .set_conditions(true, NOMINAL_TEMPERATURE_C);
            compositor.set_phase_counts(vendor_phase_counts(NOMINAL_TEMPERATURE_C));
            self.compositor = Some(compositor);
            self.dims = Some(dims);
        }
        self.compositor
            .as_mut()
            .expect("the compositor was just built")
    }

    /// Wipes the glass: a new panel, as blank as the device's after a power
    /// cycle.
    fn reset(&mut self) {
        self.compositor = None;
        self.dims = None;
    }
}

/// The companion's **refresh queue**: refreshes to run, in order.
///
/// The device's controller serialises the refreshes the application asks
/// for — they cannot overlap, and each one costs the panel a frame's worth
/// of time. The queue is that serialisation, made visible: the steps run
/// one after another against the same glass, so the console shows what a
/// **sequence** of updates does to the panel — which is the one thing a
/// single preview cannot show.
#[derive(Debug, Default)]
pub struct RefreshQueue {
    steps: Vec<QueueStep>,
}

/// How many pixels of `shown` differ from `target`.
///
/// The residual image the model leaves: the glass is not quite what the page
/// asked for. The **plan** does not see it — the device refreshes the
/// framebuffer's changed region and cannot read the glass back — but the
/// picture does, and this is the number that says how much of it.
fn differing_pixels(shown: &Frame, target: &Frame) -> u64 {
    let dims = target.dims();
    let mut count = 0u64;
    for y in 0..dims.height {
        for x in 0..dims.width {
            let p = Point::new(x, y);
            if shown.get(p) != target.get(p) {
                count += 1;
            }
        }
    }
    count
}

/// Drives one refresh against the session's glass and reports what the
/// scheduler decided.
///
/// The frame the panel is driven with is the **device's screen** — the same
/// one the kernel draws — so the scheduler's decision is the device's
/// decision.
fn refresh_once(
    session: &mut SessionPanel,
    path: &str,
    format: &str,
    page: u32,
    dims: Dimensions,
    intent: &str,
) -> Result<RefreshReport, String> {
    let mut app = reader_app(path, format, dims)?;
    if page as usize >= app.page_count() {
        return Err(format!(
            "page {page} out of range ({} pages)",
            app.page_count()
        ));
    }
    app.go_to_page(page as usize);
    let raster = app.render_to_frame();

    let compositor = session.compositor(dims);
    // The framebuffer is cleared before the page is drawn: the device's
    // screen is redrawn from scratch on every page, and the scheduler
    // diffs the **panel state** against the new frame — so a frame that
    // still held the previous page would plan against the wrong content.
    compositor.frame_mut().fill(Gray::WHITE);
    compositor.draw(&texet_eink_compositor::Surface {
        rect: Rect::new(0, 0, dims.width, dims.height),
        content: raster.clone(),
    });
    let plan = compositor
        .refresh(intent_from_str(intent))
        .map_err(|e| e.to_string())?;
    let stats = compositor.stats();

    // What the panel's own table moved, and what the refresh cost in
    // memory: both come out of the panel's own history.
    let last = compositor.backend().history.last();
    let moved = last.map(|record| record.moved_pixels).unwrap_or(0);
    let cost = last.map(|record| record.cost);
    // How much of the glass still differs from the page.
    let ghost = compositor
        .backend()
        .visible_content()
        .map(|shown| differing_pixels(shown, &raster))
        .unwrap_or(0);
    let session_refreshes = compositor.backend().history.len() as u32;

    // The residue each mode leaves — and whether it is a measurement. The
    // ghost above is only as good as this number, so the console says which
    // kind of claim it is: the project's own calibration until a photograph
    // of this glass says what it is (`E-298`).
    let ghosting = GhostingModel::default();
    let residue = [
        RefreshMode::Full,
        RefreshMode::Partial,
        RefreshMode::FastMono,
    ]
    .iter()
    .map(|mode| {
        let (measured, provenance) = measured_residue(*mode);
        ResidueFact {
            mode: format!("{mode:?}"),
            residue: ghosting.residue_for_mode(*mode),
            measured: measured.is_some(),
            provenance: provenance.to_string(),
        }
    })
    .collect();

    Ok(RefreshReport {
        mode: format!("{:?}", plan.mode),
        waveform: format!("{:?}", plan.waveform),
        region: plan.region.to_string(),
        changed_pixels: plan.changed_pixels,
        driven_pixels: plan.driven_pixels,
        moved_pixels: moved,
        ghost_pixels: ghost,
        session_refreshes,
        estimated_ms: plan.estimated_ms,
        timing_measured: measured_phase().0.is_some(),
        residue,
        phases: cost.map(|c| c.phases).unwrap_or(0),
        code_bytes: cost.map(|c| c.code_bytes).unwrap_or(0),
        total_bytes: cost.map(|c| c.total_bytes).unwrap_or(0),
        escalated_to_full: plan.escalated_to_full,
        stats_refreshes: stats.refreshes,
        stats_full_refreshes: stats.full_refreshes,
        stats_partial_refreshes: stats.partial_refreshes,
    })
}

/// Runs the real compositor and scheduler against the session's glass and
/// reports what the scheduler decided.
#[command]
fn simulate_refresh(
    session: tauri::State<'_, Mutex<SessionPanel>>,
    path: String,
    format: String,
    page: u32,
    width: u32,
    height: u32,
    intent: String,
) -> Result<RefreshReport, String> {
    let dims = Dimensions::new(width, height);
    let mut session = session
        .lock()
        .map_err(|_| "the session panel is poisoned".to_string())?;
    refresh_once(&mut session, &path, &format, page, dims, &intent)
}

/// The session's glass, as a base64-encoded binary PGM.
///
/// This is what the panel **really shows** after the last refresh — the
/// ghost included. The preview's other picture is the *target*: what the
/// page asked for. The difference between the two pictures **is** the ghost.
#[command]
fn panel_pgm(session: tauri::State<'_, Mutex<SessionPanel>>) -> Result<String, String> {
    let session = session
        .lock()
        .map_err(|_| "the session panel is poisoned".to_string())?;
    let compositor = session
        .compositor
        .as_ref()
        .ok_or("no refresh has been driven yet")?;
    let glass = compositor
        .backend()
        .visible_content()
        .ok_or("the panel keeps no history")?;
    Ok(base64_encode(&frame_to_pgm(glass)))
}

/// Wipes the session's glass: the next refresh starts from a blank panel.
#[command]
fn reset_panel(session: tauri::State<'_, Mutex<SessionPanel>>) {
    if let Ok(mut session) = session.lock() {
        session.reset();
    }
}

/// Adds a step to the refresh queue.
#[command]
fn queue_refresh(
    queue: tauri::State<'_, Mutex<RefreshQueue>>,
    intent: String,
    label: String,
) -> Result<Vec<QueueStep>, String> {
    let mut queue = queue
        .lock()
        .map_err(|_| "the refresh queue is poisoned".to_string())?;
    queue.steps.push(QueueStep { intent, label });
    Ok(queue.steps.clone())
}

/// Empties the refresh queue.
#[command]
fn clear_refresh_queue(
    queue: tauri::State<'_, Mutex<RefreshQueue>>,
) -> Result<Vec<QueueStep>, String> {
    let mut queue = queue
        .lock()
        .map_err(|_| "the refresh queue is poisoned".to_string())?;
    queue.steps.clear();
    Ok(Vec::new())
}

/// The refresh queue, as it stands.
#[command]
fn read_refresh_queue(
    queue: tauri::State<'_, Mutex<RefreshQueue>>,
) -> Result<Vec<QueueStep>, String> {
    Ok(queue
        .lock()
        .map_err(|_| "the refresh queue is poisoned".to_string())?
        .steps
        .clone())
}

/// Runs every queued step, in order, against the session's glass.
///
/// The queue is emptied afterwards: the steps are refreshes that **ran**,
/// not intentions that are still held. The reports come back in the order
/// the steps ran, and the glass keeps everything they left behind.
#[command]
fn run_refresh_queue(
    queue: tauri::State<'_, Mutex<RefreshQueue>>,
    session: tauri::State<'_, Mutex<SessionPanel>>,
    path: String,
    format: String,
    page: u32,
    width: u32,
    height: u32,
) -> Result<Vec<RefreshReport>, String> {
    let steps = {
        let mut queue = queue
            .lock()
            .map_err(|_| "the refresh queue is poisoned".to_string())?;
        let steps = queue.steps.clone();
        queue.steps.clear();
        steps
    };
    let dims = Dimensions::new(width, height);
    let mut session = session
        .lock()
        .map_err(|_| "the session panel is poisoned".to_string())?;
    run_steps(&mut session, &steps, &path, &format, page, dims)
}

/// Runs queued steps, in order, against the session's glass.
///
/// Each step is a refresh on its own, and the glass keeps what the previous
/// one left: that is the whole point of running them as a **sequence**.
fn run_steps(
    session: &mut SessionPanel,
    steps: &[QueueStep],
    path: &str,
    format: &str,
    page: u32,
    dims: Dimensions,
) -> Result<Vec<RefreshReport>, String> {
    let mut reports = Vec::with_capacity(steps.len());
    for step in steps {
        reports.push(refresh_once(
            session,
            path,
            format,
            page,
            dims,
            &step.intent,
        )?);
    }
    Ok(reports)
}

/// Where the exported frames go.
///
/// Beside the reader's own state (`~/.texet`), because that is where the
/// console already keeps what it writes.
fn frames_dir() -> PathBuf {
    // `TEXET_FRAMES_DIR` overrides it, so a development console can be kept
    // apart from the real one — and so a test can write into a scratch
    // directory instead of the owner's home.
    if let Ok(path) = std::env::var("TEXET_FRAMES_DIR") {
        return PathBuf::from(path);
    }
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
    PathBuf::from(home).join(".texet").join("frames")
}

/// Writes the session's frames to disk: the glass (ghost included) and the
/// target the page asks for.
///
/// These are the **test frames**: the two pictures the console works with,
/// written out unchanged so they can be compared with the golden frames the
/// compositor is checked against.
#[command]
fn export_frames(
    session: tauri::State<'_, Mutex<SessionPanel>>,
    path: String,
    format: String,
    page: u32,
    width: u32,
    height: u32,
) -> Result<ExportedFrames, String> {
    let dims = Dimensions::new(width, height);
    let session = session
        .lock()
        .map_err(|_| "the session panel is poisoned".to_string())?;
    export_frames_to(&frames_dir(), &session, &path, &format, page, dims)
}

/// Writes the frames into `dir`: the glass (ghost included) and the target
/// the page asks for.
///
/// These are the **test frames**: the two pictures the console works with,
/// written out unchanged so they can be compared with the golden frames the
/// compositor is checked against.
fn export_frames_to(
    dir: &Path,
    session: &SessionPanel,
    path: &str,
    format: &str,
    page: u32,
    dims: Dimensions,
) -> Result<ExportedFrames, String> {
    let mut app = reader_app(path, format, dims)?;
    if page as usize >= app.page_count() {
        return Err(format!(
            "page {page} out of range ({} pages)",
            app.page_count()
        ));
    }
    app.go_to_page(page as usize);
    let target = app.render_to_frame();

    let compositor = session
        .compositor
        .as_ref()
        .ok_or("no refresh has been driven yet")?;
    let glass = compositor
        .backend()
        .visible_content()
        .ok_or("the panel keeps no history")?;

    std::fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    // The frames are numbered, so an export never overwrites an earlier
    // one: the sequence of exports is the sequence of states.
    let index = std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .flatten()
                .filter(|e| e.file_name().to_string_lossy().starts_with("glass-"))
                .count()
        })
        .unwrap_or(0)
        + 1;
    let glass_path = dir.join(format!("glass-{index:04}.pgm"));
    let target_path = dir.join(format!("target-{index:04}.pgm"));
    std::fs::write(&glass_path, frame_to_pgm(glass))
        .map_err(|e| format!("cannot write {}: {e}", glass_path.display()))?;
    std::fs::write(&target_path, frame_to_pgm(&target))
        .map_err(|e| format!("cannot write {}: {e}", target_path.display()))?;

    Ok(ExportedFrames {
        glass: glass_path.display().to_string(),
        target: target_path.display().to_string(),
        directory: dir.display().to_string(),
    })
}

/// One milestone of the canonical sequence, as a console log shows it.
#[derive(Serialize)]
pub struct ConsoleMilestone {
    pub index: u16,
    pub name: String,
    /// Whether the log carries this milestone.
    pub seen: bool,
    /// The detail the log carried, if any.
    pub detail: Option<String>,
}

/// One boot's worth of a console log.
#[derive(Serialize)]
pub struct ConsoleBoot {
    /// The milestones the boot shows, in the order they appear.
    pub milestones: Vec<ConsoleMilestone>,
    /// The highest milestone the boot reached.
    pub reached: u16,
    /// The first milestone the boot did **not** reach — where it stopped.
    pub stopped_at: Option<String>,
    /// The verdict: the boot's own sentinel, if the log carries one.
    pub verdict: Option<String>,
    /// The lines that say what the **panel** did.
    pub panel_lines: Vec<String>,
    /// The boot's text, with the capture's own notes removed.
    pub text: String,
}

/// What a console log says, boot by boot.
#[derive(Serialize)]
pub struct ConsoleAnalysis {
    pub boots: Vec<ConsoleBoot>,
}

/// The lines that say what the panel did.
///
/// The panel's own console lines — the ones the owner reads after a write.
fn panel_lines_of(text: &str) -> Vec<String> {
    text.lines()
        .filter(|line| {
            line.starts_with("panel:")
                || line.starts_with("vcom-probe:")
                || line.contains(texet_diagnostics::console::BOOT_OK)
                || line.contains(texet_diagnostics::console::BOOT_FAIL)
        })
        .map(|line| line.to_string())
        .collect()
}

/// Reads a console log and says what it shows.
///
/// The log is the **evidence** of a boot: which milestones it reached, where
/// it stopped, whether it finished and what the panel did. The reading rules
/// live in the crate that wrote the log (`texet-diagnostics`), so the console
/// and the kernel cannot disagree about the format — and the capture's own
/// notes are stripped, because a note that lands inside a kernel line is
/// what shredded the first captures.
#[command]
fn analyse_console_log(text: String) -> ConsoleAnalysis {
    let clean = texet_diagnostics::console::strip_capture_notes(&text);
    let boots = texet_diagnostics::console::split_boots(&clean);
    let mut out = Vec::with_capacity(boots.len());
    for boot in boots {
        let summary = texet_diagnostics::console::summarise(&boot);
        // The **canonical** sequence, with each milestone marked as the log
        // shows it or not: the list of twelve is the protocol's, so the
        // console does not keep a second copy of it.
        let milestones = texet_diagnostics::Milestone::ALL
            .iter()
            .map(|milestone| {
                let seen = summary
                    .milestones
                    .iter()
                    .find(|record| record.milestone == *milestone);
                ConsoleMilestone {
                    index: milestone.index(),
                    name: milestone.name().to_string(),
                    seen: seen.is_some(),
                    detail: seen.and_then(|record| record.detail.clone()),
                }
            })
            .collect();
        out.push(ConsoleBoot {
            milestones,
            reached: summary.reached,
            stopped_at: summary.stopped_at.map(|m| m.name().to_string()),
            verdict: summary.verdict.map(|v| v.to_string()),
            panel_lines: panel_lines_of(&boot),
            text: boot,
        });
    }
    ConsoleAnalysis { boots: out }
}

/// The console captures on this machine, if any.
///
/// The captures are the owner's device data and are **not** in the
/// repository (`.gitignore`), so the list is whatever this machine happens
/// to hold — and the console reads a pasted log when there is none.
#[command]
fn read_console_captures() -> Vec<ConsoleCapture> {
    let dir = repo_root().join("research/device/uart");
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        out.push(ConsoleCapture {
            name,
            bytes: meta.len(),
        });
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// One console capture on disk.
#[derive(Serialize)]
pub struct ConsoleCapture {
    pub name: String,
    pub bytes: u64,
}

/// Reads one console capture from this machine and says what it shows.
///
/// The name is a **plain file name**: it is joined with the captures'
/// directory, and a name that carries a path separator is refused — the
/// console reads the owner's captures, and it must not be talked into
/// reading something else.
/// Captures are diagnostic input, not an unbounded file-read interface.
const MAX_CAPTURE_BYTES: u64 = 16 * 1024 * 1024;

fn read_console_capture_at(dir: &Path, name: &str) -> Result<ConsoleAnalysis, String> {
    if name.is_empty() || name.contains('/') || name.contains('\\') || name.contains("..") {
        return Err("that is not a capture's name".to_string());
    }
    let path = dir.join(name);
    // Do not follow a link out of the capture directory. In particular, the
    // plain-name check alone does not make `uart/capture.log -> /etc/passwd`
    // safe. `symlink_metadata` inspects the directory entry itself.
    let metadata =
        std::fs::symlink_metadata(&path).map_err(|e| format!("cannot inspect {name}: {e}"))?;
    if !metadata.file_type().is_file() {
        return Err(format!("{name} is not a regular capture file"));
    }
    if metadata.len() > MAX_CAPTURE_BYTES {
        return Err(format!("{name} exceeds the 16 MiB capture limit"));
    }

    // Bound the read as well as checking the metadata, so a file that grows
    // after inspection cannot make the console allocate without limit.
    use std::io::Read as _;
    let file = std::fs::File::open(&path).map_err(|e| format!("cannot read {name}: {e}"))?;
    let mut text = String::new();
    file.take(MAX_CAPTURE_BYTES + 1)
        .read_to_string(&mut text)
        .map_err(|e| format!("cannot read {name}: {e}"))?;
    if text.len() as u64 > MAX_CAPTURE_BYTES {
        return Err(format!("{name} exceeds the 16 MiB capture limit"));
    }
    Ok(analyse_console_log(text))
}

#[command]
fn read_console_capture(name: String) -> Result<ConsoleAnalysis, String> {
    read_console_capture_at(&repo_root().join("research/device/uart"), &name)
}

/// The **hardware-test suite**: what has been run, and what still needs the
/// book.
///
/// This is the checklist for the session with the device: the tests that are
/// still `NOT RUN — HARDWARE REQUIRED` are the ones the book can answer, and
/// each carries the procedure in words — what it probes, how it is run and
/// which open question it would settle.
///
/// The suite's own rules are machine-checked (`scripts/check-hardware-tests.py`),
/// so a test may claim a result only with evidence — and never the other way
/// round. The manifest is the suite's single source of truth, and the console
/// reads it rather than keeping a second copy.
#[command]
fn read_hardware_tests() -> Result<Vec<HardwareTest>, String> {
    let path = repo_root().join("research/device/hardware-tests.json");
    let bytes = std::fs::read(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let manifest: TestManifest =
        serde_json::from_slice(&bytes).map_err(|e| format!("the manifest is not readable: {e}"))?;
    Ok(manifest
        .tests
        .into_iter()
        .map(|test| HardwareTest {
            id: test.id,
            category: test.category,
            title: test.title,
            status: test.status,
            probes: test.probes,
            how: test.how,
            settles: test.settles,
            result: test.result,
        })
        .collect())
}

/// The on-device interface's layout: the thirteen screens and their panels.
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

/// The panel under the point `(x, y)` on `screen`.
///
/// The hit test is the **model's** (`texet_ui_model::Layout::panel_at`), so
/// the console and the firmware cannot disagree about what is under the
/// finger. The frontend used to re-implement it in TypeScript while the
/// firmware had no hit test at all — so the promise that the two "cannot
/// disagree" was empty: there was nothing to agree with.
#[command]
fn panel_at(screen: String, x: u32, y: u32) -> Option<PanelPlacement> {
    let screen = texet_ui_model::Screen::from_title(&screen)?;
    let layout = texet_ui_model::panel_layout(screen);
    layout.panel_at(x, y).map(|p| PanelPlacement {
        panel: format!("{:?}", p.panel),
        x: p.rect.x,
        y: p.rect.y,
        w: p.rect.width,
        h: p.rect.height,
        zone: format!("{:?}", p.zone),
        touchable: p.touchable,
    })
}

/// What a touch at `(x, y)` on `screen` **means**.
///
/// The hit test says which panel is under the finger; this says what the
/// device would *do* about it — and the answer comes from the **model's**
/// navigation (`texet_ui_model::navigation`), the same rules the firmware
/// asks. So the console and the device cannot disagree about what a touch
/// does, only about what is drawn.
#[command]
fn navigate(screen: String, x: u32, y: u32) -> NavigationOutcome {
    use texet_ui_model::navigation::{Action, Navigator};

    let Some(start) = texet_ui_model::Screen::from_title(&screen) else {
        return NavigationOutcome {
            action: "none".into(),
            target: None,
            panel: None,
            screen: screen.clone(),
        };
    };
    let layout = texet_ui_model::panel_layout(start);
    let panel = layout.panel_at(x, y).map(|p| format!("{:?}", p.panel));
    let mut nav = Navigator::new(start);
    let action = nav.pointer(x, y);
    let (kind, target) = match action {
        Action::None => ("none", None),
        Action::Goto(s) => ("goto", Some(s.title().to_string())),
        Action::NextPage => ("next-page", None),
        Action::PreviousPage => ("previous-page", None),
        Action::Menu => ("menu", None),
        Action::Activate => ("activate", None),
        Action::Focus(_) => ("focus", None),
    };
    NavigationOutcome {
        action: kind.into(),
        target,
        panel,
        screen: nav.screen().title().to_string(),
    }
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
    //
    // These are the *canonical* rows of `research/hardware/HARDWARE-INVENTORY.md`,
    // and they carry the inventory's own confidence labels. Several of them
    // were wrong here and have been corrected: the SoC is an **RK2906**
    // (the teardown read the chip's top mark — `E-002b`), the DRAM is
    // **256 MiB** (`E-029b`, `E-092`; the RKAF's `size=128` is the SDK
    // template's value, not this board's), and the E-Ink controller and the
    // waveform container were recovered from the factory kernel.
    for (k, v, c) in [
        (
            "soc",
            "Rockchip RK2906 (APSB284; rk29sdk / machine 2929)",
            "VERIFIED",
        ),
        ("cpu", "Single ARM Cortex-A8, ARMv7-A", "CORROBORATED"),
        ("dram.base", "0x60000000", "VERIFIED"),
        (
            "dram.size",
            "256 MiB (WINS VP5TQ2G1635FFP-F9, DDR3)",
            "VERIFIED",
        ),
        ("storage", "NAND flash, 10 mtdparts partitions", "VERIFIED"),
        ("console", "ttyS1, 115200 8N1", "VERIFIED"),
        (
            "wifi",
            "Realtek RTL8188EUS (802.11n 1x1, USB 2.0)",
            "VERIFIED",
        ),
        ("touch", "Cypress TrueTouch CYTTSP", "VERIFIED"),
        ("pmic", "TI TPS65185 (E-Ink power)", "VERIFIED"),
        ("gpu", "Vivante Galcore GC800", "VERIFIED"),
        (
            "eink.iface",
            "/dev/graphics/fb0 + requestEpdMode ioctl",
            "VERIFIED",
        ),
        (
            "eink.controller",
            "RK29 EBC (EPD): base 0x10114000, IRQ 47",
            "VERIFIED",
        ),
        (
            "eink.waveform",
            "rkf:v container at 0x6BE00000 (1 MiB window)",
            "VERIFIED",
        ),
        ("panel.geometry", "600 x 800, portrait, 4 bpp", "VERIFIED"),
        (
            "mmio.bases",
            "EBC verified on the device; the rest are RK29xx-tree values, not confirmed on this board",
            "PROVISIONAL",
        ),
    ] {
        out.push(Fact {
            key: k.into(),
            value: v.into(),
            confidence: c.into(),
        });
    }

    out
}

// --- E-Ink facts of this board ----------------------------------------------

/// The SHA-256 of **this board's own** waveform container.
///
/// The container is the file the loader stages into the EBC window: 38 676
/// bytes of payload plus four bytes of trailing CRC-32. The crate does not
/// carry the digest — it is a property of the *file*, not of the board — so
/// it lives here with its source: the artefact table in
/// `research/eink/artifacts/README.md` and the live read of the window in
/// `research/device/rkflashtool/live-20261109/ebc-window-verify.json`
/// (evidence row `E-209`).
const BOARD_CONTAINER_SHA256: &str =
    "e9c3b97d4eb1a9694d1fdf06ce850c4b556842d83d6119893b3f8e971d8ddea7";

/// The upper bound of the panel temperature, in °C.
///
/// The driver clamps the panel temperature to `0..=49` before it picks the
/// record (`epd_lut_data_get` @`0xC05A0908`) — see the crate's
/// `TEMPERATURE_BANDS` documentation. The crate keeps that clamp in prose
/// rather than in a constant, so the companion carries it as one.
const PANEL_TEMP_MAX_C: i32 = 49;

/// The bytes the container's trailing CRC-32 takes.
const CONTAINER_CRC_BYTES: usize = 4;

/// One temperature band the panel is driven in.
#[derive(Debug, Clone, Serialize)]
pub struct TemperatureBand {
    /// The band's index — the column it takes in the phase table.
    pub index: usize,
    /// The lowest panel temperature in the band, in °C.
    pub min_c: i32,
    /// The highest panel temperature in the band, in °C.
    pub max_c: i32,
}

/// One refresh mode of the factory dispatcher: what the vendor calls it,
/// which waveform path it reads and how many phases it runs in every band.
#[derive(Debug, Clone, Serialize)]
pub struct ModeFacts {
    /// The mode id the dispatcher accepts (`0…12`).
    pub id: u8,
    /// The vendor's name for the mode (`EPD_FULL_GC16`, …).
    pub vendor_name: String,
    /// The semantic kind — auto, overlay, full, partial or fast-mono.
    pub kind: String,
    /// The waveform path the mode reads: `Mode1`…`Mode4` or `Default`.
    pub path: String,
    /// The container offset of that path's temperature table (`0x91`, …).
    pub temp_table: String,
    /// The measured phase counts, one per temperature band.
    pub phases: Vec<u8>,
    /// Whether the path carries a waveform at all.
    ///
    /// `false` for the path this board's container leaves empty — every band
    /// there declares zero phases — so the mode that reads it cannot be
    /// selected on this panel.
    pub usable: bool,
}

/// This board's E-Ink facts: the panel, the waveform container and the
/// measured phase table.
#[derive(Debug, Clone, Serialize)]
pub struct EinkFacts {
    /// The panel's own model — `ED060SCET1`.
    pub panel_model: String,
    /// The panel code the container carries at `+0x2C`.
    pub panel_code: String,
    /// The container's own version string, at `+0x0C`.
    pub container_version: String,
    /// The container's magic, at `+8` — `rkf:v`.
    pub container_magic: String,
    /// The payload length the container declares at `+0`.
    pub container_payload_bytes: usize,
    /// The whole file: the payload plus its trailing CRC-32.
    pub container_total_bytes: usize,
    /// The SHA-256 of that file.
    pub container_sha256: String,
    /// Where the loader stages the container.
    pub ebc_window_base: u32,
    /// The second copy of the container, 256 KiB higher.
    pub ebc_window_copy: u32,
    /// The temperature bands the driver picks a record by.
    pub bands: Vec<TemperatureBand>,
    /// Every refresh mode, with the phases it runs in every band.
    pub modes: Vec<ModeFacts>,
}

/// The bands the driver picks a record by.
///
/// The crate's own `band_index` counts the boundaries that are `<= temp`, so
/// band 0 is everything below the first boundary and the last band reaches
/// the driver's clamp.
fn temperature_bands() -> Vec<TemperatureBand> {
    let last = TEMPERATURE_BANDS.len();
    (0..=last)
        .map(|index| TemperatureBand {
            index,
            min_c: if index == 0 {
                0
            } else {
                TEMPERATURE_BANDS[index - 1]
            },
            max_c: if index == last {
                PANEL_TEMP_MAX_C
            } else {
                TEMPERATURE_BANDS[index] - 1
            },
        })
        .collect()
}

/// The name of a waveform path — the crate's own variant names.
fn path_name(path: ModePath) -> &'static str {
    match path {
        ModePath::Mode1 => "Mode1",
        ModePath::Mode2 => "Mode2",
        ModePath::Mode3 => "Mode3",
        ModePath::Mode4 => "Mode4",
        ModePath::Default => "Default",
    }
}

/// The semantic kind of a mode, in the crate's own words.
fn kind_name(kind: ModeKind) -> &'static str {
    match kind {
        ModeKind::Auto => "auto",
        ModeKind::Overlay => "overlay",
        ModeKind::Full => "full",
        ModeKind::Partial => "partial",
        ModeKind::FastMono => "fast-mono",
        ModeKind::Unknown => "unknown",
    }
}

/// This board's E-Ink facts, read out of `crates/platform-rk29`.
///
/// Every number here is the crate's own: the panel identity, the container's
/// size and version, the EBC window and the measured phase table. The
/// console shows what the hardware does — not a drawing of it, and not a
/// second copy of the numbers that could drift from the firmware's.
pub fn eink_facts() -> EinkFacts {
    let modes = (0..=12u8)
        .filter_map(ModeId::new)
        .map(|mode| {
            let path = ModePath::for_mode_id(mode.get());
            let phases = VENDOR_PHASE_COUNTS[path.phase_row()].to_vec();
            ModeFacts {
                id: mode.get(),
                vendor_name: mode.vendor_name().to_string(),
                kind: kind_name(mode.kind()).to_string(),
                path: path_name(path).to_string(),
                temp_table: format!("0x{:X}", path.temp_base()),
                usable: phases.iter().any(|&count| count != 0),
                phases,
            }
        })
        .collect();

    EinkFacts {
        panel_model: PANEL_MODEL.to_string(),
        panel_code: PANEL_CODE.to_string(),
        container_version: BOARD_CONTAINER_VERSION.to_string(),
        container_magic: String::from_utf8_lossy(&MAGIC).to_string(),
        container_payload_bytes: BOARD_CONTAINER_SIZE,
        container_total_bytes: BOARD_CONTAINER_SIZE + CONTAINER_CRC_BYTES,
        container_sha256: BOARD_CONTAINER_SHA256.to_string(),
        ebc_window_base: EBC_WINDOW_BASE as u32,
        ebc_window_copy: EBC_WINDOW_COPY as u32,
        bands: temperature_bands(),
        modes,
    }
}

/// This board's E-Ink facts: the panel, the waveform container and the
/// measured phase table.
///
/// The facts come from `crates/platform-rk29` — the crate the firmware uses —
/// so the console shows the board's own numbers and cannot drift from them.
#[command]
fn board_eink_facts() -> EinkFacts {
    eink_facts()
}

// --- The EBC register map ----------------------------------------------------

/// One register of the EBC block, as the console shows it.
#[derive(Debug, Serialize)]
pub struct RegisterRow {
    /// The register's name.
    pub name: String,
    /// Its offset inside the block.
    pub offset: u32,
    /// Its absolute address — computed from the block's base, never typed
    /// twice.
    pub address: u32,
    /// What the register is.
    pub what: String,
    /// How well the claim is known: `VERIFIED`, `INFERRED` or `UNKNOWN`.
    pub confidence: String,
    /// When the **factory** driver writes it.
    pub factory: String,
    /// Where the claim comes from.
    pub source: String,
    /// How many times **our** driver writes it in one full refresh.
    pub ours: u32,
    /// The write numbers (1-based) at which our driver writes it.
    pub ours_at: Vec<u32>,
    /// The values our driver writes into it, in that order.
    pub values: Vec<String>,
}

/// One write of the driver's own sequence.
#[derive(Debug, Serialize)]
pub struct RegisterWrite {
    /// The write's number, counting from 1.
    pub index: u32,
    /// The register's offset inside the block.
    pub offset: u32,
    /// Its absolute address.
    pub address: u32,
    /// Its name.
    pub name: String,
    /// The value written.
    pub value: String,
}

/// The EBC register map, as the console shows it.
#[derive(Debug, Serialize)]
pub struct RegisterMap {
    /// The register block's base address.
    pub base: u32,
    /// Its size.
    pub size: u32,
    /// The interrupt the controller raises.
    pub irq: u16,
    /// The DSP RAM aperture — the waveform and command data are copied here.
    pub dsp_ram_base: u32,
    /// Its size.
    pub dsp_ram_size: u32,
    /// The window the loader fills with the waveform container.
    pub waveform_window_base: u32,
    /// Its size.
    pub waveform_window_size: u32,
    /// The window the EBC reads the frame from.
    pub framebuffer_window_base: u32,
    /// Its size.
    pub framebuffer_window_size: u32,
    /// Every register the project knows.
    pub registers: Vec<RegisterRow>,
    /// The driver's own writes, in order.
    pub sequence: Vec<RegisterWrite>,
    /// Where the sequence came from — and whether it is there at all.
    pub sequence_source: String,
}

/// One hexadecimal word of the golden — `0x0C`, `0C` and `0c` all parse.
fn hex16(text: &str) -> Option<u16> {
    u16::from_str_radix(text.trim_start_matches("0x").trim_start_matches("0X"), 16).ok()
}

/// One hexadecimal word of the golden — `0x01510014`, `1510014` and
/// `0x1510014` all parse.
fn hex32(text: &str) -> Option<u32> {
    u32::from_str_radix(text.trim_start_matches("0x").trim_start_matches("0X"), 16).ok()
}

/// The driver's own recorded writes, read from the pinned golden.
///
/// The file is **written by the driver**: `firmware/drivers`'s golden test
/// runs the real driver through the recording HAL and writes down every
/// register write it made, and the gate fails when the file and the driver
/// disagree. So the console reads the driver's own recording rather than
/// keeping a second copy of the list.
///
/// A missing or malformed file is not fatal: the map still shows every
/// register, and the console says that the recording is not there.
fn driver_sequence() -> Option<Vec<(u16, u32)>> {
    let path = repo_root().join("tests/golden/panel-sequence.txt");
    let text = std::fs::read_to_string(path).ok()?;
    let mut writes = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        // `<offset> <register> <value>`, all hexadecimal.
        let mut parts = line.split_whitespace();
        let offset = hex16(parts.next()?)?;
        let _name = parts.next()?;
        let value = hex32(parts.next()?)?;
        writes.push((offset, value));
    }
    Some(writes)
}

/// The EBC register map: the block, every register in it, and the writes our
/// own driver makes.
///
/// The **map** is data — `crates/platform-rk29/src/regs.rs`, the crate the
/// firmware uses. Each row's offset *is* the constant (`TOP_CTRL`,
/// `SCAN_CTRL`, …), so the address the console shows cannot drift away from
/// the firmware's own.
///
/// The **sequence** is the driver's own recording: the golden
/// `tests/golden/panel-sequence.txt` is written by the driver itself, and
/// the gate checks it against the driver on every run.
///
/// The console deliberately does **not** link `firmware/drivers` — that crate
/// is GPL, and the companion is `Apache-2.0 OR MIT`
/// (`docs/LICENSE-DECISION.md`). Reading the recording keeps both true.
pub fn register_map() -> RegisterMap {
    let mut rows: Vec<RegisterRow> = texet_platform_rk29::regs::REGISTERS
        .iter()
        .map(|row| RegisterRow {
            name: row.name.to_string(),
            offset: row.offset as u32,
            address: row.address(),
            what: row.what.to_string(),
            confidence: row.confidence.label().to_string(),
            factory: row.factory.label().to_string(),
            source: row.source.to_string(),
            ours: 0,
            ours_at: Vec::new(),
            values: Vec::new(),
        })
        .collect();

    let recorded = driver_sequence();
    let mut sequence = Vec::new();
    if let Some(recorded) = &recorded {
        for (index, (offset, value)) in recorded.iter().enumerate() {
            let name = texet_platform_rk29::regs::REGISTERS
                .iter()
                .find(|row| row.offset == *offset)
                .map(|row| row.name)
                .unwrap_or("UNKNOWN");
            sequence.push(RegisterWrite {
                index: index as u32 + 1,
                offset: *offset as u32,
                address: texet_platform_rk29::regs::EBC_BASE + *offset as u32,
                name: name.to_string(),
                value: format!("0x{value:08X}"),
            });
            if let Some(row) = rows.iter_mut().find(|row| row.offset == *offset as u32) {
                row.ours += 1;
                row.ours_at.push(index as u32 + 1);
                row.values.push(format!("0x{value:08X}"));
            }
        }
    }

    let block = texet_platform_rk29::regs::BLOCK;
    RegisterMap {
        base: block.base,
        size: block.size,
        irq: block.irq,
        dsp_ram_base: block.dsp_ram_base,
        dsp_ram_size: block.dsp_ram_size,
        waveform_window_base: block.waveform_window_base,
        waveform_window_size: block.waveform_window_size,
        framebuffer_window_base: block.framebuffer_window_base,
        framebuffer_window_size: block.framebuffer_window_size,
        registers: rows,
        sequence,
        sequence_source: match recorded {
            Some(_) => "the driver's own recording — tests/golden/panel-sequence.txt, \
                        written by the driver through the recording HAL and checked \
                        by the gate"
                .to_string(),
            None => "not available here — the pinned recording \
                     (tests/golden/panel-sequence.txt) could not be read"
                .to_string(),
        },
    }
}

/// The EBC register map: the block, every register, and the driver's writes.
#[command]
fn board_register_map() -> RegisterMap {
    register_map()
}

// --- the prepared images ----------------------------------------------------

/// One prepared board image, as the manifest states it.
///
/// The image the owner writes is **one-shot**: the write verb may be used
/// once per approved image, and the fourth write taught the project what that
/// costs when one thing is wrong (`E-266`). The file on the disk does not say
/// what it is — the probe image and the panel image differ by one
/// compile-time constant, and their hashes cannot be compared by eye either,
/// because the hash changes with the build path (`E-271`).
///
/// So each image carries a **stamp** (`scripts/board-image-stamp.py`), and the
/// manifest embeds it: the variant, the VCOM the image carries and whether
/// that voltage was **measured**, the source it was built from, and the
/// hashes of the files it describes.
///
/// The console does **not** re-hash the archives: the gate's check
/// (`scripts/check-prepared-images.py`) and the write's preflight
/// (`scripts/board-write-preflight.py`) do that, where the hashing is
/// already implemented. What the console adds is the thing the hashes cannot
/// say — *which* image is this, what it is for, and whether the voltage in
/// it is a measurement or the project's own default.
#[derive(Serialize)]
pub struct PreparedImage {
    pub id: String,
    pub title: String,
    pub why: String,
    pub variant: String,
    pub status: String,
    pub status_note: String,
    pub written: Option<String>,
    pub archive: String,
    pub record: String,
    /// `build` — the build's own stamp, machine truth. `record` — a stamp
    /// written afterwards from the project's record, for an image that was
    /// built before stamps existed.
    pub stamp_kind: String,
    /// Which of the files below is the **container** — the image the loader
    /// takes. The project's own images carry `our-boot.bin`; the factory
    /// restore's payload is the factory's own file and names itself
    /// (`E-352`).
    pub container: String,
    pub features: String,
    pub vcom: PreparedVcom,
    pub source: PreparedSource,
    pub files: Vec<PreparedFile>,
    /// Whether the archive is on this machine at all.
    pub archive_present: bool,
    /// The verified write record, when this image has one. Its schema is the
    /// registry's evidence schema, not presentation state, so preserve it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub write: Option<serde_json::Value>,
    /// The owner's approval, when the image has one.
    ///
    /// An approval is bound to a **hash**, not to a name: a rebuild hashes
    /// differently and needs a new one (`E-271`). So the block carries the
    /// hash it was given for — the number the write's preflight checks.
    pub approval: Option<PreparedApproval>,
}

/// The owner's approval of one image.
#[derive(Serialize)]
pub struct PreparedApproval {
    pub date: String,
    pub by: String,
    pub sha256: String,
    pub scope: String,
}

/// The voltage the image carries — and whether it is a measurement.
#[derive(Serialize)]
pub struct PreparedVcom {
    pub mv: Option<u32>,
    pub code: Option<u32>,
    pub measured: Option<String>,
    /// Where a voltage that is **not** a meter reading came from — the
    /// factory's own held register, for instance.
    pub source: Option<String>,
    pub state: String,
}

/// Where the image came from.
#[derive(Serialize)]
pub struct PreparedSource {
    pub commit: Option<String>,
    pub branch: Option<String>,
    pub state: String,
}

/// One file the stamp describes.
#[derive(Serialize)]
pub struct PreparedFile {
    pub name: String,
    pub bytes: u64,
    pub sha256: String,
    /// Whether the file is in the archive on this machine.
    pub present: bool,
}

/// The manifest, as it is on disk.
#[derive(Deserialize)]
struct PreparedManifest {
    images: Vec<ManifestImage>,
}

#[derive(Deserialize)]
struct ManifestImage {
    id: String,
    title: String,
    #[serde(default)]
    why: String,
    variant: String,
    status: String,
    #[serde(default)]
    status_note: String,
    #[serde(default)]
    written: Option<String>,
    archive: String,
    #[serde(default)]
    record: String,
    stamp: ManifestStamp,
    /// The write evidence is opaque to the UI, but must not disappear from
    /// the browser's copy of the registry.
    #[serde(default)]
    write: Option<serde_json::Value>,
    /// The owner's approval — absent for an image nobody approved yet.
    #[serde(default)]
    approval: Option<ManifestApproval>,
}

/// The manifest's own approval block.
#[derive(Deserialize, Default)]
struct ManifestApproval {
    #[serde(default)]
    date: String,
    #[serde(default)]
    by: String,
    #[serde(default)]
    sha256: String,
    #[serde(default)]
    scope: String,
}

#[derive(Deserialize)]
struct ManifestStamp {
    #[serde(default)]
    kind: String,
    #[serde(default)]
    features: String,
    /// The file among the ones below that is the **container** — the image the
    /// loader takes. The project's own images name it `our-boot.bin`; the
    /// factory restore's payload is the **factory's** own file and names
    /// itself (`E-352`).
    #[serde(default)]
    container: Option<String>,
    #[serde(default)]
    vcom: ManifestVcom,
    #[serde(default)]
    source: ManifestSource,
    #[serde(default)]
    files: Vec<ManifestFile>,
}

#[derive(Deserialize, Default)]
struct ManifestVcom {
    #[serde(default)]
    mv: Option<u32>,
    #[serde(default)]
    code: Option<u32>,
    #[serde(default)]
    measured: Option<String>,
    #[serde(default)]
    source: Option<String>,
    #[serde(default)]
    state: String,
}

#[derive(Deserialize, Default)]
struct ManifestSource {
    #[serde(default)]
    commit: Option<String>,
    #[serde(default)]
    branch: Option<String>,
    #[serde(default)]
    state: String,
}

#[derive(Deserialize)]
struct ManifestFile {
    name: String,
    bytes: u64,
    sha256: String,
}

/// The prepared images, out of the project's own manifest.
///
/// The manifest is the single source of truth (`research/device/prepared-images.json`);
/// the console reads it rather than keeping a second copy, and the gate
/// checks it (`scripts/check-prepared-images.py`).
pub fn prepared_images() -> Result<Vec<PreparedImage>, String> {
    let path = repo_root().join("research/device/prepared-images.json");
    let bytes = std::fs::read(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let manifest: PreparedManifest =
        serde_json::from_slice(&bytes).map_err(|e| format!("the manifest is not readable: {e}"))?;

    Ok(manifest
        .images
        .into_iter()
        .map(|image| {
            let archive = expand_home(&image.archive);
            let archive_present = archive.is_dir();
            let files = image
                .stamp
                .files
                .into_iter()
                .map(|file| {
                    let present = archive_present && archive.join(&file.name).is_file();
                    PreparedFile {
                        name: file.name,
                        bytes: file.bytes,
                        sha256: file.sha256,
                        present,
                    }
                })
                .collect();
            PreparedImage {
                id: image.id,
                title: image.title,
                why: image.why,
                variant: image.variant,
                status: image.status,
                status_note: image.status_note,
                written: image.written,
                archive: image.archive,
                record: image.record,
                write: image.write,
                stamp_kind: image.stamp.kind,
                container: image
                    .stamp
                    .container
                    .unwrap_or_else(|| "our-boot.bin".to_string()),
                features: image.stamp.features,
                vcom: PreparedVcom {
                    mv: image.stamp.vcom.mv,
                    code: image.stamp.vcom.code,
                    measured: image.stamp.vcom.measured,
                    source: image.stamp.vcom.source,
                    state: image.stamp.vcom.state,
                },
                source: PreparedSource {
                    commit: image.stamp.source.commit,
                    branch: image.stamp.source.branch,
                    state: image.stamp.source.state,
                },
                files,
                archive_present,
                approval: image.approval.map(|approval| PreparedApproval {
                    date: approval.date,
                    by: approval.by,
                    sha256: approval.sha256,
                    scope: approval.scope,
                }),
            }
        })
        .collect())
}

/// A path the way the manifest writes it — `~/backups/…` — as a real one.
fn expand_home(path: &str) -> PathBuf {
    if let Some(rest) = path.strip_prefix("~/")
        && let Some(home) = std::env::var_os("HOME")
    {
        return PathBuf::from(home).join(rest);
    }
    PathBuf::from(path)
}

/// The prepared board images — what is ready to write, and what it carries.
#[command]
fn read_prepared_images() -> Result<Vec<PreparedImage>, String> {
    prepared_images()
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
        // The **session glass** and the refresh queue live for as long as
        // the console does: the panel remembers what the last refresh left
        // behind, and that memory is the ghosting simulation.
        .manage(Mutex::new(SessionPanel::default()))
        .manage(Mutex::new(RefreshQueue::default()))
        .invoke_handler(tauri::generate_handler![
            list_fixtures,
            search_document,
            load_document,
            paginate,
            contents,
            reader_state,
            set_reader_position,
            set_reader_settings,
            render_page_pgm,
            simulate_refresh,
            panel_pgm,
            reset_panel,
            queue_refresh,
            clear_refresh_queue,
            read_refresh_queue,
            run_refresh_queue,
            export_frames,
            read_hardware_facts,
            read_hardware_tests,
            analyse_console_log,
            read_console_capture,
            read_console_captures,
            board_eink_facts,
            board_register_map,
            read_prepared_images,
            read_boot_milestones,
            read_ui_layout,
            panel_at,
            navigate,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

// --- Tests ------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use texet_common::{Gray, Point};
    use texet_eink_core::Frame;

    /// The register map carries the block, every register, and the driver's
    /// own writes.
    ///
    /// The **map** comes from the crate the firmware uses, so the addresses
    /// the console shows are the firmware's own; the **sequence** comes from
    /// the pinned recording the driver wrote, so it is the driver's own.
    #[test]
    fn the_register_map_carries_the_block_the_registers_and_the_writes() {
        let map = register_map();
        assert_eq!(map.base, 0x1011_4000, "the EBC block's base");
        assert_eq!(map.size, 0x4000);
        assert_eq!(map.irq, 47);
        assert_eq!(map.dsp_ram_base, 0x1011_5000, "the DSP RAM aperture");
        assert_eq!(map.waveform_window_base, 0x6BE0_0000);
        assert_eq!(map.framebuffer_window_base, 0x6BF0_0000);

        // Every register the map names is in the crate's own table, and
        // every address is the base plus the offset.
        assert_eq!(
            map.registers.len(),
            texet_platform_rk29::regs::REGISTERS.len()
        );
        for row in &map.registers {
            assert_eq!(row.address, map.base + row.offset);
        }

        // The recording is there and every write lands on a named register.
        assert!(
            !map.sequence.is_empty(),
            "the driver's own recording was not read: {}",
            map.sequence_source
        );
        for write in &map.sequence {
            assert!(
                map.registers.iter().any(|row| row.offset == write.offset),
                "the driver writes 0x{:02X}, which the map does not name",
                write.offset
            );
            assert_ne!(write.name, "UNKNOWN");
        }

        // The border registers are named — and marked as the ones nobody
        // writes.
        let border = map
            .registers
            .iter()
            .find(|row| row.name == "BORDER")
            .expect("the border registers are in the map");
        assert_eq!(border.ours, 0, "nobody writes the border registers");
        assert!(border.factory.contains("never"));
    }

    /// The hexadecimal words of the golden parse with and without the
    /// `0x` prefix.
    #[test]
    fn the_golden_s_words_parse() {
        assert_eq!(hex16("0x0C"), Some(0x0C));
        assert_eq!(hex16("0C"), Some(0x0C));
        assert_eq!(hex16("0x3C"), Some(0x3C));
        assert_eq!(hex32("0x01510014"), Some(0x0151_0014));
        assert_eq!(hex32("0xFFFF"), Some(0xFFFF));
        assert_eq!(hex16("nonsense"), None);
    }

    /// The prepared images carry their stamps — the variant, the voltage, and
    /// the hashes of the files they describe.
    ///
    /// The manifest is the project's own record (`research/device/prepared-images.json`),
    /// and the console reads it rather than keeping a second copy: an image
    /// that is not in the manifest cannot be shown, and one that is in it
    /// cannot be shown without its stamp.
    #[test]
    fn the_prepared_images_carry_their_stamps() {
        let images = prepared_images().expect("the manifest is readable");
        assert!(!images.is_empty(), "the manifest lists prepared images");

        let mut ids: Vec<&str> = Vec::new();
        for image in &images {
            assert!(!image.id.is_empty());
            assert!(!image.title.is_empty());
            assert!(
                matches!(
                    image.variant.as_str(),
                    "probe" | "panel" | "scan" | "factory" | "ui"
                ),
                "{} has the variant {:?}",
                image.id,
                image.variant
            );
            assert!(
                !image.vcom.state.is_empty(),
                "{} says what its voltage is",
                image.id
            );
            assert!(
                image.stamp_kind == "build" || image.stamp_kind == "record",
                "{} says what kind of stamp it has",
                image.id
            );

            // The container is among the files, and the hashes are hashes.
            // The project's own images carry `our-boot.bin`; the factory
            // restore's payload is the **factory's** own file and names
            // itself in the stamp (`E-352`).
            assert!(
                image.files.iter().any(|f| f.name == image.container),
                "{} describes the loader's container ({})",
                image.id,
                image.container
            );
            for file in &image.files {
                assert_eq!(file.sha256.len(), 64, "{}: {}", image.id, file.name);
                assert!(
                    file.sha256.chars().all(|c| c.is_ascii_hexdigit()),
                    "{}: {} has a malformed hash",
                    image.id,
                    file.name
                );
            }

            // The chip's code is the voltage in units of 10 mV.
            if let (Some(mv), Some(code)) = (image.vcom.mv, image.vcom.code) {
                assert_eq!(code, mv / 10, "{}: the code is the voltage", image.id);
            }

            // The kernel refuses to build a panel image without a voltage
            // that can be **traced**: a meter reading, or a source that says
            // where the number came from. The manifest cannot claim one
            // either.
            if image.variant == "panel" {
                assert!(
                    image.vcom.measured.is_some() || image.vcom.source.is_some(),
                    "{} is a panel image with an untraceable voltage",
                    image.id
                );
            }

            ids.push(&image.id);
        }
        ids.sort();
        let count = ids.len();
        ids.dedup();
        assert_eq!(count, ids.len(), "the ids are unique");
    }

    /// An approved image is the one the owner is about to write — so the
    /// console must be able to say what it carries before it goes on the
    /// device.
    ///
    /// This test used to say more than that: that an approved image is
    /// always a **diagnostic** one (the probe or the scan), because a panel
    /// image could not be built until the voltage had been measured. That
    /// stopped being true when the guard learned its second way in — a
    /// **provenance** (`TEXET_VCOM_SOURCE`, the part's own held register) —
    /// and Board40 is a panel image approved on exactly that (`E-399`). The
    /// rule that was meant is the one the kernel and the build script already
    /// hold: the voltage must be **traceable**, and the image must name what
    /// it carries.
    #[test]
    fn the_approved_image_says_what_it_carries() {
        let images = prepared_images().expect("the manifest is readable");
        let approved: Vec<&PreparedImage> = images
            .iter()
            .filter(|image| image.status == "approved")
            .collect();
        for image in approved {
            // A **panel** image puts the bias on the glass, so its voltage
            // must be traceable — a meter reading or a source that says where
            // the number came from (the kernel's own guard, `E-399`). The
            // older diagnostic images predate provenance and carry the
            // project's own default, so the rule is asked only of the panel.
            if image.variant == "panel" {
                assert!(
                    image.vcom.measured.is_some() || image.vcom.source.is_some(),
                    "{}: a panel image's voltage must be traceable — a meter reading or a source \
                     that says where the number came from",
                    image.id
                );
            }
            assert!(
                image.vcom.mv.is_some(),
                "{} says what voltage it carries",
                image.id
            );
            assert!(
                !image.files.is_empty(),
                "{} names the files it describes",
                image.id
            );
        }
    }

    /// The repository root must be the directory that holds the fixtures and
    /// the research documents.
    ///
    /// It used to be one level too shallow — it landed in `apps/`, where
    /// there is no `tests/fixtures` — and the native shell showed an empty
    /// document list and a blank preview while the browser (which serves the
    /// mock) looked fine. The bug was invisible to the gate, because the
    /// gate only checks that the crate compiles.
    #[test]
    fn the_repository_root_is_the_repository_root() {
        let root = repo_root();
        assert!(
            root.join("tests/fixtures").is_dir(),
            "{} has no tests/fixtures",
            root.display()
        );
        assert!(
            root.join("research").is_dir(),
            "{} has no research directory",
            root.display()
        );
        assert!(
            root.join("Cargo.toml").is_file(),
            "{} is not the workspace root",
            root.display()
        );
    }

    /// The fixtures the picker offers must actually be there.
    #[test]
    fn the_fixtures_are_found() {
        let fixtures = list_fixtures();
        assert!(
            fixtures.iter().any(|f| f.name == "golden-doc.md"),
            "the golden fixture is missing from {fixtures:?}"
        );
        for f in &fixtures {
            assert!(
                repo_root().join("tests/fixtures").join(&f.name).is_file(),
                "{} is listed but does not exist",
                f.name
            );
        }
    }

    /// The console must be able to open **every** format the parsers know.
    ///
    /// The CSV, FB2 and PNG parsers were finished and adversarially tested,
    /// and *no application could open them*: the console kept its own,
    /// shorter list of formats, so a `.csv` was parsed as plain text. The
    /// formats are the parsers' business, so the console asks the parsers.
    #[test]
    fn every_format_the_parsers_know_can_be_opened() {
        // The formats the fixture directory holds.
        for (name, format) in [
            ("sample.csv", "csv"),
            ("picture.png", "png"),
            ("photo.jpg", "jpg"),
            ("sample.md", "md"),
            ("sample.json", "json"),
            ("sample.txt", "txt"),
            ("sample.docx", "docx"),
        ] {
            let summary = load_document(name.to_string(), format.to_string())
                .unwrap_or_else(|e| panic!("{name} ({format}) must open: {e}"));
            if matches!(format, "png" | "jpg") {
                // A picture has no text blocks — but it must still open.
                assert_eq!(summary.block_count, 0);
            } else {
                assert!(summary.block_count > 0, "{name} has no blocks");
                assert!(summary.char_count > 0, "{name} has no text");
            }
        }
    }

    /// A CSV opens as a **table**, not as text.
    ///
    /// The point of the CSV parser is the table layout; parsed as plain text
    /// the commas would be part of the sentences.
    #[test]
    fn a_csv_opens_as_a_table() {
        let summary = load_document("sample.csv".into(), "csv".into()).expect("the CSV must open");
        let kinds: Vec<&str> = summary.blocks.iter().map(|b| b.kind.as_str()).collect();
        assert!(
            kinds.contains(&"table"),
            "the CSV did not become a table: {kinds:?}"
        );
    }

    /// The format the console reports for a fixture is the one the parsers
    /// know it by — the frontend used to re-derive the list in TypeScript,
    /// and the two lists drifted.
    #[test]
    fn the_reported_format_is_the_parser_s_format() {
        let fixtures = list_fixtures();
        for f in &fixtures {
            let expected = match Format::from_extension(f.name.rsplit('.').next().unwrap_or("")) {
                Format::Unknown => Format::PlainText,
                known => known,
            }
            .extension();
            assert_eq!(
                f.format, expected,
                "{} is reported as {} but the parsers say {expected}",
                f.name, f.format
            );
        }
    }

    /// A relative path resolves against the fixtures directory.
    #[test]
    fn a_relative_document_path_resolves() {
        let resolved = resolve_document("sample.md");
        assert!(resolved.is_file(), "{:?} does not exist", resolved);
    }

    /// The interface's layout is the model's, at the panel's real geometry.
    #[test]
    fn the_interface_layout_is_the_models() {
        let layouts = read_ui_layout();
        assert_eq!(layouts.len(), 13, "the device has thirteen screens");
        for layout in &layouts {
            assert_eq!(layout.width, 600, "{} is not 600 wide", layout.screen);
            assert_eq!(layout.height, 800, "{} is not 800 tall", layout.screen);
            assert!(!layout.panels.is_empty(), "{} has no panels", layout.screen);
        }
    }

    /// The console's hit test must be the **model's**.
    ///
    /// The frontend used to re-implement it in TypeScript while the firmware
    /// had none, so the promise that the console "cannot disagree with the
    /// firmware about what is under the finger" was empty. Both now ask
    /// `ui_model::Layout::panel_at`; this checks that the command and the
    /// model answer the same, for every panel of every screen.
    #[test]
    fn the_hit_test_is_the_models() {
        for screen in texet_ui_model::Screen::ALL {
            let layout = texet_ui_model::panel_layout(screen);
            for p in &layout.panels {
                let x = p.rect.x + p.rect.width / 2;
                let y = p.rect.y + p.rect.height / 2;
                let expected = layout.panel_at(x, y).map(|h| format!("{:?}", h.panel));
                let actual = panel_at(screen.title().to_string(), x, y).map(|h| h.panel);
                assert_eq!(
                    actual, expected,
                    "{:?}: the console and the model disagree at ({x},{y})",
                    screen
                );
            }
            // A point outside the screen belongs to no panel.
            assert!(panel_at(screen.title().to_string(), 5000, 5000).is_none());
        }
    }

    /// The console's answer to a touch must be the **model's** answer.
    ///
    /// The console is an engineering console for a device that is not
    /// reachable yet, so its touch emulation has to be the device's own
    /// navigation — not a second set of rules in TypeScript that could
    /// drift from the firmware's.
    #[test]
    fn the_navigation_is_the_models() {
        use texet_ui_model::navigation::{Action, Navigator};

        for screen in texet_ui_model::Screen::ALL {
            for p in &texet_ui_model::panel_layout(screen).panels {
                let x = p.rect.x + p.rect.width / 2;
                let y = p.rect.y + p.rect.height / 2;
                let mut nav = Navigator::new(screen);
                let expected = match nav.pointer(x, y) {
                    Action::None => "none",
                    Action::Goto(s) => {
                        assert_eq!(s.title(), nav.screen().title());
                        "goto"
                    }
                    Action::NextPage => "next-page",
                    Action::PreviousPage => "previous-page",
                    Action::Menu => "menu",
                    Action::Activate => "activate",
                    Action::Focus(_) => "focus",
                };
                let actual = navigate(screen.title().to_string(), x, y);
                assert_eq!(
                    actual.action, expected,
                    "{:?}: the console and the model disagree at ({x},{y})",
                    screen
                );
                // And the panel it names is the model's own hit test.
                let expected_panel = texet_ui_model::panel_layout(screen)
                    .panel_at(x, y)
                    .map(|h| format!("{:?}", h.panel));
                assert_eq!(actual.panel, expected_panel);
            }
        }
    }

    /// The facts the companion shows must agree with the evidence index.
    ///
    /// They used to say the SoC was an RK2918 and the DRAM 128 MB — both
    /// contradicted by the teardown (`E-002b`) and by the DRAM part number
    /// (`E-092`) — while the browser's mock said otherwise. The two paths
    /// must not drift.
    #[test]
    fn the_facts_agree_with_the_evidence() {
        let facts = read_hardware_facts();
        let find = |key: &str| {
            facts
                .iter()
                .find(|f| f.key == key)
                .unwrap_or_else(|| panic!("{key} is missing from the facts"))
        };
        assert!(
            find("soc").value.contains("RK2906"),
            "the SoC is an RK2906: {:?}",
            find("soc").value
        );
        assert!(
            find("dram.size").value.contains("256"),
            "the DRAM is 256 MiB: {:?}",
            find("dram.size").value
        );
        assert!(
            !find("soc").value.contains("RK2918"),
            "RK2918 was rejected — it must not appear as the SoC"
        );
    }

    /// A page really is rendered, at the panel's geometry.
    #[test]
    fn a_page_is_rendered_at_the_panel_geometry() {
        let pgm = render_page_pgm("golden-doc.md".into(), "md".into(), 0, 600, 800)
            .expect("the golden fixture must render");
        let bytes = decode_base64(&pgm);
        let decoded = String::from_utf8_lossy(&bytes);
        assert!(decoded.starts_with("P5"), "not a binary PGM: {decoded:?}");
        assert!(
            decoded.contains("600 800"),
            "the PGM is not 600x800: {decoded:?}"
        );
    }

    /// The console's preview is the **device's screen**.
    ///
    /// Not a drawing of the document: the status bar, the panels and the
    /// book's own page, laid out for the page panel exactly as the kernel
    /// lays it out. The console asks the reader application — the same one
    /// the kernel uses — so the two cannot drift.
    #[test]
    fn the_preview_is_the_devices_screen() {
        let dims = Dimensions::new(600, 800);
        let app = reader_app("golden-doc.md", "md", dims).expect("the fixture must open");
        let frame = app.render_to_frame();
        assert_eq!(frame.dims(), dims);

        // The status bar is a black band across the top of the screen.
        let bar_ink = (0..dims.width)
            .filter(|x| frame.get(Point::new(*x, 2)) == Some(Gray::BLACK))
            .count();
        assert!(
            bar_ink > dims.width as usize / 2,
            "the status bar is missing: only {bar_ink} of {} columns carry ink",
            dims.width
        );

        // And the book's text is inside the page panel, below the bar.
        let panel = texet_ui_model::panel_layout(texet_ui_model::Screen::Reader)
            .panels
            .iter()
            .find(|p| p.panel == texet_ui_model::Panel::Page)
            .expect("the reader screen has a page panel")
            .rect;
        let page_ink = (panel.y..panel.y + panel.height)
            .flat_map(|y| (panel.x..panel.x + panel.width).map(move |x| (x, y)))
            .filter(|(x, y)| frame.get(Point::new(*x, *y)) == Some(Gray::BLACK))
            .count();
        assert!(
            page_ink > 100,
            "the page panel is empty — the book's text was not drawn: {page_ink}"
        );
    }

    /// The scheduler really runs, against the simulated panel.
    #[test]
    fn the_scheduler_reports_a_decision() {
        let mut session = SessionPanel::default();
        let report = refresh_once(
            &mut session,
            "golden-doc.md",
            "md",
            0,
            Dimensions::new(600, 800),
            "fast",
        )
        .expect("the refresh must be planned");
        assert!(report.changed_pixels > 0, "nothing changed");
        assert!(report.driven_pixels > 0, "nothing was driven");
        assert!(!report.region.is_empty(), "the plan has no region");
    }

    /// **The session glass remembers.** This is the whole point of the
    /// ghosting simulation: one panel for the whole console, so the second
    /// refresh is planned against the first one's result and the glass keeps
    /// what the first one left behind.
    ///
    /// The companion used to build a **fresh** panel for every call, so every
    /// preview started from a blank glass and the ghost never accumulated —
    /// the simulation showed a panel that could not ghost at all.
    #[test]
    fn the_glass_remembers_between_refreshes() {
        let dims = Dimensions::new(600, 800);
        let mut session = SessionPanel::default();

        // A partial update leaves a ghost: the drive moves the tone most of
        // the way towards the target, not all of it.
        let first = refresh_once(&mut session, "golden-doc.md", "md", 0, dims, "fast")
            .expect("the first refresh must be planned");
        assert!(
            first.ghost_pixels > 0,
            "a partial refresh must leave a ghost on the glass"
        );
        assert_eq!(first.session_refreshes, 1);

        // The **same** session drives the next refresh — so the glass carries
        // the first one's ghost into it.
        let second = refresh_once(&mut session, "golden-doc.md", "md", 0, dims, "quality")
            .expect("the second refresh must be planned");
        assert_eq!(
            second.session_refreshes, 2,
            "the session kept its panel instead of building a new one"
        );

        // And the full refresh cleans: it drives every pixel as if it were
        // at the far end of the scale, which is the one thing the partial
        // cannot do.
        assert!(
            second.ghost_pixels < first.ghost_pixels,
            "a full refresh must clean what the partial left: {} vs {} ghost pixels",
            second.ghost_pixels,
            first.ghost_pixels
        );
    }

    /// The **refresh queue** runs its steps one after another against the
    /// same glass — and the glass keeps everything the sequence left.
    #[test]
    fn the_refresh_queue_runs_its_steps_in_order() {
        let dims = Dimensions::new(600, 800);
        let mut session = SessionPanel::default();
        let steps = vec![
            QueueStep {
                intent: "fast".into(),
                label: "partial".into(),
            },
            QueueStep {
                intent: "fast".into(),
                label: "partial again".into(),
            },
        ];
        let reports = run_steps(&mut session, &steps, "golden-doc.md", "md", 0, dims)
            .expect("the queue must run");
        assert_eq!(reports.len(), 2, "both steps must run");
        // The second step is planned against the first one's result — the
        // panel state says the page is already there, so there is nothing
        // left to change.
        assert_eq!(
            reports[1].changed_pixels, 0,
            "the second refresh has nothing to change — the first one wrote the page"
        );
        assert_eq!(reports[1].session_refreshes, 2);
    }

    /// The refresh's **cost in memory** is the device's own, and the console
    /// reports it: the EBC's drive codes for the whole panel, at the mode's
    /// own phase count.
    #[test]
    fn the_refresh_reports_the_devices_own_cost() {
        let dims = Dimensions::new(600, 800);
        let mut session = SessionPanel::default();
        let report = refresh_once(&mut session, "golden-doc.md", "md", 0, dims, "fast")
            .expect("the refresh must be planned");
        assert!(report.phases > 0, "the plan must carry a phase count");
        // One byte of codes per source word, per phase: the panel has
        // 120 000 words at this geometry.
        assert_eq!(
            report.code_bytes,
            report.phases as u32 * 120_000,
            "the drive codes are one byte per source word, per phase"
        );
        assert!(
            report.total_bytes > report.code_bytes,
            "the window and the lane array are on top of the codes"
        );
    }

    /// The ghost model says **which kind of claim** each residue is.
    ///
    /// The console shows the ghost, and the ghost is only as good as the
    /// residue that produced it — and the residue alone does not say: 0.10 is
    /// the project's own calibration and could also be a measurement. So the
    /// report carries the flag and the provenance for every mode, the way it
    /// does for the duration (`E-295`, `E-298`).
    #[test]
    fn the_ghost_model_says_whether_it_was_measured() {
        let dims = Dimensions::new(600, 800);
        let mut session = SessionPanel::default();
        let report = refresh_once(&mut session, "golden-doc.md", "md", 0, dims, "fast")
            .expect("the refresh must be planned");
        assert_eq!(
            report.residue.len(),
            3,
            "every refresh mode has a residue: {}",
            report.residue.len()
        );
        for fact in &report.residue {
            assert!(
                (0.0..=1.0).contains(&fact.residue),
                "a residue is a fraction of the old tone: {}",
                fact.residue
            );
            assert!(
                !fact.provenance.is_empty(),
                "a residue without a provenance is a guess: {}",
                fact.mode
            );
            // The flag and the provenance must agree: a calibration says it
            // is not a measurement, and a measurement does not.
            assert_eq!(
                fact.measured,
                !fact.provenance.contains("not measured"),
                "the residue of {} says it is measured ({}) and its provenance says otherwise",
                fact.mode,
                fact.provenance
            );
        }
    }

    /// The exported frames are the **test frames**: the glass and the
    /// target, written out unchanged.
    #[test]
    fn the_frames_are_exported_for_the_test() {
        let dir = std::env::temp_dir().join("texet-companion-export-test");
        let _ = std::fs::remove_dir_all(&dir);

        let dims = Dimensions::new(600, 800);
        let mut session = SessionPanel::default();
        refresh_once(&mut session, "golden-doc.md", "md", 0, dims, "fast")
            .expect("the refresh must be planned");

        let exported = export_frames_to(&dir, &session, "golden-doc.md", "md", 0, dims)
            .expect("the frames must be exported");

        let glass = std::fs::read(&exported.glass).expect("the glass must be written");
        let target = std::fs::read(&exported.target).expect("the target must be written");
        assert!(glass.starts_with(b"P5\n600 800\n255\n"), "a PGM header");
        assert_eq!(
            glass.len(),
            target.len(),
            "both frames are the panel's size"
        );
        assert_eq!(glass.len(), 15 + 600 * 800);

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A console capture is **read back**: the watcher's notes are stripped,
    /// the log is cut into the boots it holds, and the milestones are
    /// matched against the canonical twelve.
    ///
    /// The capture in this test is **shredded** the way the real ones were:
    /// a note lands inside the boot sentinel, and the milestones arrive
    /// between the notes. The reading rules live in the crate that wrote the
    /// log (`texet-diagnostics`), so the console and the kernel cannot
    /// disagree about the format — and this pins them on the console's side.
    #[test]
    fn a_capture_is_read_back_into_milestones() {
        let capture = "\
Loader DDR Init Version 2.06
[16:04:55] 32 bytes (total 734)
[00] BOOT_ENTER qemu:realview-pb-a8
[16:04:56] 32 bytes (total 766)
[01] STACK_READY sp=__stack_top
[16:04:57] 32 bytes (total 798)
TB176FL_BOO[16:04:58] 14 bytes (total 812)
T_OK
";
        let analysis = analyse_console_log(capture.to_string());
        assert_eq!(analysis.boots.len(), 1, "the capture holds one boot");
        let boot = &analysis.boots[0];
        // The sentinel was torn in half by a note, and is whole again.
        assert_eq!(boot.verdict.as_deref(), Some("TB176FL_BOOT_OK"));
        let seen: Vec<&str> = boot
            .milestones
            .iter()
            .filter(|m| m.seen)
            .map(|m| m.name.as_str())
            .collect();
        assert!(seen.contains(&"BOOT_ENTER"), "got {:?}", seen);
        assert!(seen.contains(&"STACK_READY"), "got {:?}", seen);
        // And the milestone it did **not** reach is named.
        assert_eq!(boot.stopped_at.as_deref(), Some("BSS_READY"));
        // The clean text carries no note at all.
        assert!(!boot.text.contains("bytes (total"));
    }

    /// The console reads the owner's captures — and only captures. A name
    /// that carries a path is refused, so the console cannot be talked into
    /// reading something else.
    #[test]
    fn a_capture_name_that_is_a_path_is_refused() {
        assert!(read_console_capture("../Cargo.toml".into()).is_err());
        assert!(read_console_capture("/etc/passwd".into()).is_err());
        assert!(read_console_capture("".into()).is_err());
    }

    #[test]
    fn captures_reject_links_directories_and_oversized_files() {
        let dir = std::env::temp_dir().join(format!(
            "texet-capture-security-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("the capture test directory must exist");
        std::fs::write(dir.join("outside.txt"), "not a capture").unwrap();
        std::fs::create_dir(dir.join("directory.log")).unwrap();
        assert!(read_console_capture_at(&dir, "directory.log").is_err());

        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(dir.join("outside.txt"), dir.join("link.log"))
                .expect("the link must be created");
            let error = read_console_capture_at(&dir, "link.log")
                .err()
                .expect("a symlink must be refused");
            assert!(error.contains("regular capture file"), "{error}");
        }

        // A sparse file checks the metadata limit without writing 16 MiB.
        use std::io::{Seek as _, Write as _};
        let mut large = std::fs::File::create(dir.join("large.log")).unwrap();
        large
            .seek(std::io::SeekFrom::Start(MAX_CAPTURE_BYTES))
            .unwrap();
        large.write_all(b"x").unwrap();
        drop(large);
        let error = read_console_capture_at(&dir, "large.log")
            .err()
            .expect("an oversized capture must be refused");
        assert!(error.contains("16 MiB"), "{error}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The hardware-test suite is read from its **manifest** — the suite's
    /// single source of truth, and the one the machine check reads too
    /// (`scripts/check-hardware-tests.sh`). A second copy in the console
    /// would drift, and the drift would be invisible: the suite's status is
    /// what the owner's session with the book is planned from.
    #[test]
    fn the_hardware_tests_come_from_the_manifest() {
        let tests = read_hardware_tests().expect("the manifest must be readable");
        assert!(!tests.is_empty(), "the suite has tests");
        for test in &tests {
            assert!(!test.probes.is_empty(), "{} probes nothing", test.id);
            assert!(!test.how.is_empty(), "{} says nothing about how", test.id);
        }
        // And the suite says which of them still need the book — that is the
        // list the session with the device is planned from.
        let pending = tests
            .iter()
            .filter(|t| t.status.contains("NOT RUN"))
            .count();
        assert!(pending > 0, "some tests still need the device");
    }

    /// The E-Ink facts are **this board's own**: the panel the container
    /// names, the container's size and version, and the window the loader
    /// stages it in.
    ///
    /// These numbers came out of the device's NAND on 2026-11-09 (`E-209`),
    /// not out of Rockchip's OEM packet — so the panel is the `ED060SCET1`
    /// and not the `ED060XC5` the reference file describes.
    #[test]
    fn the_eink_facts_are_this_boards_own() {
        let facts = eink_facts();
        assert_eq!(facts.panel_model, "ED060SCET1");
        assert_eq!(facts.panel_code, "V220_C200_60_WN8231_ED060SCET1_B");
        assert_eq!(facts.container_version, "v1.0.108/16/13");
        assert_eq!(facts.container_magic, "rkf:v");
        assert_eq!(facts.container_payload_bytes, 0x9714);
        assert_eq!(facts.container_total_bytes, 38_680);
        assert_eq!(facts.ebc_window_base, 0x6BE0_0000);
        assert_eq!(facts.ebc_window_copy, 0x6BE4_0000);
        assert_eq!(facts.container_sha256.len(), 64);
    }

    /// The phase table covers every mode and every band, and the empty path
    /// is marked — a mode that reads it cannot be used on this panel.
    #[test]
    fn the_phase_table_covers_every_mode_and_band() {
        let facts = eink_facts();
        assert_eq!(facts.bands.len(), 14, "the container has fourteen bands");
        assert_eq!(
            facts.modes.len(),
            13,
            "the dispatcher accepts thirteen modes"
        );
        for mode in &facts.modes {
            assert_eq!(mode.phases.len(), 14, "mode {} has no full row", mode.id);
        }

        // The bands tile the driver's clamped range without a gap.
        assert_eq!(facts.bands[0].min_c, 0);
        assert_eq!(facts.bands[13].max_c, 49);
        for pair in facts.bands.windows(2) {
            assert_eq!(pair[0].max_c + 1, pair[1].min_c, "the bands leave a gap");
        }

        // The table the console shows is the crate's own answer, cell by
        // cell — the companion must not re-derive it.
        for mode in &facts.modes {
            for (band, count) in mode.phases.iter().enumerate() {
                let temp = facts.bands[band].min_c;
                assert_eq!(
                    Some(*count),
                    texet_platform_rk29::waveform::vendor_phase_count(mode.id, temp),
                    "mode {} disagrees with the crate at band {band}",
                    mode.id
                );
            }
        }
    }

    /// The path this board's container leaves empty is marked as empty:
    /// `EPD_PART_GLD16` (mode 10) reads the `Mode3` table, and every band
    /// of it declares **zero** phases — so the mode is not selectable here,
    /// whatever the vendor's enum says about it.
    #[test]
    fn the_empty_path_is_marked() {
        let facts = eink_facts();
        let gld16 = facts
            .modes
            .iter()
            .find(|m| m.id == 10)
            .expect("the dispatcher accepts mode 10");
        assert_eq!(gld16.vendor_name, "EPD_PART_GLD16");
        assert_eq!(gld16.path, "Mode3");
        assert!(
            !gld16.usable,
            "the empty path must not be reported as usable"
        );
        assert!(
            gld16.phases.iter().all(|&count| count == 0),
            "the empty path must declare zero phases everywhere"
        );
        // Every other path carries a waveform.
        for mode in &facts.modes {
            if mode.id != 10 {
                assert!(mode.usable, "mode {} must be usable", mode.id);
            }
        }
    }

    /// The boot milestones are the diagnostics crate's own.
    #[test]
    fn the_milestones_are_the_crates_own() {
        let milestones = read_boot_milestones();
        assert_eq!(milestones.len(), Milestone::ALL.len());
        assert_eq!(milestones[0].name, "BOOT_ENTER");
        assert_eq!(milestones[milestones.len() - 1].name, "UI_READY");
    }

    /// The contents command returns the document's table of contents, with
    /// the page each chapter starts on.
    #[test]
    fn the_contents_command_returns_the_table_of_contents() {
        let entries = contents("golden-doc.md".into(), "md".into(), 600, 800)
            .expect("the golden fixture must have contents");
        assert_eq!(entries.len(), 1, "{entries:?}");
        assert_eq!(entries[0].text, "Golden Fixture");
        assert_eq!(entries[0].level, 1);
        assert_eq!(entries[0].page, Some(0), "the heading is on the first page");
    }

    /// The reader's state survives between runs: the position is written
    /// to the store and read back from it.
    #[test]
    fn the_reader_state_survives_between_runs() {
        let dir = std::env::temp_dir().join("texet-reader-state-test");
        let _ = std::fs::remove_dir_all(&dir);
        let store = dir.join("state");

        // First run: the document is opened and the position recorded.
        let first = set_reader_position_at(&store, "/books/one.txt", 42);
        assert_eq!(first.page, 42);
        assert_eq!(first.history, vec!["/books/one.txt".to_string()]);

        // Second run: a fresh read of the store finds the position.
        let second = reader_state_at(&store, "/books/one.txt");
        assert_eq!(second.page, 42, "the position must survive");
        assert_eq!(second.history, vec!["/books/one.txt".to_string()]);

        // A second document joins the history, newest first.
        let third = reader_state_at(&store, "/books/two.txt");
        assert_eq!(third.history.len(), 2);
        assert_eq!(third.history[0], "/books/two.txt");

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The text size really changes the layout: the settings are stored,
    /// and the layout follows them.
    #[test]
    fn the_text_size_changes_the_layout() {
        let dir = std::env::temp_dir().join("texet-reader-settings-test");
        let _ = std::fs::remove_dir_all(&dir);
        let store = dir.join("state");

        let mut state = texet_reader_state::ReaderState::new();
        state.settings.size = texet_text_layout::settings::TextSize::Huge;
        texet_reader_state::host::save_file(&store, &state).unwrap();

        let loaded = texet_reader_state::host::load_file(&store);
        assert_eq!(
            loaded.settings.size,
            texet_text_layout::settings::TextSize::Huge
        );
        let config = loaded
            .settings
            .to_layout_config(texet_eink_raster::font::GLYPH_HEIGHT);
        assert_eq!(config.body_size_pt, 4);
        assert_eq!(config.heading_size_pt, 8);
        // A line must be taller than the glyphs it holds.
        assert!(config.line_height >= texet_eink_raster::font::GLYPH_HEIGHT * 4);

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A bigger text size really changes the rendered page.
    ///
    /// Not the configuration — the *pixels*: at a larger size fewer
    /// characters fit on a line, so the page holds less text. This is the
    /// whole point of the setting on a six-hundred-pixel-wide panel.
    #[test]
    fn a_bigger_text_size_fits_fewer_characters_on_a_line() {
        let mut state = texet_reader_state::ReaderState::new();

        let bytes =
            std::fs::read(resolve_document("golden-doc.md")).expect("the fixture must load");

        // The **reader application** — the path the console and the device
        // both take — so the test measures what they measure.
        let mut render_at = |size: texet_text_layout::settings::TextSize| -> Frame {
            state.settings.size = size;
            let settings = state.settings;
            let dims = Dimensions::new(600, 800);
            let mut app = ReaderApp::new(FileSystem::new(256 * 1024, 8), dims);
            app.add_book("book.md", &bytes)
                .expect("the store must take it");
            app.open("book.md").expect("the book must open");
            app.set_settings(settings);
            app.render_to_frame()
        };

        let small = render_at(texet_text_layout::settings::TextSize::Small);
        let huge = render_at(texet_text_layout::settings::TextSize::Huge);
        assert_ne!(
            small.data(),
            huge.data(),
            "the two sizes must render differently"
        );

        // The glyphs are bigger: the same words occupy more of the panel's
        // width.
        //
        // Note that the *page* holds **less** text at the bigger size —
        // fewer characters fit on a line — so the total ink can be smaller.
        // The width of the inked area is the honest measure of the size.
        //
        // The frame is the device's **screen**, so the measure is taken
        // inside the **page panel** — the status bar is a black band across
        // the whole width and would drown the measurement out.
        let page_rect = texet_ui_model::panel_layout(texet_ui_model::Screen::Reader)
            .panels
            .iter()
            .find(|p| p.panel == texet_ui_model::Panel::Page)
            .expect("the reader screen has a page panel")
            .rect;
        let inked_width = |frame: &Frame| {
            let mut widest = 0u32;
            // The page sits **inside** the panel's frame: the frame itself is
            // ink, and the book is blitted 4 px in from it. The measure is
            // the text, so the frame and its margin are left out.
            for x in (page_rect.x + 4)..(page_rect.x + page_rect.width - 4) {
                let column_has_ink = (page_rect.y + 4..page_rect.y + page_rect.height - 4)
                    .any(|y| frame.get(Point::new(x, y)) == Some(Gray::BLACK));
                if column_has_ink {
                    widest = x;
                }
            }
            widest
        };
        assert!(
            inked_width(&huge) > inked_width(&small),
            "the bigger text must be wider: {} against {}",
            inked_width(&huge),
            inked_width(&small)
        );
    }

    /// The base64 encoder produces the standard alphabet's output.
    #[test]
    fn base64_matches_the_standard_vectors() {
        // The vectors from RFC 4648 §10.
        assert_eq!(base64_encode(b""), "");
        assert_eq!(base64_encode(b"f"), "Zg==");
        assert_eq!(base64_encode(b"fo"), "Zm8=");
        assert_eq!(base64_encode(b"foo"), "Zm9v");
        assert_eq!(base64_encode(b"foob"), "Zm9vYg==");
        assert_eq!(base64_encode(b"fooba"), "Zm9vYmE=");
        assert_eq!(base64_encode(b"foobar"), "Zm9vYmFy");
    }

    /// A base64 decoder, for the tests only.
    fn decode_base64(text: &str) -> Vec<u8> {
        let mut out = Vec::new();
        let mut buffer = 0u32;
        let mut bits = 0u32;
        for ch in text.chars() {
            if ch == '=' || ch.is_whitespace() {
                continue;
            }
            let value = B64
                .iter()
                .position(|c| *c as char == ch)
                .expect("the standard alphabet only") as u32;
            buffer = (buffer << 6) | value;
            bits += 6;
            if bits >= 8 {
                bits -= 8;
                out.push((buffer >> bits) as u8);
            }
        }
        out
    }
}
