# HANDOFF — the TB-176FL bring-up, for whoever picks this up

**STATUS:** Board46 is written, booted and recorded (`E-406`, §129). **Its result:
the VCOM ready bit SET** — and the board then panicked, not in the rail but in the
panel's own power-up, because `MmioBus`'s window array had gone stale. That bug is
**fixed and tested in the tree**, and the panel path now prints the moment a
successful wait finds the bit. **Board47 is NOT built and NOT written.** The book
is **not in loader mode**: it halted at the panic and `rkflashtool v` answers
`cannot open device`, so the next write needs a power cycle into loader mode.

**LAST DONE:** the `MmioBus` fix, `Block::ALL`, `ReadyWatch::ready_moment()` and
the `panel: vcom ready +Xms program=N` line; `E-406` and §129 recorded.

**NEXT:** a power cycle into loader mode, then build Board47, register, approve,
preflight, write, capture, record. Steps below. Update this STATUS block when a
step finishes — if the session dies mid-way, the next reader must be able to tell
where it stopped.

---

## Read this first

1. This file is self-contained on purpose. Do not assume any chat history.
2. Then read `AGENTS.md` (hard constraints) and `docs/MISSION-STATE.md`
   §127–§129 (the last three runs).
3. The board is attached over USB but **not in loader mode**: it is halted in the
   Board46 kernel's panic and does not answer `rkflashtool v`. It holds the
   **Board46** image in `boot`.
4. Nothing is at risk. The factory bootloader is in flash and untouched; a power
   cycle brings the book back. The write verb used was `w`, which writes only the
   `boot` partition, and its backup exists.
5. **If a step fails in a way this file does not cover: STOP.** Write what you
   saw into STATUS above and report. Do not improvise on the device.

## The goal, in one sentence

Drive one real frame to the e-ink glass. The VCOM rail's ready bit now sets; what
stands between us and the glass is one stale-array bug (fixed, not yet run) and
then the frame.

## Where the project stands

### Board46's result (this is the newest fact)

Image `3c4c2919459a8b1fc5a1be75469715e331623f606bbaf24c8fc84cd647b43a82`
(tree `c6a3ccdebcf692aa4bb46384b4fbce2155ad21e0`, panel variant, VCOM 1730 mV).
Backup `52bed8e7515aa11a897d32454ba8a0d5e4e831c98ee11ad57179e590b859f468`
(Board45's bytes), read-back `f455fed48f91cb905d1677f785cef69158d147d7754f8531f4765e397e05ed23`
over the image range, whole partition
`4648d3cb6695de9fca9c88f3602507ea821a8b0e4b58dbda076a852264c31326`, loader
digest `acb81b94a28471eefcbc4895dc99cd7a8aed7335`, all 8 loader rules accept,
644 pages (586 content / 3 erased / 55 zero / 0 partial).

It booted and printed:

```
[ 86.672s] panel: drive start
[ 86.672s] panel: i2c scl=93535 Hz div=0x24
[ 92.770s] KERNEL PANIC
[ 92.770s] …/crates/platform-rk29/src/backend.rs
[ 92.770s] 368
[ 92.770s] KERNEL_PANIC_HALT
```

`backend.rs:368` is `MmioBus::read32`'s `self.windows[block as usize]`. `MmioBus`
still held `[MmioWindow; 5]` written out in the enum's *old* order, and `Gpio1`
had since been inserted into the middle of `Block`, so `Gpio6` (discriminant 5)
indexed past the end. The first true `Gpio6` access is `bring_up_ops()`'s
`VCOM_GPIO` (209, port 6), driven by `PowerPath::power_up`.

**The panic is the answer, not a new question.** `drive_with_rail()` calls
`panel.power_up()` only after `rail.power_on()` and `rail.program_vcom()` both
returned `Ok`, and `program_vcom()` answers `Ok` only when the strict wait saw
`INT_STATUS1` (`0x07`) bit 0 set. So **the ready bit was observed** — the first
*panel* image ever to get past the wait. Which pass found it is not printed; the
next image prints it. The same misdirection sent the panel's power line (GPIO
186, port 5) into port 6's pin 26 (GPIO 218), so GPIO 186 was never driven on
this run.

The panic left the TPS65185's rails up — the factory's rail-first order — with
the VCOM control line (209) never driven, so no bias reached the glass.

### Board45's result (the one before it)

