//! Renders every interface screen to a PGM and pins its hash.
//!
//! The device's interface is a model (`texet-ui-model`) plus a renderer
//! (`texet-ui-render`). Until this tool existed, "the screen renders" was
//! checked only by unit tests that looked at one pixel; a change to a panel,
//! a border or the header could pass unnoticed. The harness renders the whole
//! 600x800 screen, writes it as a PGM for a human, and pins a hash of the
//! frame in `tests/golden/ui/screens.fnv`.
//!
//!     cargo run -p ui-harness -- --list
//!     cargo run -p ui-harness -- --out /tmp/texet-ui
//!     cargo run -p ui-harness -- --check tests/golden/ui/screens.fnv
//!     cargo run -p ui-harness -- --write-manifest tests/golden/ui/screens.fnv
//!
//! The hash is FNV-1a 64 over the frame's packed bytes. It is a change
//! detector, not a cryptographic digest: the point is that a UI change is a
//! deliberate diff, reviewed with its image.

use std::env;
use std::fs;
use std::path::Path;
use std::process::ExitCode;

use texet_common::{Dimensions, Gray, Point};
use texet_eink_core::Frame;
use texet_ram_fs::FileSystem;
use texet_reader_app::{DeviceStatus, ReaderApp};
use texet_ui_model::Screen;

const WIDTH: u32 = 600;
const HEIGHT: u32 = 800;
#[cfg(test)]
const MANIFEST: &str = "tests/golden/ui/screens.fnv";

fn fixture() -> ReaderApp {
    let mut fs = FileSystem::new(256 * 1024, 32);
    for index in 0..20 {
        let name = format!("book-{index:02}.txt");
        let mut text = String::new();
        for line in 0..120 {
            text.push_str(&format!(
                "Book {index}, line {line}. The quick brown fox jumps over the lazy dog.\n\n"
            ));
        }
        fs.write(&name, text.as_bytes())
            .expect("the fixture book fits the store");
    }
    ReaderApp::new(fs, Dimensions::new(WIDTH, HEIGHT))
}

/// The reader with the card the kernel reads already imported.
///
/// The Library and Files frames are made of this card, so their pictures are
/// of the product's own storage path and not of a fixture store.
fn card_app() -> ReaderApp {
    let bytes = fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../assets/card.img"
    ))
    .expect("the card image is in the tree");
    let mut app = ReaderApp::new(
        FileSystem::new(256 * 1024, 32),
        Dimensions::new(WIDTH, HEIGHT),
    );
    app.import_card(&bytes).expect("the card image mounts");
    app
}

fn frame_for(screen: Screen) -> Frame {
    let mut app = fixture();
    match screen {
        Screen::Home => {
            // The home screen's job is "continue reading", so the frame is
            // the card's own book, opened once and closed: a recent row with
            // its title and its cover, not a placeholder.
            app = card_app();
            app.open("Книга с обложкой.epub")
                .expect("the card's EPUB opens");
            let _ = app.next_page();
            app.close();
            let _ = app.go_to_screen(Screen::Home);
            app.set_device_status(DeviceStatus {
                hour: Some(12),
                minute: Some(30),
                battery_percent: Some(82),
                charging: false,
            });
        }

        Screen::Reader => {
            app.open("book-00.txt").expect("the fixture book opens");
            let _ = app.next_page();
        }
        Screen::Notes => {
            app.open("book-00.txt").expect("the fixture book opens");
            let _ = app.next_page();
            let _ = app.bookmark("p.2");
            let _ = app.go_to_screen(Screen::Notes);
        }
        Screen::Files => {
            app = card_app();
            let _ = app.go_to_screen(Screen::Files);
            // The frame is the book's own row, not the root: the path in the
            // status bar, the long Cyrillic name and its size in one picture.
            assert!(app.files_open(0), "the card has a directory to enter");
        }
        Screen::Library => {
            // The shelf the card gives, not a synthetic store: titles, format
            // labels and the EPUB's cover in one picture.
            app = card_app();
            let _ = app.go_to_screen(Screen::Library);
        }
        other => {
            let _ = app.go_to_screen(other);
        }
    }
    app.render_to_frame()
}

