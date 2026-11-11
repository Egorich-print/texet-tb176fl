# The residual experiment — what the glass keeps, measured in one photograph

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
built, and **one photograph** now carries the whole measurement — including
the calibration that makes the number readable.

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
`lanes::lane_array_with_history`), and a differential refresh without the
history still **refuses** rather than guessing.

⇒ **and nothing at the controller distinguishes a full from a partial drive
on this board.** The DSP groups put modes 2, 3, 6 and 7 in **one** group
(`crates/platform-rk29/src/mode.rs`), so the full mode (3) and the partial
mode (7) write the **same** DSP control word (`0xF8030000`) and read the
**same** waveform table (the `0xD1` row, 54 phases at 22 °C, `E-280`). The
**only** difference between them is **what the driver carries** — the
opposite extreme, or the tone the pixel is in now.

---

## 2. The pattern

Two ladders, both on the panel's own geometry (**600×800**, `E-209`).

### The clean ladder — the reference

**Sixteen patches, one per grey level**, in the **top** half. The
differential refresh does **not** touch them: they are at their target, the
diagonal balances out, and they are not moved. They therefore show what the
panel renders **cleanly** — and that is what makes a faint tint in the other
ladder readable as *a number of levels* instead of "a bit grey".

| | |
|---|---|
| patches | 4 × 4 |
| size | 140 × 95 px |
| origin | (5, 5), step 150 × 100 |
| tones | 0, 1, 2 … 15 (row × 4 + column) |

### The residual ladder — the measurement

**Sixteen patches** in the **bottom** half, each one **inverted** by the
differential refresh: it was drawn in one tone and is asked for the opposite
one. What the glass shows afterwards is the **residual** — how much of the old
tone survived the new drive.

| | |
|---|---|
| patches | 4 × 4 |
| size | 100 × 70 px |
| origin | (20, 420), step 140 × 90 |
| tones | 0, 1, 2 … 15 → **15 − tone** |

The sixteen inversions cover the whole range: the first patch is asked to go
from black to white and the last from white to black — the two changes that
leave the most visible ghost — and the ones in the middle are asked for
changes of a single level, which the table's balance says are the **weakest**
drives (`E-282`).

The background is white in both stages, so it is **not** part of the change:
the changed area is exactly the sixteen patches — **112 000 pixels**, which
is **under** the scheduler's own threshold for a partial update
(`120 000`, `SchedulerPolicy::partial_update_pixel_threshold`). That matters:
a bigger change escalates to a **full** refresh, and a full refresh cleans
the glass — there would be nothing left to measure.

**The pattern is a description, not a picture.** `texet_eink_core::pattern`
hands out the patches' rectangles and tones, so the photograph is read
against the same numbers the device drew. Nothing about the layout is
written down twice.

---

## 3. What the device does

The **panel** image drives **three** frames, in this order:

| # | what | mode | why |
|---|---|---|---|
| 1 | the **reader's page** | full (3) | the product path on the glass: a parsed, paginated, rasterised book, driven through the real registers. It is also a full refresh, so the glass is **clean** when the measurement starts. |
| 2 | the pattern's **base** stage | full (3) | sixteen clean patches and the residual ladder at the tones it starts from. |
| 3 | the pattern's **differential** stage | partial (7) | the residual ladder inverted, every pixel carried in the tone it is in now. |

The three frames share **one** set of buffers: the drive codes are one byte
per source word **per phase** (`E-142`), so this panel's GC16 waveform needs
**6.5 MB** of them, and the heap's allocator never frees
(`firmware/kernel/src/heap.rs`). A second set would not fit in the 16 MiB
heap; the same set used three times does.

The console says what happened, and the last line says what to do:

