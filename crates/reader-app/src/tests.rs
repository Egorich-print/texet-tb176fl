use super::*;
use texet_ui_model::navigation::Key;

fn app() -> ReaderApp {
    let mut fs = FileSystem::new(64 * 1024, 16);
    fs.write(
        "book.txt",
        b"Chapter one\n\nThe first page of the book.\n\nChapter two\n\nMore text.\n",
    )
    .unwrap();
    ReaderApp::new(fs, Dimensions::new(600, 800))
}

#[test]
fn the_shelf_lists_the_books() {
    let app = app();
    assert_eq!(app.shelf_len(), 1);
    assert_eq!(app.shelf()[0].name, "book.txt");
    assert!(app.shelf()[0].size > 0);
}

#[test]
fn a_book_opens_and_is_paginated() {
    let mut app = app();
    assert!(app.open("book.txt").is_ok());
    assert_eq!(app.open_book(), Some("book.txt"));
    assert!(app.page_count() >= 1);
    assert_eq!(app.current_page(), 0);
    assert_eq!(app.current_page_number(), 1);
    // And the screen became the reader's.
    assert_eq!(app.screen(), Screen::Reader);
}

#[test]
fn a_missing_book_is_not_found() {
    let mut app = app();
    assert_eq!(app.open("nothing.txt"), Err(AppError::NotFound));
}

#[test]
fn a_book_without_a_known_format_is_refused() {
    let mut app = app();
    app.store_mut().write("mystery", b"data").unwrap();
    assert_eq!(app.open("mystery"), Err(AppError::UnknownFormat));
}

#[test]
fn a_book_that_does_not_parse_is_refused() {
    let mut app = app();
    app.store_mut().write("broken.json", b"{not json").unwrap();
    assert_eq!(app.open("broken.json"), Err(AppError::ParseFailed));
}

#[test]
fn the_reader_turns_the_pages() {
    let mut app = app();
    app.open("book.txt").unwrap();
    // A book this short may be one page; then "next" must refuse rather
    // than run off the end.
    if app.page_count() > 1 {
        assert!(app.next_page());
        assert_eq!(app.current_page(), 1);
        assert!(app.previous_page());
        assert_eq!(app.current_page(), 0);
        // And there is no page before the first.
        assert!(!app.previous_page());
    } else {
        assert!(!app.next_page());
    }
}

#[test]
fn the_position_is_remembered() {
    let mut app = app();
    app.open("book.txt").unwrap();
    if app.page_count() > 1 {
        app.next_page();
    }
    let page = app.current_page() as u32;
    // The reader's memory holds it.
    assert_eq!(app.state().position("book.txt"), Some(page));
    // And a fresh application over the same memory returns to it.
    let mut state = ReaderState::new();
    state.set_page("book.txt", page);
    assert_eq!(state.position("book.txt"), Some(page));
}

#[test]
fn a_bookmark_is_kept() {
    let mut app = app();
    app.open("book.txt").unwrap();
    assert!(app.bookmark("here"));
    assert_eq!(app.state().bookmarks("book.txt").len(), 1);
}

#[test]
fn the_book_draws_its_own_text_into_the_page_panel() {
    let mut app = app();
    app.open("book.txt").unwrap();
    let frame = app.render_to_frame();
    let layout = panel_layout(Screen::Reader);
    let panel = layout
        .panels
        .iter()
        .find(|p| p.panel == texet_ui_model::Panel::Page)
        .expect("the reader screen has a page panel");
    // Inside the panel there is ink — the book's text — and the panel's
    // border is there too. What matters is that the text is *inside*
    // the panel and not outside it.
    let mut ink_inside = 0usize;
    for y in panel.rect.y..panel.rect.y + panel.rect.height {
        for x in panel.rect.x..panel.rect.x + panel.rect.width {
            if frame.get(texet_common::Point::new(x, y)) == Some(Gray::BLACK) {
                ink_inside += 1;
            }
        }
    }
    assert!(
        ink_inside > 0,
        "the page panel is empty — the book's text was not drawn into it"
    );
}

#[test]
fn the_text_stays_inside_the_page_panel() {
    let mut app = app();
    app.open("book.txt").unwrap();
    let frame = app.render_to_frame();
    let layout = panel_layout(Screen::Reader);
    let panel = layout
        .panels
        .iter()
        .find(|p| p.panel == texet_ui_model::Panel::Page)
        .unwrap();
    // The area *below* the panel belongs to another screen element; the
    // page must not have spilled into it.
    let below = panel.rect.y + panel.rect.height + 4;
    for x in panel.rect.x..panel.rect.x + panel.rect.width {
        assert_eq!(
            frame.get(texet_common::Point::new(x, below)),
            Some(Gray::WHITE),
            "the page spilled out of its panel at x={x}"
        );
    }
}

#[test]
fn a_csv_opens_as_a_table() {
    let mut app = app();
    app.store_mut()
        .write(
            "data.csv",
            b"region,base\nDRAM,0x60000000\nEBC,0x10114000\n",
        )
        .unwrap();
    assert!(app.open("data.csv").is_ok());
    assert!(app.page_count() >= 1);
}

#[test]
fn closing_a_book_returns_to_the_shelf() {
    let mut app = app();
    app.open("book.txt").unwrap();
    app.close();
    assert_eq!(app.open_book(), None);
    assert_eq!(app.screen(), Screen::Library);
    // And there is no page to turn.
    assert!(!app.next_page());
}

#[test]
fn the_settings_change_the_layout() {
    let mut app = app();
    app.open("book.txt").unwrap();
    let before = app.page_count();
    app.set_settings(texet_text_layout::settings::ReaderSettings::with_size(
        texet_text_layout::settings::TextSize::Huge,
    ));
    // Bigger text, so (usually) more pages.
    assert!(app.page_count() >= before);
    assert_eq!(
        app.settings().size,
        texet_text_layout::settings::TextSize::Huge
    );
}

#[test]
fn an_empty_store_has_an_empty_shelf() {
    let app = ReaderApp::new(FileSystem::new(1024, 4), Dimensions::new(600, 800));
    assert_eq!(app.shelf_len(), 0);
    assert!(app.shelf().is_empty());
    assert_eq!(app.page_count(), 0);
    assert_eq!(app.current_page(), 0);
}

#[test]
fn a_search_finds_the_word_in_the_book() {
    let mut app = app();
    app.open("book.txt").unwrap();
    let hits = app.search("page");
    assert_eq!(hits.len(), 1, "the word 'page' is in the book exactly once");
    assert_eq!(hits[0].text, "page");
    assert_eq!(hits[0].page, 0);
}

#[test]
fn a_search_is_case_insensitive_and_finds_nothing_when_there_is_nothing() {
    let mut app = app();
    app.open("book.txt").unwrap();
    assert_eq!(app.search("PAGE").len(), 1);
    assert_eq!(app.search("PaGe").len(), 1);
    assert!(app.search("hippopotamus").is_empty());
    assert!(app.search("").is_empty());
}