/// The reader with its contents menu open: the overlay is a state of the
/// reader screen, not a screen of its own, so it is pinned beside the
/// thirteen screens rather than replacing one.
fn menu_frame() -> Frame {
    let mut fs = FileSystem::new(128 * 1024, 4);
    let mut text = String::from("# Chapter one\n\n");
    for line in 0..40 {
        text.push_str(&format!(
            "First chapter line {line}. The quick brown fox jumps over the lazy dog.\n\n"
        ));
    }
    text.push_str("# Chapter two\n\n");
    for line in 0..40 {
        text.push_str(&format!(
            "Second chapter line {line}. The quick brown fox jumps over the lazy dog.\n\n"
        ));
    }
    fs.write("menu.md", text.as_bytes())
        .expect("the menu fixture fits the store");
    let mut app = ReaderApp::new(fs, Dimensions::new(WIDTH, HEIGHT));
    app.open("menu.md").expect("the menu fixture opens");
    let layout = texet_ui_model::panel_layout(Screen::Reader);
    let page = layout
        .panels
        .iter()
        .find(|p| p.panel == texet_ui_model::Panel::Page)
        .expect("the reader has a page panel")
        .rect;
    let _ = app.handle(texet_ui_model::navigation::Input::Pointer {
        x: page.x + page.width / 2,
        y: page.y + page.height / 2,
    });
    app.render_to_frame()
}

/// The manifest's name for the menu frame.
const MENU_NAME: &str = "READER-MENU";

/// FNV-1a 64: deterministic across runs and machines, unlike `DefaultHasher`.
fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn hash_line(screen: Screen) -> String {
    let frame = frame_for(screen);
    format!("{} {:016x}", screen.title(), fnv1a64(frame.data()))
}

fn hash_menu() -> String {
    format!("{MENU_NAME} {:016x}", fnv1a64(menu_frame().data()))
}

fn all_lines() -> Vec<String> {
    let mut lines: Vec<String> = Screen::ALL.iter().copied().map(hash_line).collect();
    lines.push(hash_menu());
    extra_scenes(|name, frame| {
        lines.push(format!(
            "{} {:016x}",
            name.to_ascii_uppercase(),
            fnv1a64(frame.data())
        ));
    });
    lines
}

fn to_pgm(frame: &Frame) -> Vec<u8> {
    let dims = frame.dims();
    let mut out = Vec::with_capacity(32 + (dims.width * dims.height) as usize);
    out.extend_from_slice(format!("P5\n{} {}\n255\n", dims.width, dims.height).as_bytes());
    for y in 0..dims.height {
        for x in 0..dims.width {
            let tone = frame.get(Point::new(x, y)).unwrap_or(Gray::WHITE);
            out.push(tone.to_u8());
        }
    }
    out
}

// Exercise the real navigator, not a second rendering implementation.
fn extra_scenes(mut capture: impl FnMut(&str, Frame)) {
    use texet_ui_model::navigation::{Input, Key};
    let mut empty = ReaderApp::new(FileSystem::new(1024, 4), Dimensions::new(WIDTH, HEIGHT));
    for screen in [Screen::Home, Screen::Library, Screen::Files, Screen::Notes] {
        empty.go_to_screen(screen);
        assert_eq!(empty.screen(), screen);
        capture(
            &format!("empty-{}", screen.title().to_ascii_lowercase()),
            empty.render_to_frame(),
        );
    }
    let mut app = fixture();
    app.go_to_screen(Screen::Library);
    for _ in 0..19 {
        app.handle(Input::Key(Key::Down));
    }
    capture("library-end", app.render_to_frame());
    app.go_to_screen(Screen::Settings);
    app.set_brightness(52);
    for _ in 0..7 {
        app.handle(Input::Key(Key::Down));
    }
    capture("settings-light", app.render_to_frame());
    let name = "Путешествие к центру Земли 1864.txt";
    let make_book = || {
        let mut book = ReaderApp::new(
            FileSystem::new(256 * 1024, 8),
            Dimensions::new(WIDTH, HEIGHT),
        );
        book.add_book(
            name,
            "Ветер и снег. Ёлки над рекой.

"
            .repeat(80)
            .as_bytes(),
        )
        .unwrap();
        book.open(name).unwrap();
        book.set_device_status(DeviceStatus {
            hour: Some(23),
            minute: Some(59),
            battery_percent: Some(100),
            charging: true,
        });
        book
    };
    let book = make_book();
    capture("reader-long", book.render_to_frame());
    for (screen, label) in [
        (Screen::Home, "home-long"),
        (Screen::Library, "library-long"),
    ] {
        let mut scene = make_book();
        scene.go_to_screen(screen);
        capture(label, scene.render_to_frame());
    }
    let mut note = make_book();
    note.handle(Input::Pointer { x: 300, y: 400 });
    note.handle(Input::Key(Key::Down));
    note.handle(Input::Key(Key::Ok));
    capture("note-editor", note.render_to_frame());
    for _ in 0..62 {
        note.handle(Input::Pointer { x: 55, y: 510 });
    }
    capture("note-text", note.render_to_frame());

    for (label, x, y) in [("search-miss", 231, 558), ("search-hit", 55, 490)] {
        let mut search = make_book();
        search.go_to_screen(Screen::Search);
        search.handle(Input::Pointer { x, y });
        search.handle(Input::Pointer { x: 545, y: 744 });
        capture(label, search.render_to_frame());
    }
    for (label, x) in [("latin", 170), ("symbols", 110), ("shift", 50)] {
        let mut search = make_book();
        search.go_to_screen(Screen::Search);
        search.handle(Input::Pointer { x, y: 744 });
        capture(label, search.render_to_frame());
    }
}

