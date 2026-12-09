# Night run plan — 2026-12-10/11 (autonomous, YOLO)

**Why this file exists.** The owner goes to sleep and hands the bench over. This
plan says what may be done without asking, in what order, and where the run must
stop. It is written to be followed by a fresh session that has only the repo.

## Goal

Advance the panel bring-up overnight **without risking the device**, and leave a
morning report with evidence. In order of value:

1. A **hands-free loader entry** — the keystone: every write now needs the owner's
   HOME gesture because `reboot loader` crashes.
2. A **front light** in this kernel, so bench photographs stop depending on room
   light.
3. One **panel experiment** chosen by evidence, not by guess.

## Non-goals

No vendor-blob edits, no pushes, no `e`/`j`/`P`, no `l`/`L`, no `M`/`B`, and
`w` only as one deliberate typed command after every gate below passes. No
second write to the same partition in one night without a human decision. No
changes to `AGENTS.md`.

## Hard constraints that do not relax at night

* The write protocol of `AGENTS.md`: exact-SHA registration and approval, fresh
  full 16 MiB backup with its own hash, a preflight against a **live** read-back,
  one write, a complete read-back with the loader digest and all nine rules.
* The loader erases up to the 4 MiB mark, so the rollback is the **full backup**,
  never a prefix.
* A crash costs a power cycle, which needs hands. So: **anything that can wedge the
  board is scheduled where a failure ends the night cleanly**, not mid-sequence.
* Console output is read as **lines** (`scripts/capture_lines.py`), never grepped
  raw. Photographs are evidence only with their cue timestamps.
* Board80 (`a4660979`) is on the board now; its record is `§139.9`.

## Waves

Each wave is read-only research first, then implementation, then proof. Research
waves run **in parallel** as child sessions (`task`, `deepseek/deepseek-flash`,
effort high); writers never share a file.

### W0 — research, parallel, read-only (no device)

| # | question | why it blocks |
|---|---|---|
| 1 | Which CRU gate bit and which register runs the **PWM** block at `0x20050000`, and what is the iomux field for `gpio1b5` → PWM0? | without it the front light cannot be enabled at all |
| 2 | What exactly does `loader_reboot.rs` copy into SRAM, and which instruction faults (`EXCEPTION slot=4`)? Compare against the factory stub byte for byte. | the crash is the only thing keeping writes hands-on |
| 3 | Which LUT row does the EBC actually apply for mode 1 vs mode 3, and what does `prepare` stage (`crc=0x0aac1d35`, 54 chunks)? | the artefact tracks the mode, not the payload (§139.9) |

Acceptance: each answer cites `file:line` or a binary offset, and states what is
unknown. A wave that cannot answer says so and stops; no invented values.

### W1 — front light (code, additive)

Add PWM enable to the board preparation path: clock gate, pin mux, `period`,
`duty`, `ctl`. Brightness is a build-time or boot-time constant, defaulting to
**off** so an image never lights the panel unexpectedly. Host test: the register
sequence and the duty arithmetic (`brightness x period / 255`). Board proof: the
panel lights with the room dark.

Acceptance: gate green; on the board the light comes on and the photograph shows
the panel without room light.

### W2 — loader entry (code, the risky one)

Fix the trampoline from W0.2, or replace it with the simplest path that reaches
RockUsb. **Test it once while the owner is still reachable if possible**; if not,
run it as the last act of the night, because a failure leaves the board halted
until morning.

Acceptance: from our kernel, the board re-enumerates as `2207:290a` and
`rkflashtool v` answers; the next boot reaches our image again.

### W3 — one panel experiment

Only after W1 and W2 succeed, and only from W0.3's evidence. One variable, one
write, one boot, one paired capture. If the staged LUT row is the answer, the
experiment is the row; if not, the plan says so and stops.

Acceptance: the pre-registered optical criterion of `docs/task.md` — two legible
labels, one at the bottom, no band across the interface — or an explicit negative.

### W4 — morning report

One file per wave under `target/night-2026-12-10/` plus a dated section appended
to `docs/MISSION-STATE.md`: what was tried, what was measured, what changed on the
glass, what is still unknown. Commit only, never push.

## Stop conditions

Stop the whole night, leave the board in a known state and write the report if:

* a preflight, a read-back, or the loader's rules fail;
* the board stops answering on UART **and** USB;
* a write would be the second one in the night without a human decision;
* a wave's premise turns out false (then record the refutation and stop that
  wave, not the night).

## What "YOLO" means here, precisely

Autonomy covers: reading anything in the repo, running the gate, building images,
running host tests, writing code and tests, committing, and **one** verified write
per approved experiment. It does not cover: pushing, editing vendor artefacts,
touching `AGENTS.md`, weakening the write protocol, or deciding on its own that a
failed premise means "try something else on the board".

## Morning reading, in one screen

1. `docs/MISSION-STATE.md` §139 and the new dated section.
2. `target/night-2026-12-10/REPORT.md`.
3. The last `target/boardNN-session/*.jpg` with its cue timestamps.
