# v97 diagnostic report — 2026-12-19 night shift (real Home frame on the glass)

## 1. What was written and verified

| Step | Verdict | Evidence |
|---|---|---|
| Board image built | PASS (2 605 056 B, sha256 `b04c631d…`) | `board/board-image.stamp.json`, `board/our-boot.bin` |
| Backup of the partition before the write | PASS (16 MiB = 16 777 216 B, sha256 `328e4495b1bace2394b0f9b8ba1089eb640156df2d4dd8b40090da403071aaf8`) | `backup/boot-part.bin`; acquisition-time shasum in session snapshot g7 |
| Preflight live read-back | PASS (the whole-partition sha256 printed by the preflight equals the backup dump's) | session snapshot g7 (preflight stdout; no separate log file was kept) |
| Write + loader verify + read-back | PASS (all eight loader rules + digest match) | `evidence/after-write.log` |
| Boot | PASS (boot banner, VCOM 1730 mV, 205 test rows) | `evidence/after-v97.lines` |
| Frame = `home` | PASS (line 82: `win2 0x320`, line 83: `panel drive`) | lines 82–83 |
| Drive path complete | PASS (line 85: `frame=home pair_match=true`) | line 85 |
| White payload proven | PASS (line 86: `cur[0,400,239999]=00/00/FF`) | line 86 |
| CRC attribution | PASS: `crc_prev=D0A5B096` = runtime `crc32_vendor` over the DDR slice (display.rs:1467, golden from the v95 capture); `crc_cur=E13E742D` = the live read-back of the **current Home payload** (samples 00/00/FF — the frame's own ink, not white) | line 84 |
| Optical (glyph crispness, bottom 784–800) | **OPEN — day step** | `HOME-LAYOUT-CHECKLIST.md` |

Ground truth of the geometry on the glass (console): win2 code 0x320 = 800 (H1),
54 phases at 120 000 lines, payload 240 000 B, samples 0x00 / 0x00 / 0xFF.
The old 896 constants are gone from the active Rust/shell code (only
historical notes in `prepared-images.json`, `panel-sequence.txt` and the
`eink-simulator` comments mention them).

### 2.0 Backup-SHA provenance (resolved 2026-12-19 night, cross-review)

Two SHAs were on record for `backup/boot-part.bin` (16 MiB):
`328e4495b1bace2394b0f9b8ba1089eb640156df2d4dd8b40090da403071aaf8` and
`328e449542155428042c3e0338240b812e485205c16c9620f8f6f1a56e815faf`, sharing only
the 8-char prefix `328e4495`. The acquisition-time tool output (session
snapshot g7, 18:45) printed the **first** value twice — once as the shasum of
the dump, once as the preflight's whole-partition sha256 — and the file has
not been touched since (mtime 18:45). The second value first appears in the
later snapshots (g8/g9) together with the registry/STATE transcription, so it
is a **transcription error** of the same hash, not a second dump. The
registry (`prepared-images.json` images[184].write.backup) and `STATE.md` now
carry the acquisition-time value; the corrupted variant is kept here only
as a record of the discrepancy. The copy is **not** used for rollback.

## 2. Open criteria for the optical morning check

1. **Home layout** — all five labels legible at the documented rows
   (ЧАСЫ/ЗАРЯД y96, НЕДАВНИЕ y288, БИБЛИОТЕКА/НАСТРОЙКИ y683, Page at the
   right edge), `HOME-LAYOUT-CHECKLIST.md`.
2. **Contours / stretching / bands** — the four 200×50 glyph regions and the
   full-page ghosting; the 800-stride change is a candidate for a visible
   seam where the old 896-geometry images used to live.
3. **Bottom strip** — rows 784–800 must stay white (no ink outside the
   200×50 label rectangles), `ui-model/src/lib.rs:306–313`.
4. **Residue zones for Stage 2** — y 80–314 / 314–549 / 549–784
   (`STAGE2-TRANSITION-GRAPH.md` §6; the Reader Page panel is Rect(16, 80, 568, 704),
   so it ends at y 784 and the white strip is 784–800): the old content must not
   bleed through when a transition is painted.

## 3. Stage 2 / 3 readiness (specs written)

- **Stage 2** — `research/eink/STAGE2-TRANSITION-GRAPH.md`: navigation
  graph, tap coordinates (Page tap = (500, 424) → RightThird →
  NextPage; menu tap (300, 424)), transition residue zones, the
  `ui-autoadvance` harness (pointer events are injected at render time,
  no new driver needed).
- **Stage 3** — `research/network/WIFI-INTERSECTIONS-MAP.md` §wake: the
  GPIO-199 wake path (PMU enable bits 0x80/0x40, GPIO interrupt register at
  0x4000802c, `rk2918_gpio_interrupt_handler`), USB/SD/RTC alternatives,
  and the three GPIO-199 edge cases that must be handled (deep sleep,
  debounce, long press).
