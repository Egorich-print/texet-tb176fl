# Product roadmap — from a proven slice to a daily reader (2026–2030)

**Status:** approved 2026-12-02 (product plan); Phase 0's stand is in place
— the ADRs, the screen harness, the widget kit, the feature matrix, the host
benchmark and the claims and documentation checks. Phase 1 waits on a
hardware session with the book.
This file is the durable summary. The detailed phase brief lives with the
approved plan; the decisions it depends on are recorded as ADR-0015…ADR-0022.

## North star

> A person picks up the book, opens a book and reads it — without a PC,
> without a console, without surprises; the charge lasts for weeks, the place
> is never lost, and the page looks better than the factory's.

The portable core (documents, layout, raster, compositor, refresh policy)
outlives this device. The teXet TB-176FL is the reference port.

## Principles

1. **The book is the product.** Network, browser, ports and experiments serve
   reading and never block it.
2. **Honesty over completeness.** `UNKNOWN` is a legitimate answer; a labelled
   measurement is worth more than a nice guess.
3. **Bounded memory.** 190 MiB kernel window, 256 MiB DDR; every cache, index
   and dictionary has an explicit ceiling.
4. **E-Ink is a medium, not a screen.** No animation; a refresh is a resource
   owned by policy, not by a screen.
5. **One writer per state.** Settings, index, positions and annotations have
   one owning service; UI asks.
6. **User data is files.** Positions, bookmarks, notes and settings are
   readable files on the card; export loses nothing.
7. **No telemetry, no accounts.** Network is opt-in; secrets are never logged.
8. **Portability is proven, not promised.** A second port or an honest "no".

## Non-goals

- A full local browser (Gecko/Firefox): memory and ARMv7.
- GPU rendering: there is no `/dev/mali`; the panel scans the framebuffer.
- Audio/TTS/audiobooks: no audio hardware is evidenced.
- Video playback: the VPU exists, the panel cannot show motion.
- DRM, cloud accounts, telemetry, a third-party app store.
- Writing system NAND from the OS; unattended flashing.

## Phases

| Phase | Outcome | Gate |
|---|---|---|
| **0. Truth and harness** | Documentation agrees with the tree; ADR-0015…0022; a screen harness with pinned hashes; a generated feature matrix | Gate green; a verifier finds no stale top-level claims |
| **1. Glass and senses** | The panel is driven by our code; touch, keys, battery, clock, frontlight and sleep work | VCOM rail measured; a photo of a page and a tap that turns it |
| **2. Storage and library** | SD/FAT and a VFS; a real library with metadata, covers and progress; settings and positions survive power | 100 books on a card; resume after a power cut |
| **3. Reading comfort** | Anti-aliased text, hyphenation, justification, a status line, TOC and a reader menu | 300-page book; page turn ≤ 400 ms; no clipped runs |
| **4. Memory of reading** | Anchored highlights, notes, bookmarks, search UI, dictionary, reading statistics | Highlight → restart → re-anchor; lookup ≤ 200 ms |
| **5. Formats and fixed layout** | EPUB images/CSS, FB2 images/tables, CBZ, PDF via host pre-render, HTML/RTF/ODT as time permits | 200-book corpus; no panics; a PDF page on the glass |
| **6. Daily polish** | Russian/English UI, onboarding, sleep screen, recovery screen, diagnostics, accessibility | A week of daily use without a PC |
| **7. Network and remote** | USB transport, LAN OPDS, companion content server, remote rendering; Wi-Fi optional | A book from a LAN catalog; a remote PDF page |
| **8. Platform and ports** | Vivanta ARMv7-A, EL0 reader, a port kit and a second port | The reader runs as an EL0 app; a second device reads a book |
| **9. Ecosystem and longevity** | Releases, documentation, community, a second hardware target, maintenance | A release with assets; a contributor can build in a day |

## Success metrics

