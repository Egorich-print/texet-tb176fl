# The simulator's completeness — what is left, and what the book still owes

**Date:** 2026-11-11 · **Scope:** what stands between the host simulator and a
model that is as complete as this book allows it to be. This is an
**inventory**, not a wish list: every line says what the number is, what it
would take, and who can close it.

**The owner's mandate:** *"Книга на месте, можешь добирать всё что нужно для
симулятора чтобы не обращаться постоянно к книге"* — do everything the
simulator needs **without** the book, so that the book is asked as rarely as
possible and each visit produces as much as possible.

⇒ **the short answer:** the simulator is closed on everything that can be
closed without silicon. What is left is **four numbers and one gate** — and
the gate is the rail's voltage, without which the four cannot even be
reached. The whole remainder is **one visit**.

---

## 1. The inventory

| # | what | state | closes with | evidence |
|---|---|---|---|---|
| 1 | the **VCOM rail's voltage** | `UNKNOWN` — the chip could not be read | the probe image + the owner's multimeter | `E-309` (why the chip was silent), `E-304` (the panel's own range) |
| 2 | the **price of one phase** (`MEASURED_PHASE_MS`) | `None` | the panel image's console capture: `per-phase=<N> ms over <P> phases` (or `scripts/refresh-timing.py` over the same capture) | `E-295`, `E-306` |
| 3 | the **partial** residue (`MEASURED_RESIDUE_PARTIAL`) | `None` | **photograph C** (the differential stage) | `E-298`, `E-299` |
| 4 | the **full** residue (`MEASURED_RESIDUE_FULL`) | `None` | **photograph B** | `E-299` |
| 5 | the **fast monochrome** residue (`MEASURED_RESIDUE_FAST_MONO`) | `None` | **photograph A** | `E-299` |

Numbers 2–5 live in **one** file — `research/simulator/panel-measurements.json`
— and the Rust constants that consume them are checked against it by
`scripts/check-panel-measurements.py`, which the gate runs. Number 1 is a
**build-time** input (`TEXET_VCOM_MV` / `TEXET_VCOM_MEASURED`): the voltage is
in the image, and there is nothing to configure on the device.

**Number 1 gates numbers 2–5.** The panel image may only be built with a
**measured** voltage, and it may only be built at all inside the panel's own
range (300 … 2500 mV, E Ink's ED060 datasheet §6.2 — the magnitude of
−2.5 … −0.3 V). So the chain is: **the rail's voltage → the panel image →
the measurements**.

### 1.1 The other hardware facts the same visit can settle

They are not simulator numbers, but the visit is already happening, so they
are listed here — with what each one takes:

| what | state | what it takes | evidence |
|---|---|---|---|
| the panel's **own timings** (VCOM, borders, drive levels) | `VERIFIED` for the VCOM band; the rest `UNKNOWN` | the datasheet + the board's own table | `E-304`, `E-209` |
| the touch's **report rate** | `UNKNOWN` (the resolution is measured: 800×600 landscape) | a **factory** session — the Android side, not ours | `E-185` |
| the **battery's capacity in mAh** | `UNKNOWN` (the voltage and the charge are measured) | a **factory** session | `E-192` |
| the **frontlight's** PWM levels | `UNKNOWN` | a **factory** session | — |

⇒ **and these three are not this visit's.** They were read through the
factory's own Android (`/sys/class/power_supply`, the touch's
`ABS_MT_*` maxima) — and our image **replaces** the operating system, so
there is no `/sys` and no Android to ask during the probe or the panel
session. They are listed here so that nobody goes looking for them in the
wrong session: they need the **factory** image running, which is a
different thing and a different risk.

---

## 2. The chain the next visit walks

The rail's silence was the **head** of the chain: nothing downstream of it
could start (`E-309`). With the boot state in place, the chain is four steps,
and each one is prepared:

1. **the probe image** (variant `probe`) — **prepared, approved and waiting**:
   `board12-busspeed`, sha256 `6e322881…87d9`, 768 sectors, built from
   `5fb91e3`; the write preflight passes every line of it (the layout check
   included: `stack=0x61470fa8`, a board address) and **the owner approved
   that hash on 2026-11-11** — the manifest says `approved`. (The eleventh
   image's approval was for its own bytes and did not carry over: `E-271`,
   `E-322`.) The write waits for the book, which is disconnected (`E-315`,
   `E-317`, `E-318`). ⇒ **and a thirteenth image stands beside it**:
   `board13-sclladder`, sha256 `8603a9ad…c3e0`, built from the tree at
   `0e9cc70` — the **same probe** plus the **speed ladder** (`E-325`), so a
   wrong guess about the bus's speed cannot cost the visit. Its preflight
   passes every line and **the owner approved its hash on 2026-11-12**
   (`E-271`) ⇒ **the thirteenth image is the one to write**, and the twelfth
   is `superseded`;
