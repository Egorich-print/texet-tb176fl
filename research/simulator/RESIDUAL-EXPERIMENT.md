# The residual experiment — what the glass keeps, measured in three photographs

**Date:** 2026-11-11 · **Scope:** the third of the simulator's three missing
numbers — the **residual image** the panel keeps after a refresh.

**The question.** The simulator's residue model is a **calibration**: three
constants (`0.02` full, `0.10` partial, `0.02` fast mono), chosen to have the
right *order* and anchored on a structural law that the board's own waveform
then falsified (`E-282`). The absolute value of the residual is a property of
**this film** — no table, no waveform and no datasheet carries it. The only
way to it is a **photograph of this board's own glass**.

**The obstacle, until now.** A full refresh **cleans** the glass: it carries
the opposite extreme of every target and moves every pixel, so a photograph
after it shows a clean picture and no residual at all. The residual is what a
**partial** refresh leaves — and a partial refresh has to carry the page's
**previous tone**, because the table's balance is what makes a differential
update differential (`E-281`, `E-282`). **That path was not implemented**: the
driver refused rather than guess (`firmware/drivers/src/lanes.rs`).

**The answer.** The path is implemented, the pattern it is measured on is
built as a **sequence of stages**, and **one visit to the book** now produces
**three photographs** — one per refresh mode — each of which carries its own
calibration.

---

## 1. What the differential drive is

The board's own tables are indexed by **(target grey, the tone the pixel is in
now)**: the sixteen 2-bit lanes of a grey's word are the sixteen possible
current tones, and the code says how hard to push that pixel from there
(`E-281`). So the array the driver carries per pixel is **the tone the pixel
is in now** — and the device cannot read the glass back, so that is what it
last wrote: **the page's previous tone**.

The **imbalance** of the two polarities says where the drive cancels out
(`E-282`), and on this board's `0xD1` GC16 row it cancels out **on the
diagonal**: a pixel that is already at its target is **not moved**. That is
the differential behaviour in one number — an unchanged pixel keeps its tone,
**ghost included**.

⇒ **the driver now carries the previous tone** (`lanes::differential_lanes`,
`lanes::lane_array_into`), and a differential refresh without the history
still **refuses** rather than guessing.

⇒ **and nothing at the controller distinguishes a full from a partial drive
on this board.** The DSP groups put modes 2, 3, 6 and 7 in **one** group
(`crates/platform-rk29/src/mode.rs`), so the full mode (3) and the partial
mode (7) write the **same** DSP control word (`0xF8030000`) and read the
**same** waveform table (the `0xD1` row, 54 phases at 22 °C, `E-280`). The
**only** difference between them is **what the driver carries** — the
opposite extreme, or the tone the pixel is in now.

---

## 2. The pattern — four stages, not one picture

One visit to the book must measure as much as possible: every extra trip
costs the owner a power cycle and a photograph. So the pattern is not one
picture but **four stages**, and each is driven in the mode that measures a
*different* residue.

| stage | mode | what it measures | photograph |
|---|---|---|---|
| `base` | full (3) | nothing — it is the **reference** picture | — |
| `fast` | fast mono (12) | the **fast monochrome** pass's residue | **A** |
| `full` | full (3) | the **full** refresh's residue | **B** |
| `differential` | partial (7) | the **partial** refresh's residue | **C** |

**The stages are a chain.** Each one starts from the state the previous one
left, so the tone a measurement starts from is a **fact** — the previous
stage's target — and not a guess.

### The clean ladder — the reference

**Sixteen patches, one per grey level**, in the **top** half. They are drawn
in the base stage and the differential stage does **not** touch them: they are
at their target, the diagonal balances out, and they are not moved. They
therefore show what the panel renders **cleanly** — and that is what makes a
faint tint in the other ladder readable as *a number of levels* instead of
"a bit grey".

| | |
|---|---|
| patches | 4 × 4 |
| size | 140 × 95 px |
| origin | (5, 5), step 150 × 100 |
| tones | 0, 1, 2 … 15 (row × 4 + column) |

### The residual ladder — the measurement

**Sixteen patches** in the **bottom** half, each one asked for a different
tone by the stage that measures it. What the glass shows afterwards is the
**residual** — how much of the old tone survived the drive.

| | |
|---|---|
| patches | 4 × 4 |
| size | 100 × 70 px |
| origin | (20, 420), step 140 × 90 |
| tones | 0, 1, 2 … 15 → **15 − tone** (the `full` stage) |

The sixteen inversions cover the whole range: the first patch is asked to go
from black to white and the last from white to black — the two changes that
leave the most visible ghost — and the ones in the middle are asked for
changes of a single level, which the table's balance says are the **weakest**
drives (`E-282`).

