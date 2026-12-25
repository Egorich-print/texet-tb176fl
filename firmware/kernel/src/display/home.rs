use super::*;

// Diagnostic 40-column marker grid on the current window row stride; stretch the row axis for v101.
#[cfg(feature = "ui-frame")]
fn marker400(data: &mut [u8], tall: bool) -> bool {
    let row_bytes = (SCAN_ROWS as usize) / 2;
    let height = if tall { 25 } else { 20 };
    if row_bytes < 40 || data.len() != (PANEL_WIDTH as usize) * row_bytes {
        return false;
    }
    for (y, row) in data.chunks_exact_mut(row_bytes).enumerate() {
        for x in 0..40usize {
            let cell = &mut row[x * row_bytes / 40..(x + 1) * row_bytes / 40];
            let n = ((40 * (y / height) + x + 1) as u16).wrapping_mul(40503);
            let bit = (n ^ (n >> 7)).wrapping_mul(25173) >> 15;
            cell.fill(if bit == 0 { 0 } else { 255 });
        }
    }
    texet_platform_rk29::waveform::crc32_vendor(data)
        == if tall { 0xE592_4A08 } else { 0xE855_2BE4 }
}

#[cfg(all(test, feature = "ui-frame"))]
#[test]
fn marker400_matches_offline_grid() {
    let row_bytes = (SCAN_ROWS as usize) / 2;
    let mut data = std::vec![0x55; (PANEL_WIDTH as usize) * row_bytes];
    let short_len = data.len() - 1;
    assert!(!marker400(&mut data[..short_len], false));
    assert!(data.iter().all(|&b| b == 0x55));
    assert!(marker400(&mut data, false));
    let original = data.clone();
    assert!(marker400(&mut data, true));
    for (y, row) in data.chunks_exact(row_bytes).enumerate() {
        assert_eq!(
            row,
            original
                .chunks_exact(row_bytes)
                .nth(y / 25 * 20)
                .expect("row in range")
        );
    }
    assert!(data.iter().all(|&b| b == 0 || b == 255));
}