Image `aee451271320e29ffa140fb2931947735c3b3ccf271bd412a4f4a4c9fb681ea9`
(tree `3f9a19273eeb33c6f4b2da49e5200a9b86527eca`, panel variant, VCOM 1730 mV).
Backup `fcc235942e20a069b650f4858782b43010cdc284c30ccc69dcb57cbc5376beaf`,
read-back `5c2c30cf48be8b94c3a22792b9d1b18601de3c8b09443730f9713b800483e088`,
loader digest `8c55045912629997358804e237699b5f5bde8428`, all 8 loader rules
accept, 644 pages (585 content / 3 erased / 56 zero / 0 partial).

It booted (`TB176FL_BOOT_OK`, handover `r1=0x00000b71`, clock `74802960 Hz`) and
stopped in the same place — but now the wait **prints a table**:

```
[ 86.941s] panel: drive start
[ 92.691s] panel: vcom wait +0ms    int=0x00 pg=0xA0 ready=0
[ 92.691s] panel: vcom wait +50ms   int=0x00 pg=0xFA ready=0
[ 92.691s] panel: vcom wait +100ms  int=0x00 pg=0xFA ready=0
   … every 50 ms up to +1200, then +2000, +5000 — int=0x00 pg=0xFA at every one
[ 92.771s] panel: … error=the VCOM rail failed: VcomTimeout waveform=container
```

The whole wait took 86.941 → 92.771 = **5.83 s** = 540 ms edge settle + 5 s
schedule + I²C. So the schedule and the clock are not the problem.

### The comparison that matters

Board42 is the only run that ever saw the ready bit. It was a **probe** image
(panel never touched), and it read **both** registers:

| moment | Board42 (probe) | Board45 (panel) |
|---|---|---|
| +0    | int=0x00 **pg=0xFA** | int=0x00 **pg=0xA0** |
| +50   | 0x00 **0xA8** | 0x00 0xFA |
| +100  | 0x00 **0x20** | 0x00 0xFA |
| +200  | 0x00 **0x00** | 0x00 0xFA |
| +1000 | **int=0x01** pg=0x00 | 0x00 0xFA |
| +2000 | 0x00 0x00 | 0x00 0xFA |
| +5000 | 0x00 0x00 | 0x00 0xFA |

Board39 (also a **probe** image, older code) shows the same split from the other
side: its **strict** wait returned `Ok` and the chip echoed `vcom1=0xAD
vcom2=0x00` about 405 ms after the program started.

**⇒ Every probe image's wait succeeds (Board39, Board42). Every panel image's
wait times out (Board41, Board43, Board44, Board45).** That is a systematic
difference between the two code paths, not luck.

### Two facts that are already settled — do not re-litigate them

1. **The bit and the rhythm are right.** The factory's own loop was disassembled
   byte by byte (file offsets `0x1A44C8`–`0x1A44F8`, kernel base `0xC0408000`):
   read register `0x07` → `msleep(50)` → `tst r3,#1` → `beq` back while bit 0 is
   clear. So polling bit 0 of `INT_STATUS1` at 50 ms is what the factory does.
2. **The clock is not broken.** `E-402`'s "sleep_ms collapses in the long range"
   was an artefact of the probe printing its samples after the watch returned
   (`E-404`). The long sleeps hold: Board42's watch ran 5.05 s for 5 s asked.

### The open question

**Why does the update never complete in the panel path?** The polarity of
`POWER_GOOD` is now read from the factory's own bytes, not inferred: `power_ack`
(file `0x1A42AC`–`0x1A4354`, base `0xC0408000`) masks `0x0F` with `0xFA` and
returns 1 only when `(value & 0xFA) == 0xFA`. So **`0xFA` is good and `0x00` is
the rails down** — which inverts the first reading of Board45.

Board45's `pg=0xFA` from `+50 ms` therefore means the panel path's **rails were
up for the whole five seconds**, and the ready bit still never set. In Board42
(probe) the decay `0xFA → 0xA8 → 0x20 → 0x00` is the rails going **down**, and
the bit set at `+1000` with `pg=0x00` — so bit 0 of `0x07` is not a rail-good
flag either.

**⇒ The question moved twice, and Board46 moved it again.** The trigger is no
longer the suspect: Board46 got **past** the wait, so the ready bit set in the
panel path for the first time (see "Board46's result"). What is left of the
trigger question is only *which* program found it — the first 5 s pass or the
retrigger — and the next image prints that. The speed-ladder difference between
the probe and the panel path is therefore **not** the blocker it was thought to
be; do not spend an image on it.

---

## Step 1 — record Board45 (DONE, 2026-12-04)