#[test]
fn a_search_finds_cyrillic() {
    let mut app = app();
    app.store_mut()
        .write(
            "ru.txt",
            "Электронная бумага. Бумага и чернила.\n".as_bytes(),
        )
        .unwrap();
    app.open("ru.txt").unwrap();
    let hits = app.search("бумага");
    assert_eq!(hits.len(), 2);
    assert!(app.search("БУМАГА").len() == 2);
    assert!(app.search("бумаге").is_empty());
}

#[test]
fn finding_a_word_turns_to_its_page() {
    let mut app = app();
    app.open("book.txt").unwrap();
    // The book may be one page; then "find" turns to the page that is
    // already showing, and reports that it found something.
    assert!(app.find("page"));
    assert_eq!(app.current_page(), 0);
    // And a word that is not there turns nowhere.
    assert!(!app.find("hippopotamus"));
}

#[test]
fn a_search_without_an_open_book_finds_nothing() {
    let app = app();
    assert!(app.search("page").is_empty());
    assert!(app.document().is_none());
}

#[test]
fn a_tap_on_the_page_turns_it() {
    let mut app = app();
    app.open("book.txt").unwrap();
    let layout = panel_layout(Screen::Reader);
    let page = layout
        .panels
        .iter()
        .find(|p| p.panel == texet_ui_model::Panel::Page)
        .expect("the reader screen has a page panel");
    let mid_y = page.rect.y + page.rect.height / 2;
    // The left third goes back...
    app.handle(Input::Pointer {
        x: page.rect.x + 2,
        y: mid_y,
    });
    assert_eq!(app.current_page(), 0);
    // ...and the rest goes forward.
    let changed = app.handle(Input::Pointer {
        x: page.rect.x + page.rect.width - 2,
        y: mid_y,
    });
    // The book may be a single page, in which case there is nowhere to
    // go — but the *decision* was made by the model either way.
    assert_eq!(changed, app.page_count() > 1);
}

#[test]
fn the_key_turns_the_page_too() {
    let mut app = app();
    app.open("book.txt").unwrap();
    app.handle(Input::Key(Key::Right));
    assert_eq!(app.current_page(), if app.page_count() > 1 { 1 } else { 0 });
    app.handle(Input::Key(Key::Left));
    assert_eq!(app.current_page(), 0);
}

#[test]
fn a_tap_on_the_shelf_opens_the_focused_book() {
    let mut app = app();
    app.store_mut()
        .write("second.txt", b"Another book.\n\nWith a page of its own.\n")
        .unwrap();
    // Go to the shelf.
    app.close();
    assert_eq!(app.screen(), Screen::Library);
    // Move the focus to the second book and open it.
    app.handle(Input::Key(Key::Down));
    assert_eq!(app.navigator().focus(), 1);
    assert!(app.handle(Input::Key(Key::Ok)));
    assert_eq!(app.open_book(), Some("second.txt"));
    assert_eq!(app.screen(), Screen::Reader);
}

#[test]
fn back_from_the_reader_returns_to_the_shelf() {
    let mut app = app();
    app.open("book.txt").unwrap();
    assert_eq!(app.screen(), Screen::Reader);
    app.handle(Input::Key(Key::Back));
    assert_eq!(app.screen(), Screen::Home);
}

#[test]
fn an_input_the_model_ignores_changes_nothing() {
    let mut app = app();
    app.open("book.txt").unwrap();
    // A point on the header is not a touch target.
    assert!(!app.handle(Input::Pointer { x: 300, y: 2 }));
    assert_eq!(app.screen(), Screen::Reader);
    assert_eq!(app.current_page(), 0);
}

#[test]
fn no_run_is_wider_than_the_text_column() {
    // A run must be **drawn** inside the text column.
    //
    // The layout reserves a rectangle from the *measured* width, and
    // the rasteriser paints the glyphs at their own advances. If the
    // measurer under-measures — as the rasteriser's own measurer once
    // did, by ignoring the pixel scale — the paginator thinks a long
    // heading fits on one line, does not break it, and the heading is
    // then painted across the margin.
    //
    // This is the test that would have caught it on the device.
    let mut app = app();
    app.store_mut()
        .write(
            "head.md",
            b"# A heading that is much too long to fit on a single line at the heading size

And a body paragraph under it.
",
        )
        .unwrap();
    app.open("head.md").unwrap();

    let content = app.page_rect();
    let margin = app.settings().margin;
    let right = content.width.saturating_sub(margin);
    for page in app.pages() {
        for op in &page.ops {
            let texet_document_core::DrawOp::Text {
                rect,
                spans,
                size_pt,
            } = op
            else {
                continue;
            };
            let scale = (*size_pt).max(1) as u32;
            // The **ink** of the run: a trailing space is not counted,
            // because a space has no ink — and the layout deliberately
            // does not count it either, so that a line may end flush
            // with the column.
            let text: alloc::string::String = spans.iter().map(|s| s.text.as_str()).collect();
            let drawn: u32 = text
                .trim_end()
                .chars()
                .map(texet_eink_raster::font::advance)
                .sum::<u32>()
                * scale;
            assert!(
                rect.x + drawn <= right,
                "a run of {drawn} px at scale {scale} starts at {} and ends at {}, past the column's right edge {right}",
                rect.x,
                rect.x + drawn
            );
        }
    }
}

#[test]
fn a_store_that_refuses_the_book_is_a_storage_error() {
    // A store with room for 1 KiB cannot hold a 4 KiB book.
    let mut app = ReaderApp::new(FileSystem::new(1024, 4), Dimensions::new(600, 800));
    let big = alloc::vec![0u8; 4096];
    assert_eq!(app.add_book("big.txt", &big), Err(AppError::Storage));
    // And the shelf is unchanged.
    assert_eq!(app.shelf_len(), 0);
    // A book that fits is accepted.
    assert!(app.add_book("small.txt", b"hello").is_ok());
    assert_eq!(app.shelf_len(), 1);
}

fn long_store() -> FileSystem {
    let mut fs = FileSystem::new(128 * 1024, 16);
    let mut text = String::new();
    for index in 0..80 {
        text.push_str(&format!(
            "Paragraph {index}. The quick brown fox jumps over the lazy dog.\n\n"
        ));
    }
    fs.write("long.txt", text.as_bytes()).unwrap();
    fs
}

#[test]
fn the_state_survives_a_restart() {
    let dims = Dimensions::new(600, 800);
    let mut first = ReaderApp::new(long_store(), dims);
    first.open("long.txt").unwrap();
    assert!(first.page_count() > 3, "the fixture must have pages");
    first.go_to_page(2);
    first.set_settings(texet_text_layout::settings::ReaderSettings::with_size(
        texet_text_layout::settings::TextSize::Large,
    ));
    let page = first.current_page();
    let settings = *first.settings();
    assert_eq!(
        first.state().settings.size,
        texet_text_layout::settings::TextSize::Large,
        "the settings must travel with the state"
    );
    let text = first.state_text();

    let mut second = ReaderApp::new(long_store(), dims);
    second.restore_state(&text);
    assert_eq!(second.settings().size, settings.size);
    assert!(
        !second.dirty(),
        "restoring the state is not an unsaved change"
    );
    second.open("long.txt").unwrap();
    assert_eq!(second.current_page(), page);
    assert_eq!(second.settings().size, settings.size);
}