impl<'a, H> PanelRun<'a, H>
where
    H: EbcHal<Error: core::fmt::Debug> + HalView,
{
    /// Drives the panel's own **full reset** (mode 5) over the run's two
    /// all-white payloads, before anything is drawn. Nothing is rasterised:
    /// Home is packed into the current payload only **after** it completed.
    /// A failure comes back in [`ResetProbe::failure`] and blocks Home.
    #[cfg(feature = "ui-frame")]
    pub(super) fn reset_panel<P: PreFrame>(&mut self, prepare: &mut P) -> Option<ResetProbe> {
        if self.drive_kind != PanelDrive::Mmio {
            return None;
        }
        let PanelRun {
            compositor, images, ..
        } = self;
        // **The pair the reset is pointed at.** On the board they are the two
        // payloads' own addresses, and the driver's pair validation covers the
        // very buffers Home then gets. The host heap is not the board's RAM:
        // its addresses are refused by that same validation, so the recorded
        // run uses the stand-in pair inside the RAM window — the loop that
        // runs between the writes is the driver's either way.
        #[cfg(feature = "panel-hw")]
        let (previous, current) = images.addresses();
        #[cfg(not(feature = "panel-hw"))]
        let (previous, current) = (HOST_RESET_PREVIOUS, HOST_RESET_CURRENT);
        // **What the reset is about to drive.** Both payloads must be white
        // here — the factory's pool fill — because the reset runs them over
        // the glass. The CRCs go on the console so a capture can say whether
        // a second experiment started from a clean pair or carried the first
        // one's page into the reset.
        let (previous_bytes, current_bytes) = images.slices();
        let pair = (
            texet_platform_rk29::waveform::crc32_vendor(previous_bytes),
            texet_platform_rk29::waveform::crc32_vendor(current_bytes),
        );
        say(&format!(
            "panel: reset pair crc_prev=0x{:08X} crc_cur=0x{:08X}",
            pair.0, pair.1
        ));
        let Some(phases) = prepare.reset_phases(RESET_MODE_ID) else {
            return Some(ResetProbe {
                pages: Vec::new(),
                driven: false,
                geometry: None,
                failure: Some(String::from("no reset table at this temperature")),
                pair: Some(pair),
            });
        };
        let phases = phases as u32;
        let mut pages: Vec<u32> = Vec::new();
        say(&format!(
            "panel: reset start mode={} phases={phases} prev=0x{previous:08X} cur=0x{current:08X}",
            RESET_MODE_ID
        ));
        use texet_firmware_drivers::PagedStep;
        let mut stage = |step| -> Result<(), &'static str> {
            let page = match step {
                PagedStep::Stage(page) => page,
                PagedStep::BeforeGo { first } => {
                    return prepare.before_go("before reset GO", first);
                }
            };
            let chunks = prepare.stage_page(RESET_MODE_ID, page)?;
            pages.push(chunks);
            say(&format!(
                "panel: reset page={page} chunks={chunks} mode={}",
                RESET_MODE_ID
            ));
            Ok(())
        };
        #[cfg(all(feature = "vcom-held", not(feature = "panel-pair")))]
        if previous_bytes.iter().all(|&b| b == 0xff) {
            compositor.backend_mut().arm_first_white_reset();
            say("panel: OEM white reset both inputs=prev; cur reserved for Home");
        }
        // **The driver's own page loop** — stage, GO, wait, acknowledge, per
        // page — and it is the same code in both builds. What the host lacks
        // is the chip: its HAL records the writes and answers the frame-done
        // wait from the stand-in, so a failed interrupt ends the loop and
        // blocks Home exactly as it does on the board.
        let outcome: Result<(), String> = compositor
            .backend_mut()
            .drive_paged_checked(
                texet_platform_rk29::mode::ModeId::new(RESET_MODE_ID).expect("valid reset mode"),
                previous,
                current,
                phases,
                &mut stage,
            )
            .map_err(|error| format!("{error:?}"));
        if outcome.is_ok() {
            compositor.backend_mut().hal_mut().report_pages("reset");
        }
        // **The premise, read back.** Only a reset that finished every page has
        // programmed these words, and only a read can say whether they are the
        // board's own. A block that answers with zeros was not observable.
        let geometry = if outcome.is_ok() {
            match read_geometry(compositor.backend_mut().hal_mut()) {
                Ok(check) => Some(check),
                Err(_) => Some(GeometryCheck::ReadFailed),
            }
        } else {
            None
        };
        match geometry {
            Some(GeometryCheck::Mismatch {
                offset,
                expected,
                actual,
            }) => say(&format!(
                "panel: geometry after reset=mismatch offset=0x{offset:02X} expected=0x{expected:08X} actual=0x{actual:08X}"
            )),
            Some(check) => say(&format!("panel: geometry after reset={}", check.label())),
            None => {}
        }
        Some(ResetProbe {
            pages,
            driven: cfg!(feature = "panel-hw"),
            geometry,
            failure: outcome.err(),
            pair: Some(pair),
        })
    }

    /// Plans and drives **one** refresh.
    ///
    /// The refresh is **differential** when the plan says so: it then
    /// carries the tone every pixel is in **now** — the run's own history,
    /// the picture the glass is showing (`E-281`) — so the board's own table
    /// leaves the pixels that did not change **alone** (`E-281`, `E-282`).
    /// That is what makes a partial update differential, and what lets a
    /// residual survive it. A **full** refresh ignores the history: it
    /// carries the opposite extreme of every target and moves every pixel.
    /// **The first Home in the factory's own mode.**
    ///
    /// The factory's frame register holds 0xD0030000 -- the op10_a group with
    /// bit 27 cleared, i.e. a mode-1 frame ended by a count -- while this
    /// firmware drives the same LUT row through mode 3 (0xF8030000). The two
    /// share that row and its table -- 54 phases at 22 C in this container --
    /// so the mode is the only variable; the paged form is used because it is
    /// the shape the factory drives a full frame with, and because it keeps
    /// working unchanged if a longer table arrives.
    #[cfg(feature = "ui-frame")]
    pub(super) fn home_in_mode_one<P: PreFrame>(
        &mut self,
        prepare: &mut P,
        reuse_geometry: bool,
    ) -> PanelProbe {
        const MODE_ONE: u8 = 1;
        let drive_kind = self.drive_kind;
        let real_waveform = self.real_waveform;
        let PanelRun {
            compositor, images, ..
        } = self;

        let Some(phases) = prepare.reset_phases(MODE_ONE) else {
            return no_drive(
                drive_kind,
                real_waveform,
                Some(HwReport {
                    mode_id: MODE_ONE,
                    staged_chunks: 0,
                    staged_bytes: 0,
                    table: Default::default(),
                    frame_done: false,
                    refresh_ns: None,
                    message: Some(String::from("no mode-1 table at this temperature")),
                }),
            );
        };
        // The page is the **factory's own mode-1 tiling**, not the mode-3 one.
        //
        // The vendor's producer writes the posted 800x600 surface straight into
        // the slot -- 600 rows of 448 B, 800 px of content and 48 B of pad per
        // row -- and never rotates it; the quarter turn lives in the surface
        // itself (E-353), so the page's column `x` is payload row `599 - x`.
        // Board79 wrote `x` there (a mirror), Board80 wrote 896 rows of 300 B
        // (a shear); this is the first revision with the vendor's own order.
        // A build made with `TEXET_DIAG_PATTERN=diag1` carries the measuring
        // stick instead of the page: the same tiling, four quadrants of known
        // tone, two corner markers and a ruler. The ui build has no such
        // variable set and is unchanged.
        // The diagnostic switch has three settings: `diag1` draws the measuring
        // stick, `paper` and `ink` fill the payload with one tone. `paper` is the
        // control for "is the buffer being read at all": if a payload of pure
        // paper still turns the glass dark, the DSP is not reading this buffer.
        let packed = match option_env!("TEXET_DIAG_PATTERN") {
            // One tone, the whole payload: the control for "is this buffer read".
            Some("paper") => {
                say("panel: mode1 pattern=paper (a payload of pure paper)");
                images.current_mut().fill(0xFF);
                true
            }
            Some("ink") => {
                say("panel: mode1 pattern=ink (a payload of pure ink)");
                images.current_mut().fill(0x00);
                true
            }
            Some("diag1") => {
                say("panel: mode1 pattern=diag1 (the channel is being measured)");
                texet_platform_rk29::ebc::pack_mode1_pattern(
                    PANEL_WIDTH as usize,
                    PANEL_HEIGHT as usize,
                    (SCAN_ROWS / 2) as usize,
                    0xFF,
                    images.current_mut(),
                )
            }
            Some("marker400") => {
                say("panel: mode1 pattern=marker400 (40x30 cells, not Home)");
                marker400(images.current_mut(), false)
            }
            Some("marker425") => {
                say("panel: mode1 pattern=marker425 (40x24 cells, not Home)");
                marker400(images.current_mut(), true)
            }
            Some("colgrad") => {
                say("panel: mode1 pattern=colgrad (the column stride is being read)");
                texet_platform_rk29::ebc::pack_colgrad_pattern(
                    PANEL_WIDTH as usize,
                    PANEL_HEIGHT as usize,
                    (SCAN_ROWS / 2) as usize,
                    0xFF,
                    images.current_mut(),
                )
            }
            _ => {
                let bytes = compositor.frame().data();
                // `TEXET_PACK=rows` lays the page out **row by row**: 800 rows
                // of 300 B and 96 rows of pad -- the window read as 896 lines of
                // 600 pixels. The default is the column-major form
                // `pack_mode1_payload` writes (600 lines of 896 pixels). One
                // variable, decided by a photograph.
                // The switch rides on the variable that is known to reach the
                // compiler: `TEXET_DIAG_PATTERN=rows` keeps the product page and
                // changes only how it is laid into the slot.
                if option_env!("TEXET_DIAG_PATTERN") == Some("rowsdiag") {
                    say(
                        "panel: mode1 pack=rows pattern=rowsdiag (the measuring stick, row by row)",
                    );
                    let frame = compositor.frame_mut();
                    let dims = frame.dims();
                    for y in 0..dims.height {
                        for x in 0..dims.width {
                            let tone = texet_platform_rk29::ebc::diagnostic_grey(
                                x as usize,
                                y as usize,
                                dims.width as usize,
                                dims.height as usize,
                            );
                            frame.set(
                                texet_common::Point::new(x, y),
                                texet_common::Gray(tone * 17),
                            );
                        }
                    }
                    texet_platform_rk29::ebc::pack_image_payload(
                        compositor.frame().data(),
                        PANEL_WIDTH as usize,
                        PANEL_HEIGHT as usize,
                        SCAN_ROWS as usize,
                        0xFF,
                        images.current_mut(),
                    )
                } else if option_env!("TEXET_DIAG_PATTERN") == Some("rows") {
                    say("panel: mode1 pack=rows (896 lines of 600 px)");
                    texet_platform_rk29::ebc::pack_image_payload(
                        bytes,
                        PANEL_WIDTH as usize,
                        PANEL_HEIGHT as usize,
                        SCAN_ROWS as usize,
                        0xFF,
                        images.current_mut(),
                    )
                } else {
                    texet_platform_rk29::ebc::pack_mode1_payload(
                        bytes,
                        PANEL_WIDTH as usize,
                        PANEL_HEIGHT as usize,
                        (SCAN_ROWS / 2) as usize,
                        0xFF,
                        images.current_mut(),
                    )
                }
            }
        };
        if !packed {
            return no_drive(drive_kind, real_waveform, None);
        }
        // **How many passes this frame gets.** One by default. A diagnostic
        // build can ask for more (`TEXET_REPEAT=n`): the same buffers, the same
        // table, the same pair, driven again. If a single 54-phase pass merely
        // under-drives the glass, the page deepens with every pass — and that
        // is a different defect from a wrong layout, decided by one photograph.
        let repeat = match option_env!("TEXET_REPEAT") {
            Some(value) => value.trim().parse::<u32>().unwrap_or(1).clamp(1, 16),
            None => 1,
        };
        if reuse_geometry {
            compositor.backend_mut().arm_geometry_reuse_for_frame();
            say("panel: mode1 reuse verified reset geometry once");
        }
        self.drive_mode_one(prepare, phases as u32, ("home", "before Home GO"), repeat)
    }

    #[cfg(feature = "ui-frame")]
    pub(super) fn drive_mode_one<P: PreFrame>(
        &mut self,
        prepare: &mut P,
        phases: u32,
        (name, before_go): (&str, &'static str),
        repeat: u32,
    ) -> PanelProbe {
        const MODE_ONE: u8 = 1;
        let PanelRun {
            compositor,
            images,
            drive_kind,
            real_waveform,
            words,
            ..
        } = self;
        let (drive_kind, real_waveform, words) = (*drive_kind, *real_waveform, *words);
        // On the board the pair is the payloads' own addresses; the host heap
        // is not the board's RAM, so the recorded run uses the same stand-in
        // pair the reset does -- the driver's validation is the same either way.
        #[cfg(feature = "panel-hw")]
        let (previous, current) = images.addresses();
        #[cfg(not(feature = "panel-hw"))]
        let (previous, current) = (HOST_RESET_PREVIOUS, HOST_RESET_CURRENT);
        compositor.backend_mut().use_image_pair(previous, current);

        let mut pages: Vec<u32> = Vec::new();
        use texet_firmware_drivers::PagedStep;
        let mut stage = |step| -> Result<(), &'static str> {
            let page = match step {
                PagedStep::Stage(page) => page,
                PagedStep::BeforeGo { first } => {
                    return prepare.before_go(before_go, first);
                }
            };
            let chunks = prepare.stage_page(MODE_ONE, page)?;
            pages.push(chunks);
            say(&format!("panel: mode1 page={page} chunks={chunks}"));
            Ok(())
        };
        let trace_start = compositor.backend().hal().trace().len();
        // The one line that makes a capture auditable: the mode, both roles
        // and their physical addresses, the payload's size and stride, a CRC-32
        // of **each DDR buffer** (the vendor's own CRC, and deliberately not the
        // LUT's) and samples at both row starts and the final byte.
        // A reader that only has the UART can tell the two payloads apart.
        {
            let (previous_bytes, current_bytes) = images.slices();
            let stride = SCAN_ROWS as usize / 2;
            let bytes = current_bytes.len();
            let last = bytes - 1;
            let sample = |buffer: &[u8], at: usize| u32::from(buffer[at]);
            say(&format!(
                "panel: {name} mode={MODE_ONE} phases={phases} rows={PANEL_WIDTH} stride={stride} bytes={bytes} prev=0x{previous:08X} cur=0x{current:08X} crc_prev=0x{:08X} crc_cur=0x{:08X} prev[0,{stride},{last}]={:02X}/{:02X}/{:02X} cur[0,{stride},{last}]={:02X}/{:02X}/{:02X} reg24=prev reg28=cur",
                texet_platform_rk29::waveform::crc32_vendor(previous_bytes),
                texet_platform_rk29::waveform::crc32_vendor(current_bytes),
                sample(previous_bytes, 0),
                sample(previous_bytes, stride),
                sample(previous_bytes, last),
                sample(current_bytes, 0),
                sample(current_bytes, stride),
                sample(current_bytes, last),
            ));
        }
        let mut outcome = Ok(());
        for pass in 0..repeat {
            if pass > 0 {
                say(&format!("panel: {name} pass {pass} of {repeat}"));
            }
            #[cfg(feature = "vcom-held")]
            compositor
                .backend_mut()
                .hal_mut()
                .pace_home(matches!(name, "home" | "pair-b") && phases == 54 && repeat == 1);
            outcome = compositor.backend_mut().drive_paged_checked(
                texet_platform_rk29::mode::ModeId::new(MODE_ONE).expect("mode 1 is a valid id"),
                previous,
                current,
                phases,
                &mut stage,
            );
            #[cfg(feature = "vcom-held")]
            compositor.backend_mut().hal_mut().pace_home(false);
            if outcome.is_err() {
                break;
            }
            compositor.backend_mut().hal_mut().report_pages(name);
        }
        let writes = compositor.backend().hal().trace()[trace_start..].to_vec();
        let refresh_ns = compositor.backend().hal().frame_duration_ns();
        let table = prepare.staged_fingerprint().unwrap_or_default();
        let done = outcome.is_ok();
        if let Err(error) = &outcome {
            say(&format!("panel: {name} mode=1 failed: {error:?}"));
        } else if drive_kind == PanelDrive::Mmio {
            // Post-DONE register values, not proof of what DMA fetched during scan.
            let hal = compositor.backend_mut().hal_mut();
            let a = hal.read_reg(regs::IMAGE_ADDR).ok();
            let b = hal.read_reg(regs::IMAGE_ADDR_2).ok();
            let matched = a == Some(previous) && b == Some(current);
            let irq = hal.frame_irq();
            let polls = hal.frame_polls();
            say(&format!(
                "panel: {name} post-DONE reg24={a:X?} reg28={b:X?} pair_match={matched} pre_ack_irq={irq:X?} polls={polls:?}"
            ));
        }
        PanelProbe {
            mode: Some(RefreshMode::Full),
            writes,
            status: regs::IRQ_FRAME_DONE,
            sequence_ok: done,
            words: words as u32,
            width: PANEL_WIDTH,
            height: PANEL_HEIGHT,
            image_address_ok: true,
            code_bytes: 0,
            phases,
            moved_pixels: 0,
            window_word: texet_platform_rk29::ebc::WinDsp::tb176fl().registers()[2].1,
            real_waveform,
            drive: drive_kind,
            hw: if drive_kind == PanelDrive::Mmio {
                Some(HwReport {
                    mode_id: MODE_ONE,
                    staged_chunks: pages.iter().sum(),
                    staged_bytes: pages.iter().sum::<u32>() * 64,
                    table,
                    frame_done: done,
                    refresh_ns,
                    message: outcome.err().map(|error| format!("{error:?}")),
                })
            } else {
                None
            },
        }
    }
}