The background is white in every stage, so it is **not** part of any change:
the changed area of the differential stage is exactly the sixteen patches —
**112 000 pixels**, which is **under** the scheduler's own threshold for a
partial update (`120 000`, `SchedulerPolicy::partial_update_pixel_threshold`).
That matters: a bigger change escalates to a **full** refresh, and a full
refresh cleans the glass — there would be nothing left to measure.

### The fast monochrome stage — two patches

The fast pass reads a **two-level** waveform: the board's own table drives
black out of white and white out of black and **nothing else** (`E-280`,
`E-282`). A grey patch asked for a grey is therefore **not driven at all**.

⇒ the stage asks the clean ladder's **black** patch (tone 0) for **white** and
its **white** patch (tone 15) for **black** — the only two pixels the
waveform can move. The board says so itself: `moved=26600/480000`, that is
2 × 140 × 95 pixels and nothing else.

**The pattern is a description, not a picture.** `texet_eink_core::pattern`
hands out the patches' rectangles and the tone each of them carries in each
stage, so the photograph can be read against the same numbers the device
drew — and `cargo run -p calibration-plan` prints that description as JSON
(`apps/calibration-plan`), so nothing about the layout is written down twice.

---

## 3. What the device does

The **panel** image drives **five** frames, in this order:

| # | what | mode | why |
|---|---|---|---|
| 1 | the **reader's page** | full (3) | the product path on the glass: a parsed, paginated, rasterised book, driven through the real registers. It is also a full refresh, so the glass is **clean** when the measurement starts. |
| 2 | the pattern's **base** stage | full (3) | sixteen clean patches and the residual ladder at the tones it starts from. |
| 3 | the pattern's **fast** stage | fast mono (12) | the clean ladder's black and white patches asked for the opposite tone — **photograph A**. |
| 4 | the pattern's **full** stage | full (3) | the residual ladder asked for the opposite end of the scale — **photograph B**. |
| 5 | the pattern's **differential** stage | partial (7) | the residual ladder asked for the tones the full stage left behind, every pixel carried in the tone it is in now — **photograph C**. |

**⇒ the order is the safety net.** The stage worth the most — the **partial**
one, the simulator's own `MEASURED_RESIDUE_PARTIAL` — is driven **last**. The
glass keeps its state, so a photograph taken late still measures it; the
stages before it are the ones that are lost.

### The pause — the photograph has a window

The glass can show **one** state at a time, so the next stage would overwrite
the picture before the camera had a chance. The experiment therefore
**pauses** after each photographed stage:

* the wait is **120 seconds** by default (`TEXET_PHOTO_PAUSE_MS` at build
  time);
* it is timed on the **kernel's own clock** when there is one, and on the
  board's **timer at its nominal rate** when the console calibration failed —
  the timer is a hardware counter that runs either way;
* the console says which, because **a pause that did not happen is a pause
  the owner has to know about**.

⇒ **the rail stays up during the pause.** The experiment runs inside one
rail cycle — rail up, panel up, frames, rail down, panel down — in the
factory's order (`firmware/kernel/src/vcom_hw.rs`) — and the pause is inside
it. So the VCOM rail is up, and the panel powered, for the length of the
wait: the bias sits on the film with no drive codes running, which is what
the panel does between refreshes anyway, and the same rail-up hold the
**probe** image does while the owner's meter is on it. It is a deviation
from the factory's *cycle*, and it is deliberate: the alternative — tearing
the rail down and up again between stages — would put the panel's own power
through a second cycle for a picture that needs no drive.

### The memory

The five frames share **one** set of buffers: the drive codes are one byte per
source word **per phase** (`E-142`), so this panel's GC16 waveform needs
**6.5 MB** of them, and the heap's allocator never frees
(`firmware/kernel/src/heap.rs`).

The per-refresh allocations are gone as well. The frames used to cost
**960 KB each** — a temporary word array in the driver's `publish`, a lane
array per refresh, a clone of the frame and a clone of the history. The lane
array and the history are now the run's **own** buffers, filled again for
every stage, and the packing goes **straight into the source window**.

⇒ the peak heap after the whole experiment fell from **15 591 176** to
**13 678 970** bytes: **1.9 MB** returned, and the free heap rose to
**3 098 246** bytes. That is what made the extra stages free.

### The console

```text
panel: reader moved=480000/480000
panel: residue: stage=base mode=full moved=480000/480000 changed=324800
panel: residue: stage=fast mode=fast_mono moved=26600/480000 changed=26600
panel: residue: PHOTO A — the glass shows the fast stage; photograph it now
panel: residue: waiting 120000 ms for the photograph
panel: residue: stage=full mode=full moved=480000/480000 changed=138600
panel: residue: PHOTO B — the glass shows the full stage; photograph it now
panel: residue: waiting 120000 ms for the photograph
panel: residue: stage=differential mode=partial moved=112000/480000 changed=112000
panel: residue: PHOTO C — the glass shows the differential stage; photograph it now
panel: residue: waiting 120000 ms for the photograph
panel: residue: the experiment is over — the glass keeps the differential stage
```