Committed as `af42e8b` and then corrected as `bd5c06b`: `E-405`, §128, the
registry (`board45-both-reads` → `written`), the 45th header id, and the derived
documents. The correction is the factory's own `power_ack` rule — see "The open
question". Nothing left to do here.

## Step 2 — Board47: the fixed bus, and the moment the bit was found

**The code is committed and tested.** Board46's result is recorded; the fix is
`Block::ALL` + `MmioBus` built from it + `ReadyWatch::ready_moment()` + the
`panel: vcom ready +Xms program=N` line. The next image is **this tree, no
further logic changes**: it asks one question — *does the panel now reach the
frame, and when did the ready bit set?* — and its console lines are:

* `panel: vcom ready +Xms program=N` — the success the last run could only infer;
* the 27-moment table and the register dump, **only if** the wait fails;
* `panel: frame start` / `panel: frame done` and the frame's own report if the
  panel powers up;
* `panel: vcom regs …`, the I²C rate, and the usual clock and boot markers.

**A new image is needed for the write, even though only the bus changed:** the
Board46 image panics at the panel's power-up, and the fixed tree cannot be
proven on the board without it. Keep one question per image and add host tests
**above** the existing `#[test]` attribute (an insertion between the attribute
and its function silently steals the test).

### Step 2a — build, register, write

1. Build — **only** through the script (a hand build links the QEMU base and the
   board hangs in silence, `E-266`):

```bash
cd /Volumes/Netac_SSD/ai-workstation/Projects/texet-tb176fl
TEXET_VCOM_MV=1730 \
TEXET_VCOM_SOURCE="2026-12-04 this unit TPS65185 VCOM1 register 0xAD, read back by Board39 (code 173)" \
BOARD_VARIANT=panel \
OUT_DIR=/Users/egorich/backups/2026-12-05-board47-busfix/image \
bash scripts/build-board-image.sh
```

The last lines print the image's sha256 and its **sector count** — keep both.

2. Register and approve (the approver string must be exactly `the agent`):

```bash
python3 scripts/prepared-images.py add --id board47-busfix \
  --archive /Users/egorich/backups/2026-12-05-board47-busfix/image \
  --title "Board47: the fixed MMIO bus, and the moment the ready bit sets" \
  --why "Board46 got past the VCOM wait - the ready bit set - and then panicked at backend.rs:368 because MmioBus's window array had gone stale when Gpio1 was inserted into the middle of Block. This image is the same tree with Block::ALL as the one ordered list, the bus built from it, and a success line that prints when and which program found the ready bit. One question: does the panel now reach the frame?" \
  --status prepared --status-note "Built on <commit>, not written yet." --variant panel

python3 scripts/prepared-images.py approve --id board47-busfix \
  --sha256 <the sha the build printed> --by "the agent" --date 2026-12-05 \
  --standing-authorisation --scope "one write of the boot partition, Board47, this image only" \
  --status-note "Approved by the agent under the standing authorisation of 2026-11-12."
```

3. **Put the book in loader mode first.** It is halted in Board46's panic and
   does not answer `rkflashtool v`; a power cycle into loader mode is the owner's
   step, and nothing below runs until `rkflashtool v` prints `Detected RK2918`.
   Then back up, preflight, write, verify, boot — in this order, and stop on the
   first non-zero exit:

```bash
B=/Users/egorich/backups/2026-12-05-board47-busfix
bash scripts/board-pre-write-backup.sh --out $B/backup
python3 scripts/board-write-preflight.py --image $B/image/our-boot.bin \
  --backup $B/backup --expect-sha256 <sha>          # must end "the write may go ahead"
mkdir -p $B/after
rkflashtool w boot < $B/image/our-boot.bin > $B/after/write.log 2>&1
OUT_DIR=$B/session bash scripts/session-after-write.sh \
  --image $B/image/our-boot.bin --sectors <the build's sector count> \
  --capture 120 --whole-partition
```

4. Read the capture **as lines**, never as a raw log (the adapter reads ~40 bytes
   at a time, so a console line spans several chunks and a `grep` for a number
   can miss it — `E-314`):

```bash
python3 - <<'PY'
import sys; sys.path.insert(0,'scripts')
from pathlib import Path
import capture_lines as cl
for t, s in cl.read_lines(Path('/Users/egorich/backups/2026-12-05-board47-busfix/session/after-write.log')):
    print(f'[{t:9.3f}s] {s}')
PY
```

## Step 3 — read the next capture with this table

