# The device session — one visit, everything the simulator needs

**What this document is for.** The simulator is missing three numbers, and all
three can only come from the book itself:

| the number | what it is | who has to produce it |
|---|---|---|
| the **rail's voltage** | what the TPS65185 actually puts on VCOM | the book + a multimeter |
| the **refresh's duration** | how long a full / partial / fast pass really takes | the book, measured through the console |
| the **residual image** | what the glass keeps after a refresh | the book + a camera — **the path exists now** (§6, `E-298`) |

Everything the book can give is taken **in one pass**, so the next question
about the panel does not need the device to come back. This is the order, and
the only two things in it that need the owner's hands are the **power cycle**
and the **multimeter**.

> **There is a second road to the same visit — and it is the one that needs no
> multimeter.** If the goal is *a picture on the glass* rather than *the
> simulator's three numbers*, the way back to the **factory's own reader** is
> a file on this machine: the board's own `boot` partition, read from it on
> 2026-11-09 and kept since (`E-338`). Writing it back brings the factory's
> interface up on the panel, and it is rehearsed, audited and re-checked by
> the loader's own rules (`docs/flashing/FACTORY-RESTORE.md`, `E-339`,
> `E-341`). The two roads share the same first step — the book has to
> enumerate over USB — so the visit can do **one** of them, not both.

## The three rules that shape the session

1. **Nothing is driven on the panel before the voltage is measured.** The
   kernel refuses to build a panel image without a *measured* voltage
   (`firmware/kernel/src/vcom_hw.rs`), and that refusal is the project's own
   safety rail — an E-Ink panel driven at the wrong VCOM is not recoverable
   by re-flashing.
2. **The flash is only written from a prepared image**, with its stamp, after
   a backup, with the preflight and with a read-back
   (`research/device/prepared-images.json`, `scripts/board-write-preflight.py`,
   `scripts/boot-readback-verify.py`).
3. **The owner's hands are used twice.** Everything else — the write, the
   capture, the analysis — is the agent's.

## 0. Before the owner's hands touch the book (the agent)

* The image is **built** (`scripts/build-board-image.sh` — the only way to
  build a board image), **stamped** and **registered** in the manifest
  (`scripts/prepared-images.py`).
* The gate is green (`bash scripts/gate.sh`): rc 0, no skips.
* The backup of the `boot` partition is taken **before** the write
  (`scripts/nand-partition-backup.py`), and its SHA-256 is recorded.

## 0a. The first measurement — no flash, no USB, no disassembly

**The cheapest question about the board can be answered before a single byte
is written to it, and it decides whether the rest of the session is worth its
length: *is the E-Ink PMIC powered at all?***

**Why that is the first question.** The TPS65185's supply is **3 … 6 V** with
an undervoltage lockout at 2.9 V (`E-324`), and none of the ACT8931's rails
can feed it — the factory's own recipe puts every other rail at 2.5 / 1.8 /
1.5 / 1.25 V, and the two 3.0 V ones belong to the board
(`research/hardware/ACT8931-POWER-RECIPE.md`). The board's silkscreened
**`3.3V`** pad is the **only exposed net inside the chip's range**
(`E-323`), so a reading there is the closest thing the tree has to a direct
answer:

| the `3.3V` pad reads | what it means |
|---|---|
| **≈3.3 V** | this candidate rail is **up** ⇒ the chip's silence is the **bus** or the chip's own state, not this rail |
| **≈0 V** | this candidate rail is **down** ⇒ whatever feeds the chip is **not** up, and no code can make a chip answer on a bus whose other end has no power |

⚠ **What the reading does not settle on its own.** Whether the `3.3V` pad
*is* the net that reaches the chip's `VIN` is `UNKNOWN` — the topology
between the silkscreen and the pin is not in the firmware and not in the tree
(`E-323`, `E-324`). So **0 V is a hard result** (that net is down, and it is
the only exposed candidate) and **3.3 V is a weaker one** (the candidate is
up, but the chip may be fed from another net entirely).

**Why it needs nothing but the book.** The image on the board today is the
**probe** variant — `board10b-clock-probe`, `written` in the manifest: it
brings the rail up for a measurement and **never touches the glass**. The
reading does not need the book to enumerate over USB, and it does not need a
write: the book is already running the image that answers the question. ⇒
**power the book on** (the recipe is §1) and **wait for the boot** — the
kernel's trace and its probe take **about 35 seconds**, and the probe's
power edge (GPIO 217 low → high) is part of that boot, so the rail's state
the meter has to see exists **after** it, not before. Then **put the meter on
the pad** and **read the number**. The console is not needed for any of it.

**The pads.** The marked photo is the same teardown photo with the pads
circled (`research/device/teardown/markings/pads-measurement-annotated.jpg`):
the **round** pads of the silkscreened column on the **right edge** of the
main board — `GND` (the top pair, the right one) and `3.3V` (further down
the column, the pad above the `3V` silkscreen). The meter is in **DC volts**:
the **black** lead on `GND`, the **red** lead on `3.3V`.

⇒ **the answer is one number**, and it is worth more than the whole session
if it says `0 V`: no amount of code can make a chip answer on a bus whose
other end has no power.

## 1. The power cycle (the owner's hands)

**When it is needed:** the book is in `EXCEPTION_HALT` — the CPU is stopped,
the console is silent and the board does not enumerate over USB. Nothing from
the outside can reach it in that state: there is no USB gadget in our kernel
and the exception handler does not watch the power key.

**The recipe** (the same one the relay would do, `docs/flashing/RECOVERY-PLAN.md`):