fn app_with_books(count: usize) -> ReaderApp {
    let mut fs = FileSystem::new(64 * 1024, 16);
    for index in 0..count {
        let name = alloc::format!("book-{index}.txt");
        fs.write(&name, b"Chapter one\n\nThe first page.\n")
            .unwrap();
    }
    let mut app = ReaderApp::new(fs, Dimensions::new(600, 800));
    // The library is the shelf screen: no book needs to be open.
    app.close();
    app
}

#[test]
fn home_lists_the_recent_books() {
    let mut app = app_with_books(2);
    app.open("book-1.txt").expect("the second book opens");
    app.close();
    assert!(app.go_to_screen(Screen::Home));
    assert_eq!(
        app.recent_names().first().map(String::as_str),
        Some("book-1.txt")
    );
    let list = app.list_for(Screen::Home).expect("Home has a recent list");
    assert_eq!(list.rows[0].label, "book-1.txt");
    assert_eq!(list.rows[0].value, "с. 1/1");
}

#[test]
fn a_tap_on_a_recent_book_reopens_it() {
    let mut app = app_with_books(2);
    app.open("book-1.txt").expect("the second book opens");
    app.close();
    assert!(app.go_to_screen(Screen::Home));
    let rect = app.list_rect(Screen::Home).expect("Home has a list");
    let y = rect.y + texet_ui_kit::ROW_HEIGHT / 2;
    assert!(app.handle(Input::Pointer { x: rect.x + 30, y }));
    assert_eq!(app.open_book(), Some("book-1.txt"));
    assert_eq!(app.screen(), Screen::Reader);
}

#[test]
fn the_home_header_keeps_the_device_brand() {
    let mut app = app_with_books(2);
    app.open("book-0.txt").expect("the book opens");
    app.close();
    assert!(app.go_to_screen(Screen::Home));
    let bar = app.status_bar(Screen::Home);
    assert_eq!(bar.left, "ГЛАВНАЯ");
    // Clock and battery live in their own Home panels; the header keeps
    // the device brand instead of repeating them.
    assert_eq!(bar.right, "teXet");
}

#[test]
fn a_touch_report_opens_the_row_under_the_finger() {
    use texet_platform_rk29::touch::{TouchCalibration, TouchReport, TouchRotation};

    for rotation in [TouchRotation::Clockwise, TouchRotation::CounterClockwise] {
        let mut app = app_with_books(6);
        let rect = app
            .list_rect(Screen::Library)
            .expect("the library has a list");
        let px = rect.x + 50;
        let py = rect.y + 3 * texet_ui_kit::ROW_HEIGHT + texet_ui_kit::ROW_HEIGHT / 2;

        // The controller reports in its landscape space; build the raw
        // 11-bit pair that turns into this panel point.
        let (tx, ty) = match rotation {
            TouchRotation::Clockwise => (799 - py, px),
            TouchRotation::CounterClockwise => (py, 599 - px),
        };
        let raw_x = ((tx * 2048 + 400) / 800) as u16;
        let raw_y = ((ty * 2048 + 300) / 600) as u16;
        let mut page = [0u8; 13];
        page[2] = 0x01; // one finger
        page[3..5].copy_from_slice(&raw_y.to_le_bytes());
        page[5..7].copy_from_slice(&raw_x.to_le_bytes());

        let report = TouchReport::parse(&page);
        let point = report.first.expect("the page reports one finger");
        let (x, y) = TouchCalibration::new(rotation, 600, 800).apply(point);
        assert!(
            (i64::from(x) - i64::from(px)).abs() <= 1 && (i64::from(y) - i64::from(py)).abs() <= 1,
            "{rotation:?}: the page mapped to ({x}, {y}), expected ({px}, {py})"
        );
        assert!(app.handle(Input::Pointer { x, y }));
        assert_eq!(
            app.open_book(),
            Some("book-3.txt"),
            "{rotation:?}: the finger did not open the row it landed on"
        );
    }
}

#[test]
fn the_device_status_falls_back_to_dashes_and_is_bounded() {
    let empty = DeviceStatus::default();
    assert_eq!(empty.clock_text(), "--:--");
    assert_eq!(empty.battery_text(), "BATTERY --");

    let status = DeviceStatus {
        hour: Some(12),
        minute: Some(30),
        battery_percent: Some(150),
        charging: true,
    };
    assert_eq!(status.clock_text(), "12:30");
    assert_eq!(status.battery_text(), "BATTERY 100%");

    let invalid = DeviceStatus {
        hour: Some(24),
        minute: Some(0),
        ..DeviceStatus::default()
    };
    assert_eq!(invalid.clock_text(), "--:--");
}

#[test]
fn home_draws_the_clock_and_battery_it_is_given() {
    let mut with = app_with_books(2);
    with.set_device_status(DeviceStatus {
        hour: Some(12),
        minute: Some(30),
        battery_percent: Some(82),
        charging: false,
    });
    assert!(with.go_to_screen(Screen::Home));
    let shown = with.render_to_frame();

    let mut without = app_with_books(2);
    assert!(without.go_to_screen(Screen::Home));
    let blank = without.render_to_frame();
    assert_ne!(
        shown.data(),
        blank.data(),
        "the Home screen ignores the device status"
    );
}

fn tap_search_key(app: &mut ReaderApp, wanted: impl Fn(SearchKey) -> bool) -> bool {
    let rect = app
        .search_keys()
        .into_iter()
        .find(|(key, _)| wanted(*key))
        .map(|(_, rect)| rect);
    match rect {
        Some(rect) => app.handle(Input::Pointer {
            x: rect.x + 10,
            y: rect.y + 10,
        }),
        None => false,
    }
}

#[test]
fn the_search_keyboard_builds_a_query_and_shows_results() {
    let mut app = menu_app();
    app.open("book.md").expect("the book opens");
    assert!(app.go_to_screen(Screen::Search));
    // The keyboard opens on the Cyrillic layout; switch to Latin for the
    // English fixture.
    assert!(tap_search_key(&mut app, |key| key == SearchKey::Layout));
    for ch in "CHAPTER".chars() {
        assert!(
            tap_search_key(&mut app, |key| key == SearchKey::Char(ch)),
            "no key for {ch:?}"
        );
    }
    assert!(tap_search_key(&mut app, |key| key == SearchKey::Enter));
    let results = &app.search.as_ref().expect("search is open").results;
    assert!(!results.is_empty(), "the search found nothing");
    let rect = app.search_results_rect();
    assert!(app.handle(Input::Pointer {
        x: rect.x + 10,
        y: rect.y + 10,
    }));
    assert_eq!(app.screen(), Screen::Reader);
}

