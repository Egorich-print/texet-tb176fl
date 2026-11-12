# UI Model vs Desktop Companion Mocks — Parity Check (Wave 2)
# teXet TB-176FL

Status: **research-grade, evidence-backed**. No firmware, host code or mock data was
modified by this pass; the deliverable is documentation only.

Scope of this pass: the twelve-screen UI model in `crates/ui-model` and the
desktop companion's fallback/mock representations of that model:

* `apps/ui-layout-dump/src/main.rs` (the generator)
* `apps/desktop-companion/src/lib/ui-layout.mock.json` (the committed mock)
* `apps/desktop-companion/src-tauri/src/lib.rs` (`read_ui_layout`, `panel_at`,
  `navigate`)
* `apps/desktop-companion/src/lib/api.ts` (DTOs, mock wiring, `mockPgmBase64`)
* `apps/desktop-companion/src/lib/Interface.svelte` (rendering + touch emulation)
* `apps/desktop-companion/dist/assets/index-*.js` (built bundle)

Hardware facts, reader document mocks and the PGM preview are adjacent but are not
the UI model; Section 5 states where this report stops.

## 1. Result summary

* **Layout parity holds today.** The committed mock is byte-for-byte identical to a
  fresh run of the generator against the current model, and the bundle embedded in
  `dist/` carries the same twelve screens. Coordinate drift between the model and
  the companion mock is **zero** in the inspected state.
* **Interaction parity does not hold in mock (browser) mode.** The layout mock is
  real, but the fallback functions for the model's own hit test and navigation
  return `null` / `none`, so the Interface view can only emulate touches when the
  native (Tauri) backend is reachable. In `BACKEND: MOCK` the touch emulation is
  inert even though the panels are drawn.
* **The dominant defect is not coordinate drift but a regeneration trap.** The
  regeneration command written into `api.ts` names a package/binary that does not
  exist, so a future model edit can leave the mock stale with no failure. The gate
  does not check mock currency, so such drift would not be caught.

Confidence for the above: `VERIFIED` for the diff/evaluations in Section 2;
`INFERRED` for the stated future-drift risk.

## 2. Evidence actually gathered

| Check | Command / method | Result |
|---|---|---|
| Regenerate and compare | `cargo run -q -p ui-layout-dump` diffed against `apps/desktop-companion/src/lib/ui-layout.mock.json` | identical (no output from `diff`) |
| Bundle vs source mock | Node `eval` of the `Za=[...]` literal in the built bundle (`dist/assets/index-*.js`), compared with parsed JSON | both 12 screens, string-equal |
| Frontend type check | `pnpm exec svelte-check --threshold error` | 0 errors, 0 warnings |
| Backend + model tests | `cargo test -p texet-ui-model`, `cargo test -p desktop-companion` | 23 + 19 passed |
| Mission rules | `scripts/check-mission-rules.sh` | all passed |
| Mock regeneration claim in code | grep for `dump-layout`/`ui-layout.mock` | two stale instruction sites (Section 4, A-02) |

Line references below use the repository state at HEAD `510af7d` plus the
uncommitted working-tree edits present during this session.

## 3. Verified parity (no findings here)

These are the surfaces where the model and the companion currently agree, and
which a change to either side must keep agreeing:

| Surface | Model source | Companion / mock source | Status |
|---|---|---|---|
| Panel size | `crates/ui-model/src/lib.rs:40-43` (`PANEL_WIDTH=600`, `PANEL_HEIGHT=800`) | mock `width`/`height`, `Interface.svelte` viewBox fallback `600`/`800` | match |
| Minimum touch target | `crates/ui-model/src/lib.rs:51` (`MIN_TOUCH=64`) | Interface note + backend DTO (no re-derivation) | match |
| Screen count / titles | `crates/ui-model/src/lib.rs:84-99`, `:100-115` (twelve, `HOME`...`FIRMWARE`) | mock `screen`, `ScreenLayout.screen`, segment buttons keyed by title | match |
| Layout coordinates | `crates/ui-model/src/lib.rs:397` `panel_layout` -> `layout` | `ui-layout.mock.json`, backend `read_ui_layout` (`src-tauri/src/lib.rs:664-684`) | match |
| Panel identity (Debug) | `Panel` enum in `crates/ui-model/src/lib.rs:132-177` | mock `panel`, `PanelPlacement.panel`, Interface `p.panel` | match |
| Zone identity (Debug) | `Zone` enum in `crates/ui-model/src/lib.rs:179-187` | mock `zone`, `Zone` text styling keyed on `'Partial'` | match |
| Touchability flag | `Placement.touchable` | mock `touchable`, Interface `TOUCHABLE`/`STATUS` | match |
| Header is a whole-screen panel | layout code (`Zone::Whole`, `touchable:false`) | mock first panel `SystemHeader ... Whole ... false` | match |
| Hit-test ordering | `Layout::panel_at` (`crates/ui-model/src/lib.rs:237-245`, later-on-top) | backend `panel_at` command (`src-tauri/src/lib.rs:690-710`); Interface calls through `api.panelAt` | match (host test `the_hit_test_is_the_models`) |
| Navigation semantics | `navigation::Navigator` (`navigation.rs`) | backend `navigate` (`src-tauri/src/lib.rs:717-752`) | match (host test `the_navigation_is_the_models`) |