| step | action | why |
|---|---|---|
| 1 | **hold** the power key ~15 s | the factory's "hold to power off" — a forced off |
| 2 | **release** ~3 s | the board's rail has to drop |
| 3 | **press** ~1 s | power on |

The book comes up on **whatever image is in the flash** — the **tenth**
(`4e47e83f…c05c0`), written on 2026-11-11, which boots, prints its trace and
drives nothing on the panel.

**⇒ and the eighth image left the board pointed at the loader.** The
hand-over writes the **boot mode** (`GRF + 0xDC = 6`, "boot from USB") and the
**boot reason** (`0x1888AAFF`) *before* it enters the factory's SRAM stub —
and it was the stub that died (`docs/MISSION-STATE.md` §44.5). Both writes
are in the always-on domain, so they may survive a forced off, and the board
may come up **in the loader** instead of on the eighth image. **⇒ the first
thing to try after the cycle is the loader, not the console:**

```sh
rkflashtool v          # the board is a Rockchip device → write the fourteenth image
```

**⇒ the owner's power cycle may bring the book up in the loader** — and the
**order** of the two gestures matters, because of the chip:

| gesture | what it does | what it costs |
|---|---|---|
| **hold ~15 s → release ~3 s → press ~1 s** (the USB cable stays plugged) | the SoC is power-cycled; the **USB stays up**, so the TPS65185 stays powered and **keeps its registers** | it only works if the PMIC acts on the long press by itself — the board is hung in `EXCEPTION_HALT`, and the CPU that would normally watch the key is stopped |
| **unplug the micro-USB and plug it back in** | a cold start, always | the chip's registers are lost with it — and the chip's registers are where the **factory's own VCOM code** is (`E-296`, `E-297`) |

⇒ **⇒ hold first, unplug second.** If the hold does nothing after ~20 s,
unplug and replug — the loader's RockUsb path works either way, but the
chip's held voltage code survives only the first way.

⇒ the capture says which happened: if the board comes up on the **tenth
image** (it prints its trace), the hold worked and the chip kept its
registers; if it comes up as a **Rockchip device**, the loader took it.

**⇒ and the console says how far the gesture got.** The loader prints its
first line the moment it starts — `Loader DDR Init Version 2.06` — and a
**successful** entry adds `RECOVERY key is pressed` → `Start RockUsb...` →
`UsbConnected`. ⇒ so a capture that shows the DDR line and nothing else means
the loader **started** and its USB function never came up: the key was not
down at the board's power edge (`E-251`), and the plug was not an edge
because the battery was connected. That is the reading of the attempt of
2026-11-12: 32 bytes of `Loader DDR Init Version 2.06` in the adapter's
buffer, no `RECOVERY key is pressed`, no `UsbConnected`, and
`rkflashtool v` → *\"cannot open device\"*. ⇒ **the fix is the edge, not the
cable**: hold HOME and tap RESET (or, with the book off, hold HOME and press
POWER), or disconnect the battery and hold HOME while plugging — the path
that worked on 2026-11-09 (`E-250`).

If it does not enumerate, the tenth image boots again — it is **alive** and
answers the console — but *its* hand-over is the broken one, and the fix is
in the fourteenth image, which is not in the flash yet. That is the deadlock this
step exists to break, so the fallback is the gesture that enters the loader
**without** our kernel: with the **battery disconnected** the loader's
recovery pin floats low, the loader prints `RECOVERY key is pressed` and
takes RockUsb (`E-250`, `E-251`) — the path that worked on 2026-11-09.

**⇒ the relay can do the cycle itself** (`scripts/relay-power-cycle.py`,
`docs/flashing/RECOVERY-PLAN.md`): it closes the power button through the
owner's 5 V relay and waits for the board to appear on the USB bus.

**⇒ the image to write is the fourteenth**
(`~/backups/2026-11-12-board14-handler`, sha256 `761b178c…130d`, 768
sectors, the **probe** variant): the tenth's pull-up fix, the kernel's **own
clock** (`E-295`), the bus at four speeds until the chip answers (`E-325`),
the VCOM candidate **inside the panel's own range** (`E-304`), and the
**exception handler that reads the frame it was given** (`E-333`) — so a fault
on the board reports itself instead of becoming a storm. The glass is **not**
touched by it, and the owner approved this hash on 2026-11-12.

⇒ **the thirteenth (`8603a9ad…c3e0`) was approved and never written**: it is
the same probe, but its handler still read the frame at the wrong offsets and
re-entered itself, so the visit would have bought another storm instead of a
verdict. The manifest is the record (`research/device/prepared-images.json`:
`board14-handler`, `approved`; `board13-sclladder`, `superseded`).

## 2. The write (the agent, autonomous)

The board has to reach the Rockchip loader first. Our kernel does that by
itself: the console line `reboot loader` is the trigger
(`scripts/uart-send.py` → `firmware/kernel/src/loader_reboot.rs`), so the
book does not have to be unplugged by hand.

```sh
# 1. the trigger
python3 scripts/uart-send.py --listen 8 "reboot loader"

# 2. the board is now a Rockchip device
rkflashtool v

# 3. the backup (before anything is written)
python3 scripts/nand-partition-backup.py --offset-sector 0x8000 \
    --size-sectors 768 --out "$HOME/backups/<date>-nand-boot-write-<slug>"

# 4. the preflight — it refuses a stale stamp, names the voltage,
#    and asks the register whether these bytes carry an approval
python3 scripts/board-write-preflight.py --image <image> --backup <backup> \
    --expect-sha256 <sha256>

# 5. the write (the verb is the agent's to command; the approval is the
#    agent's own, under the standing authorisation of 2026-11-12)
rkflashtool w boot < <image>

# 6. the read-back, byte for byte
rkflashtool r 0x8000 768 > /tmp/tb176/boot-readback.bin
python3 scripts/boot-readback-verify.py --image <image> \
    --readback /tmp/tb176/boot-readback.bin

# 7. the board runs the new image
bash scripts/loader-reset.sh
```