#[test]
fn the_search_keyboard_switches_layout_and_deletes() {
    let mut app = menu_app();
    app.open("book.md").expect("the book opens");
    assert!(app.go_to_screen(Screen::Search));
    // Cyrillic by default: one letter goes into the query.
    assert!(tap_search_key(&mut app, |key| key == SearchKey::Char('П')));
    assert_eq!(app.search.as_ref().unwrap().query, "П");
    assert!(tap_search_key(&mut app, |key| key == SearchKey::Delete));
    assert!(app.search.as_ref().unwrap().query.is_empty());
    assert!(tap_search_key(&mut app, |key| key == SearchKey::Layout));
    assert_eq!(
        app.search.as_ref().unwrap().keyboard.layout,
        SearchLayout::Latin
    );
    assert!(tap_search_key(&mut app, |key| key == SearchKey::Char('Q')));
    assert_eq!(app.search.as_ref().unwrap().query, "Q");
    // Shift lowers the letters; the search itself stays case-insensitive.
    assert!(tap_search_key(&mut app, |key| key == SearchKey::Shift));
    assert!(tap_search_key(&mut app, |key| key == SearchKey::Char('q')));
    assert_eq!(app.search.as_ref().unwrap().query, "Qq");
    // The symbols page is one key away and returns to the same letters.
    assert!(tap_search_key(&mut app, |key| key == SearchKey::Delete));
    assert!(tap_search_key(&mut app, |key| key == SearchKey::Delete));
    assert!(tap_search_key(&mut app, |key| key == SearchKey::Symbols));
    assert_eq!(
        app.search.as_ref().unwrap().keyboard.layout,
        SearchLayout::Symbols
    );
    assert!(tap_search_key(&mut app, |key| key == SearchKey::Char('1')));
    assert_eq!(app.search.as_ref().unwrap().query, "1");
    assert!(tap_search_key(&mut app, |key| key == SearchKey::Symbols));
    assert_eq!(
        app.search.as_ref().unwrap().keyboard.layout,
        SearchLayout::Latin
    );
}

#[test]
fn the_menu_opens_the_search_screen() {
    let mut app = menu_app();
    app.open("book.md").expect("the book opens");
    let (x, y) = page_centre();
    app.handle(Input::Pointer { x, y });
    // Focus starts on the first chapter; SEARCH is one row above.
    app.handle(Input::Key(Key::Up));
    assert!(app.handle(Input::Key(Key::Ok)));
    assert_eq!(app.screen(), Screen::Search);
    assert!(app.search.is_some());
}

#[test]
fn the_library_shows_the_progress_of_an_opened_book() {
    let mut app = menu_app();
    app.open("book.md").expect("the book opens");
    app.go_to_page(3);
    app.close();
    let list = app.list_for(Screen::Library).expect("the library list");
    assert_eq!(list.rows[0].value, "40%");
    assert_eq!(list.rows[0].progress, Some(40));
}

#[test]
fn the_home_recent_row_shows_the_progress() {
    let mut app = menu_app();
    app.open("book.md").expect("the book opens");
    app.go_to_page(3);
    app.close();
    assert!(app.go_to_screen(Screen::Home));
    let list = app.list_for(Screen::Home).expect("the Home list");
    // Ten pages, not nine: the orphan rule keeps a paragraph from
    // starting with one line at a page's foot, and this fixture's second
    // chapter gained the page that costs.
    assert_eq!(list.rows[0].value, "с. 4/10");
    assert_eq!(list.rows[0].progress, Some(40));
}

#[test]
fn the_menu_removes_the_bookmark_it_added() {
    let mut app = menu_app();
    app.open("book.md").expect("the book opens");
    app.go_to_page(2);
    let (x, y) = page_centre();
    app.handle(Input::Pointer { x, y });
    app.handle(Input::Key(Key::Up));
    app.handle(Input::Key(Key::Up));
    app.handle(Input::Key(Key::Up));
    assert!(app.handle(Input::Key(Key::Ok)));
    assert_eq!(app.state().bookmarks("book.md").len(), 1);

    app.handle(Input::Pointer { x, y });
    app.handle(Input::Key(Key::Up));
    app.handle(Input::Key(Key::Up));
    app.handle(Input::Key(Key::Up));
    let list = app.menu_list().expect("the menu has rows");
    assert_eq!(list.rows[0].label, "Убрать закладку");
    assert!(app.handle(Input::Key(Key::Ok)));
    assert!(app.state().bookmarks("book.md").is_empty());
}

fn russian_app() -> ReaderApp {
    let mut fs = FileSystem::new(64 * 1024, 4);
    fs.write(
        "rus.txt",
        "Привет, мир!\n\nЭто проверка поиска по-русски.\n".as_bytes(),
    )
    .expect("the Russian fixture fits");
    ReaderApp::new(fs, Dimensions::new(600, 800))
}

#[test]
fn russian_search_uses_the_cyrillic_keyboard() {
    let mut app = russian_app();
    app.open("rus.txt").expect("the book opens");
    assert!(app.go_to_screen(Screen::Search));
    for ch in "МИР".chars() {
        assert!(
            tap_search_key(&mut app, |key| key == SearchKey::Char(ch)),
            "no Cyrillic key for {ch:?}"
        );
    }
    assert!(tap_search_key(&mut app, |key| key == SearchKey::Enter));
    let results = &app.search.as_ref().expect("search is open").results;
    assert!(!results.is_empty(), "the Russian search found nothing");
    let rect = app.search_results_rect();
    assert!(app.handle(Input::Pointer {
        x: rect.x + 10,
        y: rect.y + 10,
    }));
    assert_eq!(app.screen(), Screen::Reader);
}

#[test]
fn a_search_result_snippet_shows_the_match() {
    let text = "Начало страницы. Привет, мир! Конец страницы.";
    let shown = snippet(text, "мир", 20);
    assert!(
        shown.to_lowercase().contains("мир"),
        "the snippet lost the match: {shown:?}"
    );
    assert!(
        shown.chars().count() <= 22,
        "the snippet is longer than its window: {shown:?}"
    );
    // A query that is not on the page falls back to the page's start.
    assert!(snippet(text, "нет", 12).starts_with("Начало"));
}

fn tap_note_key(app: &mut ReaderApp, wanted: impl Fn(SearchKey) -> bool) -> bool {
    let rect = app
        .note_keys()
        .into_iter()
        .find(|(key, _)| wanted(*key))
        .map(|(_, rect)| rect);
    match rect {
        Some(rect) => app.handle(Input::Pointer {
            x: rect.x + 10,
            y: rect.y + 10,
        }),
        None => false,
    }
}

#[test]
fn the_menu_opens_the_note_editor() {
    let mut app = menu_app();
    app.open("book.md").expect("the book opens");
    let (x, y) = page_centre();
    app.handle(Input::Pointer { x, y });
    // Focus starts on the first chapter; NOTE is two rows above.
    app.handle(Input::Key(Key::Up));
    app.handle(Input::Key(Key::Up));
    assert!(app.handle(Input::Key(Key::Ok)));
    assert!(app.note.is_some());
    assert_eq!(app.screen(), Screen::Reader);
}