⇒ `moved=480000/480000` is the **full** refresh: every pixel, because it
carries the opposite extreme of every target.
⇒ `moved=26600/480000` is the **fast monochrome** one: only the black and
white patches — the two-level waveform moves nothing else.
⇒ `moved=112000/480000` is the **differential** one: **only the residual
ladder** — the clean ladder was not moved, which is the whole point.
⇒ the frame's **duration** is on the same lines (`refresh=<ms> ms`,
`per-phase=<ms> ms over <n> phases`, `E-295`), so one visit produces the
residues **and** the durations.

**⇒ and the simulator already reproduces those three counts.** Driven through
the same pattern, the same stage order and the same modes, the model counts
**480 000 / 26 600 / 480 000 / 112 000** — the device's own numbers, pixel
for pixel (`E-308`; the test runs in the gate). So the picture the camera
will see is the picture the **model** predicts, and the one thing that could
be checked without the glass **is** checked: *which* pixels each refresh
moves. What is left for the photographs is the other number — how much of
the old tone survives — and §4b says how the photograph tests even that.

---

## 4. How the photograph is read

1. Photograph the panel in flat light, straight on, after the console says
   *photograph it now*. The glass shows that stage.
2. For each **reference** patch, take the mean grey of its interior. That is
   the panel's rendering of its tone — the **calibration** that turns a photo
   into a number.
3. For each **measured** patch, take the mean grey of its interior and
   convert it to a tone with that calibration. That is the **observed** tone
   after the drive; the patch's **target** and its **old** tone are known.
4. The residue of that patch is the fraction of the old tone that survived:

   ```text
   residue = (observed − target) / (old − target)
   ```

   — the very number the simulator's `mix_tone` uses
   (`texet_eink_simulator`, `GhostingModel::residue`).

The measured value goes into `texet_eink_simulator::MEASURED_RESIDUE_PARTIAL`
( or `MEASURED_RESIDUE_FULL`, or `MEASURED_RESIDUE_FAST_MONO`) **together
with** its provenance, exactly as the measured per-phase price goes into
`texet_platform_rk29::waveform::MEASURED_PHASE_MS` (`E-295`). Until the
photographs exist, the constants are `None` and every tool says the residue is
a **calibration**, not a measurement.

**The tool.** `scripts/residue-from-photo.py` does the reading: it takes the
plan (`cargo run -p calibration-plan`), the photograph and the stage, finds
the screen in the photograph, works out which way round the device was held,
builds the calibration from the reference patches, and prints the residue of
every measured patch with its own quality verdict — a photograph with uneven
light or a wrong crop says so instead of printing a clean-looking number.

```text
cargo run -p calibration-plan --quiet > /tmp/tb176/plan.json
scripts/residue-from-photo.py --plan /tmp/tb176/plan.json \
    --stage differential --photo /tmp/tb176/photo-c.jpg --out /tmp/tb176/c.json
```

The human report (the table of patches and the verdict) goes to **stderr** and
the JSON to **stdout**, so the JSON can be piped straight into a file. The
tool's own test is a **synthetic photograph with a known residue** (0.12): it
writes the picture, reads it back through the whole pipeline and fails if the
number comes out wrong — `scripts/residue-from-photo.py --self-test`. The gate
runs it, because a reader that gets the glass wrong would put a wrong number
into the model and nothing else would notice.

**Where the number lives.** The measurements are recorded in **one** file,
`research/simulator/panel-measurements.json` (`texet.panel-measurements/1`):
the value, the date, the artefact it was read from and that artefact's
SHA-256. The Rust constants that consume it are checked against that record
by `scripts/check-panel-measurements.py`, which the gate also runs: a value
means a `Some`, the constant carries the record's number, and its provenance
names the evidence and the artefact's hash. So the number and its source
cannot drift apart — which is the one way a "measurement" quietly becomes a
guess.

## 4b. The photograph is also a **test** (2026-11-11)

The residue model is **one constant per mode** — `0.10` for the partial, and
so on — and the measurement reads **sixteen** patches. Those two facts only
agree if the residue really is the same for every pair.

