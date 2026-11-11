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
| the touch's **report rate** | `UNKNOWN` (the resolution is measured: 800×600 landscape) | the device | `E-185` |
| the **battery's capacity in mAh** | `UNKNOWN` (the voltage and the charge are measured) | the device | `E-192` |
| the **frontlight's** PWM levels | `UNKNOWN` | the device | — |

---

## 2. The chain the next visit walks

The rail's silence was the **head** of the chain: nothing downstream of it
could start (`E-309`). With the boot state in place, the chain is four steps,
and each one is prepared:

1. **the probe image** (variant `probe`) — built by `scripts/build-board-image.sh`,
   **written only after the owner approves its SHA-256**;
2. **`vcom hold`** — the rail comes up and stays up; the owner reads the
   **rail's** voltage with the multimeter (against GND, the panel's VCOM pin);
3. the measured voltage → `TEXET_VCOM_MV=<measured> TEXET_VCOM_MEASURED=<date>
   BOARD_VARIANT=panel bash scripts/build-board-image.sh` → the **panel**
   image — which is also what measures the **price of a phase** (the board's
   clock is up: 74 856 240 Hz);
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

---

## 3. What is closed offline already — the inventory's own history

So that the next agent does not walk these again:

| closed | what it was | evidence |
|---|---|---|
| `E-306` | the panel's **declared 85 Hz** (E Ink's `ED060SCE` §8-1) → the duration became a **prediction** (635 ms full / 158 ms partial / 117 ms fast) instead of a typed-in number | `E-306` |
| `E-307` | the board's **own table** says how hard it pushes each of the sixteen pairs (2 … 21 pulses) → the photograph became a **test** of the model, not only a source for it | `E-307` |
| `E-308` | the model **moves the pixels the board says it moves** — the three counts agree exactly, so the one thing that could be checked without the glass **is** checked | `E-308` |
| `E-309` | the rail's silence was **the board's state**, not the driver: the factory powers the panel (GPIO 186 low, 0.563 s) and raises the EBC's bus mux (`GRF[0xC0]`, 0.895 s) **before** the chip answers (1.105 s); the probe asked a chip that was not in that state | `E-309` |
| — | the **measurement's whole path is one command** (`scripts/fill-panel-measurements.py`), and the console port is **found, not remembered** (`scripts/console_lines.py`) | — |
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
| `max_partials_before_full` (12) and `partial_update_pixel_threshold` (120 000) | unmeasured. The first becomes derivable once the residues are (it is the accumulated ghost's tolerance); the second is a **project policy** — the device's own reader picks its mode by *intent*, not by diff size | `SchedulerPolicy` |

---

## 5. What a failed probe would mean

If the probe image does **not** answer, the head of the chain is somewhere
else, and the next candidate is already named and testable: the **ACT8931**,
the main PMIC. The factory probes it at 0.246 s and programs it at 0.306 s
(`act_ldo1`…`act_ldo3`), and our kernel never touches it. Which rail feeds
the TPS65185 is `UNKNOWN` (`research/hardware/POWER-TREE.md`).

⇒ the fallback is not a guess: it is one more image, one more visit, and one
more named PMIC.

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
| the board image and its two variants | `scripts/build-board-image.sh`, `docs/flashing/DEVICE-SESSION.md` §6 |
| the session runbook | `docs/flashing/DEVICE-SESSION.md` |
| the model under review, with its addendum | `research/simulator/SIMULATOR-REVIEW.md` |
| the residual experiment | `research/simulator/RESIDUAL-EXPERIMENT.md` |
