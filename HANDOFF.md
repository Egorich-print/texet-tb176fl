# HANDOFF — the TB-176FL bring-up, for whoever picks this up

**STATUS:** Board45 is written, booted and its result is read. Step 1 (the
record) is NOT done. Step 2 (the Board46 image) is NOT built.

**LAST DONE:** `rkflashtool w boot` of Board45, read-back PASS, reset, capture
read. See "Board45's result" below.

**NEXT:** step 1, then step 2. One step at a time, and update this STATUS block
when a step finishes — if the session dies mid-way, the next reader must be able
to tell where it stopped.

---

## Read this first

1. This file is self-contained on purpose. Do not assume any chat history.
2. Then read `AGENTS.md` (hard constraints) and `docs/MISSION-STATE.md`
   §125–§127 (the last three runs).
3. The board is attached over USB and answers `rkflashtool`. It currently holds
   the **Board45** image.
4. Nothing is at risk. The factory bootloader is in flash and untouched; a power
   cycle brings the book back. The write verb used was `w`, which writes only the
   `boot` partition, and its backup exists.
5. **If a step fails in a way this file does not cover: STOP.** Write what you
   saw into STATUS above and report. Do not improvise on the device.

## The goal, in one sentence

Drive one real frame to the e-ink glass. Everything up to the panel's power
lines already works; the frame is blocked by the VCOM rail never reporting
"ready".

## Where the project stands

### Board45's result (this is the newest fact)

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

**⇒ The question is the trigger, not the power:** does `VCOM2` bit 6 (the
update bit) ever clear, and what does `ENABLE` hold after the write. The Board46
dump below settles it.

The one code difference between the paths before the program: the probe runs the
speed **ladder** (`ask_at_speed`: controller reset → 17 ms → release → `start()`
→ `identify()`), while the panel path calls `identify()` without that extra
reset and start. That is the first suspect.

---

## Step 1 — record Board45 (docs only, no device)

Do this first: it is cheap, it closes the registry, and it keeps the next reader
honest.

1. `research/EVIDENCE-INDEX.md` — add row `E-405` after `E-403`/`E-404`:
   image, tree, backup, read-back, loader digest, the 5.83 s wait, the table, and
   the probe-vs-panel split. Mark `VERIFIED` (write, boot, the table) and
   `UNKNOWN` (the polarity of `POWER_GOOD`; the frame).
2. `docs/MISSION-STATE.md` — new section `## 128.` after `## 127.`, with the
   table above and the sentence that **"the second read was the mechanism" is
   withdrawn**: Board45 read both registers at every moment and still saw nothing.
3. `research/device/prepared-images.json` — `board45-both-reads`: `status` →
   `"written"`, `written` → `"2026-12-04"`, and a `status_note` with the result.
   (It is currently `approved`; `written` is null. Use
   `python3 scripts/prepared-images.py --help` if you prefer the tool.)
4. `research/references/REFERENCES-MANIFEST.md` — add the 45th header id
   `8c55045912629997358804e237699b5f5bde8428`.
5. Regenerate the derived documents (the pre-commit hook refuses stale ones and
   prints these commands):

```bash
cd /Volumes/Netac_SSD/ai-workstation/Projects/texet-tb176fl
python3 scripts/index-docs.py
python3 scripts/project-inventory.py
(cd apps/desktop-companion/src-tauri && cargo run -q --bin dump-prepared-images > ../src/lib/prepared-images.mock.json)
```

6. Commit (the hook runs the mission rules by itself):

```bash
git add -A && git commit -m "Record Board45: the wait prints a table, and the rails never come up"
```

## Step 2 — Board46: one image, one question, a register dump

**Change nothing about the logic.** Add only observability, so the next run
answers the open question instead of producing another timeout.

1. In `crates/platform-rk29/src/vcom.rs`, extend `ReadyWatch` (or add a small
   `VcomRegisters` struct) to hold one dump of:
   `REVID (0x10)`, `ENABLE (0x01)`, `VCOM1 (0x03)`, `VCOM2 (0x04)`,
   `POWER_GOOD (0x0F)`.
   `INT_STATUS1 (0x07)` is deliberately **not** in the dump: the table already
   carries it at every moment, and a status read can clear what it reports.
   Take the dump **twice**: once immediately before `write_vcom_sequence` and
   once after the wait gives up. Expose it through `VcomRail::last_ready_watch`
   (rename it if the name no longer fits — it is used in
   `firmware/kernel/src/panel_hw.rs::report_ready_watch`).
2. Add the **second trigger**: if the first 5 s pass with no flag, write
   `VCOM2 | 0x40` again and run the same 27-moment table once more. Print the
   second table. This answers "was the first trigger lost while the rails were
   still ramping" without a new image.