**⇒ the board's own table says the sixteen pairs are not the same.** The
drive of a `(target, carried)` pair is a sequence of two-bit codes, and its
**balance** — the pulses towards the target minus the pulses away from it —
is the drive's *length*. Across the sixteen pairs this experiment measures
(the anti-diagonal `(15 − L → L)`) the board's own table pushes with anything
from **two** pulses to **twenty-one** (`E-307`). The balance counts the
*codes*; the amplitude of a pulse is not in the code (`E-282`'s limit) — but
the length is the panel's own number, and it differs by tenfold.

**⇒ so the plan now carries the model's prediction, and the reader compares.**
`cargo run -p calibration-plan` prints, per measured patch: the tone the
driver **carries**, the **drive length** in pulses, and the **tone the model
expects** the glass to show. `scripts/residue-from-photo.py` compares the
measurement with that prediction and says how many patches agree — the
tolerance being the photograph's own noise (its calibration RMS, at least one
grey level):

```text
--- the model against the photograph ---
  patch   pulses   model   photo   difference
     16       21   2.00    2.05      +0.05
     …
the model agrees with the photograph on 14 of 14 patches (within 1.0 grey
levels), the RMS of the difference is 0.0419 grey levels
```

**⇒ what a disagreement means.** If the residues come back *different* from
patch to patch, the simulator's constant is wrong for this panel, and the
measurement says which pairs differ — the table says how hard each of them is
pushed, so the model can be given a per-pair residue instead of a scalar. If
they come back the *same*, the constant is right, and the photograph says so
about sixteen pairs rather than one.

⇒ **evidence:** `E-307`.

---

## 4a. The one thing the second frame depends on

The experiment drives **five** frames, and the frames after the first wait
for the frame-done bit like the first one does. **Whether that wait still
means anything after the first frame is an inference, and it is stated here
because it is the experiment's one soft spot.**

The factory's own software **never writes the frame-done bit**. The
acknowledge writes the controller's **shadow** into `REG 0x3C` — and that
shadow is built from the frame's ending word (`0x8028` for the whole-page
form) by OR-ing `0x40`, `0x80`, `0x100` and `0x10` into it
(`research/eink/wave3/EBC-IRQ.md`, `E-270`). **Bit 1 — the frame-done flag —
is not among them.** So the software does not clear it, and the status bits
are cleared by writing the shadow (`EBC-IRQ.md`).

⇒ **the controller must clear the flag itself**, and the only place it can is
when a frame starts. `INFERRED`, and the reasoning is the factory's own
behaviour: **the factory's reader drives frames back to back** (page turns,
the boot animation), and a latched flag would make its handler fire for ever
— so the flag is cleared between frames, by the controller, before the next
frame's completion.

⇒ **if that inference is wrong**, the second frame's wait returns at once and
its duration is a number that means nothing — and the third frame would be
driven while the panel is still busy with the second.

⇒ **the kernel is honest about it.** The report says
`refresh=<ms> ms (the frame returned at once — the frame-done flag may be
latched)` when the wait comes back in less than a millisecond, which is what
a latched flag looks like. A frame that returns at once has **not** been
measured, and the console must not pretend otherwise.

⇒ **the first frame is the one the simulator's cost model needs** (the price
of a phase), and it is the frame that has no such doubt behind it.

## 5. What this does **not** settle

* **What the two codes mean** (which polarity darkens) and the **per-phase
  amplitudes**: the table's balance counts codes, and a waveform whose effect
  lives in the amplitudes is invisible to it (`E-282`). The photograph
  measures the *outcome*, which is why it is the measurement and the balance
  is not.
* Whether the panel's **region**-limited drive (`setUpdateRegion`) changes
  anything on this board: the experiment drives the **whole** panel and lets
  the *tones* decide what moves. A region-limited drive is a separate
  question (`E-281`'s open neighbour).
* The **glass after the fast monochrome stage** beyond the two measured
  patches: the waveform cannot show grey, so there is nothing else to read
  there.

---

## 6. The files

| what | where |
|---|---|
| the pattern (layout, tones, the four stages) | `crates/eink-core/src/pattern.rs` |
| the plan as JSON | `apps/calibration-plan` |
| the reading of a photograph | `scripts/residue-from-photo.py` |
| the differential lane array | `firmware/drivers/src/lanes.rs` (`differential_lanes`, `lane_array_into`) |
| the five-frame run and the pause | `firmware/kernel/src/display.rs` (`PanelRun`, `drive_panel_experiment`, `photo_pause`) |
| the clock the pause is timed on | `firmware/kernel/src/clock.rs` (`wait_about_ms`) |
| the console protocol | `firmware/kernel/src/main.rs` (`report_refresh`) |
| the measured-residue hooks | `crates/eink-simulator/src/lib.rs` (`MEASURED_RESIDUE_*`, `measured_residue`) |
| the record of the measurements | `research/simulator/panel-measurements.json` |
| the check that the record and the constants agree | `scripts/check-panel-measurements.py` |
| the panel's nominal temperature (plan and drive) | `crates/platform-rk29/src/waveform.rs` (`NOMINAL_PANEL_TEMPERATURE_C`) |
| the session runbook | `docs/flashing/DEVICE-SESSION.md` §6 |