```text
panel: 31 writes seq=factory offs=0c,10,…,3c,50 waveform=container
panel: geometry=600x800 words=120000 irq=0x00000002 img=ok codes=6480000/54ph win=0x02580320
panel: moved=480000/480000
panel: residue: base moved=480000/480000
panel: residue: diff 31 writes seq=factory offs=0c,10,…,3c,50 waveform=container
panel: residue: diff moved=112000/480000
panel: residue: changed=112000 patches=32
panel: residue: the glass shows the differential stage — photograph it now
```

⇒ `moved=480000/480000` is the **full** refresh: every pixel, because it
carries the opposite extreme of every target.
⇒ `moved=112000/480000` is the **differential** one: **only the residual
ladder** — the clean ladder was not moved, which is the whole point.
⇒ the frame's **duration** is on the same lines (`refresh=<ms> ms`,
`per-phase=<ms> ms over <n> phases`, `E-295`), so one visit produces the
residual **and** the durations.

---

## 4. How the photograph is read

1. Photograph the panel in flat light, after the console says *photograph it
   now*. The glass shows the **differential stage**.
2. For each of the **sixteen clean patches**, take the mean grey of its
   interior. That is the panel's rendering of tone `T` — the **calibration**
   that turns a photo into a number.
3. For each of the **sixteen residual patches**, take the mean grey of its
   interior and convert it to a tone with that calibration. That is the
   **observed** tone after the differential refresh; the patch's **target**
   is `15 − T` and its **old** tone was `T`.
4. The residue of that patch is the fraction of the old tone that survived:

   ```text
   residue = (observed − target) / (old − target)
   ```

   — the very number the simulator's `mix_tone` uses
   (`texet_eink_simulator`, `GhostingModel::residue`).

The sixteen patches give sixteen residues for sixteen different (old, target)
pairs. The simulator's model carries **one** number per mode, so the
measurement is a **calibration curve** against which that one number is
fitted — and the curve is worth more than the number: it says how the
residual depends on **how far** the drive has to push.

⇒ the measured value goes into `texet_eink_simulator::MEASURED_RESIDUE_PARTIAL`
**together with** its provenance, exactly as the measured per-phase price
goes into `texet_platform_rk29::waveform::MEASURED_PHASE_MS` (`E-295`). Until
the photograph exists, the constant is `None` and every tool says the residue
is a **calibration**, not a measurement.

---

## 4a. The one thing the second frame depends on

The experiment drives **three** frames, and the second and the third wait for
the frame-done bit like the first one does. **Whether that wait still means
anything after the first frame is an inference, and it is stated here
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

* The **absolute** residue of a **full** refresh: the experiment's third frame
  is the differential one, and only the final state is photographable. The
  full refresh's residue stays a calibration.
* The **fast monochrome** pass's residue: it is a two-level drive
  (`EPD_A2`, `E-280`) and needs its own pattern — one the fast mode can
  actually reach.
* **What the two codes mean** (which polarity darkens) and the **per-phase
  amplitudes**: the table's balance counts codes, and a waveform whose effect
  lives in the amplitudes is invisible to it (`E-282`). The photograph
  measures the *outcome*, which is why it is the measurement and the balance
  is not.
* Whether the panel's **region**-limited drive (`setUpdateRegion`) changes
  anything on this board: the experiment drives the **whole** panel and lets
  the *tones* decide what moves. A region-limited drive is a separate
  question (`E-281`'s open neighbour).

---

## 6. The files

| what | where |
|---|---|
| the pattern (layout, tones, the two stages) | `crates/eink-core/src/pattern.rs` |
| the differential lane array | `firmware/drivers/src/lanes.rs` (`differential_lanes`, `lane_array_with_history`) |
| the three-frame run | `firmware/kernel/src/display.rs` (`PanelRun`, `drive_panel_experiment`) |
| the console protocol | `firmware/kernel/src/main.rs` (`report_refresh`) |
| the measured-residue hook | `crates/eink-simulator/src/lib.rs` (`MEASURED_RESIDUE_PARTIAL`, `measured_residue`) |
| the session runbook | `docs/flashing/DEVICE-SESSION.md` §6 |