#[test]
fn a_note_is_saved_on_the_page_it_was_written_on() {
    let mut app = menu_app();
    app.open("book.md").expect("the book opens");
    app.go_to_page(4);
    let (x, y) = page_centre();
    app.handle(Input::Pointer { x, y });
    app.handle(Input::Key(Key::Up));
    app.handle(Input::Key(Key::Up));
    app.handle(Input::Key(Key::Ok));
    for ch in "ПРИВЕТ".chars() {
        assert!(
            tap_note_key(&mut app, |key| key == SearchKey::Char(ch)),
            "no note key for {ch:?}"
        );
    }
    assert!(tap_note_key(&mut app, |key| key == SearchKey::Enter));
    assert!(app.note.is_none());
    let marks = app.state().bookmarks("book.md");
    assert_eq!(marks.len(), 1);
    assert_eq!(marks[0].page, 4);
    assert_eq!(marks[0].label, "ПРИВЕТ");
    assert!(
        marks[0].quote.is_some(),
        "the note has no quote to be re-anchored by"
    );
    assert!(
        app.state_text().contains("\nq "),
        "the note is not a q line"
    );
}

#[test]
fn a_cyrillic_note_keeps_its_quote_within_the_state_byte_limit() {
    let mut fs = FileSystem::new(128 * 1024, 8);
    let text = "Ветер и снег. Ёлки над рекой. ".repeat(40);
    fs.write("book.txt", text.as_bytes()).unwrap();
    let mut app = ReaderApp::new(fs, Dimensions::new(600, 800));
    app.open("book.txt").expect("the book opens");
    app.note = Some(NoteState {
        text: String::from("Заметка"),
        keyboard: KeyboardState::default(),
    });
    assert!(tap_note_key(&mut app, |key| key == SearchKey::Enter));
    let marks = app.state().bookmarks("book.txt");
    assert_eq!(marks.len(), 1, "a Cyrillic note must be saved");
    let quote = marks[0].quote.as_deref().expect("the note is anchored");
    assert!(quote.len() <= texet_reader_state::MAX_QUOTE);
    assert!(quote.starts_with("Ветер"));
}

#[test]
fn a_note_keeps_the_draft_at_the_label_byte_limit() {
    let mut app = menu_app();
    app.open("book.md").expect("the book opens");
    app.note = Some(NoteState {
        text: "П".repeat(128),
        keyboard: KeyboardState::default(),
    });
    assert!(tap_note_key(&mut app, |key| key == SearchKey::Char('П')));
    assert_eq!(
        app.note.as_ref().map(|note| note.text.len()),
        Some(texet_reader_state::MAX_LABEL),
        "the 129th Cyrillic letter would exceed the state limit"
    );
    assert!(tap_note_key(&mut app, |key| key == SearchKey::Enter));
    let marks = app.state().bookmarks("book.md");
    assert_eq!(marks.len(), 1);
    assert_eq!(marks[0].label.len(), texet_reader_state::MAX_LABEL);
}

#[test]
fn a_rejected_note_is_not_discarded() {
    let mut app = menu_app();
    app.open("book.md").expect("the book opens");
    for page in 1..=texet_reader_state::MAX_BOOKMARKS as u32 {
        assert!(app.state_mut().add_bookmark("book.md", page, "x"));
    }
    app.note = Some(NoteState {
        text: String::from("важное"),
        keyboard: KeyboardState::default(),
    });
    assert!(!tap_note_key(&mut app, |key| key == SearchKey::Enter));
    assert_eq!(
        app.note.as_ref().map(|note| note.text.as_str()),
        Some("важное"),
        "a refused save must keep the draft open"
    );
}

#[test]
fn a_note_follows_its_quote_after_a_typography_change() {
    use texet_text_layout::settings::{ReaderSettings, TextSize};

    let mut app = ReaderApp::new(long_store(), Dimensions::new(600, 800));
    app.open("long.txt").expect("the book opens");
    app.go_to_page(2);
    let quote = app.page_quote().expect("the page has text");
    assert!(
        app.find_quote_page(&quote).is_some(),
        "the quote is on no page before the change: {quote:?}"
    );
    assert!(
        app.state_mut()
            .add_anchored_bookmark("long.txt", 2, "a note", &quote)
    );
    app.set_settings(ReaderSettings::with_size(TextSize::Large));
    let bookmark = &app.state().bookmarks("long.txt")[0];
    assert_eq!(
        app.find_quote_page(&quote),
        Some(bookmark.page as usize),
        "the note is not on the page its quote now lives on"
    );
}

#[test]
fn a_note_can_be_cancelled() {
    let mut app = menu_app();
    app.open("book.md").expect("the book opens");
    let (x, y) = page_centre();
    app.handle(Input::Pointer { x, y });
    app.handle(Input::Key(Key::Up));
    app.handle(Input::Key(Key::Up));
    app.handle(Input::Key(Key::Ok));
    assert!(tap_note_key(&mut app, |key| key == SearchKey::Char('П')));
    assert!(app.handle(Input::Key(Key::Back)));
    assert!(app.note.is_none());
    assert!(app.state().bookmarks("book.md").is_empty());
}

#[test]
fn the_reader_status_names_the_chapter() {
    let mut app = menu_app();
    app.open("book.md").expect("the book opens");
    assert!(app.go_to_page(5));
    let bar = app.status_bar(Screen::Reader);
    assert!(
        bar.center.contains("Chapter two"),
        "the chapter is missing from the status: {:?}",
        bar.center
    );
}

fn sort_app() -> ReaderApp {
    let mut fs = FileSystem::new(64 * 1024, 8);
    fs.write(
        "zzz.txt",
        b"a much larger book with quite a few words in it",
    )
    .unwrap();
    fs.write("aaa.txt", b"tiny").unwrap();
    fs.write("mmm.txt", b"a middle sized book with words")
        .unwrap();
    let mut app = ReaderApp::new(fs, Dimensions::new(600, 800));
    app.close();
    app
}

#[test]
fn the_library_sorts_by_name_size_and_recent() {
    use texet_reader_state::LibrarySort;

    let mut app = sort_app();
    let names = |app: &ReaderApp| -> Vec<String> {
        app.list_for(Screen::Library)
            .expect("the library list")
            .rows
            .iter()
            .map(|row| row.label.clone())
            .collect()
    };
    assert_eq!(names(&app), ["aaa.txt", "mmm.txt", "zzz.txt"]);
    app.state_mut().set_library_sort(LibrarySort::Size);
    assert_eq!(names(&app), ["zzz.txt", "mmm.txt", "aaa.txt"]);

    // The recent order follows the history; an unread book comes after.
    app.state_mut().set_library_sort(LibrarySort::Recent);
    app.open("mmm.txt").expect("the middle book opens");
    app.close();
    assert_eq!(names(&app), ["mmm.txt", "aaa.txt", "zzz.txt"]);

    // The focus, and therefore Open, uses the same sorted shelf.
    app.state_mut().set_library_sort(LibrarySort::Size);
    app.close();
    assert!(app.handle(Input::Key(Key::Ok)));
    assert_eq!(app.open_book(), Some("zzz.txt"));
}

#[test]
fn the_backlight_row_cycles_with_enter_and_wraps_at_the_ceiling() {
    let mut app = app_with_books(1);
    assert!(app.go_to_screen(Screen::Settings));
    for _ in 0..SETTINGS_BACKLIGHT_ROW {
        app.handle(Input::Key(Key::Down));
    }
    assert_eq!(
        app.brightness_level(),
        0,
        "down moves the focus, it does not turn the light up"
    );
    assert!(app.handle(Input::Key(Key::Ok)));
    assert_eq!(app.brightness_level(), BRIGHTNESS_STEP);
    for _ in 0..12 {
        app.handle(Input::Key(Key::Ok));
    }
    assert_eq!(
        app.brightness_level(),
        BRIGHTNESS_MAX,
        "the factory's ceiling"
    );
    assert!(app.handle(Input::Key(Key::Ok)));
    assert_eq!(app.brightness_level(), 0, "and it wraps back to off");
}