fn write_screens(dir: &Path) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    for screen in Screen::ALL.iter().copied() {
        let frame = frame_for(screen);
        let name = format!("{}.pgm", screen.title().to_ascii_lowercase());
        let path = dir.join(name);
        fs::write(&path, to_pgm(&frame))
            .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    }
    let menu = menu_frame();
    let path = dir.join("reader-menu.pgm");
    fs::write(&path, to_pgm(&menu)).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    let mut result = Ok(());
    extra_scenes(|name, frame| {
        if result.is_ok() {
            result = fs::write(dir.join(format!("{name}.pgm")), to_pgm(&frame))
                .map_err(|e| e.to_string());
        }
    });
    result
}

fn parse_manifest(text: &str) -> Result<Vec<(String, u64)>, String> {
    let mut entries = Vec::new();
    for (number, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (name, hash) = line
            .split_once(char::is_whitespace)
            .ok_or_else(|| format!("line {}: expected '<screen> <hash>'", number + 1))?;
        let hash = u64::from_str_radix(hash.trim(), 16)
            .map_err(|e| format!("line {}: bad hash: {e}", number + 1))?;
        entries.push((name.to_string(), hash));
    }
    Ok(entries)
}

fn check(path: &Path) -> Result<(), String> {
    let text =
        fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let entries = parse_manifest(&text)?;
    let expected: Vec<(String, u64)> = all_lines()
        .into_iter()
        .map(|line| {
            let (name, hash) = line.split_once(' ').expect("a line is '<name> <hash>'");
            (
                name.to_string(),
                u64::from_str_radix(hash, 16).expect("a hex hash"),
            )
        })
        .collect();
    if entries.len() != expected.len() {
        return Err(format!(
            "{} has {} entries, the model has {} frames",
            path.display(),
            entries.len(),
            expected.len()
        ));
    }
    for ((want_name, want_hash), (got_name, got_hash)) in expected.iter().zip(entries.iter()) {
        if want_name != got_name {
            return Err(format!(
                "screen order differs: expected {want_name}, manifest has {got_name}"
            ));
        }
        if want_hash != got_hash {
            return Err(format!(
                "{want_name}: frame changed (manifest {got_hash:016x}, now {want_hash:016x});                  review the PGM with --out and update the manifest deliberately"
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
fn manifest_path() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(MANIFEST)
}

fn usage() -> &'static str {
    "ui-harness [--list | --out DIR | --check FILE | --write-manifest FILE | --self-test]"
}

fn self_test() -> Result<(), String> {
    for screen in Screen::ALL.iter().copied() {
        let frame = frame_for(screen);
        if frame.dims() != Dimensions::new(WIDTH, HEIGHT) {
            return Err(format!("{}: wrong dimensions", screen.title()));
        }
        let ink = (0..HEIGHT)
            .flat_map(|y| (0..WIDTH).map(move |x| (x, y)))
            .filter(|&(x, y)| frame.get(Point::new(x, y)) != Some(Gray::WHITE))
            .count();
        if ink == 0 {
            return Err(format!("{}: the screen is blank", screen.title()));
        }
        if frame.get(Point::new(0, 0)) != Some(Gray::BLACK) {
            return Err(format!("{}: the header is not inverted", screen.title()));
        }
    }
    let menu = menu_frame();
    if menu.get(Point::new(0, 0)) != Some(Gray::BLACK) {
        return Err(String::from("the menu frame has no status bar"));
    }
    if menu.data() == frame_for(Screen::Reader).data() {
        return Err(String::from("the menu frame is the plain reader frame"));
    }
    println!(
        "ui-harness: {} screens + the contents menu, all non-blank, headers inverted",
        Screen::ALL.len()
    );
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() {
        for line in all_lines() {
            println!("{line}");
        }
        return ExitCode::SUCCESS;
    }
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--list" => {
                for screen in Screen::ALL.iter().copied() {
                    println!("{}", screen.title());
                }
                println!("{MENU_NAME}");
            }
            "--out" => {
                let Some(dir) = args.get(index + 1) else {
                    eprintln!("--out needs a directory");
                    return ExitCode::from(2);
                };
                if let Err(error) = write_screens(Path::new(dir)) {
                    eprintln!("{error}");
                    return ExitCode::FAILURE;
                }
                println!("wrote gallery to {dir}");
                index += 1;
            }
            "--check" => {
                let Some(path) = args.get(index + 1) else {
                    eprintln!("--check needs a manifest");
                    return ExitCode::from(2);
                };
                if let Err(error) = check(Path::new(path)) {
                    eprintln!("ui-harness: {error}");
                    return ExitCode::FAILURE;
                }
                println!("ui-harness: {} frames match {}", all_lines().len(), path);
                index += 1;
            }
            "--write-manifest" => {
                let Some(path) = args.get(index + 1) else {
                    eprintln!("--write-manifest needs a path");
                    return ExitCode::from(2);
                };
                let text = all_lines().join("\n") + "\n";
                if let Err(error) = fs::write(path, text) {
                    eprintln!("cannot write {path}: {error}");
                    return ExitCode::FAILURE;
                }
                println!("wrote {path}");
                index += 1;
            }
            "--self-test" => {
                if let Err(error) = self_test() {
                    eprintln!("ui-harness: {error}");
                    return ExitCode::FAILURE;
                }
            }
            "--help" | "-h" => {
                println!("{}", usage());
            }
            other => {
                eprintln!("unknown argument {other}\n{}", usage());
                return ExitCode::from(2);
            }
        }
        index += 1;
    }
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_screen_renders_with_ink() {
        for screen in Screen::ALL.iter().copied() {
            let frame = frame_for(screen);
            let ink = (0..HEIGHT)
                .flat_map(|y| (0..WIDTH).map(move |x| (x, y)))
                .filter(|&(x, y)| frame.get(Point::new(x, y)) != Some(Gray::WHITE))
                .count();
            assert!(ink > 0, "{} is blank", screen.title());
        }
    }

    #[test]
    fn the_header_is_inverted_on_every_screen() {
        for screen in Screen::ALL.iter().copied() {
            let frame = frame_for(screen);
            assert_eq!(
                frame.get(Point::new(0, 0)),
                Some(Gray::BLACK),
                "{}: the header is not inverted",
                screen.title()
            );
        }
    }

    #[test]
    fn every_screen_has_a_distinct_frame() {
        let mut hashes: Vec<u64> = Screen::ALL
            .iter()
            .copied()
            .map(|screen| fnv1a64(frame_for(screen).data()))
            .collect();
        hashes.sort_unstable();
        hashes.dedup();
        assert_eq!(
            hashes.len(),
            Screen::ALL.len(),
            "two screens render identically"
        );
    }

    #[test]
    fn the_menu_frame_is_not_the_reader_frame() {
        let reader = fnv1a64(frame_for(Screen::Reader).data());
        let menu = fnv1a64(menu_frame().data());
        assert_ne!(reader, menu, "the menu must change the frame");
    }

    #[test]
    fn the_manifest_round_trips() {
        let text = all_lines().join("\n") + "\n";
        let entries = parse_manifest(&text).expect("the manifest parses");
        let lines = all_lines();
        assert_eq!(entries.len(), lines.len());
        for (entry, line) in entries.iter().zip(lines.iter()) {
            let (name, _) = line.split_once(' ').expect("a line is a name and a hash");
            assert_eq!(entry.0, name);
        }
    }

    #[test]
    fn the_committed_manifest_matches_the_model() {
        let path = manifest_path();
        if !path.is_file() {
            // The manifest is generated once; a fresh checkout without it
            // still has the other tests. The gate's --check covers a tree
            // that has it.
            return;
        }
        check(&path).expect("the committed golden manifest must match the model");
    }
}