Conclusion for Section 3: the PROMISE "the companion and the firmware cannot disagree" is
now backed by code for the native path (`285b7ed`, `2f32353`). The layout mock carries
the same geometry as the model. No coordinate finding.

## 4. Drift / generation artifacts found

### A-01 — No automated check that the committed mock still matches the model

* Evidence: `scripts/gate.sh` contains no stage diffing
  `apps/desktop-companion/src/lib/ui-layout.mock.json` against
  `cargo run -p ui-layout-dump`. The `M6` row in
  `research/audit/SOFTWARE-GAP-AUDIT.md:183` claims the mock "holds exactly the
  model's twelve screens" with "yes — `gate.sh:72`", but gate stage 72 runs
  `cargo test --workspace`, which exercises the Rust model and the backend adapter,
  not the committed JSON.
* Risk: **medium**. A model edit followed by a forgotten regeneration leaves the
  mock silently stale; the gate stays green. This is the same class of defect as the
  old "docs claim something the code does not do" rows in the software gap audit.
* Status: **open** (process/gate gap, not a coordinate drift today).

### A-02 — Regeneration command in `api.ts` names a non-existent package/binary

* Evidence: `apps/desktop-companion/src/lib/api.ts:333-336`:

  It is GENERATED from the model the firmware uses, so it cannot drift:
    cargo run -p texet-ui-model --bin dump-layout \
        > apps/desktop-companion/src/lib/ui-layout.mock.json

  There is no `dump-layout` binary in `texet-ui-model` (`crates/ui-model/Cargo.toml`
  has no `[[bin]]`), and the crate is `no_std` by design. The dump binary lives in
  a separate host crate, as its own header documents:
  `apps/ui-layout-dump/src/main.rs:7-10` —
  `cargo run -p ui-layout-dump > apps/desktop-companion/src/lib/ui-layout.mock.json`.
* Risk: **high**, but for process not for data. Today the mock is current, so this
  is a *latent* trap: the one documented regeneration command fails, and a developer
  who follows it either stops or hand-edits the JSON.
* Status: **open** (documentation artifact). Not fixed here (no code edits).

### A-03 — Mock-mode Interface cannot perform the model's touch emulation

* Evidence:
  * `api.ts:344`: `panelAt` fallback `() => null`.
  * `api.ts:349-354`: `navigate` fallback `{ action: 'none', target: null, panel: null, screen }`.
  * `Interface.svelte:105-110` then renders `NO PANEL AT ...` and `none` for every
    click in browser mode.
