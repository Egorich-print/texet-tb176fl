# VCOM queue — one session, one question at a time

**Status:** prepared 2026-12-02; **not run**. The board's last probe is
board19 (2026-11-30): every I²C1 address times out, SCL is an input and low,
while touch (I²C2) and the PMIC (I²C3) still answer. The glass was driven
once, on 2026-11-10 (`E-258`); nothing since.

This is the checklist for the next hardware session. It does not repeat the
runbook — `docs/flashing/DEVICE-SESSION.md` is the procedure — it fixes the
**order** and the **decision after each step**, so a session answers one
question instead of producing another pile of numbers.

## The rules

* One question, one image, one capture, one report. If an experiment cannot
  change the next decision, it does not go in the queue.
* **No flash write without the full preflight**: registered image, exact
  sha256, backup, live read-back, loader rules
  (`docs/flashing/RECOVERY-PLAN.md`, `scripts/board-write-preflight.py`).
* **Never force SCL/SDA**, never change a pull-up, never drive the panel
  without a **measured** VCOM (`docs/KNOWN-LIMITATIONS.md` §1).
* A capture is read as **lines** (`scripts/capture_lines.py`,
  `scripts/session-report.py`); never search the raw log (`E-314`).
* A probe image is read-only on the chip's registers: the scan writes no
  register of any device; the VCOM probe only takes the rail up and down.

## Current evidence

| Fact | Where |
|---|---|
| SCL is an input and low before the **scan's** I²C1 transactions; I²C2/I²C3 still answer | `docs/MISSION-STATE.md` §109, `E-361` |
| The scan's snapshot is **after** the normal boot's VCOM probe — it cannot say what the pads were before our first I²C1 access | §109, scope limit |
| The panel was driven once, 2026-11-10 (frame done, vendor waveform); no frame since | `E-258`, `docs/KNOWN-LIMITATIONS.md` §1 |
| The rail does not come up in the probe; the failure report names `en`, `grf`, `ext` | `docs/flashing/DEVICE-SESSION.md` §4 |

## 0. Before the owner's hands

* The book, the console adapter and a **multimeter**; the pads' locations are
  in `docs/flashing/DEVICE-SESSION.md` §0a and §4.
* The current `boot` partition backed up (16 MiB) before any write.
* The image to run built by `scripts/build-board-image.sh` — never by hand —
  and registered with `scripts/prepared-images.py`.
* The standing authorisation on file (`research/device/write-authorisation.json`)
  for an agent-approved write; the owner's own approval still works.

## 1. The pads before our first transaction (open item, now scripted)

**Question:** was SCL already low at the start of the boot, or does our VCOM
path pull it low? board19's snapshot ran **after** the probe, so it cannot
answer this.

**Preparation (done 2026-12-02):** `i2c_scan::snapshot` reads every bus's
GPIO `DR`/`DDR`/`EXT` words and pad levels **without muxing, without
bringing a controller up and without probing an address**
(`firmware/kernel/src/i2c_scan.rs`). `main.rs` calls it under
`feature = "i2c-scan"` after the heap and clock are up and **before** the
display/VCOM path. The scan image builds:

```sh
BOARD_VARIANT=scan scripts/build-board-image.sh
# 2026-12-02: our-boot.bin 2 228 224 B, sha256 42b461a1…32cfd,
#             4 352 sectors, kernel 2 211 112 B.
```

**At the session:** run that image (the ordinary preflight and write), capture
the first 60 s, and read the `snapshot: begin` … `snapshot: end` block
**before** the first `render:` line.

* SCL low **before** the VCOM path and untouched by us ⇒ the pad is held low
  by something external (chip, pull, board), not by our mux.
* SCL high at the snapshot and low after our path ⇒ our init or the chip's
  power edge is the cause; the capture names the step that changed it.

The snapshot is read-only; it cannot repair the bus. It only decides which of
the two images is worth building next. After the capture, let the tool name
the branch and its evidence:

```sh
python3 scripts/vcom-verdict.py "$CAPTURE"
```

It rebuilds the lines (never greps the raw log) and prints one of: chip
answered, SCL low before our path, SCL low after the snapshot, no snapshot,
or no probe — with the next step.

## 2. Static checks (power off, meter only)

* `3.3V` pad against `GND`: the chip's supply, the only exposed net in the
  chip's range (`E-323`).
* `VCOM` against `GND`: the rail must read **negative** when up; with the
  board off it should be 0.
* SCL and SDA against `GND` and `3.3V`: a short is a hard stop; do not
  "fix" it by forcing a level.
* Pull-ups: measured, not changed.

## 3. The rail, if the chip answers

Run the probe image (`BOARD_VARIANT=probe`) and look for
`vcom: chip id=0x65` — the factory's own probe printed exactly that. If the
rail is up:

```sh
python3 scripts/uart-send.py "vcom hold"     # the rail stays up
# meter: VCOM against the GND pad beside it; read the magnitude, note the sign
python3 scripts/uart-send.py "vcom release"
python3 scripts/vcom-from-meter.py -1.487 --note "VCOM against GND, board19 session"
```

The last command prints the exact `TEXET_VCOM_MV` / `TEXET_VCOM_MEASURED`
build line. **Only then** a panel image may be built:

```sh
TEXET_VCOM_MV=<magnitude> \
TEXET_VCOM_MEASURED="<YYYY-MM-DD> <note>" \
BOARD_VARIANT=panel scripts/build-board-image.sh
```

The panel image is a **new** write, with its own preflight; it is not part of
the probe visit unless the visit has time for both.

## 4. If the chip does not answer

Read the console's own diagnosis before touching anything:

* `vcom: en=…` — the enable line;
* `vcom: grf …` — the mux;
* `vcom: ext …` — the pads' live levels;
* `snapshot: …` — the words **before** our path.

Then the static readings from step 2 decide between:

| Reading | What it means | Next |
|---|---|---|
| 3.3V pad ≈ 3.3 V, SCL held low, all speeds time out | the chip is powered, the bus is held low by something external | electrical inspection; no firmware change |
| 3.3V pad ≈ 0 V | the chip's supply is down | check the PMIC/LDO recipe; no I²C "fix" |
| SCL high before us, low after | our mux/power edge pulls it | bisect the exact step from the capture; fix the kernel, not the board |
| SCL high, chip NACKs | bus works, chip does not answer its address | chip state/address; no forcing |

**Do not** add a retry, a pull change or a "recovery" write to make the probe
pass. A probe that passes by changing the thing it measures is not a probe.

## Artifacts of a session

* The capture, read as lines, with its first and last lines checked for cuts
  (`scripts/session-report.py`).
* The `snapshot:` block and the `vcom-probe:` block, quoted whole.
* The meter reading, its date and its pad, through `vcom-from-meter.py`.
* One sentence: which branch of the table above the session took, and what
  the **next** single question is.

## References

* `docs/flashing/DEVICE-SESSION.md` — the session procedure, console
  commands and the meter's pads.
* `docs/flashing/RECOVERY-PLAN.md` — what may be written, and how.
* `docs/KNOWN-LIMITATIONS.md` §1, §6 — what has run, and what has not.
* `firmware/kernel/src/vcom_hw.rs` — the rail, the probe and the hold.
* `firmware/kernel/src/i2c_scan.rs` — the scan and the early snapshot.
* `scripts/build-board-image.sh`, `scripts/vcom-from-meter.py`,
  `scripts/uart-send.py`, `scripts/prepared-images.py`,
  `scripts/board-write-preflight.py`.