#[test]
fn left_and_right_adjust_the_light_only_on_the_backlight_row() {
    let mut app = app_with_books(1);
    assert!(app.go_to_screen(Screen::Settings));
    // The first row is the text size: left and right must leave the light
    // alone there.
    assert!(!app.handle(Input::Key(Key::Right)));
    assert_eq!(app.brightness_level(), 0);
    for _ in 0..SETTINGS_BACKLIGHT_ROW {
        app.handle(Input::Key(Key::Down));
    }
    assert!(app.handle(Input::Key(Key::Right)));
    assert_eq!(app.brightness_level(), 1);
    assert!(app.handle(Input::Key(Key::Left)));
    assert_eq!(app.brightness_level(), 0);
    assert!(
        !app.handle(Input::Key(Key::Left)),
        "the light is already off"
    );
}

#[test]
fn the_status_bar_shows_the_light_only_when_it_is_on() {
    let mut app = app_with_books(1);
    app.open("book-0.txt").expect("the first book opens");
    let dark = app.status_bar(Screen::Reader);
    assert!(
        !dark.right.contains('%'),
        "an off light is not clutter: {:?}",
        dark.right
    );
    app.set_brightness(26);
    let lit = app.status_bar(Screen::Reader);
    assert!(
        lit.right.ends_with("50%"),
        "a light that is on shows its level: {:?}",
        lit.right
    );
}

#[test]
fn the_settings_row_cycles_the_library_sort() {
    use texet_reader_state::LibrarySort;

    let mut app = sort_app();
    assert!(app.go_to_screen(Screen::Settings));
    for _ in 0..5 {
        app.handle(Input::Key(Key::Down));
    }
    assert!(app.handle(Input::Key(Key::Ok)));
    assert_eq!(app.state().library_sort(), LibrarySort::Size);
    let list = app.list_for(Screen::Settings).expect("the settings list");
    assert_eq!(list.rows[5].label, "Сортировка");
    assert_eq!(list.rows[5].value, "Размер");
}

#[test]
fn a_library_row_names_the_format() {
    assert_eq!(format_label("book.epub"), "EPUB");
    assert_eq!(format_label("BOOK.FB2"), "FB2");
    assert_eq!(format_label("notes.md"), "MD");
    assert_eq!(format_label("plain.txt"), "TXT");
    assert_eq!(format_label("table.csv"), "CSV");
    assert_eq!(format_label("no-extension"), "?");
}

#[test]
fn a_book_with_a_cover_draws_it_in_its_row() {
    fn app_with_cover(with_cover: bool) -> ReaderApp {
        let mut app = ReaderApp::new(FileSystem::new(64 * 1024, 8), Dimensions::new(600, 800));
        app.add_book("aaa.txt", b"Plain book.").expect("fits");
        app.add_book("zzz.txt", b"Covered book.").expect("fits");
        if with_cover {
            let pixels = alloc::vec![0u8;
                (crate::cover::COVER_WIDTH * crate::cover::COVER_HEIGHT / 2) as usize];
            app.meta.push(crate::card::BookMeta {
                name: String::from("zzz.txt"),
                title: String::from("Covered"),
                cover: Some(crate::cover::Cover {
                    width: crate::cover::COVER_WIDTH,
                    height: crate::cover::COVER_HEIGHT,
                    pixels,
                }),
            });
        }
        assert!(app.go_to_screen(Screen::Library));
        app
    }

    let covered = app_with_cover(true);
    let plain = app_with_cover(false);
    let frame = covered.render_to_frame();
    let bare = plain.render_to_frame();
    let rect = covered
        .list_rect(Screen::Library)
        .expect("the library lists");
    let list = covered.list_for(Screen::Library).expect("it has rows");
    let row = list.row_rect(rect, 1).expect("the second row is shown");
    let mut any_white = false;
    for x in (row.x + 6)..(row.x + 6 + crate::cover::COVER_WIDTH) {
        for y in (row.y + 8)..(row.y + row.height - 8) {
            let point = Point::new(x, y);
            assert_ne!(
                frame.get(point),
                Some(Gray::WHITE),
                "the cover fills the row's lead at {point:?}"
            );
            any_white |= bare.get(point) == Some(Gray::WHITE);
        }
    }
    assert!(
        any_white,
        "a row without a cover leaves that space as paper"
    );
}

#[test]
fn a_recent_book_with_a_cover_draws_it_on_home() {
    fn app_with_cover(with_cover: bool) -> ReaderApp {
        let mut app = ReaderApp::new(FileSystem::new(64 * 1024, 8), Dimensions::new(600, 800));
        app.add_book("zzz.txt", b"Recent book.").expect("fits");
        app.open("zzz.txt").expect("the book opens");
        app.close();
        if with_cover {
            // A white cover: the focused row is an ink bar, so a white
            // thumbnail is what proves the picture is on top of it.
            let pixels = alloc::vec![0xFFu8;
                (crate::cover::COVER_WIDTH * crate::cover::COVER_HEIGHT / 2) as usize];
            app.meta.push(crate::card::BookMeta {
                name: String::from("zzz.txt"),
                title: String::from("Recent"),
                cover: Some(crate::cover::Cover {
                    width: crate::cover::COVER_WIDTH,
                    height: crate::cover::COVER_HEIGHT,
                    pixels,
                }),
            });
        }
        assert!(app.go_to_screen(Screen::Home));
        app
    }

    let covered = app_with_cover(true);
    let bare = app_with_cover(false);
    let lead_of = |app: &ReaderApp| {
        app.list_for(Screen::Home)
            .expect("home has rows")
            .rows
            .first()
            .expect("the recent book is listed")
            .lead
    };
    assert_eq!(
        lead_of(&covered),
        crate::cover::COVER_WIDTH + 12,
        "a screen with a cover reserves its space on the recent row"
    );
    assert_eq!(lead_of(&bare), 0, "no cover, no reservation");
    // And the picture itself is the library row's job, pinned there.
    assert!(covered.cover_of("zzz.txt").is_some());
}

#[test]
fn the_search_results_scroll_and_open_the_focused_hit() {
    let mut text = String::new();
    for index in 0..60 {
        text.push_str("Иголка лежит в стоге сена. ");
        text.push_str(&format!("Строка {index}.\n\n"));
    }
    let mut app = ReaderApp::new(FileSystem::new(256 * 1024, 8), Dimensions::new(600, 800));
    app.add_book("book.md", text.as_bytes())
        .expect("the book fits");
    app.open("book.md").expect("the book opens");
    assert!(app.go_to_screen(Screen::Search));
    if let Some(state) = &mut app.search {
        state.query = String::from("иголка");
    }
    assert!(app.search_key(SearchKey::Enter));
    let total = app
        .search
        .as_ref()
        .map(|state| state.results.len())
        .unwrap_or(0);
    assert!(total > 1, "the search found {total} hits");
    assert_eq!(app.search_window().0, 0, "the first hit is in view");
    assert!(
        !app.search_keyboard_key(Key::Up),
        "the first hit has nothing above it"
    );

    let target = app
        .search
        .as_ref()
        .and_then(|state| state.results.get(1))
        .map(|hit| hit.page)
        .expect("there is a second hit");
    assert!(app.search_keyboard_key(Key::Down));
    assert!(app.search_keyboard_key(Key::Ok));
    assert_eq!(app.screen(), Screen::Reader);
    assert_eq!(app.current_page(), target);
}