2. **`vcom hold`** — the rail comes up and stays up; the owner reads the
   **rail's** voltage with the multimeter, on the board's **silkscreened
   `VCOM` pad** with the **`GND` pad beside it** (the right edge of the main
   board; `research/device/teardown/markings/vcom-signal-pads.jpg`, `E-323`).
   ⇒ the **reading** says which net the pad carries: the rail reads
   **negative** (−0.3 … −2.5 V) and the EBC's `EBC_VCOM` control line reads
   0 V or 3.3 V; a reading outside **300 … 2500 mV** is refused by the tool,
   so the wrong pad cannot become the image's voltage;
3. the measured voltage → `TEXET_VCOM_MV=<measured> TEXET_VCOM_MEASURED=<date>
   BOARD_VARIANT=panel bash scripts/build-board-image.sh` → the **panel**
   image — which is also what measures the **price of a phase** (the board's
   clock is up: **74 856 240 Hz** — the tree the loader left, measured on the
   board, `research/boot/live/probe-fail-clock-20261111.txt`);
4. the panel image drives the calibration pattern → **three photographs**
   (A fast, B full, C differential) → the three residues.

⇒ **and the software half of that visit is already rehearsed offline.** The
QEMU smoke test runs the panel path end to end on an emulated Cortex-A8 and
checks the factory's register sequence, the three stages' **moved-pixel**
counts (480 000 / 26 600 / 112 000), the three **"PHOTO A/B/C"** cues and the
drive-code size (`codes=6480000/54ph`). What it cannot rehearse is the
silicon: the TPS65185's answer and the glass's response.

⇒ **the reading of the photographs is rehearsed too.** The tool
(`scripts/residue-from-photo.py`) has its own test — a synthetic photograph
with a known residue (0.12) written, read back through the whole pipeline and
checked — and the gate runs it. The filling of the record is one command
(`scripts/fill-panel-measurements.py --id … --reading …`), and it was
rehearsed on a scratch tree with placeholder numbers: every wrong state is
refused.

⇒ **and so is the reading of the capture.** The tool that turns the board's
console capture into the **price of a phase**
(`scripts/refresh-timing.py`) has its own rehearsal: a synthetic capture
with a known answer, in **both** of its modes — a board that measured the
drive (`refresh=… ms … per-phase=… ms over … phases`) and a board that could
not (`refresh=unmeasured`). The tool reads the **board's own** number when
the capture carries it, falls back to the **host's** bracket when it does
not, and **names the source** in its JSON (`source: board` / `host`) — so the
provenance of the number is a fact the tool states, not a judgement the
person makes. (The board's own per-phase figure is integer milliseconds and
therefore rounded down; the tool divides the board's `refresh` by the phase
count and keeps the fraction.) The gate runs the rehearsal, and the tool was
checked against the **real** capture of the last visit — where it correctly
refused to invent a frame the probe image never drove.

⇒ **and the number reaches the record without a hand typing it.** The
session driver's `--fill` runs the whole chain — the capture → the reading →
`scripts/fill-panel-measurements.py` — and the chain is rehearsed on every
gate run, as a dry run, so the rehearsal does not touch the record
(`E-320`). The rail's voltage travels the same way:
`scripts/vcom-from-meter.py` turns the meter's reading into the next image's
voltage — the sign, the chip's 10 mV step and the panel's own band — and
prints the exact command to run (`E-319`). ⇒ the visit's four numbers reach
the tree without anyone typing one of them.

⇒ **and the rail's last guard is rehearsed too.** The write's **preflight**
(`scripts/board-write-preflight.py`) is the last thing between a wrong image
and the flash, and its most important check is the **layout** one: the
kernel's stack pointer has to be a *board* address — because the fourth
write put an image linked for the QEMU model into the flash (every absolute
address `0x6000_0000` too low) and the board said nothing, for ever
(`E-266`). Its own test builds **that** image and asks the preflight about
it: it must refuse. It also proves the rails around it — the approved
sha256, the stamp's freshness (`E-271`) and the rollback's coverage. The
preflight was run against the **real** image of the last visit
(`4e47e83f…c05c0`) and passed every line.