3. Print the panel path's I²C rate — the probe already prints
   `vcom: i2c1 scl=… div=0x…`; the panel path does not. One line.
4. Host tests, inserted **above** the existing `#[test]` attribute (an insertion
   between attribute and function silently steals the test):
   the dump contains exactly those registers in that order; the second trigger
   is one more `VCOM2|0x40` write and one more full table; a timeout still
   returns `VcomTimeout` and still keeps every sample.
5. Build — **only** through the script (a hand build links the QEMU base and the
   board hangs in silence, `E-266`):

```bash
cd /Volumes/Netac_SSD/ai-workstation/Projects/texet-tb176fl
TEXET_VCOM_MV=1730 \
TEXET_VCOM_SOURCE="2026-12-04 this unit TPS65185 VCOM1 register 0xAD, read back by Board39 (code 173)" \
BOARD_VARIANT=panel \
OUT_DIR=/Users/egorich/backups/2026-12-05-board46-regdump/image \
bash scripts/build-board-image.sh
```

The last lines print the image's sha256 and its **sector count** — keep both.

6. Register and approve (the approver string must be exactly `the agent`):

```bash
python3 scripts/prepared-images.py add --id board46-regdump \
  --archive /Users/egorich/backups/2026-12-05-board46-regdump/image \
  --title "Board46: the chip's registers before and after the wait" \
  --why "Board45's table shows the rails are good (POWER_GOOD 0xFA, per the factory's own power_ack rule) while the ready bit never sets in the panel path, and every probe image's wait succeeds. This image prints REVID, ENABLE, VCOM1, VCOM2 and POWER_GOOD before the program and after the failed wait, retriggers the update once, and prints the panel path's I2C rate." \
  --status prepared --status-note "Built on <commit>, not written yet." --variant panel

python3 scripts/prepared-images.py approve --id board46-regdump \
  --sha256 <the sha the build printed> --by "the agent" --date 2026-12-05 \
  --standing-authorisation --scope "one write of the boot partition, Board46, this image only" \
  --status-note "Approved by the agent under the standing authorisation of 2026-11-12."
```

7. Backup, preflight, write, verify, boot — in this order, and stop on the first
   non-zero exit:

```bash
B=/Users/egorich/backups/2026-12-05-board46-regdump
bash scripts/board-pre-write-backup.sh --out $B/backup
python3 scripts/board-write-preflight.py --image $B/image/our-boot.bin \
  --backup $B/backup --expect-sha256 <sha>          # must end "the write may go ahead"
mkdir -p $B/after
rkflashtool w boot < $B/image/our-boot.bin > $B/after/write.log 2>&1
OUT_DIR=$B/session bash scripts/session-after-write.sh \
  --image $B/image/our-boot.bin --sectors <the build's sector count> \
  --capture 120 --whole-partition
```

8. Read the capture **as lines**, never as a raw log (the adapter reads ~40 bytes
   at a time, so a console line spans several chunks and a `grep` for a number
   can miss it — `E-314`):

```bash
python3 - <<'PY'
import sys; sys.path.insert(0,'scripts')
from pathlib import Path
import capture_lines as cl
for t, s in cl.read_lines(Path('/Users/egorich/backups/2026-12-05-board46-regdump/session/after-write.log')):
    print(f'[{t:9.3f}s] {s}')
PY
```

## Step 3 — read the dump with this table

| What the dump shows | What it means | What to do |
|---|---|---|
| `VCOM2` bit 6 is **still 1** after 5 s, or `ENABLE != 0xAF` | the write did not land: the trigger (or the rail enable) never reached the chip | run the panel path through the same **ladder** the probe uses (`ask_at_speed`: reset → 17 ms → release → `start()` → `identify()`) before `power_on`. It is already written and proven by Board39/Board42. |
| `VCOM2` bit 6 is **0** and `INT_STATUS1` bit 0 is 0 | the conversion ran and bit 0 is not the "ready" flag | stop and report. Re-read `research/unknown-aspects-wave2/TPS65185-REGS.md` §2.4 and the datasheet's registers 4/7; do not guess a new bit on the board. |
| `POWER_GOOD` is **not** `0xFA` after the first moments (it reads `0x00`) | the rails are down: a power problem, not a VCOM one | check the `ENABLE` bits, the 209/217 GPIOs, and the settle after `ENABLE=0xAF`. Report before changing anything. |
| the bit sets on the **second** trigger only | the first trigger was lost while the rails ramped | lengthen the settle after `ENABLE=0xAF` and drop the retrigger. |
| the bit sets and `pg` reaches `0xFA` | the rail is up | the next image drives the frame (`mode=Full`, `phases=54`, `changed=69402`). |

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
never report good in the panel path. Print the chip's registers before and after
the wait; the dump decides between "the write does not land" (→ use the ladder)
and "the bit means something else" (→ stop and read the datasheet).