#[test]
fn the_results_window_follows_the_focus() {
    let mut app = ReaderApp::new(FileSystem::new(1024, 4), Dimensions::new(600, 800));
    assert!(app.go_to_screen(Screen::Search));
    let total = 30usize;
    if let Some(state) = &mut app.search {
        state.results = (0..total)
            .map(|page| PageHit {
                page,
                text: String::from("a hit"),
            })
            .collect();
        state.submitted = true;
        state.focus = total - 1;
    }
    let (first, count) = app.search_window();
    assert!(
        count > 0 && count < total,
        "the window is smaller than the list: {count}"
    );
    assert_eq!(first + count, total, "the last hit ends the window");
    assert!(
        first < total && total - 1 < first + count,
        "the focused hit is inside the window"
    );
}

#[test]
fn the_library_draws_its_books() {
    let app = app_with_books(3);
    let frame = app.render_to_frame();
    let layout = panel_layout(Screen::Library);
    let panel = layout
        .panels
        .iter()
        .find(|p| p.panel == Panel::DocumentList)
        .unwrap()
        .rect;
    let mut ink = 0;
    for y in panel.y..panel.y + panel.height {
        for x in panel.x..panel.x + panel.width {
            if frame.get(Point::new(x, y)) != Some(Gray::WHITE) {
                ink += 1;
            }
        }
    }
    assert!(
        ink > 300,
        "the library panel is nearly empty: {ink} ink pixels"
    );
}

#[test]
fn the_focused_row_is_inverted() {
    let app = app_with_books(3);
    let frame = app.render_to_frame();
    let rect = app
        .list_rect(Screen::Library)
        .expect("the library has a list");
    // The first row is focused: its fill is ink. The fill starts at
    // rect.x + 4 (the kit's inset); x + 6 is inside it and left of the
    // label's first glyph.
    assert_eq!(
        frame.get(Point::new(rect.x + 6, rect.y + 4)),
        Some(Gray::BLACK),
        "the focused row is not inverted"
    );
    // The second row is not focused: its background is paper.
    assert_eq!(
        frame.get(Point::new(
            rect.x + 6,
            rect.y + texet_ui_kit::ROW_HEIGHT + 4
        )),
        Some(Gray::WHITE),
        "an unfocused row is inverted"
    );
}

#[test]
fn a_tap_opens_the_book_under_the_finger() {
    let mut app = app_with_books(6);
    let rect = app
        .list_rect(Screen::Library)
        .expect("the library has a list");
    let row = 4;
    let y = rect.y + row * texet_ui_kit::ROW_HEIGHT + texet_ui_kit::ROW_HEIGHT / 2;
    assert!(app.handle(Input::Pointer { x: rect.x + 50, y }));
    assert_eq!(app.open_book(), Some("book-4.txt"));
    assert_eq!(app.screen(), Screen::Reader);
}

#[test]
fn a_tap_on_a_setting_moves_the_focus() {
    let mut app = app_with_books(1);
    assert!(app.go_to_screen(Screen::Settings));
    let rect = app
        .list_rect(Screen::Settings)
        .expect("the settings have a list");
    let y = rect.y + 2 * texet_ui_kit::ROW_HEIGHT + texet_ui_kit::ROW_HEIGHT / 2;
    assert!(app.handle(Input::Pointer { x: rect.x + 50, y }));
    assert_eq!(app.navigator().focus(), 2);
    assert_eq!(app.screen(), Screen::Settings);
}

#[test]
fn a_tap_below_the_last_row_opens_nothing() {
    let mut app = app_with_books(2);
    let rect = app
        .list_rect(Screen::Library)
        .expect("the library has a list");
    // The panel is tall enough for ten rows; two books leave the rest
    // blank. A finger in the blank space is not a book.
    let y = rect.y + 5 * texet_ui_kit::ROW_HEIGHT + 4;
    assert!(!app.handle(Input::Pointer { x: rect.x + 50, y }));
    assert_eq!(app.screen(), Screen::Library);
}

#[test]
fn the_status_bar_carries_the_screen_the_page_and_the_count() {
    let mut app = app_with_books(3);
    let bar = app.status_bar(Screen::Library);
    assert_eq!(bar.left, "БИБЛИОТЕКА");
    assert_eq!(bar.right, "1/3");
    app.open("book-0.txt").expect("the first book opens");
    let bar = app.status_bar(Screen::Reader);
    assert_eq!(bar.left, "ЧТЕНИЕ");
    let pages = app.page_count();
    assert!(
        bar.center.starts_with(&format!("1/{pages} ")),
        "the page is not in the status: {:?}",
        bar.center
    );
    assert!(bar.center.ends_with('%'), "the percentage is missing");
    assert_eq!(bar.right, "book-0.txt");
}

#[test]
fn the_reader_status_reaches_one_hundred_percent_on_the_last_page() {
    let mut app = menu_app();
    app.open("book.md").expect("the book opens");
    let last = app.page_count() - 1;
    assert!(app.go_to_page(last));
    let bar = app.status_bar(Screen::Reader);
    assert!(
        bar.center.contains("100%"),
        "the last page is not 100 %: {:?}",
        bar.center
    );
}

#[test]
fn changing_the_size_relayouts_the_book_without_leaving_settings() {
    let mut app = app_with_books(1);
    app.open("book-0.txt").expect("the book opens");
    let before = app.render_to_frame();
    assert!(app.go_to_screen(Screen::Settings));
    assert!(app.handle(Input::Key(Key::Ok)));
    assert_eq!(
        app.settings().size,
        texet_text_layout::settings::TextSize::Large
    );
    assert_eq!(app.state().settings.size, app.settings().size);
    assert_eq!(app.screen(), Screen::Settings);
    assert_eq!(app.open_book(), Some("book-0.txt"));
    assert!(app.handle(Input::Key(Key::Back)));
    assert_eq!(app.screen(), Screen::Reader);
    assert_ne!(
        before.data(),
        app.render_to_frame().data(),
        "the page did not change with the text size"
    );
}

#[test]
fn the_margin_and_leading_ladders_wrap() {
    assert_eq!(next_margin(16), 24);
    assert_eq!(next_margin(24), 32);
    assert_eq!(next_margin(32), 16);
    assert_eq!(next_margin(40), 16);
    assert_eq!(next_leading(2), 4);
    assert_eq!(next_leading(4), 6);
    assert_eq!(next_leading(6), 2);
    assert_eq!(next_leading(0), 2);
}