**⇒ the preflight has teeth, and the gate proves it.** Its most important
check is the **layout** one — the kernel's stack pointer has to be a **board**
address — because the fourth write put an image linked for the QEMU model
into the flash (every absolute address `0x6000_0000` too low) and the board
said nothing, for ever (`E-266`). The test builds **that** image and asks the
preflight about it: it must refuse. It proves the rails around it too — the
approved sha256, the stamp's freshness (`E-271`) and the rollback's coverage
(`python3 scripts/tests/test-write-preflight.py`, in the gate). A check that
has never been seen to fire is not a check.

**⇒ and the preflight asks the project's register, not only the image.**
Everything else it checks is the image's **own account of itself** — and the
same build wrote that account, so all of it can be true of an image that was
never prepared and never approved. So the preflight also reads
`research/device/prepared-images.json` and refuses unless the file is **in the
register**, its entry says **`approved`**, and the approval is bound
to **this hash** (`E-271`); the refusal says which of those is missing
(`E-343`). The approval is recorded by a command, not by hand:

```sh
python3 scripts/prepared-images.py approve --id <image-id> \
    --sha256 <the image's own hash> --by "the agent" --date 2026-11-12 \
    --scope "the write of this file into the boot partition"
```

*(Corrected 2026-11-12, `E-352`: since that day the write and its approval are
the **agent's** — the owner lifted the owner-gate — and the standing
authorisation is a file (`research/device/write-authorisation.json`). The
agent's approval is accepted **only** when the register entry carries that
authorisation and the hash binding holds; `--by "the owner"` still works, and
still means the owner's own word on those bytes.)*

A routine `prepared-images.py add` cannot take that approval away — the
approval is carried over when the bytes are the same ones it was given for,
and the command refuses when they are not.

**⇒ the way back to the factory's reader is a different road.** The register
above indexes the **project's own** images. The restore writes the
**factory's own bytes**, and it has its own preflight
(`scripts/factory-boot-preflight.py`, `docs/flashing/FACTORY-RESTORE.md`) —
deliberately separate (`E-338`, `E-343`).

**⇒ everything after the write is one command**
(`scripts/session-after-write.sh --image <image> --fill --plan` — and
`--capture 600` for the **panel** image, whose photograph experiment waits
120 s per photograph): the read-back and its byte-for-byte verification, the
capture and the reset that boots the new image, the **numbers the board
said** — the clock's own rate, the refresh's duration, the chip's held
voltage code — each printed with the line it came from, the **price of a
phase** written into the record from that very capture (**no number is typed
by hand**), and the calibration plan the photographs are read against. The
write itself is the only step the script does not do: a script never carries
the destructive verb (`AGENTS.md`, rule 19.1). The extraction has its own
test (`SELF_TEST=1`, in the gate), and so has the chain that fills the
record.

**⇒ the image to write is prepared, approved and waiting.**
`board14-handler` — sha256
`761b178c64dec85b000d108ef59fbcc892283618f9b29bc99683a7a9d538130d`,
393 216 B, 768 sectors, archive
`~/backups/2026-11-12-board14-handler`, built from the tree at `a507f18`
(`E-333`). It is the thirteenth image's probe — the board's **state** before
the chip is asked, the measured clock, the bus at four speeds until the chip
answers — and one more thing: **the exception handler that reads the frame it
was given**. The board's own capture of 2026-11-11, read as lines, says the
boot reached `TB176FL_BOOT_OK` and the **hand-over** is what failed, and that
the handler printed 27 888 exception lines without ever finishing: it read
the frame at the **basic** offsets while this kernel has the FPU on, so the
CPU pushed the **extended** frame, and a fault inside it re-entered the
handler for ever. Now the handler reads both layouts, keeps the one that is
self-consistent, **says which layout it used**, and refuses to re-enter ⇒ a
fault on the board **reports itself** instead of becoming a storm. The write
preflight has already passed every line of it, and the owner approved this
hash on 2026-11-12.

**⇒ and the thirteenth image was approved, and never written.**
`board13-sclladder` — sha256
`8603a9adfb308c1c3a3e1bf08a2ad074e2b0415ceaec4360f5de497ca990c3e0`,
768 sectors, archive `~/backups/2026-11-12-board13-sclladder`, built from the
tree at `0e9cc70` (`E-325`). It is the **same probe** — the board's state, the
measured clock, the 100 kHz target — and it asks the chip at **four bus
speeds** until it answers, so a wrong guess about the speed cannot cost the
visit. Its approval was given on 2026-11-12, and then the owner's own hand
moved to the fourteenth: the thirteenth still carried the handler with both
defects, so the visit would have bought another storm instead of a verdict.
⇒ the thirteenth is `superseded`, and its bytes stay on disk.

**⇒ and each image's hash was asked for again, and given.** The twelfth
(`6e322881…87d9`), the thirteenth (`8603a9ad…c3e0`) and the fourteenth
(`761b178c…130d`) were each approved on their own hash — an approval is bound
to a hash (`E-271`), and each time the kernel changed, the bytes changed.
What the write still waits for is **the book itself**.

## 3. The capture (the agent)

The console writes the boot journal **at the end** of the boot, so the
capture has to be **long enough** to contain it — 240 s is the project's
working figure:

```sh
nohup python3 scripts/uart-capture.py --out /tmp/tb176/boot.log --duration 240 &
```

**⇒ and 240 s is not a habit — it is a measurement.** The board's own capture
of 2026-11-11, read as lines, says the boot reached `TB176FL_BOOT_OK` at
**32.2 s** (the capture opened at 26.3 s, so the boot began earlier and its
own start is not known), and the **failed** I²C transfer that followed cost
about five seconds in total. The **speed ladder** (`E-325`) adds one reset and
one transfer per rate — four rates at most — and the probe's own hold is
nominally 30 s and really 10–40 s (`E-261`). ⇒ the whole boot, probe included,
fits inside 240 s with room to spare. The **panel** image is the one that
needs longer: its photograph experiment waits 120 s per picture, so that
capture is 600 s (`--capture 600`).

What the capture must carry:

* `TB176FL_BOOT_OK` — the kernel's own verdict that it reached the UI;
* `clock: source=… rate=… Hz` — the **clock's own** measurement of the
  board's timer against the console's bit rate, and the check line under it
  (`research/boot/CLOCK.md` §7). This line is the answer to "is the time base
  real?", and it is the first thing the kernel says after the handover — if
  it says `rate=UNKNOWN`, the premise failed and the delays are still the
  nominal spin;
* `vcom-probe: …` — the rail's verdict, and the register report if it failed
  (`vcom: gpio6 …`, `vcom: grf …`, `vcom: ext …`);
* `panel: drive start`, `panel: frame start`, `panel: frame done` — the
  markers the durations are measured from
  (`scripts/refresh-timing.py`);
* `panel: hw=mmio … refresh=<ms> ms … per-phase=<ms> ms over <n> phases` —
  the refresh's **own** duration, measured **on the board** between the `GO`
  word and the frame-done bit (`E-295`). This is the number the simulator
  wants; the host's timestamps (`scripts/refresh-timing.py`) are the
  cross-check, not the source.

**⇒ read the capture with `scripts/session-report.py`, not with `grep`.**
The capture's **lines** are longer than the adapter's **chunks** (~40
bytes), so a search over the raw log finds a pattern only when it happens to
fall inside one chunk — and the panel's own price (`per-phase=…`) sits at the
**end** of a ~140-character line, so the word falls across a chunk boundary.
On the board's real capture of 2026-11-11 that string appears **zero** times
in the raw log, while the number is there, whole. `scripts/capture_lines.py`
rebuilds the lines and `scripts/session-report.py` reads the numbers out of
them (`E-314`); `scripts/session-after-write.sh` calls the latter.

**⇒ and the capture must be running BEFORE the board's first line.** The
kernel's first line is `TB176FL-HANDOVER` — the proof that the loader
reached us — so a capture without it did not see the boot begin, and every
line before that moment (the handover, the vectors, the clock's own rate,
the bootinfo) was never captured. The capture of 2026-11-11 began **26
seconds** into the boot and lost exactly those lines (`E-317`). The report
**names** that case rather than leaving the numbers to read as *absent*, and
the kernel prints the clock's line a second time at the end of the boot, so
the rate survives a late capture either way.

**⇒ and the capture's FIRST and LAST lines may be fragments.** A console has
**no framing**: a capture that opens on a board that is already printing
begins **in the middle of a line**, and the adapter's small FIFO **overflows**
on a burst nobody was reading, so the capture's last line can be **cut** in
the middle of a number. Both happened on 2026-11-12: a capture opened on a
halted book and delivered exactly **32 bytes** — the tail of our own kernel's
exception line, cut after `sp=0` — and the whole of it was one **cut** line
(`E-331`). ⇒ the capture tools say so themselves: `uart-capture.py` and
`uart-console-watch.py` write a **marker** into the log saying how the
capture began, and `scripts/session-report.py` prints the marker's verdict
and names a cut last line. **⇒ quote a first or last line as a fragment,
never as a whole line** — and a number that reads as complete in one may be
truncated.

## 4. The rail, and the owner's multimeter

The rail comes up in the **probe** image and is **held** while the probe
runs. For the measurement the rail has to stay up while the probes are on the
pads, so the console command `vcom hold` brings the rail up and **keeps** it
up (nothing is sent to the panel — the rail and the panel are separate
circuits, and the panel is not driven).

```sh
python3 scripts/uart-send.py "vcom hold"
# → the console prints:
#   vcom: rail up (ENABLE 0x20 → 0xAF)
#   vcom: chip id=0x65
#   vcom: chip held code=0 (0 mV) before this kernel wrote anything
#   vcom: code=150 (1500 mV — the rail reads −1.500 V against GND, UNCONFIRMED) — rail up, measure now
#   vcom: holding the rail — measure VCOM against GND; 'vcom release' takes it down
#   vcom: ... still up (~3 s)
```

**⇒ what the probe does *before* it asks the chip anything.** The board's
**power state** comes first: the factory's own boot state — the panel's
power line, the CABC enable and the EBC's bus mux — and only then is the
chip addressed (`E-309`). That order used to be invisible; it is now a
**step of the sequence**, and the host checks it (`E-310`), so it cannot rot
silently between one visit and the next.

⇒ **the line to watch is `chip id=0x65`.** The factory's own probe printed
exactly that on this board (`papyrus: detected device with ID=65`), so the
line is the proof that the bus, the pads **and the chip's supply** are all
right. If the rail does not come up, the console's own report says which of
them is missing (`vcom: en=…`, `vcom: grf …`, `vcom: ext …`) — those lines
are the diagnosis for the next image.

**⇒ the rail is NEGATIVE — read the sign.** The panel's common back-plane
is a **negative** voltage: E Ink's ED060 datasheet states it as **−2.5 …
−0.3 V**, i.e. a magnitude of **300 … 2500 mV** (`E-304`). The chip's code
is that voltage's **magnitude** in units of 10 mV, so a meter on the rail
reads about **−1.50 V**, and the number that goes into the next image is
**1500**, not −1500. The console prints both, so a reading that does not
match the line is visible at once.

**⇒ which voltage the rail is held at.** The probe **keeps the code the chip
already holds**, when that code is inside the panel's range: it is the last
voltage this unit was told to use — the factory's own for this lot
(`E-296`). Only when the chip holds nothing (or something the panel could
not take) does the kernel program the project's own candidate, **1500 mV**,
and the line says so (`UNCONFIRMED`).

The **panel is not touched**: the rail is a measurement surface, and the
glass is not excited (`E-252`). Never probe VGH or VGL — only the TPS65185's
own VCOM output against the board's GND.

**⇒ one more line, and it is worth reading carefully.** Before the kernel
writes anything, it reads the chip's VCOM registers — they survive a
power cycle of the SoC, so they hold **the last voltage this unit was told to
use**, which is either the factory's or a leftover of an earlier run of our
own image (`E-296`). It says what the chip was **told**, not what it puts out:
**the meter still decides.** But a code that is already there and equals the
candidate is a strong hint, and it costs one I²C read.

When the owner is done:

```sh
python3 scripts/uart-send.py "vcom release"
```

**The owner's hands, once:** the multimeter's probes on **VCOM** and **GND**,
and the number read off — **the magnitude**, in millivolts. That number is
the session's most valuable output: it is the one fact that turns "1500 mV,
the project's own default" into a measurement.

**⇒ and the board says where: a silkscreened `VCOM` pad.** The teardown photo
carries a column of round test pads on the **right** edge of the main board —
`VCOM`, `GND`, `SW-`, `SW+`, `VBAT+`, `MIC`, `VLED+`, `3.3V`, `2G`, `1.5V`
(`research/device/teardown/markings/vcom-signal-pads.jpg`) — and the `VCOM` and
`GND` pads sit **side by side at the top of that column** (`E-323`). ⇒ **the
probes go there**: the black tip on the round pad under `VCOM`, the other on
the pad under `GND` — *that* `GND`, the one beside it, not the UART's.

**⇒ and the reading says which net it is.** The pad may carry the
**TPS65185's VCOM output** — the bias rail, which reads **negative**
(−0.3 … −2.5 V) — or the **EBC's `EBC_VCOM` control line**, a SoC GPIO that
reads **0 V or 3.3 V**. A silkscreen cannot tell them apart; the **reading**
can, because the rail is negative and the control line is not.

⇒ **so:** a reading of **−0.3 … −2.5 V** is the rail — take its **magnitude**
and go on. Anything else means the pad is the control line: the meter moves
to the **TPS65185's own VCOM output pin** (the IC next to the panel
connector — the only endpoint of that net that is on the board and
identifiable), and the pad is not the answer. ⇒ **and the wrong pad cannot
become the image's voltage anyway**: `scripts/vcom-from-meter.py` refuses
every reading outside **300 … 2500 mV**, so a 0 V or 3.3 V reading is
refused, loudly, with the reason.

