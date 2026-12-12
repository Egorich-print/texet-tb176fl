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

## W0 findings (filled in as the studies land, 2026-12-10)

### W0.1 — the PWM gate and the mux for the front light: **answered**

* **Clock gate:** CRU `CLKGATE2_CON`, offset **`0x64`** (physical `0x2000_0064`),
  **bit 21**, mask `0x0020_0000`, **active low** — clear it to run the clock.
  Derivation: the factory's `pwm` clock object is at file `0x4E3AE0`, its gate-id
  byte at `+0x44` (file `0x4E3B24`) is **85**; `(85>>5)*4 + 0x5C = 0x64`,
  `85 & 0x1F = 21`. Written by `gate_mode` (file `0x34974` opens) through
  `clk_enable` at file `0x192AB4`, *before* the first PWM write.
  **Corroborated live:** the factory read `CLKGATE2 = 0x07CC300E` with bit 21
  **clear** while the light was on at brightness 130.
* **Pin mux:** `GPIO1L_CON` = GRF + `0x50` (physical `0x2000_8050`), field
  **bits 27:26** (shift 26), **function 1 = PWM0** (0 = GPIO). Factory record
  `gpio1b5_pwm0_name` at file `0x4DF6FC`; call sites `0x4046C` (to PWM) and
  `0x403B4` (back to GPIO on suspend).
* **GPIO 186:** the factory drives it as an **output held high** — `direction_output(186, 0)`
  at `0x4049C`, `set 186 = 0` at `0x404A8`, `msleep(50)`, `set 186 = 1` at
  `0x192B20/0x192B2C`. ⚠ The same pin is the EBC's panel-power line and
  `ebc_power_off` also drives it high (file `0x401B8`), so the polarity is
  **contested** in the tree (`FRONTLIGHT-DEEP.md` §6.1–6.4). This kernel's panel
  path already drives it, so the front light should start with **gate + mux + PWM
  only** and touch 186 only if the glass stays dark.
* Registers to write, already measured live: `period = 18000` (`0x4650`),
  `duty = brightness * period / 255`, control `0x9`; block at `0x20050000`.

### W0.2 — the loader-reboot fault: **answered, and the recorded cause was wrong**

The fault is inside our own clock_gating, not in the factory stub: the two
unconditional prints that must follow the gating are absent from the capture while
the console was alive. The ambiguous exception branch discards sp and dfar, so the
instruction cannot be named yet. Four fixes, none touching the trampoline, are in
docs/MISSION-STATE.md section 140.

### W0.3 — which LUT row the EBC applies: **answered after the run**

Mode 1 and mode 3 both resolve to the **same** `0xD1` row, slot 2, the 54-phase
band-7 table (structurally, through `ModePath::for_mode_id` and
`LutSlot::for_mode_id`), and the board proves it: both stage
`crc=0x0aac1d35`, `nz=3361`, 3456 bytes. The DSP word is the only mode-level
difference. **No LUT experiment is warranted.**

## Night outcome (at the end of the autonomous run)

> **Morning follow-up:** the owner approved one additional write, outside the
> night run. Board82 completed the hands-free RockUSB round trip and its front
> light worked with external light removed. Home was still not readable. The
> book was left running Board82. See [MISSION-STATE §142](MISSION-STATE.md#142-board82-hands-free-loader-round-trip-on-the-board-2026-12-10-morning).

* **W1 (light)** — implemented, and **the sequence ran** (`brightness=130
  duty=9176`, 82.194 s). The glass stayed dark: both photographs are black. The
  next variable is the LED rail (GPIO 186); Board82 adds the PWM read-back that
  separates "the block never received the writes" from "the rail is off".
* **W2 (loader)** — the real defect was not the trampoline: the gating table
  carried two transcribed addresses. `0x10100000` is the read-only **BootROM**
  (the factory writes `0x10000000`, the 32-bit wrap); `0x1012_1C0C` is the GPU
  (the factory writes `0x1021C00C`, eMMC). Corrected, the gating completes and
  the **loader starts** (`Loader DDR Init`, `Start RockUsb`) — then the loader's
  first IRQ lands in this kernel's **VBAR** and halts it. The factory kernel
  never writes VBAR; Board82 restores the reset value `0` before the jump.
* **W3 (panel)** — the one experiment was the image-address pair (`0x24` = the
  Home buffer, `0x28` = 0, the form `ebc_frame_start` uses). It ran, but with
  the room dark and the light off there is **no optical result**; repeat it with
  a working light.
* **W4 (report)** — `target/night-2026-12-10/REPORT.md` and
  `docs/MISSION-STATE.md` §141.
* **Stop condition** — the board is halted at `EXCEPTION_HALT` and needs a power
  cycle. The night's one write was spent; **Board82 is prepared, not written.**
