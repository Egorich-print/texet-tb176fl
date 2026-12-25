use super::*;

impl<'a, H> PanelRun<'a, H>
where
    H: EbcHal<Error: core::fmt::Debug> + HalView,
{
    pub(super) fn refresh<P: PreFrame>(
        &mut self,
        prepare: &mut P,
        intent: RefreshIntent,
    ) -> PanelProbe {
        // **Taken before anything that can fail.** The grant belongs to this
        // attempt: a plan that does not fit, a transform that refuses or a
        // packer that rejects drops it with the attempt.
        let reuse_geometry = self.compositor.backend_mut().take_geometry_reuse();
        // **The factory's own mode for the full frame.** See home_in_mode_one.
        #[cfg(feature = "ui-frame")]
        if intent == RefreshIntent::Quality {
            return self.home_in_mode_one(prepare, reuse_geometry);
        }
        // The frame is packed into the source window and transformed into the
        // EBC's image buffer — the factory's chain, in the factory's order — and
        // only then is the panel driven.
        //
        // The frame is **not** copied: the compositor's own frame is what is
        // transformed, and the backend is borrowed immutably while it is. The
        // copy this used to make was 240 KB per refresh, on a heap whose
        // allocator never frees.
        let plan = self.compositor.plan(intent);
        // The lane array is one word per source word, one nibble per pixel.
        //
        // The board's own tables are indexed by **(target grey, the tone the
        // pixel is in now)** (`E-281`), and the imbalance of the two
        // polarities says where the drive cancels out: on the `0xD1` GC16 row
        // it cancels out **on the diagonal** (`E-282`) — a pixel already at its
        // target is not moved.
        //
        // The **zero** array this replaces was not a neutral placeholder: it
        // carries every pixel in lane 0, and lane 0 *is* the diagonal for a
        // black target — so every black pixel of the image got **no drive at
        // all** (`E-280`), and the panel would have been told to lighten the
        // whites and nothing else. The image would have come out half-drawn.
        //
        // A full refresh therefore carries the **opposite extreme** of each
        // target — the strongest drive the table has, and the only one that
        // moves every pixel. A differential refresh carries the page's
        // *previous* tone, and that needs the page's history: without it the
        // driver **refuses** rather than guess.
        //
        // The array goes into the run's own buffer: the heap never frees, and
        // a lane array per refresh would be 240 KB that stays gone for good.
        if !texet_firmware_drivers::lane_array_into(
            self.compositor.frame(),
            plan.mode,
            Some(&self.previous_frame),
            &mut self.lane_buffer,
        ) {
            return no_drive(self.drive_kind, self.real_waveform, None);
        }
        let transformed = self.compositor.backend().transform(
            self.compositor.frame(),
            &self.lane_buffer,
            &mut self.source_window,
            &mut self.code_buffer,
            &plan,
        );
        if !transformed {
            // The driver's own refusal: the frame did not fit, or the mode has no
            // waveform. Nothing is driven in that case.
            return no_drive(self.drive_kind, self.real_waveform, None);
        }

        // --- the mode-3 pair: two 4-bpp frames -----------------------------
        //
        // Mode 3 is not the transform's path (report §15). It reads the
        // **previous** and **current** 4-bpp frames and applies the LUT staged
        // in the aperture. The frame is already Gray4 — two pixels per byte,
        // the even one low — which is the payload's own layout; the rows the
        // panel does not scan stay white, as the factory's pool is.
        {
            // The payload is **not** the frame: it is the factory's column-major
            // 600 × 448 frame — one row per page column, 800 pixels along the
            // row and 96 px of pad (report §16). Copying the page straight in
            // is what Board74 did, and it is why only a strip of it landed.
            // No copy: the frame is borrowed, the payload written in place.
            // A `to_vec` here would be another 240 KB on a heap that never
            // frees, per refresh.
            let bytes = self.compositor.frame().data();
            let packed = texet_platform_rk29::ebc::pack_image_payload(
                bytes,
                PANEL_WIDTH as usize,
                PANEL_HEIGHT as usize,
                SCAN_ROWS as usize,
                0xFF,
                self.images.current_mut(),
            );
            if !packed {
                return no_drive(self.drive_kind, self.real_waveform, None);
            }
            let (previous, current) = self.images.addresses();
            self.compositor
                .backend_mut()
                .use_image_pair(previous, current);
        }

        // --- the frame's ending --------------------------------------------------
        //
        // The factory's rule is a **runtime** one: the number of 64-byte chunks
        // it staged into the EBC's own memory decides which of its two endings it
        // writes — the whole-page form (`0x3C = 0x8028`, `0x00 = 0xFC` then
        // `0xFD`) when a whole page went in, the count form
        // (`0x3C = (count << 9) | 0x28`, `0x00 = ((count - 1) << 2) & 0xFF` then
        // that word with bit 0 set) when a short tail did. The factory writes
        // the `REG 0x00` word **twice**, the first time with bit 0 clear
        // (`crates/platform-rk29/src/ebc.rs`, `FrameTail`;
        // `research/eink/EBC-FRAME-ENDING.md`, `E-269`). The count comes from the
        // preparation: on the board, from the phase table that was actually
        // staged; on the host, from the vendor's own phase count.
        let Some(mode_id) = mode_id_for(plan.mode) else {
            return no_drive(
                self.drive_kind,
                self.real_waveform,
                Some(HwReport {
                    mode_id: 0,
                    staged_chunks: 0,
                    staged_bytes: 0,
                    table: Default::default(),
                    frame_done: false,
                    refresh_ns: None,
                    message: Some(String::from("the refresh mode has no vendor mode id")),
                }),
            );
        };
        // **How much of the picture the table predicts the refresh moves.**
        //
        // The board's own table says which pixels a refresh is supposed to
        // move: where the drive balances out, the pixel keeps its tone —
        // ghost included — so a refresh that changes little is predicted to
        // move few pixels (`E-282`). The full refresh carries the opposite
        // extreme of every target, so its prediction is the whole picture.
        //
        // This is a **prediction from the mask**, not evidence about the
        // glass (§135): board70 printed 480000/480000 and moved no ink at
        // all. What the glass did is the photograph's answer, and the byte
        // report below is what the EBC was actually handed.
        // The prediction is about the **picture**, so it counts the panel's
        // own rows: the window is taller (896 rows against 800), and the extra
        // rows carry no picture at all.
        let source = self.source_window.window();
        let panel_words = source_words(PANEL_WIDTH, PANEL_HEIGHT) as usize;
        let moved_pixels = waveform::moved_pixels(
            &source[..panel_words],
            &self.lane_buffer[..panel_words],
            mode_id,
        );

        let staged = match prepare.prepare(mode_id) {
            Ok(count) => count,
            Err(message) => {
                return no_drive(
                    self.drive_kind,
                    self.real_waveform,
                    Some(HwReport {
                        mode_id,
                        staged_chunks: 0,
                        staged_bytes: 0,
                        table: Default::default(),
                        frame_done: false,
                        refresh_ns: None,
                        message: Some(String::from(message)),
                    }),
                );
            }
        };
        // The table's own content — what actually went into the EBC's memory.
        // The count above says how much; this says what.
        let table = prepare.staged_fingerprint().unwrap_or_default();
        self.compositor
            .backend_mut()
            .set_frame_tail(FrameTail::Count(staged.max(1)));

        // Drive: the compositor's own refresh, with the panel as the backend.
        //
        // The HAL's trace is **cumulative** — it holds every write since the
        // run began — so the writes of *this* refresh are the ones after the
        // mark. Without the mark the second refresh would be checked against
        // the first one's sequence.
        // **The second half of the premise.** The reset said these words are
        // the board's own; this says they still are, immediately before the
        // frame that would keep them. Only an equal reading may skip the
        // writes, and an unreadable one simply does not take the experiment.
        let mut geometry_reused = false;
        if reuse_geometry {
            let check = match read_geometry(self.compositor.backend_mut().hal_mut()) {
                Ok(check) => check,
                Err(_) => GeometryCheck::ReadFailed,
            };
            match check {
                GeometryCheck::Equal => {
                    self.compositor.backend_mut().arm_geometry_reuse_for_frame();
                    geometry_reused = true;
                    say("panel: geometry=reused");
                }
                GeometryCheck::Mismatch {
                    offset,
                    expected,
                    actual,
                } => {
                    say(&format!(
                        "panel: geometry mismatch before the frame offset=0x{offset:02X} expected=0x{expected:08X} actual=0x{actual:08X}"
                    ));
                    say("panel: geometry: Home was not driven");
                    return no_drive(
                        self.drive_kind,
                        self.real_waveform,
                        Some(HwReport {
                            mode_id,
                            staged_chunks: staged,
                            staged_bytes: staged * 64,
                            table,
                            frame_done: false,
                            refresh_ns: None,
                            message: Some(String::from(
                                "the geometry read back wrong before the frame",
                            )),
                        }),
                    );
                }
                GeometryCheck::ReadFailed => {
                    say("panel: geometry=read-failed before the frame");
                    say("panel: geometry: Home was not driven");
                    return no_drive(
                        self.drive_kind,
                        self.real_waveform,
                        Some(HwReport {
                            mode_id,
                            staged_chunks: staged,
                            staged_bytes: staged * 64,
                            table,
                            frame_done: false,
                            refresh_ns: None,
                            message: Some(String::from(
                                "the geometry could not be read before the frame",
                            )),
                        }),
                    );
                }
                GeometryCheck::Unmeasured => {
                    say("panel: geometry=not-measured: the ten writes stay");
                }
            }
        }
        let trace_start = self.compositor.backend().hal().trace().len();
        // **What the EBC will actually read.**
        //
        // `moved_pixels` above is a **prediction** from the mask: it says
        // what the codes *should* be. This says what they **are** — the
        // address the EBC is handed, how many bytes the frame uses, how many
        // of them are non-zero, and a hash. But a non-zero count only says
        // the buffer is not empty (§135): board70 staged a factory-identical
        // table (nz=3361, crc=0x0aac1d35), completed the frame, and still
        // moved no ink. The observation of the glass is the photograph's.
        let driven = self.compositor.refresh(intent);
        // Always: an unspent frame grant must not survive the frame it was
        // armed for, whatever that frame did.
        self.compositor.backend_mut().disarm_geometry_reuse();
        // **What the EBC will read**, measured **after** the driver filled it.
        //
        // The order matters and an earlier revision of this line got it wrong:
        // the buffer is empty until `refresh` fills it, so a reading taken
        // before the call would always say zero and would "prove" the
        // empty-buffer hypothesis out of its own timing. Read after the
        // refresh, the number is a fact about the frame that was just queued.
        let used = (self.words * usize::from(plan.mechanism.phases)).min(self.code_buffer.len());
        let codes = self.code_buffer.codes_slice();
        let nonzero = codes[..used].iter().filter(|byte| **byte != 0).count();
        let fingerprint = texet_platform_rk29::waveform::fingerprint(&codes[..used]);
        say(&format!(
            "panel: codes addr=0x{:08X} bytes={used} nonzero={nonzero} crc=0x{:08X}",
            self.code_buffer.address(),
            fingerprint.crc
        ));
        let writes = self.compositor.backend().hal().trace()[trace_start..].to_vec();
        // The status the driver saw is the frame-done bit the factory's IRQ
        // handler acks; the HAL reports it directly.
        // **Read the EBC back.** Every write above was reported as taken; that
        // is a claim about the bus, not about the chip's state after the frame
        // ran. `TOP_CTRL` says whether the GO bit is still set (a frame that
        // never started), `SCAN_CTRL`/`DSP_CTRL` whether the scan and the DSP
        // are enabled at all, and `IRQ_STATUS` what the frame's end left there.
        let (top, scan, dsp, irq, img_a, img_b) = {
            let hal = self.compositor.backend_mut().hal_mut();
            (
                hal.read_reg(regs::TOP_CTRL).unwrap_or(0),
                hal.read_reg(regs::SCAN_CTRL).unwrap_or(0),
                hal.read_reg(regs::DSP_CTRL).unwrap_or(0),
                hal.read_reg(regs::IRQ_STATUS).unwrap_or(0),
                hal.read_reg(regs::IMAGE_ADDR).unwrap_or(0),
                hal.read_reg(regs::IMAGE_ADDR_2).unwrap_or(0),
            )
        };
        // The address the chip was **given** is printed beside the address the
        // buffer actually has: if the two differ, the frame was read from
        // somewhere else, which explains `frame=done` and a glass that never
        // moves without any need for an analogue fault.
        // How many polls the wait took. Beside the status word, this is what
        // tells a frame that really lasted that long from a wait that ran out
        // its bound: the first carries its own count, the second sits on the
        // limit. Board65's 155 s had no such number and could not be read.
        let polls = {
            let hal = self.compositor.backend().hal();
            let count = match hal.frame_polls() {
                Some(count) => alloc::format!("{count}"),
                None => alloc::string::String::from("none"),
            };
            // The wait's own duration, measured by the kernel's clock. Beside
            // the count it says **when** the wait ended, not merely that it
            // did: 155 s with a count of 400 000 000 is a bound, 155 s with a
            // count of 4 000 is a real frame.
            let ns = match hal.frame_duration_ns() {
                Some(ns) => alloc::format!("{ns}"),
                None => alloc::string::String::from("none"),
            };
            alloc::format!("{count} ns={ns}")
        };
        say(&format!(
            "panel: ebc top=0x{top:08X} scan=0x{scan:08X} dsp=0x{dsp:08X} irq=0x{irq:08X} img=0x{img_a:08X}/0x{img_b:08X} buffer=0x{:08X} wait={polls}",
            self.code_buffer.address()
        ));
        let irq_status = regs::IRQ_FRAME_DONE;

        // What the hardware reported — only when the panel was really driven.
        //
        // The **duration** is the frame's own: the wait for the frame-done bit,
        // measured by the kernel's clock (`TimedHal`). It is `None` when the
        // kernel had no time base — never a zero.
        let refresh_ns = self.compositor.backend().hal().frame_duration_ns();
        let hw = if self.drive_kind == PanelDrive::Mmio {
            Some(HwReport {
                mode_id,
                staged_chunks: staged,
                staged_bytes: staged * 64,
                table,
                frame_done: driven.is_ok(),
                refresh_ns,
                message: driven.err().map(|error| format!("{error:?}")),
            })
        } else {
            None
        };

        PanelProbe {
            mode: Some(plan.mode),
            sequence_ok: {
                let addresses = if plan.mode == RefreshMode::Full {
                    let (previous, current) = self.images.addresses();
                    ImageAddresses::Pair(previous, current)
                } else {
                    ImageAddresses::Single(self.code_buffer.address())
                };
                // The shortened form is accepted **only** for the frame that
                // actually took the grant; every other frame is judged by the
                // factory's full 31-write sequence.
                if geometry_reused {
                    is_factory_sequence_reusing_geometry(&writes, addresses)
                } else {
                    is_factory_sequence(&writes, addresses)
                }
            },
            writes,
            status: irq_status,
            words: self.words as u32,
            width: PANEL_WIDTH,
            height: PANEL_HEIGHT,
            image_address_ok: image_address_is_in_ram(
                self.code_buffer.address(),
                crate::heap::heap_base() as u32,
                (crate::heap::heap_end() - crate::heap::heap_base()) as u32,
            ),
            // The bytes **this** refresh used: one per source word, per
            // phase. The buffer is bigger — it is sized for the panel's
            // longest table — and the fast monochrome pass writes only its
            // own ten phases into it (`E-280`).
            code_bytes: (self.words * usize::from(plan.mechanism.phases)) as u32,
            // The phases the **plan** ran, not the ones the buffer is sized
            // for: the fast monochrome pass runs ten of the buffer's fifty-four
            // (`E-280`), and the per-phase price is the ratio of the frame's
            // own duration to the phases it really ran.
            phases: plan.mechanism.phases as u32,
            moved_pixels,
            window_word: WinDsp::tb176fl().registers()[2].1,
            real_waveform: self.real_waveform,
            drive: self.drive_kind,
            hw,
        }
    }
}