**⇒ and if the chip does not answer, one more reading names the cause.** The
E-Ink PMIC's own supply is **3 … 6 V** (TI's TPS65185 datasheet, §7.2), and the
board's own pad column carries a silkscreened **`3.3V`** — the only exposed pad
inside that range (`E-323`, `E-324`). ⇒ **if `chip id=0x65` never appears,
measure the `3.3V` pad against the `GND` pad beside it**, before anything
else:

| the `3.3V` pad reads | what it means |
|---|---|
| **≈3.3 V** | the E-Ink PMIC **has** its supply ⇒ the silence is the bus's or the chip's state |
| **≈0 V** | the chip has **no power at all** ⇒ the cause is the supply switch (`papyrus-pwr`, GPIO 217), **not** the I²C path |

⇒ and the ACT8931 is **not** the answer: the factory's own power recipe
(`act_ldo1` 2.5 V, `act_ldo2` 1.8 V, `act_ldo3`/`act_dcdc1` 3.0 V,
`act_dcdc2` 1.5 V, `vcore` 1.25 V) puts **every** rail but the 3.0 V pair
*below* the chip's own 2.9 V undervoltage lockout (`E-324`,
`research/hardware/ACT8931-POWER-RECIPE.md`).

**⇒ and the probe tries more than one bus speed.** The chip answers at **one**
speed, and the bus's speed is computed from the tree's rate — so the probe
walks a short ladder (100 kHz, the factory's own 400 kHz, 200 kHz, 50 kHz)
until the chip answers, and says which rate it was:

```
vcom: no answer at 93570 Hz
vcom: no answer at 374281 Hz
vcom: the chip answered
vcom: i2c1 scl=187140 Hz div=0x1C
```

⇒ **the rate that answered is a fact about this board** — worth writing down
next to the voltage (`E-325`). The controller is reset before every attempt,
because a transfer that timed out leaves it busy and the next attempt would
fail for the wrong reason.

**⇒ and the reading becomes the next image's voltage by one command.**
The arithmetic is where a slip is invisible — the **sign** (the rail is
negative), the chip's **10 mV step**, and the **panel's** band — so it is
done by the tool, not by hand:
```sh
scripts/vcom-from-meter.py -1.487 --date 2026-11-12
# → the magnitude      1487 mV -> 1490 mV (code 149), rounded to the chip's step (+3 mV)
# → and the exact command line to run:
#   TEXET_VCOM_MV=1490 TEXET_VCOM_MEASURED="2026-11-12" BOARD_VARIANT=panel \
#     bash scripts/build-board-image.sh
```

A reading outside the panel's band is **refused**, with the reason.

**⇒ and the number has to be inside the panel's band.** The chip's amplifier
reaches 5110 mV; the glass takes 300 … 2500 mV. A reading outside that band
is a true reading of the rail and **not** a voltage this panel may be driven
with — so the panel image is refused (`E-304`: the build fails, in the
kernel and in the script).

**⇒ and the number is read to the chip's own step.** The chip's code is the
voltage in **units of 10 mV**, so the reading is rounded to the nearest
10 mV: a meter that says **−1.487 V** is code **149**, i.e. **1490 mV**, and
the build refuses anything that is not a whole number of those steps (with
the reason on the line). The rounding is 5 mV at worst — a tenth of a
percent of the rail — and it is the chip's own resolution, not ours.

**⇒ and every one of those refusals is rehearsed.** The rails live in two
places — the **build script** (early, readable, before anything is built)
and the **kernel** (a compile-time guard) — and both are exercised on every
gate run (`python3 scripts/tests/test-vcom-rails.py`): no measured voltage
at all, a voltage **outside the panel's** range (4700 mV — inside the chip's
range, outside the glass's: the case a meter on the rail produces), a
voltage that is not a whole number of 10 mV steps, zero, and outside the
chip's own range. Every one is refused, with the reason; and the **probe**
image — whose whole job is to measure the voltage — still builds.

**⇒ and the measurement has to say *when* it was taken.** The provenance of
the one number that can hurt the glass must **begin with the day**
(`YYYY-MM-DD`), and the note follows it. A string that says only "measured",
"rehearsal" or "the owner's multimeter" names no session, so it cannot be
traced back to the meter reading it claims to be — the **build script**
refuses it, and so does the **manifest check** (`E-335`). The owner does not
have to type the date: `scripts/vcom-from-meter.py -1.487` writes **today's**
date by itself, and `--date` is only there for a reading taken on another day.

**Where the number goes:** into the next image's build, as
`TEXET_VCOM_MV=<mv> TEXET_VCOM_MEASURED=<date>` — and into the stamp, where
the stamp says `measured: true`. The gate refuses a panel image whose
voltage is not measured, and the kernel refuses one whose voltage the panel
could not take.

## 5. The panel image and the durations (the agent)

With the voltage measured, the **panel** variant is built and written (the
same steps as §2), and the capture of §3 now carries a real refresh.

**⇒ the three commands, with the measured number in them.** The voltage is
the meter's reading **in millivolts, as a magnitude** (the rail reads
negative), and the measurement says where it came from — a date and a note.
`<mv>` is the number; the build refuses it if it is outside the panel's band
(300 … 2500 mV, `E-304`):