⇒ **and the rails that protect the glass are rehearsed too.** The panel's
VCOM is the one number that can hurt the hardware, and the refusal lives in
**two** places: the build script (the early, readable one) and the kernel (a
compile-time guard). Both are now exercised on every gate run
(`scripts/tests/test-vcom-rails.py`): a panel image with **no measured**
voltage, with a voltage **outside the panel's** range (4700 mV — inside the
chip's, outside the glass's: the case a meter on the rail produces), with a
voltage that is not a whole number of **10 mV steps**, with **zero**, and
outside the **chip's** range — every one refused, with the reason. And the
**probe** image, whose whole job is to measure the voltage, still builds.

---

## 3. What is closed offline already — the inventory's own history

So that the next agent does not walk these again:

| closed | what it was | evidence |
|---|---|---|
| `E-306` | the panel's **declared 85 Hz** (E Ink's `ED060SCE` §8-1) → the duration became a **prediction** (635 ms full / 158 ms partial / 117 ms fast) instead of a typed-in number | `E-306` |
| `E-307` | the board's **own table** says how hard it pushes each of the sixteen pairs (2 … 21 pulses) → the photograph became a **test** of the model, not only a source for it | `E-307` |
| `E-308` | the model **moves the pixels the board says it moves** — the three counts agree exactly, so the one thing that could be checked without the glass **is** checked | `E-308` |
| `E-309` | the rail's silence was **the board's state**, not the driver: the factory powers the panel (GPIO 186 low, 0.563 s) and raises the EBC's bus mux (`GRF[0xC0]`, 0.895 s) **before** the chip answers (1.105 s); the probe asked a chip that was not in that state | `E-309` |
| `E-314` | the **reader** was losing the number: the console's lines are longer than the adapter's 40-byte chunks, and the panel's price (`per-phase=`) sits at the **end** of a ~140-character line — so it appears **zero** times in the raw log (measured on the board's own capture). Every reader now rebuilds the lines first (`scripts/capture_lines.py`), and the rehearsal asserts the defect so a reader cannot quietly go back to `grep` | `E-314` |
| `E-315` | the **probe image with the board's state** is prepared and waiting (`board11-bootstate-probe`, sha256 `8dedf2a7…aad7f`) — the image on the board predates the fix by fourteen commits, and the preflight has already passed this one. **Do not rebuild it**: the hash is bound to the path and the commit | `E-315` |
| `E-322` | the **bus's speed** was the probe's other fault, and the board's own capture had been saying so: the tree the loader left ticks at **74 856 240 Hz**, the divider was computed from the factory's **nominal** 36 MHz, and the bus ran at **748 562 Hz** — past the rail's chip. The source is now the **measured** rate, the target is **100 kHz** (so the bus lands in standard mode for any source within a factor of four), and the probe **names** the source it used. ⇒ **the twelfth image** (`board12-busspeed`, sha256 `6e322881…87d9`) replaces the eleventh, and it waits for the owner's approval of its own hash | `E-322` |
| `E-323` | the **meter's probe point** was a promise the board could not keep — the runbook said "VCOM and GND" and there is no schematic in the tree. The teardown photo shows the board's **silkscreened `VCOM` pad with a `GND` pad beside it**, on the right edge of the main board — and the **reading** says which net it is (the rail is negative, the EBC's control line is not), with the tool refusing anything outside the panel's band | `E-323` |
| `E-324` | the **board's power recipe** is readable out of the factory's own code (`act_ldo1` 2.5 V, `act_ldo2` 1.8 V, `act_ldo3`/`act_dcdc1` 3.0 V, `act_dcdc2` 1.5 V, `vcore` 1.25 V, `act_ldo4` enabled then disabled) — and the standing fallback **lost**: the E-Ink PMIC's supply is **3 … 6 V** (TI TPS65185 §7.2, lockout 2.9 V), so every one of those rails is *below* the chip's own lockout. ⇒ **the ACT8931 is not the chip's supply**, and the next question is **one multimeter reading**: the board's silkscreened **`3.3V`** pad, the only exposed net in the chip's range | `E-324` |
| `E-325` | the probe **no longer bets the visit on one bus speed**: it asks the chip at 100 / 400 / 200 / 50 kHz — resetting the controller before each attempt, because a timed-out transfer leaves it busy — and prints the rate that answered. The policy is **host-tested**, and the divider arithmetic was re-checked against the factory's own code, instruction by instruction | `E-325` |
| — | the **measurement's whole path is one command** (`scripts/fill-panel-measurements.py`), and the console port is **found, not remembered** (`scripts/console_lines.py`) | — |
| `E-335` | the **panel** variant had **never been built** — a panel image may only carry a **measured** voltage, and no reading existed. The whole path was therefore rehearsed end to end with a **placeholder** voltage (a rehearsal, never a measurement: the artefact stayed in `/tmp`, out of the manifest, and its stamp says `REHEARSAL`): the build, the loader's container and its eight rules, the stamp and the write preflight all pass. ⇒ **and the rehearsal produced a number the runbook did not carry**: the panel container is **800 sectors**, where the probe image is **768** ⇒ the panel write's backup and read-back must cover 800 (`0x8000..0x831f`), and the runbook says so now. ⇒ **and the rehearsal found a hole**: the word `measured` was checked for *presence*, never for *content*, so `"rehearsal"` or `"test"` passed as a measurement ⇒ a measurement must now **begin with the day it was taken** | `E-335` |
| — | the simulator can be **looked at**: `scripts/sim-play.py` renders every page of a document as a PNG and prints the scheduler's decision per page — the pages are what the glass *would* show, at the panel's own geometry. `--html` writes the pages as a **book** (turn them with the mouse, read what each page cost) and `--all` renders the whole shelf — one card per sample document | — |
| — | **the order the probe was missing is now host-tested**: the board's power state is a **step of the sequence** (`vcom_hw::BoardState`), not a side effect of building the rail — so "the state before the chip" is a fact the host checks, and not a fact the next visit to the book finds out | this session |

⇒ **the remaining gap is exactly the table in §1.** Nothing else in the
simulator is waiting on the book.

---

## 4. The limits that stay limits — decisions, not omissions

These are the places where the simulator deliberately does *not* model
something. They are recorded here so that they are not mistaken for gaps
waiting to be filled.

| the limit | why it stays | evidence |
|---|---|---|
| the **rotation** between the framebuffer (landscape `fb0`, `U:800x600p-0`) and the panel (portrait 600×800) | the firmware drives the EBC in **panel coordinates** and never through fb0 — so the rotation does not touch this project; it matters only for the Android/legacy path the simulator does not cover. The PGM is **panel space**, and the tools say so | `SIMULATOR-REVIEW.md` item P3.13 |
| the **plan does not diff against the glass** | the device cannot read the glass back, so its plan is a difference between two *desired* images. A simulator that planned against the glass would predict a **different** refresh than the book performs. The ghost shows in the *picture* (`ghost pixels : N`), not in the plan | `SIMULATOR-REVIEW.md` item 2 and its addendum |
| the **residue is one number per mode** | the board's table pushes the sixteen pairs with anything from two pulses to twenty-one, so the residues *might* differ from patch to patch — and the **photograph** decides that, patch by patch. Making the model per-pair before the photograph would be a guess wearing the model's clothes | `E-307`, `E-282` |
| the **register sequence** (28 registers) | it lives where it belongs — in `texet-platform-rk29::ebc` and in `firmware/drivers` — and is asserted by the drivers' own tests. The simulator is a *panel* model, not a controller model | `E-269`, `E-270` |
| the **frontlight** | the device has one (`/sys/class/leds/lcd-backlight/brightness`); its PWM levels are `UNKNOWN`, and the simulator models reflected state only | — |
| the **battery check** before a refresh | the vendor driver checks it through the SoC's ADC (`rk29_adc_ebc_battery_check`); the scheduler has the **input** (`battery_ok`), the simulator does not fake an ADC | `E-184` |
| the **age half of the ghosting escalation** (`max_residual_age_ms`) | it is **inert everywhere** — nothing ticks the compositor's clock, neither the host tools nor the kernel (`Compositor::tick` has no caller). It *could* be made live: the kernel has a clock now (`E-295`) and `crate::clock::now_ns()` exists. It is **not** made live, because the threshold (30 s) is unmeasured and switching it on would make the device start doing full refreshes on a guess. **Recorded, not activated** | `E-295`, `SchedulerPolicy` |
| the **price of a phase** is one number | the panel applies every waveform at its **declared rate** (85 Hz, `E-306`), so the two families' phases should cost the same — and the timing tool reports **every frame's own price**, so a difference between the GC16 row and the two-level row would be visible in the capture. The model would need a **second** number only if the measurement says so; until then it would be a number nobody has | `E-306`, `E-193` |
| `max_partials_before_full` (12) and `partial_update_pixel_threshold` (120 000) | unmeasured. The first becomes derivable once the residues are (it is the accumulated ghost's tolerance); the second is a **project policy** — the device's own reader picks its mode by *intent*, not by diff size | `SchedulerPolicy` |

---

## 5. What a failed probe would mean

If the probe image does **not** answer, the head of the chain is somewhere
else — and the candidates are now **named, ranked and cheap to tell apart**.

**The speed is no longer a candidate to bet on.** The probe walks a short
ladder — 100 kHz, the factory's own 400 kHz, 200 kHz, 50 kHz — until the
chip answers, and says which rate it was (`E-325`). So a wrong guess about
the bus's speed cannot cost the visit, and the rate that answered is a fact
about the board.

**The PMIC's supply is the next candidate, and the meter names it.** The
E-Ink PMIC's supply is **3 … 6 V** (TI's TPS65185 datasheet, §7.2), and the
board's pad column has a silkscreened **`3.3V`** — the only exposed pad
inside that range (`E-323`, `E-324`). ⇒ **measure the `3.3V` pad against
`GND`**: 3.3 V there means the chip *has* its supply and the silence is the
bus's or the chip's state; **0 V** means the chip has no power at all, and
the cause is the supply switch (`papyrus-pwr`, GPIO 217).

**And the ACT8931 is demoted.** It used to be the standing fallback ("the
factory programs it at 0.306 s and our kernel never touches it"). Its
**whole recipe** is now known — `act_ldo1` 2.5 V, `act_ldo2` 1.8 V,
`act_ldo3`/`act_dcdc1` 3.0 V, `act_dcdc2` 1.5 V, `vcore` 1.25 V, and
`act_ldo4` enabled then disabled (`E-324`,
`research/hardware/ACT8931-POWER-RECIPE.md`) — and **none of those rails can
feed the TPS65185**: they are all *below* the chip's own 2.9 V undervoltage
lockout, except the two 3.0 V ones, and 3.0 V is not a rail the board
exposes. ⇒ mirroring the ACT's recipe in our kernel would **not** have
brought the chip back, and the effort goes elsewhere.

⇒ the fallback is not a guess: it is **one more reading** (the `3.3V` pad)
and, if that reading is 3.3 V, **one named line** in the console's own
report.

---

## 6. The files

| what | where |
|---|---|
| the record of the four measurements | `research/simulator/panel-measurements.json` |
| the check that the record and the constants agree | `scripts/check-panel-measurements.py` |
| the one command that fills a measurement | `scripts/fill-panel-measurements.py` |
| the reader of a photograph | `scripts/residue-from-photo.py` |
| the phase duration from a capture | `scripts/refresh-timing.py` |
| the pattern, its four stages and the plan | `crates/eink-core/src/pattern.rs`, `apps/calibration-plan` |
| the probe's order, and the state that fixes it | `firmware/kernel/src/vcom_hw.rs` (`BoardState`, `BoardPower`), `firmware/kernel/tests/vcom_hw.rs` |
| the probe's **speed ladder** — the bus rates the chip may answer at | `firmware/kernel/src/vcom_hw.rs` (`SCL_LADDER_HZ`, `ProbeRail::speed_ladder`) |
| the board's **power recipe** (the factory's own PMIC settings) | `research/hardware/ACT8931-POWER-RECIPE.md`, `tools/kernel-recover/act8931_rails.py` |
| the board image and its two variants | `scripts/build-board-image.sh`, `docs/flashing/DEVICE-SESSION.md` §6 |
| the meter's reading → the image's voltage, and the build command | `scripts/vcom-from-meter.py` |
| the pages to **look at** | `scripts/sim-play.py` (and its `--html` / `--all` gallery) |
| the session runbook | `docs/flashing/DEVICE-SESSION.md` |
| the model under review, with its addendum | `research/simulator/SIMULATOR-REVIEW.md` |
| the residual experiment | `research/simulator/RESIDUAL-EXPERIMENT.md` |