/// A book with two headings on different pages, for the contents menu.
fn menu_app() -> ReaderApp {
    let mut fs = FileSystem::new(128 * 1024, 8);
    let mut text = String::from("# Chapter one\n\n");
    for index in 0..40 {
        text.push_str(&format!(
            "The first chapter's paragraph {index} has enough words to fill a line of the page.\n\n"
        ));
    }
    text.push_str("# Chapter two\n\n");
    for index in 0..40 {
        text.push_str(&format!(
            "The second chapter's paragraph {index} has enough words to fill a line of the page.\n\n"
        ));
    }
    fs.write("book.md", text.as_bytes()).unwrap();
    ReaderApp::new(fs, Dimensions::new(600, 800))
}

fn page_centre() -> (u32, u32) {
    let layout = panel_layout(Screen::Reader);
    let page = layout
        .panels
        .iter()
        .find(|p| p.panel == Panel::Page)
        .expect("the reader has a page panel")
        .rect;
    (page.x + page.width / 2, page.y + page.height / 2)
}

#[test]
fn a_tap_in_the_middle_opens_the_contents() {
    let mut app = menu_app();
    app.open("book.md").expect("the book opens");
    assert!(!app.contents().is_empty(), "the fixture has headings");
    let before = app.render_to_frame();
    let (x, y) = page_centre();
    assert!(app.handle(Input::Pointer { x, y }));
    assert!(app.menu.is_some());
    assert_ne!(
        before.data(),
        app.render_to_frame().data(),
        "the menu must be drawn over the page"
    );
}

#[test]
fn the_menu_jumps_to_the_chapter_it_names() {
    let mut app = menu_app();
    app.open("book.md").expect("the book opens");
    let contents = app.contents();
    assert!(contents.len() >= 2, "the fixture has two chapters");
    let target = contents[1].page.expect("the heading has a page") as usize;
    assert!(target > 0, "the second chapter starts after page one");
    let (x, y) = page_centre();
    app.handle(Input::Pointer { x, y });
    // The focus starts on the first entry; the second is the chapter.
    app.handle(Input::Key(Key::Down));
    assert!(app.handle(Input::Key(Key::Ok)));
    assert!(app.menu.is_none());
    assert_eq!(app.current_page(), target);
}

#[test]
fn the_close_row_closes_the_menu_without_turning_the_page() {
    let mut app = menu_app();
    app.open("book.md").expect("the book opens");
    let page = app.current_page();
    let (x, y) = page_centre();
    app.handle(Input::Pointer { x, y });
    let last = app
        .menu_list()
        .expect("the book has a menu")
        .len()
        .saturating_sub(1);
    app.menu = Some(MenuState { focus: last });
    assert!(app.handle(Input::Key(Key::Ok)));
    assert!(app.menu.is_none());
    assert_eq!(app.current_page(), page);
}

#[test]
fn the_menu_closes_with_back_or_a_tap_outside() {
    let mut app = menu_app();
    app.open("book.md").expect("the book opens");
    let (x, y) = page_centre();
    app.handle(Input::Pointer { x, y });
    assert!(app.handle(Input::Key(Key::Back)));
    assert!(app.menu.is_none());
    app.handle(Input::Pointer { x, y });
    assert!(app.handle(Input::Pointer { x: 5, y: 5 }));
    assert!(app.menu.is_none());
}

#[test]
fn the_menu_lists_the_chapters_and_a_close_row() {
    let mut app = menu_app();
    app.open("book.md").expect("the book opens");
    let (x, y) = page_centre();
    app.handle(Input::Pointer { x, y });
    let list = app.menu_list().expect("the menu has rows");
    assert_eq!(list.rows.first().unwrap().label, "Добавить закладку");
    assert_eq!(list.rows[1].label, "Заметка");
    assert_eq!(list.rows[2].label, "Поиск по книге");
    assert_eq!(list.rows.last().unwrap().label, "Закрыть");
    assert!(
        list.rows
            .iter()
            .any(|row| row.label.contains("Chapter one")),
        "the contents are not in the menu"
    );
}

#[test]
fn the_menu_bookmarks_the_page() {
    let mut app = menu_app();
    app.open("book.md").expect("the book opens");
    app.go_to_page(2);
    let (x, y) = page_centre();
    app.handle(Input::Pointer { x, y });
    // The menu opens on the first chapter; the bookmark row is three
    // rows above it (NOTE and SEARCH sit between).
    app.handle(Input::Key(Key::Up));
    app.handle(Input::Key(Key::Up));
    app.handle(Input::Key(Key::Up));
    assert!(app.handle(Input::Key(Key::Ok)));
    assert!(app.menu.is_none());
    let marks = app.state().bookmarks("book.md");
    assert_eq!(marks.len(), 1);
    assert_eq!(marks[0].page, 2);
}

#[test]
fn the_notes_screen_lists_a_bookmark_and_jumps_to_it() {
    let mut app = menu_app();
    app.open("book.md").expect("the book opens");
    app.go_to_page(3);
    let (x, y) = page_centre();
    app.handle(Input::Pointer { x, y });
    app.handle(Input::Key(Key::Up));
    app.handle(Input::Key(Key::Up));
    app.handle(Input::Key(Key::Up));
    app.handle(Input::Key(Key::Ok));
    assert_eq!(app.state().bookmarks("book.md").len(), 1);

    assert!(app.go_to_screen(Screen::Notes));
    let list = app.list_for(Screen::Notes).expect("the notes list exists");
    assert_eq!(list.rows.len(), 1);
    assert!(
        list.rows[0].label.contains("book.md"),
        "the note does not name its book: {:?}",
        list.rows[0].label
    );
    let rect = app.list_rect(Screen::Notes).expect("the notes panel");
    assert!(app.handle(Input::Pointer {
        x: rect.x + 30,
        y: rect.y + 30,
    }));
    assert_eq!(app.screen(), Screen::Reader);
    assert_eq!(app.current_page(), 3);
}

#[test]
fn the_settings_screen_shows_the_values() {
    let mut app = app_with_books(1);
    assert!(app.go_to_screen(Screen::Settings));
    let frame = app.render_to_frame();
    let layout = panel_layout(Screen::Settings);
    let panel = layout
        .panels
        .iter()
        .find(|p| p.panel == Panel::SettingRow)
        .unwrap()
        .rect;
    let mut ink = 0;
    for y in panel.y..panel.y + panel.height {
        for x in panel.x..panel.x + panel.width {
            if frame.get(Point::new(x, y)) != Some(Gray::WHITE) {
                ink += 1;
            }
        }
    }
    assert!(
        ink > 300,
        "the settings panel is nearly empty: {ink} ink pixels"
    );
}

#[test]
fn the_reader_status_shows_the_page_number() {
    let mut app = app();
    app.open("book.txt").unwrap();
    let frame = app.render_to_frame();
    let header = panel_layout(Screen::Reader).panels[0].rect;
    let mut white = 0;
    for y in header.y..header.y + header.height {
        for x in header.x..header.x + header.width {
            if frame.get(Point::new(x, y)) == Some(Gray::WHITE) {
                white += 1;
            }
        }
    }
    assert!(
        white > 20,
        "the status line has no text: {white} paper pixels"
    );
}