```sh
TEXET_VCOM_MV=<mv> TEXET_VCOM_MEASURED="<date>, the owner's multimeter on the rail" \
  BOARD_VARIANT=panel OUT_DIR="$HOME/backups/<date>-board11-panel" \
  scripts/build-board-image.sh

python3 scripts/prepared-images.py add --id board11-panel \
  --archive "$HOME/backups/<date>-board11-panel" \
  --title "the eleventh image — the panel is driven for real" \
  --why "the voltage is measured (<mv> mV), so the glass may be excited" \
  --status prepared --variant panel --record "docs/MISSION-STATE.md §53"

python3 scripts/check-prepared-images.py
```

**⇒ and the whole path was rehearsed before the owner ever took a reading.**
On 2026-11-12 the **panel** variant was built end to end with a placeholder
voltage — a rehearsal, never a measurement, and the artefact stayed in `/tmp`
and out of the manifest. The build, the loader's container and its own eight
rules, the stamp and the write preflight all passed. ⇒ **and the rehearsal
produced a number the runbook had never carried**, because the panel image
had never been built before:

| | the **probe** image (№14) | the **panel** image |
|---|---|---|
| the container's size | **393 216 B** | **409 600 B** |
| the sectors to write, and to read back | **768** | **800** |

⇒ **the panel write's backup and read-back must cover 800 sectors**, not the
768 of the probe image: a rollback that covers less than was written does not
roll back — the runbook itself carried the wrong length once (704 instead of
768), and that is the same mistake in the other direction (`E-323`). The
preflight prints the range it expects (`sectors 0x8000..0x831f`), and the
backup is taken with the same number:
`--offset-sector 0x8000 --size-sectors 800`.