| Metric | Target |
|---|---|
| Cold boot to library | ≤ 1.5 s |
| Wake from sleep to page | ≤ 1.0 s |
| Page turn (tap → ready) | ≤ 400 ms, CPU ≤ 100 ms |
| Open EPUB 1 MiB / 300 pages | ≤ 2 s |
| Scan 500 books | ≤ 10 s; incremental ≤ 1 s |
| Search 300 pages | ≤ 300 ms |
| App + caches | ≤ 24 MiB, peak ≤ 48 MiB |
| Standby | ≥ 2 weeks |
| Reading | ≥ 20 h |
| Data loss on power cut | 0 |
| UI strings ru/en | 100% parity |
| Touch targets | ≥ 64 px |

Every number is published with its date and method in `docs/PERFORMANCE.md`;
none is a fact until measured.

## Phase 0 status (2026-12-02)

Completed:

- the 2026-12-02 documentation pass was reviewed and repaired: the CPU
  record is coherent again (Cortex-A8; RK292x is A9), the NAND and touch
  status is current, the test count is measured, and the audit remains a
  dated record with a resolution note;
- ADR-0015…ADR-0022;
- `apps/ui-harness`: all thirteen screens rendered through `ReaderApp` with a
  20-book fixture, written as PGM on demand and pinned by
  `tests/golden/ui/screens.fnv`;
- the 13-screen map (ADR-0021): `Browser` removed, `Remote` is the host-render
  path, `Search` and `Notes` added; the companion mock and the 13-screen
  golden manifest were regenerated;
- the reader state as text: positions, bookmarks and settings are serialized
  by `ReaderApp::state_text` and restored by `restore_state`; the device-side
  storage service is Phase 2;
- `scripts/feature-matrix.py` and `docs/FEATURES.md` (44 rows), checked by
  `scripts/gate.sh`.

Still open in Phase 0:

- `scripts/product-bench.py` (the budgets are recorded in
  `docs/PERFORMANCE.md`; no product number is measured yet);
- `docs/CLAIMS.md`;
- the `docs/INDEX.md` generator (the file is still the old untracked copy);
- the widget layer (`crates/ui-kit`) and the App/shell contract;
- the device-side storage path for the serialized reader state (the text
  seam exists; the card/VFS is Phase 2).

## Owner decisions

| ID | Question | Needed by | Recommendation |
|---|---|---|---|
| D-01 | Product/platform name | Before packaging | Working name `texet-tb176fl`; decide before the first external release |
| D-04 | Firmware intent: personal / shared / open replacement | Before Phase 7–8 | Personal + open code; manual updates, no unattended write |
| D-11 | App model: one image vs Vivanta EL0 | Before Phase 8 | One image through year 2; Vivanta after ARMv7-A |
| D-12 | Network: offline / LAN / internet | Before Phase 7 | Offline-first; LAN OPDS; HTTPS via the companion |
| D-13 | PDF: host pre-render vs native | Before Phase 5 | Host pre-render first; native is a separate ADR |
| D-14 | Dictionary source and licence | Before Phase 4 | A CC BY-SA/OFL source; check size and quality |
| D-15 | UI language | Before Phase 3 | Russian first, English second |
| D-16 | SD-first storage | Before Phase 2 | Yes if the slot exists; otherwise the USB/RAM fallback |
| D-17 | Factory loader forever | Before Phase 7 | Yes (ADR-0014); a custom loader is a separate project |
| D-18 | Telemetry/accounts | Now | No |

Recommendations are not decisions; each is settled by an ADR or the owner's
record before its phase.

## Cross-references

- `docs/adr/0015-product-architecture-and-app-model.md`
- `docs/adr/0016-user-data-on-sd-system-storage-read-only.md`
- `docs/adr/0017-pre-generated-antialiased-text-atlases.md`
- `docs/adr/0018-russian-first-localization.md`
- `docs/adr/0019-versioned-atomic-state-files.md`
- `docs/adr/0020-offline-first-network-host-assisted-https.md`
- `docs/adr/0021-screen-map-browser-to-remote-search-notes.md`
- `docs/adr/0022-power-states-and-sleep-contract.md`
- `docs/FEATURES.md` — what the tree implements now.
- `docs/KNOWN-LIMITATIONS.md` — the honest boundary.
- `docs/audit/AUDIT-005.md` — the dated record of the 2026-11 audit.
