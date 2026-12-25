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

    let bytes = std::fs::read(resolve_document("golden-doc.md")).expect("the fixture must load");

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