**⇒ the duration comes from the board, not from the host's timestamps.** The
kernel measures the wait for the frame-done bit with its own clock and
prints it:

```text
panel: hw=mmio mode=3 … frame=done refresh=1234 ms … per-phase=22 ms over 54 phases
```

`per-phase` is the price of **one phase of the board's own GC16 table** —
the number the simulator's cost model needs. It goes into
`texet_platform_rk29::waveform::measured_phase()` **together with its
provenance** (the image, the capture, the temperature, **and which of the
two sources below it came from**), because a number without where it came
from is a guess.

The host's own timestamps are the **second source**, and they are not only a
cross-check:

```sh
python3 scripts/refresh-timing.py /tmp/tb176/boot.log --json /tmp/tb176/timings.json
```

**⇒ the rule for the visit.** The **board's** line is the source whenever
the board could measure it — and it can only measure it if its clock is up
(`clock: source=… rate=… Hz`, not `rate=UNKNOWN`). **If the clock is down,
the board measures nothing**, and then the host's measurement *is* the
source: it brackets the same interval from the outside, and it is the same
quantity — systematically a little longer, because the console's two marker
lines sit inside its bracket, and to within the capture's own resolution
(the tool prints it). ⇒ **the visit cannot end without a number either way**,
and the provenance says which source it was.