* Risk: **medium (UX/parity, not correctness)**. The Interface view *looks* live
  under `BACKEND: MOCK` (panels and coordinates are real), but the touch emulation
  that the view advertises ("the hit test is the model's, not a second
  implementation of it") is dead. A reviewer in the browser cannot exercise the
  model's navigation rules. The README already warns that `BACKEND: MOCK` values
  are samples; this is the same class of limitation applied to interaction.
* Status: **open** (expected given no Rust backend in the browser; worth recording
  because the view's copy implies otherwise).

### A-04 — The committed mock page (`mockPgmBase64`) is not derived from the panel model

* Evidence: `api.ts:314-331` paints a fixed `600x800` frame with one text bar at
  `40 < y < 60`, `20 < x < 320`. The reader page panel in the model starts at
  `x=8, y=56, w=584, h=736` (`panel_layout(Reader)`), and the status band covers
  `y=0..48`.
* Consequence: the mock "text" straddles the header/page boundary and does not sit
  inside the page panel; it is a placeholder picture, not a render of the device.
* Risk: **low**. The native path replaces it with the real reader application
  (`read_ui_layout` is unaffected), and the README labels mock output as samples.
* Status: **open** (cosmetic generation artifact). Not part of the UI-layout parity
  claim.

### A-05 — `MOCK_REFRESH` is hand-maintained, not generated

* Evidence: `api.ts:254-266` hard-codes `region: '550x204+8+8'`,
  `changed_pixels: 12700`, `driven_pixels: 112200`, etc. Nothing in the tree
  regenerates it; `apps/eink-bench` and the backend produce refresh reports from the
  real scheduler, and `simulate_refresh` is exercised only by
  `the_scheduler_reports_a_decision` (changed/driven pixels > 0).
* Risk: **low-medium**. The region `550x204+8+8` does not match the reader page
  panel width of 584, and no test pins the mock against the backend. It will only
  be noticed if someone compares the browser's Scheduler view to a native run.
* Status: **open** (adjacent mock; included for completeness).

### A-06 — Debug-derived string contract between model, backend and TS

* Evidence: both the generator and the backend serialize variants with
  `format!("{:?}", p.panel)` and `format!("{:?}", p.zone)`
  (`ui-layout-dump/src/main.rs:20-21`, `src-tauri/src/lib.rs:676-683`). The
  TypeScript `PanelPlacement.panel` / `.zone` are plain `string`, and
  `Interface.svelte` branches on the literal `'Partial'`. There is no enum on
  either side.
* Risk: **low today, latent**. Renaming a Rust variant updates generator and
  backend atomically (both come from the same enum), but the mock file, the dist
  bundle, any saved UI state and any frontend literal comparisons would lag until
  the mock is regenerated and the UI rebuilt. Nothing fails at compile time on
  the TS side.
* Status: **latent coupling / generation artifact** (no current mismatch).

### A-07 — Three-way manual coupling for any new model field

* Evidence: `Placement` (`crates/ui-model/src/lib.rs:189-204`) has five fields
  beyond `rect` (`panel`, `zone`, `touchable`); the dump prints each explicitly
  (`ui-layout-dump/src/main.rs:19-29`); the backend DTO has the matching five
  (`src-tauri/src/lib.rs:44-55`); the TS interface has the matching five
  (`api.ts:48-58`); the Svelte renderer reads `p.x`, `p.y`, `p.w`, `p.h`,
  `p.zone`, `p.touchable`, `p.panel`.
* Consequence: a new layout attribute (e.g. a per-panel refresh hint beyond
  `zone`) must be added in four places, of which two (dump, backend) are Rust and
  checked, and two (TS interface, Svelte) are not compile-checked against the
  Rust schema. The gate runs `svelte-check` on the frontend, but that only sees
  TS-to-TS consistency.
* Risk: **low (today) / medium (on next model change)**.
* Status: **open** (architectural coupling, not a drift).

### A-08 — Interface colour semantics copy matches code (no finding, recorded for clarity)

* Evidence: `Interface.svelte:121-123` uses `stroke-dasharray` of `'0'` for
  `Partial` and `'8 6'` otherwise; the side note (`:199`) says "Solid outline:
  may take a partial update. Dashed: belongs to the whole screen." This is
  consistent. It is recorded here so that a future PR that swaps dashed/solid
  (a likely accidental flip) is detected by diffing this note.

## 5. What is **not** in this report (boundary)

* `MOCK_FACTS` hardware rows and `MOCK_MILESTONES` — these are covered by
  `the_facts_agree_with_the_evidence` and the milestone count test, and are
  outside the UI model.
* Reader document mocks (`MOCK_PAGES`, `MOCK_DOCUMENT`, `MOCK_CONTENTS`) — they
  are samples, explicitly labelled in `api.ts`, and are not derived from
  `ui-model`.
* Touch *driver* / CYTOPS work — present in the very latest commits but is
  hardware-facing and outside this scope.
* The hardware-side panel controller and waveform licence — see
  `research/unknown-aspects/` and `docs/THIRD-PARTY-LICENSES.md`.

## 6. Recommendations (no code or mock data changed by this pass)

1. **Fix the regeneration instruction** at `api.ts:333-336` to use
   `cargo run -p ui-layout-dump` (or remove redundant prose and point at
   `apps/ui-layout-dump/src/main.rs:7-10`).
2. **Add a gate stage** that runs `cargo run -q -p ui-layout-dump`, compares
   its stdout to `apps/desktop-companion/src/lib/ui-layout.mock.json`, and fails
   on difference. This converts A-01/A-02 from "remember to do it" into an
   enforced check, matching the audit's claim that the mock "cannot drift".
3. **Make mock mode honest about interaction** (A-03): either wire a small
   TypeScript re-implementation of `Layout::panel_at` that is generated from the
   model, or amend the Interface copy so it states that touch emulation requires
   `BACKEND: LIVE`.
4. **Regenerate and re-check on the next model edit** rather than treating the
   mock as a hand file; in particular, confirm `MOCK_REFRESH.region` against a
   native `simulate_refresh` run if the scheduler changes (A-05).
5. **If an enum lands on the TS side**, keep it generated from the Rust `Panel`
   / `Zone` variants (or leave them as strings but add a host test that asserts
   the serialized set). The current string contract (A-06/A-07) is safe only as
   long as regeneration (step 1/2) actually happens.

No blocker for firmware work: the native path, which is the one that matters, is
parity-clean today.