The first line to look for is `panel: vcom ready +Xms program=N`. **`program=2`
means the first 5 s pass was not enough and the retrigger found it** — that is
the settled answer to the trigger question, and it costs nothing to read.

| What the capture shows | What it means | What to do |
|---|---|---|
| no `vcom ready`, the 27-moment table, `VcomTimeout` | the bit did not set this time | use the dump's `update_bit` and `enable` rows below; report before changing anything. |
| `panel: frame start` then `panel: frame done` | the panel powered up and the frame ran | read the frame's own line (`mode=`, `phases=`, `changed=`, `measured=`) and the interval between the two markers — that is the refresh measurement. |
| `panel: frame start` then a panel error | the EBC's bring-up or the frame failed | quote the error; the panel's power lines are now driven, so this is new ground. |
| the frame runs and the glass changes | **the milestone** | photograph the panel, record the image and the two markers, then plan the waveform/temperature calibration. |

Board46's dump never printed; the old decision table (kept for the next failed
wait) was: `VCOM2` bit 6 still set or `ENABLE != 0xAF` → the write did not land;
bit 6 clear with bit 0 clear → bit 0 is not the ready flag; `POWER_GOOD` not
`0xFA` → the rails are down. None of these is the current question — the current
question is the frame.

## Hard rules (they are checked, not advice)

- **Never** run `rkflashtool e`, `j`, `P`. `w` is the write and it is **never**
  inside a script (rule 19.1): you type it. `l`/`L` are not used at all. `b` is
  only ever run by `scripts/loader-reset.sh`.
- **Never** build a board image by hand: `scripts/build-board-image.sh` only.
- **Never** `grep` a capture for a number the board printed: rebuild the lines
  first (`scripts/capture_lines.py`).
- **Never** run the gate through `| tail`: `bash scripts/gate.sh > /tmp/gate.log 2>&1`.
  It prints each verdict as it goes and a pipe hides the failing step.
- **Never** claim a result you did not read from a capture. Quote the line, the
  sha256 and the command.
- One question per image. Do not bundle a fix with a measurement.
- Keep the working tree honest: the derived documents must be regenerated before
  a commit, and the pre-commit hook will refuse if they are not.

## Where the evidence lives

Captures and backups are **local and untracked** (`research/device/uart/` is
gitignored). They are cited by path, not committed.

- Board46: `/Users/egorich/backups/2026-12-05-board46-regdump/` — `image/`,
  `backup/`, `after/`, `session/after-write.log`, `WRITE-RECORD.txt`; rebuilt
  lines at `research/device/uart/board46-regdump-20261205-lines.txt`.
- Board45: `/Users/egorich/backups/2026-12-04-board45-both-reads/` — `image/`,
  `backup/`, `after/`, `session/after-write.log`.
- Board44: `/Users/egorich/backups/2026-12-04-board44-scheduled-poll/`.
- Board42/43: `/Users/egorich/backups/2026-12-04-board42-watch-poll/`,
  `/Users/egorich/backups/2026-12-04-board43-tight-poll/`; rebuilt lines under
  `research/device/uart/board4*-lines.txt`.
- The factory kernel whose loop was disassembled:
  `research/device/rkflashtool/kernel-from-device.bin`, base `0xC0408000`.

## The shortest possible version

Board45 proved the wait itself works (it prints 27 samples) and that the rails
are **good** in the panel path. Board46 proved the **ready bit sets** in the
panel path — it got past the wait and panicked in the panel's power-up, on a
stale MMIO window array that is now fixed. Board47 is that fix and one success
line: the capture should say `panel: vcom ready +Xms program=N` and then reach
`panel: frame start`.

## The other thread — the reader's UI (no device needed)

A front light now lives in the reader: `ReaderApp` carries
`texet_platform_rk29::frontlight::Frontlight`, the Settings screen has a
`BACKLIGHT` row (index 7), Enter cycles it in steps of four and wraps at the
factory's ceiling of 52, Left/Right step it by one **only while that row is
focused**, and the reader's status bar shows the percentage only when the light
is on (`fee7c87`).

It is a **model**, not a driver: `frontlight.rs` records the factory's PWM
channel, control line and ceiling, and deliberately does not touch the GPIO or
the PWM register until the board says which net the control line shares
(`CONTROL_GPIO` 186 is the same number the E-ink driver calls the panel's power
line; shared-net status is `UNKNOWN`). Turning the real light on is a hardware
step with its own image and its own measurement — do not fold it into a VCOM
run.