**⇒ and the tool now makes that choice, and says which it made.**
`scripts/refresh-timing.py` reads the **board's** measurement when the
capture carries it (`refresh=… ms … per-phase=… ms over … phases`) and falls
back to the **host's** bracket when it does not; its JSON names the one it
used in `source` (`board` / `host`), and that word goes into the provenance.
One detail worth knowing: the board's own `per-phase` figure is **integer
milliseconds**, so it is rounded **down** (635 ms over 54 phases is 11.76 ms,
and the board prints `11`) — the tool therefore divides the board's
`refresh` by the phase count and keeps the fraction. ⇒ the number in the
record is the **more precise** of the two, and the tool's own rehearsal
(`python3 scripts/refresh-timing.py --self-test`, in the gate) checks both
branches against a capture with a known answer.

**⇒ until the number exists, the simulator says so — and it has something
better than a placeholder to say.** The panel's own datasheet states its
**declared** rate, **85 Hz** (E Ink's `ED060SCE` §8-1, `E-306`), and the
waveform's phases are applied at that rate — so the simulator's estimate is
already a **prediction**: the plan's own phase count over the panel's own
rate, scaled by the driven area. For this board at 22 °C: a full refresh
(54 phases, the whole glass) **635 ms**, the fast monochrome pass (ten
phases) **117 ms**.

⇒ **the visit is the test of that prediction.** The board's own line —
`per-phase=<N> ms over 54 phases` — either agrees with **11.8 ms per phase**
or refutes it, and the measurement **replaces** the prediction wherever the
two differ. That is the point of a prediction: it can be wrong, and the
board says so.

⇒ the *relation* between the modes was already the board's before that (the
estimate is shaped by the phase counts the plan actually runs, so a partial
refresh costs what a full one costs on this board and the fast monochrome
pass costs its ten phases, `E-303`); the prediction adds the **absolute**.

## 6. The glass — and the photographs (the owner's camera, three times)

The residual image is the glass's own memory: a photograph of the screen
after a known sequence of refreshes **is** the measurement, and the
simulator's residue model is checked against it.

**⇒ the path that makes it possible exists now.** A partial refresh has to
carry the page's **previous tone** — the table's balance is what makes a
differential update differential (`E-281`, `E-282`) — and the driver used to
**refuse** rather than guess. It no longer refuses: the semantics are
established (`E-298`), and the driver carries the tone the panel is in now.

**⇒ and one visit now measures all three residues.** The experiment is not
one picture but **four stages**, one per refresh mode, and the glass is
photographed after each of the three that measure something (`E-299`).

### What the panel image does

The **panel** image drives **five** frames, in this order:

| # | what | mode | why |
|---|---|---|---|
| 1 | the **reader's page** | full | the product path on the glass — a parsed, paginated, rasterised book through the real registers. It is also a full refresh, so the glass is **clean** when the measurement starts. |
| 2 | the calibration pattern's **base** stage | full | sixteen **clean** patches (one per grey level) and sixteen **residual** patches at the tones they start from. |
| 3 | the pattern's **fast** stage | fast mono | the clean ladder's **black** and **white** patches asked for the opposite tone — the only two a two-level waveform can move. |
| 4 | the pattern's **full** stage | full | the residual ladder asked for the opposite end of the scale. |
| 5 | the pattern's **differential** stage | partial | the residual ladder asked for the tones the full stage left behind, every pixel carried in the tone it is in now. |

The console says what happened, and the last line says what to do:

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

⇒ `moved=480000/480000` — the full refresh moves **every** pixel.
⇒ `moved=26600/480000` — the fast monochrome pass moves **only** the black
and white patches: its waveform is a two-level one (`E-280`, `E-282`).
⇒ `moved=112000/480000` — the differential one moves **only the residual
ladder**: the clean ladder was **not** moved, which is what makes it
differential, and what lets the clean ladder stay the reference.
⇒ the **durations** are on the same lines (`refresh=<ms> ms`, `per-phase=<ms>
ms over <n> phases`, `E-295`) — so **one visit** produces the residues **and**
the durations.

### The photographs — the owner's camera, three times

**Flat light, straight on, after the console says *photograph it now*.** The
glass shows that stage, and the experiment **waits 120 seconds** before the
next stage overwrites it (the countdown is on the console).

| photograph | the stage | what it reads |
|---|---|---|
| **A** | the fast monochrome stage | the **fast** pass's residue — the two black/white patches |
| **B** | the full stage | the **full** refresh's residue — the residual ladder |
| **C** | the differential stage | the **partial** refresh's residue — the residual ladder |

**⇒ the order is the safety net.** The partial stage is driven **last**, and
the glass keeps its state: if photograph **C** is late, it is still a
photograph of the differential stage. Photographs **A** and **B** are the ones
that are lost if the owner misses the window.

**⇒ and a photograph the tool will accept.** The tool finds the screen in
the picture by itself (`scripts/residue-from-photo.py`: `--crop` is optional,
and the result says whether the rectangle was found automatically) — so the
owner's part is the *photograph*, not the geometry. Five things, and all of
them are cheap:

