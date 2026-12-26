//! Stateful host reader for `scripts/virtual-reader.py`.

use std::ffi::OsString;
use std::fs::File;
use std::io::{self, BufRead, BufWriter, Read, Write};
use std::path::Path;
use std::process::ExitCode;
use std::time::Instant;

use texet_common::Dimensions;
use texet_document_formats::Format;
use texet_eink_compositor::Compositor;
use texet_eink_core::{PixelFormat, RefreshIntent};
use texet_eink_simulator::{NOMINAL_TEMPERATURE_C, SimulatedPanel, vendor_phase_counts};
use texet_ram_fs::FileSystem;
use texet_reader_app::ReaderApp;
use texet_ui_model::Screen;
use texet_ui_model::navigation::{Input, Key};

const DISPLAY: Dimensions = Dimensions::new(600, 800);
const STORE_CAPACITY: usize = 32 * 1024 * 1024;
const CARD: &[u8] = include_bytes!("../../../assets/card.img");

enum Command {
    Input(Input),
    Light,
    Refresh,
}

impl Command {
    fn parse(line: &str) -> Option<Self> {
        match line.trim() {
            "up" => Some(Self::Input(Input::Key(Key::Up))),
            "down" => Some(Self::Input(Input::Key(Key::Down))),
            "left" => Some(Self::Input(Input::Key(Key::Left))),
            "right" => Some(Self::Input(Input::Key(Key::Right))),
            "ok" => Some(Self::Input(Input::Key(Key::Ok))),
            "back" => Some(Self::Input(Input::Key(Key::Back))),
            "light" => Some(Self::Light),
            "refresh" => Some(Self::Refresh),
            tap => {
                let (x, y) = tap.strip_prefix("tap ")?.split_once(' ')?;
                let (x, y) = (x.parse().ok()?, y.parse().ok()?);
                (x < DISPLAY.width && y < DISPLAY.height)
                    .then_some(Self::Input(Input::Pointer { x, y }))
            }
        }
    }
}

fn import_book(app: &mut ReaderApp, file: &Path) -> Result<(), String> {
    let name = file
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or("нужно имя файла в UTF-8")?;
    let format = file
        .extension()
        .and_then(|extension| extension.to_str())
        .map(Format::from_extension);
    if matches!(format, None | Some(Format::Unknown)) {
        return Err("неподдерживаемый формат".into());
    }
    if app.store().read(name).is_ok() {
        return Err("книга с таким именем уже есть в библиотеке".into());
    }
    let mut bytes = Vec::new();
    File::open(file)
        .and_then(|file| file.take(STORE_CAPACITY as u64 + 1).read_to_end(&mut bytes))
        .map_err(|error| error.to_string())?;
    app.add_book(name, &bytes)
        .map_err(|_| "недостаточно места в библиотеке".into())
}

fn draw(
    app: &ReaderApp,
    screen: &mut Compositor<SimulatedPanel>,
    intent: RefreshIntent,
    started: Instant,
) -> io::Result<()> {
    let elapsed = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    screen.tick(elapsed.saturating_sub(screen.now_ms()));
    app.render(screen.frame_mut());
    screen
        .refresh(intent)
        .map_err(|error| io::Error::other(format!("ошибка обновления E-Ink: {error:?}")))?;
    // The backend records each refresh. A live session only needs the glass.
    screen.backend_mut().history.clear();
    Ok(())
}

fn send_frame(
    app: &ReaderApp,
    screen: &Compositor<SimulatedPanel>,
    out: &mut impl Write,
) -> io::Result<()> {
    let reading = app.screen() == Screen::Reader && app.page_count() > 0;
    let (page, count) = if reading {
        (app.current_page() + 1, app.page_count())
    } else {
        (0, 0)
    };
    writeln!(
        out,
        "{} {page} {count} {}",
        app.screen().title(),
        app.brightness_percent()
    )?;
    out.write_all(&screen.backend().to_pgm())?;
    out.flush()
}

fn run(books: impl Iterator<Item = OsString>) -> Result<(), Box<dyn std::error::Error>> {
    let mut app = ReaderApp::new(FileSystem::new(STORE_CAPACITY, 64), DISPLAY);
    app.import_card(CARD)
        .map_err(|error| format!("не удалось открыть образ карты: {error:?}"))?;
    for book in books {
        let path = Path::new(&book);
        import_book(&mut app, path).map_err(|error| format!("{}: {error}", path.display()))?;
    }

    let start = Instant::now();
    let panel = SimulatedPanel::new(DISPLAY);
    let mut screen = Compositor::new(panel, DISPLAY, PixelFormat::Gray4);
    screen
        .panel_mut()
        .set_conditions(true, NOMINAL_TEMPERATURE_C);
    screen.set_phase_counts(vendor_phase_counts(NOMINAL_TEMPERATURE_C));

    let mut out = BufWriter::new(io::stdout().lock());
    draw(&app, &mut screen, RefreshIntent::Full, start)?;
    send_frame(&app, &screen, &mut out)?;

    for line in io::stdin().lock().lines() {
        let Some(command) = Command::parse(&line?) else {
            out.write_all(b"ERROR\n")?;
            out.flush()?;
            continue;
        };
        let previous = app.screen();
        let intent = match command {
            Command::Input(input) => app.handle(input).then_some(RefreshIntent::Interactive),
            Command::Light => app.toggle_light().then_some(RefreshIntent::Interactive),
            Command::Refresh => Some(RefreshIntent::Full),
        };
        if let Some(intent) = intent {
            let intent = if previous != app.screen() {
                RefreshIntent::Full
            } else {
                intent
            };
            draw(&app, &mut screen, intent, start)?;
        }
        send_frame(&app, &screen, &mut out)?;
    }
    Ok(())
}

fn main() -> ExitCode {
    match run(std::env::args_os().skip(1)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("tb176fl-reader: {error}");
            ExitCode::FAILURE
        }
    }
}
