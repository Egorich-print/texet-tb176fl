# Device acceptance — what Phase 1 must prove

**Status:** prepared 2026-12-02; **every device row is UNMEASURED**. This is
the checklist that decides whether Phase 1 is done, not the list of things
that would be nice to see. A row passes only with its own artifact.

## The rules

* One criterion, one method, one artifact. A photograph, a console capture
  read as lines, or a meter reading — not a recollection.
* A host test is not a device result. A QEMU result is not a device result.
* Every row carries a label: hardware-verified, qemu-verified, host-verified,
  model or UNKNOWN. A row without an artifact stays UNMEASURED.
* A failed row is recorded as failed, with its artifact. It is not reworded.
* The safety rules of docs/flashing/RECOVERY-PLAN.md and
  docs/development/VCOM-QUEUE.md apply to every step here too.

## Preconditions

* The VCOM rail is up and a **measured** voltage exists
  (docs/development/VCOM-QUEUE.md, steps 1–3).
* The panel image was built by scripts/build-board-image.sh with that
  voltage, and written under the full preflight.
* The console capture covers the boot from the loaders first line; the
  capture is read with scripts/capture_lines.py, never searched raw.
* The current boot partition has a backup with its own sha256.
* The multimeter, the console adapter and the photograph setup are at hand.

## A. Boot and glass

| # | Criterion | Method | Pass | Artifact |
|---|---|---|---|---|
| A1 | Cold boot reaches the library | power-on to the first library frame | at most 1.5 s | console timestamps + photo |
| A2 | The panel is driven | console says frame=done with the boards container | frame=done, no exception | capture lines |
| A3 | Page turn is usable | tap the right third; time to the finished page | at most 400 ms total, CPU at most 100 ms | stopwatch/console + photo |
| A4 | Partial refresh does not ghost after ten turns | ten page turns, then a full refresh | no visible residue in the photograph; the tools own threshold | photo + scripts/residue-from-photo.py |
| A5 | Contrast and tones | the calibration pattern at the three stages | all sixteen levels distinguishable; no stuck rows | photo + scripts/residue-from-photo.py |

## B. Touch and keys

| # | Criterion | Method | Pass | Artifact |
|---|---|---|---|---|
| B1 | The tap thirds work | five taps in each of the left, middle and right thirds | every tap is the expected action | capture/photo + note |
| B2 | The quarter turn is settled | a tap on a known row opens that row | the row under the finger, for the chosen rotation | capture/photo |
| B3 | The keyboard works | Back, Left, Right and the power key | the expected screen/page; the power key reaches the app | capture/photo |
| B4 | A stuck touch recovers | hold a finger through a refresh, lift | no phantom repeat; next tap works | capture |

## C. Clock, battery, front light

| # | Criterion | Method | Pass | Artifact |
|---|---|---|---|---|
| C1 | The RTC keeps time across power | set the time, remove power, boot, read | the time advanced, not reset | console/date + photo |
| C2 | Battery percentage is honest | the meter and the status bar at three voltages | within 5 percentage points | meter reading + photo |
| C3 | Low battery warns before it dies | discharge to the warning | the warning appears; the position is saved | capture/photo |
| C4 | Front light levels | levels 0, 13, 26, 39, 52 | five distinct, stable brightnesses; no flicker | photo series |
| C5 | The charge state is readable | USB in and out | the status shows charging/charged; no false full | photo + meter |

## D. Sleep, state, storage

| # | Criterion | Method | Pass | Artifact |
|---|---|---|---|---|
| D1 | Sleep and wake | let it sleep; wake on the power key | same page within 1.0 s | timestamps + photo |
| D2 | The position survives a power cut | pull power at ten different moments | at most one state record lost; the book reopens | capture + state files |
| D3 | The SD slot is real | photograph/teardown; insert a card | slot present and the card is detected, or the answer is no | photo + console |
| D4 | Reading hours | a logged discharge | at least 20 h of reading, or the measured number | log |

## What is already proven, and is not a device row

| Fact | Label | Where |
|---|---|---|
| The kernel boots in QEMU through twelve milestones | qemu-verified | scripts/run-qemu-smoke.sh |
| The host suite, the golden corpus and the UI frames pass | host-verified | scripts/gate.sh, tests/golden, tests/golden/ui/screens.fnv |
| Touch reports map to panel taps, both turns | host-verified | crates/platform-rk29/src/touch.rs |
| Battery arithmetic follows the factorys curve | host-verified | crates/platform-rk29/src/battery.rs |
| The RTC driver reads and writes the BCD block | host-verified | crates/platform-rk29/src/rtc.rs |
| The panel was driven once, 2026-11-10 | hardware-verified | E-258 |

## The verdict

Phase 1 is **not done** while any device row is UNMEASURED. A row may be
closed with a negative result only if the result is the answer the row asks
for — for example D3 may pass with "there is no SD slot" if that is what the
photograph and the console show.

The session order, the stop rules and the measurement pads are in
docs/development/VCOM-QUEUE.md and docs/flashing/DEVICE-SESSION.md. The
budgets in docs/PERFORMANCE.md are targets; this file is where a target
becomes a result.

## Artifacts

Name each artifact with the row it answers, for example A1-boot-photo.jpg,
A2-capture-lines.txt, C2-meter-1.txt. A session that produces no artifact
closes no row.