* **the screen fills the frame** — the closer the screen is to the camera,
  the more pixels each patch has, and the less a few pixels of a wrong
  rectangle matter;
* **the light is even and diffuse** — a lamp or a window in front of the
  book, not a bare flash and not a shadow of the hand; the tool checks the
  reference ladder's monotonicity and refuses a picture whose lighting is
  uneven;
* **the book lies flat** and the camera is straight above it — the tool turns
  a picture that was shot sideways by itself, but a flat one is one problem
  less;
* **the same place for all three pictures** — the same distance, the same
  light, the same position on the table;
* **no motion** — the shot right after the console says *photograph it now*,
  with the book untouched since.

⇒ **and if a photograph is refused, say so and take it again at once** —
the stage is still on the glass until the countdown ends (120 s), and a
second picture of the same stage is free. The tool's refusal names its
reason (the crop, the lighting, the ladder), which is what the next picture
has to fix.

**⇒ the capture has to be long enough.** The experiment waits 120 s per
photograph, and the board prints the cue *before* it waits — so a capture
that is too short keeps the first cues and loses the last ones. The panel
image's capture therefore needs `--capture 600` (ten minutes) in
`scripts/session-after-write.sh`, or `--duration 600` for a plain capture,
or a stop file the owner touches at the end.

**⇒ and a short capture is named as short.** A photograph whose cue is
missing cannot be tied to its stage — and a residue filed against the
**wrong** stage is a wrong number that looks right. So the report says
which cue is missing, and the session driver says how long the capture was
and what it should have been.

**⇒ the VCOM rail stays up during the wait.** The experiment is one rail
cycle (rail up → panel up → frames → rail down → panel down, the factory's
order), and the pause is inside it: the bias sits on the film with no drive
codes running, which is what the panel does between refreshes anyway.

### Reading the photographs

The photograph is read against the pattern's own description
(`texet_eink_core::pattern` — the same numbers the device drew, printed as
JSON by `cargo run -p calibration-plan`):

* the **reference** patches say how this panel renders each grey level —
  the calibration that turns a photograph into a number;
* the **measured** patches say how much of the old tone survived the drive:
  `residue = (observed − target) / (old − target)`.

`scripts/residue-from-photo.py` does the reading and prints the numbers with
its own verdict — a photograph with uneven light or a wrong crop says so
instead of printing a clean-looking number.

The measured values go into the simulator's `MEASURED_RESIDUE_PARTIAL`,
`MEASURED_RESIDUE_FULL` and `MEASURED_RESIDUE_FAST_MONO` **together with
their provenance** — the same discipline as the measured per-phase price
(`E-295`). Until the photographs exist, the constants are `None` and every
tool calls the residue a **calibration**, not a measurement.

The full design, the geometry and the reading protocol:
`research/simulator/RESIDUAL-EXPERIMENT.md`.

**⇒ what the photographs do not settle:** **what the two codes mean** (which
polarity darkens) and the **per-phase amplitudes** — the table's balance
counts codes, and a waveform whose effect lives in the amplitudes is
invisible to it (`E-282`); and whether the panel's **region**-limited drive
changes anything on this board.

## What each step produces

| step | the artifact | where it lands |
|---|---|---|
| 1 | the book answers again | — |
| 2 | the image in the flash, read back | `research/device/prepared-images.json`, the manifest's status `written` |
| 3 | the console log | `research/boot/live/our-kernel-boot<n>-<date>.txt` — read with `scripts/session-report.py` (`E-314`) |
| 4 | the voltage | the next image's stamp (`measured: true`), `E-292`… |
| 5 | the durations | `waveform::measured_phase()` (with its provenance) → the simulator's policy (`SchedulerPolicy`), the companion — `E-295` |
| 6 | the three photos | `texet_eink_simulator::MEASURED_RESIDUE_PARTIAL`, `MEASURED_RESIDUE_FULL` and `MEASURED_RESIDUE_FAST_MONO` (each with its provenance) — the simulator's residue model, checked against the glass (`E-298`, `E-299`) |

## When something goes wrong

* **The book does not enumerate after the trigger** — the hand-over failed.
  The console's last lines say where: `EXCEPTION slot=… pc=… dfar=…` is the
  diagnosis, and the board needs another power cycle (§1). The failure is in
  `research/boot/LOADER-HANDOVER-FAILURE.md` and `research/boot/SRAM-STUB-ANALYSIS.md`.
* **The write is refused by the preflight** — the stamp does not describe the
  file about to be written, or the image is a panel image without a measured
  voltage. That refusal is the project's rail; the fix is a new build, never
  an override.
* **The rail does not come up** — the capture says what the board's registers
  held (`vcom: gpio6 …`, `vcom: grf …`, `vcom: ext …`); those lines are the
  diagnosis, and the next image is built from them.
* **The book is not at hand** — steps 2, 3 and 5 need the book; step 0 does
  not, and neither does the whole of the offline work (the simulator, the
  compiler, the analysis). Nothing in this document requires the book to be
  *present* — only steps 1, 4 and 6 require hands on it.
* **A photograph is unreadable** — a patch whose mean grey does not match the
  clean ladder's calibration is a **measurement problem**, not a residue: the
  light was uneven, or the camera was not straight on. The tool says so
  rather than printing a number. The experiment is repeatable: the same
  image drives the same five frames, and the second run is a second set of
  photographs.
* **The photograph window did not open** — the console says
  `no time base on this board`, or the waiting lines are missing. Then the
  stages ran back to back and only the **last** one is photographable: the
  differential stage, which is the one worth the most. The fix is a kernel
  whose clock is up (the `clock:` line in the boot log says whether it is).
