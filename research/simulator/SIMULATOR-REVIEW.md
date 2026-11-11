# The TB-176FL E-Ink simulator, reviewed against the measured device

**Scope:** `crates/eink-simulator/`, `apps/simulator-cli/` and their dependencies,
judged against the facts measured live on the real book on 2026-11-08 (panel
600×800 portrait; fb0 `U:800x600p-0` virtual 800×1200 @32 bpp; CYTOPS touch
space 800×600 landscape; `epd.rk29board.so` on `/dev/graphics/fb0`, ioctls
0x6004/0x6005/0x6006; EBC window 0x10114000; OEM container `rkf:v`; 13 vendor
modes; the factory's 28-register refresh sequence).

---

## Verdict

The simulator is **good at what it is actually for**: a deterministic host-side
model of the *panel*, not of the framebuffer. It gets the panel geometry right
(600×800 portrait), it runs the real `texet-eink-core` scheduler and the real
compositor rather than a mock, and it is unusually honest in its own docs about
the ghosting curve being "structural, not physical"
(`crates/eink-simulator/src/lib.rs:9-24`, `docs/KNOWN-LIMITATIONS.md:105-126`).
Its **biggest blind spot** is that the ghosting model is *write-only*: the
residual image never reaches the scheduler, which diffs against a residue-free
`PanelState` (`crates/eink-core/src/lib.rs:947`, `:1055`), so the panel model
cannot influence a single refresh decision the CLI reports — and the phase
counts it does feed in are **inverted**, so the simulator claims a full
page-turn leaves 2.5× more ghosting than a scrolling partial update. Second
blind spot: the landscape framebuffer → portrait panel quarter-turn is **nowhere**
in the model; the only rotation in the tree is in the touch crate
(`crates/platform-rk29/src/touch.rs:129-134`), marked `UNKNOWN` as to direction.
Trustworthy as a *layout and scheduler* preview; **not** trustworthy as a model
of what the glass looks like or of what a refresh costs.

---

## 1. Geometry: the panel is portrait 600×800 — but the rotation is absent

**The panel is modelled correctly.** `apps/simulator-cli/src/main.rs:68-70` sets
the default `width: 600, height: 800` (*"The panel's real geometry (E-043b):
600x800 - portrait."*), `:195` builds `Dimensions::new(width, height)` from it,
and `crates/eink-simulator/src/lib.rs:123-132` / `:155-164` take and write those
dimensions verbatim (measured PGM header: `P5\n600 800\n255\n`).
`--width`/`--height` (`apps/simulator-cli/src/main.rs:109-120`) override it —
measured `--width 800 --height 600` → `page size   : 800x600`. Matches the
hardware: `crates/platform-rk29/src/ebc.rs:41-42`
(`PanelGeometry::TB176FL = 600×800`), kernel panel path
`firmware/kernel/src/display.rs:82-95`.

**The rotation between the landscape framebuffer and the portrait panel is not
represented anywhere in the model.** The measured device exposes fb0 as
`U:800x600p-0`, virtual 800×1200, 32 bpp — landscape — but the simulator never
models a framebuffer at all; it composes straight into panel space. A search for
rotation across `crates/eink-simulator`, `crates/eink-core`,
`crates/eink-compositor`, `crates/eink-raster` and `crates/common` returns
**zero** hits. The only rotation in the tree is `TouchPoint::to_panel`
(`crates/platform-rk29/src/touch.rs:125-134`), mapping the CYTOPS landscape
800×600 space (`touch.rs:52-55`) onto the portrait panel — direction explicitly
`UNKNOWN` (`touch.rs:89-103`). The simulator's own golden scene is
**landscape-shaped**: 64×48 (`crates/eink-simulator/tests/golden_frames.rs:55`)
is 4:3, the *framebuffer's* aspect, not the panel's 3:4.

**Where the rotation would have to live.** At the seam between the composed
surface and the panel — inside `PanelBackend::refresh`
(`crates/eink-simulator/src/lib.rs:190-219`) or one layer above: either the
simulator gains a second, landscape "framebuffer" surface and a quarter-turn
step before the panel model, or the model stays in panel space (as now) and the
*host* owns the rotation — but then the simulator must say so, because
`tb176fl-sim --pgm` is a **panel-space** image, 90° off from what an Android
userspace app sees through fb0. This does **not** affect the repo's own firmware
path: the kernel drives the EBC directly in panel coordinates
(`firmware/kernel/src/display.rs:181-190`), never through fb0. The rotation
matters only for the Android/legacy path the simulator does not cover.

---

## 2. The ghosting model vs the recovered waveform structure

**Structurally it tracks the waveform; numerically it is calibrated on legacy
guesses, and the phase counts it consumes are inverted.** The shape is derived,
not invented: the factory driver decomposes every waveform record into
`phases × 16 grey levels` (see `crates/platform-rk29/src/waveform.rs`), and the
model makes the residue fall with the phase count — `residue = floor + span /
phases` (`crates/eink-simulator/src/lib.rs:57-60`).

1. **The two constants are hand-tuned legacy values, not measurements.**
   `floor = 0.02`, `span = 0.53` (`crates/eink-simulator/src/lib.rs:68-75`); the
   pinning test says it — *"the two points the previous hand-tuned model
   carried"* (`crates/eink-simulator/src/lib.rs:346-355`).

2. **The phase counts are inverted, so the model says the wrong thing about
   full vs partial.** `vendor_phase_counts`
   (`crates/eink-simulator/src/lib.rs:90-97`) → `compositor_phase_counts`
   (`crates/platform-rk29/src/waveform.rs:147-153`) maps full→mode 2
   (`EPD_FULL_GC16`), partial→mode 7 (`EPD_PART_GC16`), fast_mono→mode 12
   (`EPD_A2`). `ModePath::for_mode_id`
   (`crates/platform-rk29/src/waveform.rs:542-551`) sends **mode 2 to the Default
   row (4)** and **mode 7 to the Mode2 row (1)** — while the table's own row
   labels say row 1 is *"Mode2 — EPD_FULL_GC16"* (119…51 phases) and row 4 is
   the *"Default — EPD_AUTO, the five `EPD_PART_*` modes and `EPD_A2`"*
   (22…10 phases) (`crates/platform-rk29/src/waveform.rs:77-88`). Measured:

   | intent | mode | phases @20 °C | model residue |
   |---|---|---|---|
   | `--intent full` | Full | **10** | 0.02+0.53/10 = **0.0730** |
   | `--intent fast` | Partial | **56** | 0.02+0.53/56 = **0.0295** |
   | `--intent interactive` | FastMono | **10** | 0.0730 |

   A full refresh is modelled as leaving **2.5× more** residual than a partial
   one — backwards, and it is the model's headline output.

3. **The crate's own doc example is contradicted by the crate's own behaviour.**
   `crates/eink-simulator/src/lib.rs:80-82` says *"a full refresh runs 119 phases
   at 3 °C and 68 at 43 °C on the GC16 family"* and calls them *"the panel's
   **real** phase counts"*. Measured: `--intent full --temp 0` → **22** phases;
   `--intent full --temp 45` → **10**. (119 and 68 are what the *Partial* plan
   gets.) "Real" also overstates: the platform crate itself says these are *"the
   RK2906 **reference file's**"* numbers and that *"this reader's own waveform
   may hold different waveforms in the same tables"*
   (`crates/platform-rk29/src/waveform.rs:64-70`, `:76`) — consistent with the
   device facts: this panel's waveform is not in the NAND, and the factory kernel
   carries both `epd_lut_from_nand_init` and `epd_lut_from_spi_init`, so which
   waveform this reader ends up with is unresolved.

**The golden frames do not cover this.**
`crates/eink-simulator/tests/golden_frames.rs:42` builds every plan with
`MechanismProfile::for_refresh_mode(mode)` — the **structural** estimate
(16/2/1, `crates/eink-core/src/lib.rs:481-502`), not the vendor counts — so the
pinned hashes (`golden_frames.rs:98-100`) pin a model the CLI never uses.

---

## 3. Hardware behaviour the simulator does not model

| Hardware fact | Modelled? | Evidence |
|---|---|---|
| Waveform phases | **Count only.** The phase *table* is never applied; the model blends in grey space. The real chain is frame → `apply_phase_lut` → drive codes → EBC. | `crates/eink-simulator/src/lib.rs:231-242`; `crates/platform-rk29/src/waveform.rs:320` |
| 16 grey levels | **Partly.** `Gray4` / 0..15 matches the waveform's 16 levels, but the blend axis is linear grey, not the vendor's level table. | `crates/eink-core/src/lib.rs:474` |
| Partial vs full | **Label only.** The same `mix_tone` runs for every mode: a differential update does not drive unchanged pixels, and `FastMono` (`EPD_A2`) is a **two-level** update that cannot show grey — the simulator's FastMono still produces 16-level grey. | `crates/eink-simulator/src/lib.rs:195-209` |
| 28-register sequence | **Not here — correctly so.** Modelled in `crates/platform-rk29/src/ebc.rs` and `firmware/drivers/src/lib.rs:485-515`, asserted in `firmware/drivers/tests/panel_refresh.rs:144-184`. But `tb176fl-sim` gives no hint that a register sequence exists. | as cited |
| Residual after N partials | **Not modelled.** The scheduler counts partials (`crates/eink-core/src/lib.rs:1049-1052`) and forces a full refresh at 12 (`:868`), but the simulator's residue *converges* instead of accumulating: `mix_tone(current, target, residue)` is an exponential relaxation, so repeated partials drive the tone **toward** the target rather than piling ghosting on. | `crates/eink-simulator/src/lib.rs:231-242` |
| Backlight / frontlight | **Not modelled at all.** The device has `/sys/class/leds/lcd-backlight/brightness`; the simulator models reflected state only. | `docs/HANDOFF.md:76`; `docs/hardware/HARDWARE-INVENTORY.md:36` |

**The structural gap that matters most:** the scheduler's diff is computed
against `PanelState.pixels`, which `commit` sets to the **desired** image
(`crates/eink-core/src/lib.rs:1043-1056`), and `plan` diffs against that
(`crates/eink-core/src/lib.rs:947`). The `SimulatedPanel`'s ghosted buffer is
never read by the scheduler. So `changed_pixels`, `region` and the mode choice
are computed as if the glass were perfect: the ghosting model is **write-only**,
changing the PGM and the `RefreshRecord.panel_tone` and nothing else.

---

## 4. Is the simulator honest about what it does not model?

**Mostly yes — the docs are better than the CLI.** Honest: the module doc
(`crates/eink-simulator/src/lib.rs:9-24`) — *"The ghosting model is structural,
not physical … The numbers must still not be quoted as panel characteristics."*;
`docs/KNOWN-LIMITATIONS.md:105-126` §4 — *"The ghosting model is artificial"*,
*"Its timings … are placeholders … not measurements."*;
`crates/eink-core/src/lib.rs:18-23` — *"No behaviour here has been validated
against the real teXet panel."*; the CLI labels the cost `(model)`
(`apps/simulator-cli/src/main.rs:295`) and the phases `(vendor count at N °C)`
(`:296-299`).

**Misleading — what a `tb176fl-sim` user would be wrong about:**

1. **"vendor count" / "the panel's real phase counts"** reads as a fact about
   *this* book; it is a reference-file table lookup
   (`crates/platform-rk29/src/waveform.rs:64-76`), and this reader's own waveform
   is unresolved. "vendor" should read "reference-file".
2. **The Full/Partial inversion** (§2) — the one number a reader would act on is
   wrong in direction.
3. **The PGM is panel-space.** A user comparing `tb176fl-sim --pgm` with what the
   book shows through fb0 sees a 90° difference, with nothing in the output to
   say so.
4. **~~`estimated time` is a constant**, not a function of phases, region or
   temperature: `full_refresh_ms: 1200`, `partial_refresh_ms: 180`,
   `fast_refresh_ms: 90` (`crates/eink-core/src/lib.rs:871-873`), returned
   verbatim (`:1019-1023`). The same 180 ms is reported whether the plan is 10
   phases or 119. — **Fixed 2026-11-11 (`E-303`):** the estimate is now the
   plan's own phase count times the price of a phase, and the *placeholder*
   that stands in for that price is **one** anchor shaped by the same counts
   (`full_refresh_ms × phases(mode) / phases(full)`). The two constants that
   were numbers nobody derived are gone; the golden corpus was re-blessed
   (`estimated_ms=222` for the fast pass, which is `10/54` of the full). The
   *absolute* is still a placeholder — the board's price of a phase has not
   been measured yet — and every tool says so.
5. **The waveform is always assumed present.** `WaveformAvailability::ALL` is the
   default (`crates/eink-core/src/lib.rs:599-603`, `:875`) — *"the *model* panel …
   has all three by construction"*. The CLI will happily plan a FastMono refresh
   the real device may not be able to drive.
6. **`--help` is broken as the first argument.**
   `apps/simulator-cli/src/main.rs:81-84` takes `argv[1]` as the file path before
   the flag loop at `:85`, so `tb176fl-sim --help` tries to *read a file named
   `--help`*.
7. **The preview's layout is not the device's layout.** The CLI uses `margin: 8`
   (`apps/simulator-cli/src/main.rs:202`) while the device's reader default is
   `margin: 24` (`crates/text-layout/src/settings.rs:92`). The comment at
   `main.rs:197-199` admits the divergence is deliberate — but `pages: N` and
   `region:` are then not the device's numbers.
8. **A 480 KB allocation per refresh.** `RefreshRecord.panel_tone` clones the
   whole panel (`crates/eink-simulator/src/lib.rs:216`); at 600×800 that is
   480 000 bytes *per record*. On-device the kernel calls this
   (`firmware/kernel/src/display.rs:114`) and the allocator is a **bump allocator
   that never frees** (`firmware/kernel/src/heap.rs:95-99`) inside a 16 MiB heap
   (`heap.rs:34`). Once per boot it survives; in a loop it does not.

---

## 5. Does the CLI output reflect the real refresh cost model?

**The plan fields are real; the cost is a placeholder.** `refresh mode`,
`waveform`, `region`, `changed pixels`, `driven pixels`, `escalated`
(`apps/simulator-cli/src/main.rs:290-300`) all come from the **actual**
`RefreshScheduler::plan` running against the real compositor
(`apps/simulator-cli/src/main.rs:268-287`) — trustworthy *as scheduler
decisions*. `driven pixels : 113600` against `changed pixels : 13188` is the
honest bounding-box figure and matches the hardware, which programs the EBC
with a single x/y/w/h window (`crates/platform-rk29/src/ebc.rs:317-333`).
`estimated time` is **not** a cost model: one of three hard-coded policy
constants, identical for every region size, temperature and phase count.

| Hard-coded value | Where | Status |
|---|---|---|
| `full_refresh_ms: 1200` (one anchor, shaped by the plan's own phase counts) | `crates/eink-core/src/lib.rs` (`SchedulerPolicy`) | placeholder (documented) — the *shape* is the board's (`E-303`), the absolute is still a typed-in number and wants to be phase count × a measured per-phase time |
| `max_partials_before_full: 12` | `crates/eink-core/src/lib.rs:868` | unmeasured — should come from the panel's ghosting tolerance |
| `max_residual_age_ms: 30_000` | `crates/eink-core/src/lib.rs:869` | **dead in the CLI**: `Compositor::tick` (`crates/eink-compositor/src/lib.rs:241-243`) is never called, so `clock_ms` stays 0, `residual_age` stays 0, and the age escalation (`crates/eink-core/src/lib.rs:951-954`) can never fire |
| `partial_update_pixel_threshold: 120_000` | `crates/eink-core/src/lib.rs:870` | 25 % of a 480 000-pixel panel; unmeasured |
| `floor: 0.02`, `span: 0.53` | `crates/eink-simulator/src/lib.rs:68-75` | the two legacy hand-tuned points (`lib.rs:346-355`) |
| `margin: 8, leading: 4` | `apps/simulator-cli/src/main.rs:202-203` | the preview's own, not the device's (`crates/text-layout/src/settings.rs:92`) |
| `--temp` default 20 | `apps/simulator-cli/src/main.rs:72` | a guess; the device's panel temperature comes from the TPS65185 (`crates/platform-rk29/src/ebc.rs`) |

---

## 6. Build and run — actual output

Package names: the simulator is **`texet-eink-simulator`**; the CLI package is
**`simulator-cli`** (binary `tb176fl-sim`, `apps/simulator-cli/Cargo.toml:10-12`).

```
$ cargo build -p texet-eink-simulator
   Compiling texet-eink-simulator v0.1.0 (/Volumes/Netac_SSD/ai-workstation/Projects/texet-tb176fl/crates/eink-simulator)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 4.50s

$ cargo run -p texet-simulator-cli -- --help
error: package(s) `texet-simulator-cli` not found in workspace `/Volumes/Netac_SSD/ai-workstation/Projects/texet-tb176fl`

$ cargo run -q -p simulator-cli -- --help
tb176fl-sim: cannot read --help: No such file or directory (os error 2)
EXIT=2
```

The help text *does* print — but only when a file argument precedes it:

```
$ cargo run -q -p simulator-cli -- /nonexistent.txt --help
tb176fl-sim <file> [--format txt|md|json|csv|epub|fb2|docx|png] [--page N] [--pgm out.pgm] [--ascii] [--size NAME] [--width W] [--height H] [--intent fast|interactive|quality|full] [--temp C] [--search TEXT]

     The format is taken from the file's extension when --format is not given.
```

```
$ cargo test -p texet-eink-simulator
running 5 tests
test tests::ghosting_model_is_pinned ... ok
test tests::full_refresh_clears_ghosting ... ok
test tests::pgm_has_valid_header ... ok
test tests::partial_refresh_leaves_residue ... ok
test tests::the_real_phase_counts_change_the_residue ... ok
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
running 2 tests
test golden_cycle_end_state_is_contracted ... ok
test golden_frames_pin_every_mechanism ... ok
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
running 1 test
test crates/eink-simulator/src/lib.rs - vendor_phase_counts (line 85) ... ignored
test result: ok. 0 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

All 7 tests pass. Note `the_real_phase_counts_change_the_residue`
(`crates/eink-simulator/src/lib.rs:282-318`) only asserts *cold > warm* — it
never checks the absolute count or the full-vs-partial ordering, which is why the
inversion in §2 is not caught.

```
$ cargo run -q -p simulator-cli -- tests/fixtures/sample.txt
file        : tests/fixtures/sample.txt
format      : PlainText
page size   : 600x800
text size   : NORMAL (2x)
pages       : 1
--- page 1 of 1 ---
refresh mode   : Partial
waveform       : Partial
region         : 568x200+8+12
changed pixels : 13188
driven pixels  : 113600
estimated time : 180 ms (model)
phases         : 56 (vendor count at 20 °C)
escalated      : false
```

The mode/temperature sweep (same file, only `--intent`/`--temp` changed) —
`refresh mode` / `phases` lines, verbatim:

```
--intent full           Full     phases : 10 (vendor count at 20 °C)
--intent full --temp 0  Full     phases : 22 (vendor count at 0 °C)
--intent full --temp 45 Full     phases : 10 (vendor count at 45 °C)
--temp 0                Partial  phases : 119 (vendor count at 0 °C)
--temp 45               Partial  phases : 68 (vendor count at 45 °C)
--intent interactive    FastMono phases : 10 (vendor count at 20 °C)
--width 800 --height 600         page size : 800x600, region : 756x200+8+12, phases : 56
```

PGM output (600×800 portrait, 480 015 bytes), header bytes
`50 35 0a 36 30 30 20 38 30 30 0a 32 35 35 0a` = `P5\n600 800\n255\n`.

---

## Prioritised improvements

**P1 — correctness**

1. **Fix the mode→phase-row mapping** so `EPD_FULL_GC16` (mode 2) reads the GC16
   row (119…51) and `EPD_PART_GC16` (mode 7) the partial row (22…10):
   `crates/platform-rk29/src/waveform.rs:147-153` + the row labels at `:77-88`,
   cross-checked against `ModePath::for_mode_id` (`:542-551`). Until settled, a
   full refresh must not be planned with fewer phases than a partial one.
   *(Affects the simulator, `apps/eink-bench`, and the on-device plan at
   `firmware/kernel/src/display.rs:106`.)*
2. **Make the ghosting model reach the scheduler** — give `PanelState` the
   residual the panel actually shows (or have the scheduler diff against the
   backend's `SimulatedPanel` tone) so `changed_pixels`, `region` and the
   partial→full escalation respond to accumulated ghosting. Today it is
   write-only (`crates/eink-core/src/lib.rs:947`, `:1055`).
3. **Fix `--help`**: check for the flag before consuming `argv[1]` as the path
   (`apps/simulator-cli/src/main.rs:81-84`).

**P2 — honesty**

4. **Relabel the phase count.** "vendor count" → "reference-file count"; drop
   "the panel's **real** phase counts" (`crates/eink-simulator/src/lib.rs:77-83`)
   — the table is the RK2906 reference file's, and this reader's waveform is
   unresolved (`crates/platform-rk29/src/waveform.rs:64-76`).
5. **Fix the doc example** at `crates/eink-simulator/src/lib.rs:80-82`, which the
   crate's own behaviour contradicts (Full@0 °C = 22, not 119).
6. **State the PGM's space** — "panel-space image; the device's fb0 is landscape
   800×600, so a userspace preview is a quarter-turn away."
7. **Say what the simulator does not model** in the crate doc and the CLI
   output: no waveform table, no differential-drive semantics, no two-level
   FastMono, no register sequence, no frontlight, no accumulation.

**P3 — fidelity**

8. **Make the residual accumulate** across partials instead of relaxing toward
   the target (`crates/eink-simulator/src/lib.rs:231-242`), and tie
   `max_partials_before_full` to it.
9. **Model FastMono as two-level** (`EPD_A2`): the simulator must not show grey
   in a mode the hardware cannot.
10. **Extend the golden frames** to cover the vendor counts, the full/partial
    ordering and the accumulation; today they pin only the structural model
    (`crates/eink-simulator/tests/golden_frames.rs:42`).
11. **Drive the compositor clock** in the CLI so the residual-age escalation is
    reachable, or drop that policy knob.
12. **Stop cloning the whole panel per refresh record**
    (`crates/eink-simulator/src/lib.rs:216`) — 480 KB per record on a
    never-freeing 16 MiB bump heap (`firmware/kernel/src/heap.rs:95-99`).
13. **Add a rotation model** at the fb→panel seam (§1) — in the simulator or as
    an explicit, documented host responsibility — reusing
    `TouchPoint::to_panel`'s geometry (`crates/platform-rk29/src/touch.rs:129-134`)
    so the two cannot disagree about the panel's axes.

---

## Addendum (2026-11-10): what was done, what was refused, and why

A correctness pass over the simulator, on the owner's instruction to make it
"maximally correct" before the work on the book continues.

### Done

| # | item | what changed |
|---|---|---|
| §2.2 | **the phase counts are inverted** | **the defect of the model.** The residue belonged to the *phase count*, and the count is not comparable across waveform families (`E-193`): the full refresh reads the default table (10 phases at 22 °C) and the partial one the `0xD1` table (54), so the model claimed a full refresh leaves **2.5× more** ghost. The residue now belongs to the **mode** — full 0.02, partial 0.10, fast 0.55 — and the phase count refines it **within that mode's own family** (`residue × reference / phases`, the reference being that family's count at 22 °C). A colder panel runs more phases and lands cleaner; no family's count is ever compared with another's. |
| §3 | **FastMono drives a grey target** | `EPD_A2` is a **two-level** update: its waveform asks for black or white, so the target is quantised before it is driven. (The *glass* may still carry a grey afterwards — that is the residual image, and the panel's sixteen levels are physical.) |
| §3 | **480 KB per refresh record** | `RefreshRecord.panel_tone` is now `Option` and the history is **off by default** — the tone is the whole panel, and the device's allocator is a bump allocator that never frees. |
| §4.4 | **`estimated time` is a constant** | the CLI now says so outright: *"a placeholder, not a measurement"*. The numbers themselves cannot be closed without the glass. |
| §4.5 | **the waveform is always assumed present** | unchanged — but the panel's own counts now come from the vendor table, and the model's own availability rules are unchanged. |
| §4.6 | **`--help` is broken as the first argument** | **already fixed** in the CLI (it handles `-h`/`--help` before the positional path) — the review was reading an older tree. |
| §4.3 | **the PGM is panel-space** | the CLI's line says it, and the simulator's `to_pgm` documents it: the device's `fb0` is `U:800x600p-0` (landscape), the panel is portrait. |
| §4.7 | **the preview's layout is not the device's** | unchanged — `margin: 8` against the device's `24` is a deliberate preview choice, still a divergence. |
| P3.10 | **the golden frames pin only the structural model** | they now pin **three** cycles: the structural estimate, the board's own counts at the **coldest** band, and the behavioural contracts (a full refresh lands cleaner than a partial one; a partial leaves a ghost the glass can be asked about). |
| §4 | **honesty about the model's reach** | the simulator's crate doc now lists what it does **not** model: the phase table, the register sequence, the frontlight, the framebuffer rotation, the battery check. |

### Refused, with the reason

| # | item | why not |
|---|---|---|
| P1.1 | **"fix the mode→phase-row mapping"** | **the dispatch was already right.** The review repeated the *stale* reading that `research/eink/EPD-ABI-AND-MODES.md` §7.2 and `E-193` had already corrected: the mode → row dispatch is the driver's own (`ModePath::for_mode_id`, replayed under Unicorn), and the *row labels* were what had been wrong. "Fixing" it would have replaced a verified fact with a misreading — and the review's own conclusion ("a full refresh must not be planned with fewer phases than a partial one") is exactly the cross-family comparison `E-193` forbids. **The inversion was in the *model*, not in the table** — and that is what was fixed. *(Follow-up, 2026-11-10: the dispatch was indeed right, but the *choice* of mode was not — see the addendum's second part below, `E-280`.)* |
| P1.2 | **"make the ghosting model reach the scheduler"** | **the plan must be the device's plan.** The device refreshes the framebuffer's changed region — the glass cannot be read back — so a simulator that planned against the residual image would predict a *different* refresh than the book performs. The residual belongs in the picture, not in the plan. The seam is there anyway (`PanelBackend::visible_content`), the CLI measures the ghost with it (`ghost pixels : N`), and the decision is pinned by a test (`the_plan_ignores_the_residual_image`). |
| P3.8 | **"make the residual accumulate"** | the tone *relaxes* toward the target — the du waveform's own behaviour — and the residual persists at the mode's residue level rather than compounding without bound. The **scheduler's** escalation is the counter the device has (`max_partials_before_full`), and the age-based half of it is inert until something ticks the clock — the device has no tick source yet (`Milestone::TimerReady` is pending). That is now said where the knob lives. |
| P3.13 | **"add a rotation model at the fb→panel seam"** | the firmware drives the EBC in **panel coordinates** and never through fb0, so the rotation does not touch this project; it matters only for the Android/legacy path the simulator does not cover. It is now named in the crate doc as something the model does not do. |

### Still open (and why)

* the **absolute** residue values — a physical property of the waveform, and
  the vendor's tables do not carry it (`BLOCKED_HARDWARE`: the glass);
* the **absolute** refresh timings — the phase count is real, the duration
  of a phase is not (`BLOCKED_HARDWARE`);
* the **waveform inside the tables** — the counts are this board's own
  (`E-209`), but the waveforms in those tables are the RK2906 reference
  file's, and this reader's own may differ.

### The second part (2026-11-10, later the same day): the tables were measured, and the *choice* of mode was wrong

The first part of this addendum refused P1.1 on the grounds that the mode →
row dispatch is the driver's own and verified. **That part stands.** But the
refusal rested on a question nobody had asked: *what does each table drive?*
Measuring it (`E-280`, `research/eink/WAVEFORM-TABLE-CONTENT.md`) answered:

| the compositor's mode | the vendor mode it asked for | the table | grey levels driven |
|---|---|---|---:|
| full | `EPD_FULL_GC16` (mode 2) | the `0x111` default row | **2** |
| partial | `EPD_PART_GC16` (mode 7) | the `0xD1` GC16 row | **16** |
| fast mono | `EPD_A2` (mode 12) | the `0x111` default row | **2** |

So the mode this kernel called *full* read the **two-level** waveform — the
same one the fast monochrome pass reads — and under the driver's own lane
array a black pixel got **no drive code at all** out of it (0 of 10 phases;
mode 7 gives 46 of 54). The dispatch was right; the *choice* was wrong.

**What changed:**

* the firmware's full refresh reads `EPD_FULL_GL16` (mode 3) — the
  sixteen-level row, the same one the partial refresh reads, so what
  separates the two is **how much of the panel was driven**;
* the simulator's two-level fast pass is now **read out of the board's
  table** (`texet_eink_simulator::levels_driven`) instead of being assumed
  from the mode's name;
* the simulator's residue order (full < partial < fast) now has a structural
  basis: the full and the partial read one family, and the fast pass reads a
  waveform that cannot clean the panel and cannot show grey.

**What the review got right, and this part does not undo:** the review's
complaint that the model compared two families was correct, and the model was
repaired at the model. The *mode choice* was a separate defect, one layer
down, and it only became visible once the tables were measured.

### The third part (2026-11-10, evening): which pixels a refresh moves, and what the review's P1.1 was really about

The second part measured *what the tables drive*. The question it left open
is the one the review's §2 was really about: **not** how much residue a
refresh leaves, but **which pixels the panel is told to move at all**.

Counting the two polarities per (target, carried tone) pair over each
waveform gives the **imbalance** (`E-282`,
`research/eink/WAVEFORM-TABLE-CONTENT.md` §2). Three facts:

* the **diagonal is zero** — a pixel already at its target is **not moved**;
* the two-level row moves **exactly two pairs** — black out of white, white
  out of black — and its nine phases out of ten all push one way, so the
  flip is complete;
* the imbalance grows with the distance, so the strongest drive for a target
  is the far end of the scale.

**What changed in the simulator:**

* it keeps the **source buffer** — the page's previous tones, which is what
  the driver carries per pixel (the lane array, `E-281`) because the device
  cannot read the glass back — and asks the table's balance
  (`waveform_moves()`) **which pixels move**;
* a pixel the waveform leaves alone keeps its tone, **ghost included**: a
  partial refresh now leaves the ghost of an unchanged pixel behind, exactly
  as the device does, and the fast monochrome pass flips only what changed;
* the full refresh drives every pixel **as if it were at the far end of the
  scale** — the strongest drive the table has for that target, and the only
  one that moves every pixel. Without it a full refresh could never clean a
  pixel that did not change;
* the fast monochrome residue anchor moved from `0.55` to `0.02`: the legacy
  number came from the old structural law, anchored so that a
  **single-phase** drive would leave it, and this board's `EPD_A2` runs ten
  phases, nine of them pushing one way. What the pass leaves is the pixels
  it does not move — the panel's history, ghost included.

**What this says about the review.** §2 asked for the model to stop guessing
and start using the recovered structure. It now does — not only for the
residue's magnitude, but for **which pixels the refresh touches at all**.
That is the difference between a panel simulator and a compositor preview,
and it was worth the measurement.

**What the review's verdict would now say:** the geometry (§1) and the
register sequence (§3) are still absent, and the timings are still
placeholders. The *ghosting* — §2's subject — is now derived from the
board's own tables rather than from a law over the phase count.

### The fourth part (2026-11-10, night): a panel that remembers, and a cost that is the device's own

Two things the mission asks of the host simulator were still prose rather than
numbers, and one of them was worse than prose: **the preview could not ghost
at all**.

**The glass now remembers.** The desktop companion built a **fresh**
`SimulatedPanel` for every call — so every preview started from a blank
glass, and the residual image could never accumulate. The companion now keeps
**one** panel (and the compositor that owns it) for the whole session
(`apps/desktop-companion/src-tauri/src/lib.rs`, `SessionPanel`):

* the second refresh is planned against the **panel state** — what the driver
  last wrote — while the **glass** keeps what the refresh actually left;
* turning a page twice therefore shows the ghost the first turn left, and the
  scheduler's escalation to a full refresh appears when it should;
* the console shows **two** pictures: the *glass* (what the panel shows, ghost
  included) and the *target* (what the page asked for). The difference
  between them **is** the ghost.

The companion also gained the modes the mission lists and the console did not
have: a **refresh queue** (steps run one after another against the same glass
— the device's controller serialises refreshes, and a *sequence* is what
shows what a session does to a panel), a **timed refresh** (an idle refresh
every N seconds), and an **export of the test frames** (the glass and the
target, written out unchanged, so they can be compared with the golden frames
the compositor is checked against).

**The cost is now a number, and it is the device's own.** The review's §5
complained that the CLI reported "cost" in the sense of *pixels*, while the
thing that actually costs the device is **memory**. The drive codes are one
byte per source word, per phase (`E-142`), the page is **120 000 words** at
the panel's geometry, and the kernel allocates the codes, the source window
and the lane array **before** it drives the panel. So:

| refresh | codes | window + lanes | total |
|---|---:|---:|---:|
| GC16, 54 phases (`E-280`) | 6 480 000 B | 480 000 B | **6 960 000 B** |
| fast mono, 10 phases (`E-282`) | 1 200 000 B | 480 000 B | **1 680 000 B** |

These are the numbers the kernel's **refusal** is built on (16 MiB heap, a
bump allocator that never frees), and they now live in **one** function —
`texet_platform_rk29::ebc::refresh_footprint_bytes` — which the kernel calls
for its threshold and the simulator carries in every refresh record
(`RefreshCost`). The CLI prints them; the companion prints them.

**What the review's verdict would now say.** The geometry (§1) and the
register sequence (§3) are still absent, and the timings are still
placeholders. The ghosting (§2) is derived from the board's own tables, the
panel now *keeps* its ghost, and the refresh's **cost** is the device's own
arithmetic rather than a sentence about pixels.
