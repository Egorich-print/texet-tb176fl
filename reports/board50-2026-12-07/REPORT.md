# Board49/Board50 — the write that landed, and the frame that did not move the glass

**Date:** 2026-12-07
**Board state:** loader at 13:27, written and booted, then running the image
**Images:** `board49-home` (written, read-back verified), `board51` (built, **not** written)
**Evidence:** `reports/board50-2026-12-07/console-lines.txt` (the console,
rebuilt into lines — `research/device/uart/` is git-ignored by rule),
`research/device/panel/board50-glass-20261207.jpg`

## 1. What is established

| Fact | How it is known |
|---|---|
| `board49-home` is **on the board** | pre-write backup `5c1a7806…` (2026-12-07 00:22:51) + post-write read-back: **PASS**, 644 pages, every byte the image carries is on the device |
| the loader accepts it | the loader's own digest `6c10f8a4…` matches the container, and **all 8** of the loader's rules pass |
| the board **boots** it | `TB176FL-HANDOVER` at 19.597 s, `ui: screen=HOME` at 35.602 s |
| the clock is real on the board | `clock: source=timer3 rate=74842560 Hz`, self-check `error=3144 ppm` |
| the panel path runs to the frame | `panel: drive start` 81.074 s, `panel: frame start` 87.172 s, `panel: reader moved=480000/480000` 217.507 s |
| **the glass did not change** | the photograph at 13:42 (room lamp on) shows the **factory's USB-connection screen**, not our page |

The registry said `board49-home` was "not written yet". That is **wrong**: the
backup, the read-back and the boot in this folder are all from that write. The
registry has been corrected.

## 2. What the run actually proves — and what it does not

`moved=480000/480000` is computed **host-side**, from the source words and the
lane buffer (`firmware/kernel/src/display.rs:865`). It says the *drive codes*
cover every pixel. It does **not** say the EBC finished a frame, and it does not
say the glass moved.

What would say either: the panel summary line
`panel: hw=mmio mode=… chunks=… frame=done|NO-DONE … waveform=container|synthetic`
(`firmware/kernel/src/main.rs:1301`). That line is printed **after** the
`ui-frame` branch returns, and that branch waits 180 s for a photograph
(`display.rs:1071`). The capture of the run ended at 357 s — inside the wait.
**So the one line that distinguishes "the EBC never completed a frame" from
"the EBC completed a frame of the wrong data from a synthetic table" was never
captured.** The board has printed `frame=done … waveform=container` before
(`docs/MISSION-STATE.md:2151`), so the container path itself is not broken in
principle.

## 3. Two defects found in the tree by this run

1. **The label lied.** With `ui-frame` the frame drawn is the **reader's page**
   (`draw_reader` → `display.rs:1063`), but the console said `ui: frame=home`
   and the cue said "the glass shows the home stage". Anyone photographing that
   window was photographing a page under another name. Fixed: `ui: frame=page`.
2. **The waveform source was silent before the frame.** The drive accepts both
   the board's container and a synthetic stand-in, and the only place that said
   which was the summary after the wait. Fixed: `panel: waveform=<source>
   phases=<n>` is now printed **before** the drive
   (`firmware/kernel/src/panel_hw.rs`, beside `panel: drive start`).

## 4. The image that is built and waiting

`/tmp/board51-image` (also reproducible): `BOARD_VARIANT=ui`,
features `rk2918,ebc-window,atag-block,panel-hw,ui-frame`,
VCOM 1730 mV (traced, `E`-recorded), source tree `6884d53` **plus the two
diagnostic edits above**. `our-boot.bin` sha256 `3afd2d67…` — a **pre-fix**
build; it must be rebuilt and re-approved after the edits are committed, because
the sha256 is what an approval is bound to.

The loader, not the kernel, decides the boot; the verb `b` needs the board in
loader mode, and after a boot the board leaves it. So a new write needs the
book power-cycled into loader mode — the owner's gesture, or a run that ends
with the kernel handing itself back.

## 5. What to do next, in order, with what it costs

| Step | Cost | What it buys |
|---|---|---|
| Rebuild `board51` from the committed tree, register its sha256, preflight against a live read-back, back up `boot`, write, verify the read-back | ~10 min, one write | the two diagnostic lines on the console |
| Boot it, capture **> 500 s** (the `ui-frame` wait alone is 180 s), photograph in the window **with the lamp on** | ~10 min | `frame=done|NO-DONE` and `waveform=container|synthetic` — the answer to why the glass stayed |
| If `NO-DONE`: the EBC's wait is the fault; read `IRQ_STATUS` and the mode's staged chunk count next | ~1 write | a frame the EBC actually finished |
| If `synthetic`: the window read failed; print the blob's first words and the window address | ~1 write | the panel's own phase tables |

**Do not** claim a picture on the glass until a photograph taken **with light on
it** shows our page. The two photographs of this session show, in order: an
unlit room (glass indistinguishable from the bezel — a measurement that says
nothing), and the factory's USB screen (the glass holding an image that is
**not ours**).

## 6. Board51 — the frame completes, and the glass still does not move

The instrumented image was written on 2026-12-07 (backup `1a029a53…`, read-back
PASS over 656 pages, the loader's digest and all eight of its rules pass) and
booted. The line the previous run could not reach now says everything:

```
panel: drive start
panel: i2c scl=93554 Hz div=0x24
panel: waveform=container phases=54          <- the board's OWN tables
panel: frame start
panel: reader moved=480000/480000
panel: frame done
panel: vcom ready +300ms program=2           <- the chip answered READY
panel: hw=mmio mode=3 chunks=54 bytes=3456 nz=3361 crc=0x0aac1d35
       frame=done refresh=28676 ms waveform=container per-phase=531 ms over 54 phases
panel: geometry=600x800 words=120000 irq=0x00000002 img=ok codes=6480000/54ph win=0x02580320
```

**What is now excluded.** The drive is not synthetic (`waveform=container`,
54 phases, `nz=3361` non-zero table bytes, a fingerprint CRC). The EBC did
**finish** the frame (`frame=done`, `irq=0x02`). The window word is the
factory's (`0x02580320`), the image address satisfies the factory's constraint
(`img=ok`), and the codes cover every pixel (`codes=6480000/54ph`,
`moved=480000/480000`). The VCOM controller raised its ready bit on the second
programming (`vcom ready +300ms program=2`).

**What is therefore left.** The failure is on the **analogue** side: the panel's
own high-voltage path — its power line(s), the EBC's output enable, or the
VCOM voltage actually reaching the glass. Our stack reports every digital step
green and the glass still shows the factory's USB-connection screen
(`research/device/panel/board51-glass-20261207.jpg`, taken inside the boot's own
photograph window with the room lamp on).

**A number worth keeping.** The refresh **measured itself** for the first time
on this board: `refresh=28676 ms` over **54 phases** — `per-phase=531 ms`. The
datasheet-based prediction was 635 ms for a full refresh (85 Hz, 54 phases,
driven area). The measured figure is **45× longer**, so the simulator's
prediction is wrong by more than an order of magnitude, and the reason is now a
question about the panel's own timing, not about our arithmetic.

**Next, and it is one image:** read back the panel's power pins and the EBC's
output/power registers **after** `bring_up` and **after** the frame, and print
them. A pin that is still an input, or an EBC power bit that is clear, is the
answer; nothing else in the path is unmeasured now.

**Evidence:** `reports/board50-2026-12-07/console-lines-board51.txt`,
`research/device/panel/board51-glass-20261207.jpg`, registry entry
`board51-waveform`.

## 7. Assessment of the work that was already in the tree

**Strong.** The parser chain (`crates/document-formats`) is honest and bounded:
ODT, HTML and RTF each have their own tolerant reader, a documented subset, and
a bound on every unbounded input; 165 kernel host tests and the full gate pass.
The panel plumbing is unusually well evidenced: the factory's own 28-register
sequence is pinned by a QEMU smoke test, the frame-ending and the acknowledge
are separate evidence entries, and the EBC's register writes are asserted
register-by-register. The standing write authorisation is honoured the way it
was written: preflight against a **live** read-back, a backup with its own
sha256, and a post-write read-back with the loader's digest and all of its
rules.

**Weak, and it cost this session time:**
1. **Registry drift.** `board49-home` was written and verified, and the
   registry still says "not written yet" — the one file an approval is bound to
   was the one file not updated. The write record is a step of the write, not a
   follow-up.
2. **A stale handover.** `docs/HANDOFF.md` §3 still says "Board19 is the image
   currently recorded as written" and "the current VCOM/panel path is blocked".
   Both were false before this session: Board48 reached the glass and showed
   the Home panels overlapping by 64 px.
3. **Labels that outrun the code.** `ui: frame=home` for a reader page is the
   same class of defect as an unmeasured rate printed as measured: the words
   claim more than the code did.
4. **A gate hole — now closed.** The kernel's test files are modules of the
   library (`#[path = "../tests/…"]`), and the gate ran `cargo clippy --lib`
   without `--tests`, so **no test module was ever linted**. What that hid:
   `firmware/kernel/tests/loader_reboot.rs:827` asserted
   `0x0000_0000 & !(1 << bit) == 0` — true whatever the function returned
   (`clippy::erasing_op`, deny by default) — plus eight more lints in the same
   suite (three constant assertions, a no-effect mask, a useless conversion, a
   manual `is_multiple_of`, two `Default::default()`-then-assign). All nine are
   fixed, and `scripts/check-kernel-tests.sh` now runs
   `cargo clippy --lib --tests --target "$HOST" -- -D warnings`. A test that
   cannot fail is worse than a missing one, because the count still looks
   right. (`--all-targets` is **not** the fix: it also builds the `no_std`
   binary's test harness for the host and fails on unwinding, which is a
   property of the target, not of the code.)
5. **Modularity is real but uneven.** The seams are good: `PanelBackend`,
   `Counter`/`Uart` traits, `PowerPath`, the `texet-platform-rk29` crate, and
   the variant map in `scripts/build-board-image.sh`. The board's own numbers
   were scattered; that is no longer true — `firmware/kernel/src/board.rs`
   gathers them into one `Board` struct with four tests that tie it to the
   driver's window word, the bring-up pins and the loader's window (`f15470b`).
   What remains is **parameterisation**: the kernel still names `TB176FL`
   directly rather than taking a `Board`, so a second board is a second build
   rather than a second constant.

## 8. Board63 — the glass moved

The three-point read answered what four earlier runs could not, and the answer
was in one line per moment:

```
rail before[after power_on] revid=0x65 enable=0xA0 vcom1=0xAD power_good=0x20
rail after [after power_on] revid=0x65 enable=0xAF vcom1=0xAD power_good=0xFA
rail before[after program]  revid=0x65 enable=0x00 vcom1=0xAD power_good=0x00   int1=0x00 int2=0x00
rail after [after program]  revid=0x65 enable=0x3F vcom1=0xAD power_good=0xFA
rail before[before frame]   revid=0x65 enable=0x3F vcom1=0xAD power_good=0xFA
```

**`program_vcom` drops the rails.** Its own step drives the enable line, and that
is a fresh power edge — the part clears its registers on one (`E-291`, measured
here). No fault bit is set (`int1`/`int2` are zero), so nothing aborted: the mask
was simply wiped. Writing `ENABLE = 0xAF` again puts `power_good` at `0xFA`, and
`ACTIVE` reads clear afterwards because it is **self-clearing** — `0xAF` is the
command, `0x3F` the healthy post-sequence word.

**The glass moved.** The photograph taken in the boot's own window shows the
factory's USB screen **streaked and half-erased** — the first time this kernel
has put ink on the panel. It is not a page, and the timestamp says why: the frame
started 12 ms after `power_good` rose.

**What is built for the next visit.** `board65-home` holds the rails for the
factory's own gap after they come up, prints `power_good` after the hold, and
draws **Home** from the UI model (the `ui-frame` variant had claimed Home since
board49 and drawn the reader's page instead). The pipeline this report opened
with — "no picture until a photograph shows it" — is one photograph away.

**The next suspect, if the settle does not fix the streaks.** Our driver never
programs `dclk_ebook`. The factory re-parents it to `general_pll` and sets it to
**80 MHz** (`clk_set_parent` 0x19BF08, `clk_set_rate` 0x19BF14; the rate constant
`0x04C4B400` = 80 000 000 is written by `set_epd_info` 0x19D4DC —
`research/eink/wave3/EBC-BRINGUP.md` §1). Our bring-up opens the **gate** and
stops there.

The arithmetic fits: the refresh measured **531 ms per phase** against the
panel's declared 85 Hz (11.8 ms), which is **45×** — the ratio between 80 MHz and
an effective **~1.8 MHz**, which is what an un-programmed divider looks like. A
waveform assumes its phases arrive at the panel's own rate, so a 45× slow drive
is a candidate for the streaks as well as for the 28.7 s refresh.

**What is already known, so nobody re-derives it.** The CRU block's offsets are
VERIFIED in this tree: `CLKSEL0..17_CON` at `0x14..0x58` and `CLKGATE0-3_CON` at
`0x5C..0x68`, relative to `0xFED00000`
(`research/rk29-reference/RK2918-PERIPHERAL-MAP.md:275`, from `cru.h:269-298`).
What is **missing** is the field mapping — which `CLKSEL` and which bits select
`dclk_ebook`'s source, and where its divider lives; `research/boot/CLOCK.md:503`
records the same gap for `pclk_periph`. So the next step is a small, bounded
piece of research against the public RK2918 clock table, not a guess at an
address.
## 9. Board65 — the settle held, and the glass washed instead of drawing

**What was written.** `board65-home`, sha256 `0545f72b6c816d7c…` — the image
§8 built: the rails re-asserted after `program_vcom`, the factory's gap
(`EDGE_SETTLE_MS`, 540 ms) before the frame, and **Home** drawn from the UI
model. Preflight passed against a live read-back, the write ran, and the
read-back is a **PASS over all 656 pages**: every byte the image carries is on
the device, the loader's own digest matches the container, and all 8 of its
rules accept it.

**What the rails did — the thing this image was for.** They **held**:

```
199.315 panel: rail before[before frame] revid=0x65 enable=0x3F vcom1=0xAD power_good=0xFA
199.327 panel: rail after [before frame] revid=0x65 enable=0x3F vcom1=0xAD power_good=0xFA
199.876 panel: rail before[after settle] revid=0x65 enable=0x3F vcom1=0xAD power_good=0xFA
199.888 panel: rail after [after settle] revid=0x65 enable=0x3F vcom1=0xAD power_good=0xFA
199.888 panel: frame start
```

Four readings across 573 ms, all `enable=0x3F power_good=0xFA`; board63 had the
same word but only 12 ms before the frame started. So the rail fix is **done**:
`program_vcom` drops the mask, the second `ENABLE=0xAF` restores it, and it
stays restored.

**What the frame did.** It ran with the page in it: `ui: frame=home`,
`codes … nonzero=2777057 crc=0xE35E862A`, `reader moved=480000/480000`, and the
EBC's registers are the ones §8 saw — `top=0x000000D5 scan=0x00E16403
dsp=0xF0030000`.

**What the glass did — no page.** The photograph
(`research/device/panel/board65-home-20261207.png`, crop beside it) shows a
**washed light-grey panel with vertical streaks** and a ghost of the factory
screen at the top and bottom. There is no header, no list, no text. The
factory image is gone — the panel did move — but what replaced it is not Home.
The console's own line, `panel: residue: PHOTO home — the glass shows the home
stage`, is a **label, not a reading**: it claims the glass, and only the
photograph can say that (`E-407`).

**The one number the log could not give.** `frame start` is at 199.888 s and
the codes line at 358.440 s: **158.5 s**, and board63's frame was **154.6 s**.
That is also what `FRAME_DONE_POLL_LIMIT` = 400 000 000 polls costs at ~390 ns
a poll, so two very different stories fit the same log — an EBC that really
took 155 s, and a wait that ran out its bound. `frame=done` cannot tell them
apart, and the 2.5 % spread between the two runs fits either.

**Why the wash is consistent with a slow clock.** Every phase of the waveform
would last ~240× its designed time, so the ink is driven far past the point
where the table defines a tone, and the panel saturates to the polarity of the
last phase — white — with the old image stuck where the drive was weakest. The
arithmetic for this suspect is in §8: the factory sets `dclk_ebook` to 80 MHz
and this kernel never programs its source or divider at all.

**What the code itself says — and it is a defect, not a guess.** Reading
`research/eink/wave3/EBC-BRINGUP.md` §1 against `bringup.rs`: the factory's
`ebc_clocks_enable` opens **nine** clocks, and the EBC's pair is
`CLKGATE3_CON` bit **6** (`hclk_ebook`) and bit **7** (`dclk_ebook`). Our
`bring_up_ops` cleared **bit 6 only**. The bus clock is what makes the
registers answer — and they do, on every board so far. `dclk_ebook` is the
clock the drive codes leave the controller on. A controller that accepts every
write, reads every value back, and never finishes a frame is exactly what a
shut pixel-clock gate looks like, and `poll_frame_done` would then wait out
its whole bound — 155 s, which is the number this run kept producing.

**What is built for the next visit.** `board68-gates`, approved under the
standing authorisation. It clears **the factory's own eight gates** in
`CLKGATE3_CON` — bits 0, 1, 2, 6, 7, 8, 9, 21 — rather than the EBC's pair
alone, because a frame that is clocked but cannot reach the display matrix
stalls exactly like one whose pixel clock is shut. It adds two **read-only**
readings to the same image:
the frame wait's **poll count and duration** beside the EBC registers
(`wait=`), and all **18 CRU CLKSEL** words before the frame
(`panel: cru clksel …`). The first says whether the gate was the whole fault
(a count of its own) or not (the bound again); the second says what
`dclk_ebook`'s divider is set to, which is the next thing to program.
`board66-instrument` (the instruments alone) is superseded unwritten.

## 10. Board68 — the frame was never stuck, and it is 45× too slow

**What was written.** `board68-gates` (`fd7f06c8…`), read-back **PASS** over 656
pages. It opens the factory's own **eight** clock gates in `CLKGATE3_CON` (bits
0, 1, 2, 6, 7, 8, 9, 21) — board65 had cleared bit 6 alone — and prints the
frame wait's poll count and duration beside the EBC registers.

**The eight gates changed nothing.** The rails held again
(`enable=0x3F power_good=0xFA` across the settle), the frame ran, and the glass
came out **the same wash** (`research/device/panel/board68-gates-20261207.png`).
So the pixel-clock gate was not the fault, and the CRU read-back says why the
gates cannot be it: they are *gates*, and a gate that was shut would stop the
frame, not slow it.

**The two numbers this image was built for.**

```
 86.270 panel: frame start
246.152 panel: ebc … img=0x60C1066C buffer=0x60C1066C wait=21398554 ns=28664143260
```

`wait=21 398 554` — **not** the 400-million bound: the EBC's frame-done bit
arrived on its own, so `frame=done` was true all along. `ns=28 664 143 260` is
**28.7 s** for one frame, and with 54 phases that is **531 ms per phase**
against the panel's own **11.8 ms** — the **45×** §8 predicted.

**And 131 s before that.** `frame start` is at 86.270 s and the codes line at
246.152 s: 159.9 s in all, of which the wait is 28.7 s. The other **131 s** is
the code table being staged into the EBC's own memory — 6.48 MB in 64-byte
chunks, 101 250 of them at ~1.3 ms each. The same slow clock gates the staging
and the scan, which is why both are slow by the same order.

**What that means for the picture.** A waveform's phases are defined in time.
Driven 45× long, every phase over-charges the ink and the panel saturates to the
polarity of the last one — white — with the old image stuck where the drive was
weakest. That is exactly what the photograph shows, and it is why `Home` is in
the codes (`nonzero=2777057`, the same crc as board65) and not on the glass.

**What the next image needs.** Not another gate: the **rate**. The CRU dump is
now captured (`panel: cru clksel 0…17`), and the factory's own clock decoder is
in hand — `clksel_recalc_shift` (@`0x3482C`) computes **rate = parent >>
((reg >> shift) & mask)**, reading the descriptor's bytes at **+0x46** (CRU
register offset), **+0x47** (mask), **+0x48** (shift) and **+0x49** (step count),
and `clksel_set_rate_shift` (@`0x348C4`) writes them back with the IRQ masked.
What is still open is *which* descriptor is `dclk_ebook`'s and which source it
sits on; the string and gate-id sweeps give candidates but not the struct. That
is a bounded offline job against `research/device/rkflashtool/kernel-from-device.bin`,
and it is the last step between this project and a page on the glass.


## 11. The gate was never the fault — the pixel clock's parent was (2026-12-07, offline)

**The question §10 left open** was which descriptor in the factory kernel is
`dclk_ebook`'s, and which source it sits on. The factory's own clock object
answers it, and the answer is not the shift decoder §10 guessed at: it is a
plain divider plus a source index.

**The object.** `dclk_ebook` lives at file `0x4E3040` — name at `+0x08`, gate
id `0x67` at `+0x44` — and carries, as bytes:

| offset | value | meaning |
|---|---|---|
| `+0x46` | `0x54` | the CRU register — **`CLKSEL16_CON`** |
| `+0x47` | `0x1F` | the divider's mask |
| `+0x48` | `0x0D` | its shift — bits **17:13** |
| `+0x4A` | `0x03` | the source's mask |
| `+0x4B` | `0x0B` | its shift — bits **12:11** |
| `+0x4C` | file `0x4E41B0` | the parent table |

Its rate function (file `0x347FC`) computes `parent / (field + 1)`; its
set-rate (file `0x34854`) picks the first field whose rate fits under the
target. The parent table reads `codec_pll, ddr_pll, general_pll, arm_pll`, and
`clk_set_parent` (file `0x356E4`) writes the index, read-modify-write. The
general PLL's own word (`GPLL_CON`, `CRU + 0x0C`) is
`24 MHz × (FBDIV+1) / (POSTDIV+1) / 2^OD` (file `0x35198`), and `MODE_CON`
bits 3:2 must be `NORMAL` for the PLL to be the source at all.

**What board68 was running.** `CLKSEL16 = 0x0231C01C` — source **0**,
`codec_pll` (an audio PLL in the tens of MHz), divider **14** (÷15). That is
the few-MHz pixel clock the 28.7-second frame measured. The divisor was right
for the target; the **parent was wrong**.

**The arithmetic that names the rate.** The board's own timer measurement —
74 856 240 Hz — is 0.2 % under **1.2 GHz ÷ 16**, which is exactly
`FBDIV = 99, POSTDIV = 1, OD = 0`. So `general_pll` runs at 1.2 GHz on this
board, and ÷15 is **80 MHz** — the factory's own request. None of that chain
is assumed at run time: the divider is computed from `GPLL_CON`.

**What `board69-ebcclock` does.** `bringup::program_ebook_clock` re-parents
`dclk_ebook` to `general_pll`, computes its rate from the board's `GPLL_CON`,
and writes the first divider that keeps the result at or under 80 MHz — the
factory's own rule (read-modify-write: no other field of `CLKSEL16` moves). One
line is printed before the frame,
`panel: ebc clock mode=… gpll=… cpll=… parent=… div=… dclk=… sel=…->…`, so the
next capture carries the whole chain as numbers. The image is
**`board69-ebcclock`**, sha256 `5e52500f126b6944…`, approved under the
standing authorisation.

**What it is not yet.** A picture. The write needs the loader and the owner's
power cycle, and only the photograph may say the glass shows Home. Until then
the claim stays where §10 left it: the page is in the codes, not on the glass.


---

## §12 Board69 ran — and told us the PLL was in bypass

The write went through on 2026-12-07 (preflight PASS, read-back PASS over
656 pages, loader digest `8c87b7f0…`, all eight rules accept). The board
reset through `scripts/loader-reset.sh` and booted `board69-ebcclock`.

**What the board said** (the console, read as lines, `E-314`):

```text
clock: source=timer3 … rate=74874240 Hz
ui:    screen=HOME
panel: ebc clock mode=0x00000041 gpll=0x00000578 cpll=0x00010598 parent=24000000 div=1 dclk=24000000 sel=0x0231C01C->0x0230101C
panel: ebc … wait=2188318 ns=1911970165
ui:    frame=home
```

The selector moved, as designed (`0x…C01C` → `0x…101C`, source 2), and the
frame ran **15× faster** — 1.912 s instead of 28.7 s. But the rate is the
story: `parent=24000000`, not 576 MHz. `MODE_CON = 0x41`: the **general
field (bits 3:2) is 0 — SLOW**. The loader left the general PLL **bypassed**,
so `program_ebook_clock`'s honest fallback divided the 24 MHz oscillator.
Every one of the 54 waveform phases ran 3.3× longer than the waveform was
designed for — over-driven ink. The photographs (`/tmp/panel/g69{a,b,c}.png`)
show exactly that: the stock firmware's last frame under a rain of vertical
stripes — a ghost, not a page.

**The correction (board70).** The factory's own tree leaves this field at
`NORMAL`; the loader does not. `program_ebook_clock` now sets the field
itself before it divides — and only when it was bypassed. Nothing the loader
left running consumes the general PLL's output (the board timer measures
74.856 MHz, which a bypassed 24 MHz oscillator cannot produce), and the PLL's
word is the loader's own — no new rate is programmed, only the output is
reconnected. `power_up` waits 2 ms after the switch.

**What board70 ran** (same write procedure, image sha256 `638448e2…`,
read-back PASS, loader digest `67239b3d…`):

```text
panel: ebc clock mode=0x00000041->0x00000045 gpll=0x00000578 cpll=0x00010598 parent=576000000 div=8 dclk=72000000 sel=0x0231C01C->0x0230F01C
panel: cru clksel … 16=0x0230F01C …
panel: ebc top=0x000000D5 scan=0x00E16403 dsp=0xF0030000 irq=0x00006C28 img=0x60C10CE0/0x00000000 buffer=0x60C10CE0 wait=471503 ns=636986485
panel: reader moved=480000/480000
ui:    frame=home
```

The field moved (`0x41 → 0x45`), the read-back of `CLKSEL16` confirms the
word the board holds, and the frame ran in **0.64 s** — at dclk = 72 MHz.

The `ebc` line above is the capture's **reconstruction**: the adapter lost one
~40-byte chunk mid-line (`E-314`), so the raw join reads `top=0x00000006C28`
with the `scan`/`dsp`/`irq` fields missing. The registers are the same words
board56, board63 and board65 measured cleanly (`top=0x000000D5
scan=0x00E16403 dsp=0xF0030000 irq=0x00006C28`), and the line only closes
when that chunk is put back; a fresh capture confirms it line by line.
3× board69's rate and within 10 % of the factory's 80 MHz request (the
loader's own `GPLL_CON` word encodes 576 MHz, and ÷8 is the first divider
that fits under 80). The clock chain is now the factory's chain, end to end:
PLL out of bypass, divider from the board's own word, read back and printed.

**The photograph, and what it says.** The 18:48 photographs are dark (room
light off — the glass is a reflector, not an emitter). The photograph at
19:04, in room light, is readable, and it settles the question: the glass is
**identical to board69's** — the factory USB-screen ghost under the same rain
of stripes (`research/device/panel/board70-glass-20261207.png`). The board70
frame moved **no ink at all**. Every digital fact in the path holds (codes
nonzero, `frame=home`, the rails held, the EBC reports frame-done) — and the
glass did not move. §13 has the full capture, the confirmed summary line and
the three candidates that are left.

## 13. The photograph in light, and what it settles

**The photograph (`research/device/panel/board70-glass-20261207.png`).** At 19:04,
with the room light on, the glass is readable — and it is **identical to
board69's**: the factory's USB-connection screen, mirrored, under the same
rain of vertical stripes. The board70 frame moved **no ink at all**. A second
run of the very same image (`research/device/panel/board71-glass-20261207.png`)
repeats the picture exactly, so the result is reproducible, not a moment.

**The summary line, captured in full.** Every earlier capture ended inside the
photograph window, and the panel's own summary is printed **after** it
(`firmware/kernel/src/main.rs:1293`, `REPORT.md` §5.1) — so the LUT's own
fingerprint had never been read on a recent board. The 400-second capture
reached it (`reports/board50-2026-12-07/console-lines-board71.txt`):

```text
panel: ebc top=0x000000D5 scan=0x00E16403 dsp=0xF0030000 irq=0x00006C28 img=0x60C10CE0/0x00000000 buffer=0x60C10CE0 wait=471540 ns=637506323
panel: hw=mmio mode=3 chunks=54 bytes=3456 nz=3361 crc=0x0aac1d35 frame=done refresh=637 ms waveform=container per-phase=11 ms over 54 phases
panel: geometry=600x800 words=120000 irq=0x00000002 img=ok codes=6480000/54ph win=0x02580320
```

Three facts settle, and one is withdrawn:

1. **The `ebc` line is intact here** — `top=0x000000D5 scan=0x00E16403
   dsp=0xF0030000 irq=0x00006C28`, the same words board56, board63 and board65
   measured cleanly. The reconstruction in §12 is confirmed by a capture that
   lost nothing (`E-314`).
2. **The staged table is the factory's own**: `nz=3361 crc=0x0aac1d35` over
   3456 bytes is the vendor CRC of the board's own GC16 table, identical to
   board50's. The degenerate-table branch (`E-273`) is **closed**: the DSP was
   handed a real table.
3. **The timing is the panel's own**: `per-phase=11 ms over 54 phases` = 637 ms,
   the declared 85 Hz of `ED060SCE` (`waveform.rs`, `PANEL_DECLARED_REFRESH_HZ`).
   The clock is no longer the fault.
4. ⚠ **`moved=480000/480000` proves nothing and is withdrawn as evidence.**
   It is a **mask prediction** for mode 3 + full refresh
   (`display.rs:885-887` → `waveform.rs:971-990`): the balancing set is the
   diagonal and a full refresh carries the opposite edge, so the count is
   **always** the whole picture, whatever the codes say. The byte-level counter
   that would measure it (`waveform.rs:1004`, `moved_pixels_from_codes`) is
   never called on the device — only in host tests. The one number that says
   something about the codes is `nonzero=2777057` (42.9 % of the bytes), and
   it says only that the buffer is not empty.

**What the address check settles.** The LUT (54 × 64 B) goes into the EBC's own
memory through the 4 KiB aperture `0x10115000` (`dspram.rs:121-138`,
`panel_hw.rs:321-348`); the pixels stay in System RAM at `0x60C10CE0` and the
chip reads them by DMA, the address given in `IMAGE_ADDR` being **exactly** the
buffer's address. So there is no address mismatch to explain a dead glass —
and `top=0xD5` is not an address at all but a count-word (54 phases, the same
number `irq=0x6C28` carries).

**Where the fault is now narrowed to.** The frame is complete, correctly timed,
correctly addressed, and the table is the factory's — so what is left is the
analogue path between the controller and the cells. Three candidates, from the
factory's own sequence:

1. **Register `0x04` (scan timing) is written at the wrong moment.** The factory
   writes it **at power-on, before the panel rail** (`ebc_power_set`, file
   `0x19D240`; `research/eink/wave3/EBC-BRINGUP.md` §3). We rewrite it **inside
   every frame** (`firmware/drivers/src/lib.rs:322-324`), i.e. after the rail is up.
   If the controller latches it once at power-on, our late write is ignored and
   the scan engine runs on reset timing — a frame that completes without ever
   driving rows.
2. **The panel-side output enables are never programmed.** `board.rs:156-241`
   names GDOE (gate-drive output enable, gpio0b7), SDOE (source-drive output
   enable, gpio0d0), GDCLK/GDSP/GDR1, BORDER0/1, VCOM, SDSHR, SDCE0-5 — and
   nothing in the tree writes them. Our bring-up writes only `GRF+0xC0`, the
   clock gates and three GPIOs (`bringup.rs:466-470`). **Contested:** `E-253`
   says the factory's own mux table records mode 0 for all 178 pins and
   programs none — so this is a **measurement** to take (read the pin function
   through `iomux::read_function`), not a fix to apply blind.
3. **Register `0x28` holds zero.** The factory writes a runtime descriptor
   pointer (`ebc_image_addr_set`, file `0x199E8C`,
   `research/eink/wave3/EBC-REGISTER-VALUES.md` §1 row 16); the descriptor's
   `+0x24` word is what the factory's transform substitutes into the source
   words. We write 0 there.

**The ENABLE mask is not the fault.** The log's `enable=0x3F` against the
factory's `0xAF` looks wrong at first, but board65's own record already says
`enable=0x3F` — and **board65 is the one board whose ink moved**. The mask
does not block the stroke.

**The next image.** Board72 writes register `0x04` at power-on, before the rail,
and reads back the pin functions of GDOE/SDOE so the measurement is on the
console either way.

## 14. Board72 — pre-rail scan timing (2026-12-09)

Board72 was written once to `boot` with the owner’s bench exception for the
documentation-only gate failure and register-derived VCOM. The 1730 mV value
is decoded from code `0xAD`, not a meter reading. The verified image SHA-256
is `dc63447730243ad347c7eb7287b2fc2d74918ac4e20a5fc16e1f8b1d851b2cb9`.

The full pre-write backup (16 MiB) and live preflight passed. The full
post-write read-back verified all 660 image pages and all eight applicable
loader rules (the image has no ramdisk). The loader digest was
`6341edd4…`; the 14,073,856 bytes beyond the image were byte-identical to the
backup. The hashes and approval are in `research/device/prepared-images.json`
(`board72-pre-rail-scan`). The build stamp names the base commit, not a clean
checkout of it: the image included the uncommitted Board72 code.

**UART, reconstructed from the capture:** `pre-rail scan=0x00E16403` at
76.161 s, before the first post-power-on rail snapshot at 76.878 s.
Power-good was `0xFA` before the frame and after the settle. The raw
GDOE and SDOE mux fields were both `0`; that does not identify which
peripheral drives the pads. The end-of-frame scan read-back was still
`0x00E16403`. The controller reported `frame=done`, 637 ms, factory
container `crc=0x0aac1d35` and 54 phases, matching Board71’s controller
result. The capture covered the Home photo cue, the hold and
`TB176FL_BOOT_OK` at 328.018 s. Neither `PHOTO home` nor `moved=` establishes
that the ink changed.

**The photograph (owner, 2026-12-09 04:40 Moscow).** Supplied inline in the
session and **not** stored in the tree — no file created, no image bytes copied
— so this section carries the description, not an artefact. It shows the
**original Android USB-connection screen**, with the dark stripe at the left edge
and the scattered vertical streaks, in the same places as
`board71-glass-20261207.png`. The owner's comparison verdict: **nothing new
versus board71**.

**What that settles.** Pre-rail `0x04` alone produced **no visible change**: the
one hypothesis board72 tested — "the controller latches scan timing at power-on
and ignores our late write" — got no answer from the glass. It is recorded as
*no visible improvement*, **not** as *proof that zero ink moved*: a photograph
resolves contrast, not bytes, and a change below its resolution would look
exactly like this. What the run does add is mechanical: the pre-rail write and
the end-of-frame read-back are the same word `0x00E16403`, so the value is not
lost on the bus. Board72 passed the verified early value to the driver and
skipped the late write; host/QEMU still use the original per-frame write.

**`0x28` depends on the factory call path.** One path writes a runtime
value (`ebc_image_addr_set`, file `0x199E8C`), while `ebc_frame_start` clears
the register on another path (file `0x19A83C`). This does not establish a
nonzero value for mode 3. Before any register change, compare the factory
mode-3 write order and DMA buffer indexing (stride, phase, row, column) with
`firmware/drivers/src/hal.rs`.

**Next discrimination, both measurements.** (i) Read `0x28` and, if it points
into RAM, the descriptor it names, then compare with the factory dump's
post-bring-up state: is that pointer ours to supply, or filled by the factory's
own boot path? (ii) Finish the output-enable measurement with
`iomux::read_function` against the pads the **factory's** table names, not the
tree's names — `gdoe=Some(0) sdoe=Some(0)` is already on the console, and
`E-253` says the factory programs none of the 178 pins, so a zero field proves
nothing until the comparison exists. No source change until one of the two
names the fault; no stack change — same crates, same image format, same panel
model.

**One text defect, noted and not fixed.** The board72 capture prints
`ui: frame=home` (208.039 s) although §3 records the label corrected to
`frame=page`. The working tree does print `frame=home`
(`firmware/kernel/src/display.rs:1200`) inside the `ui-frame` block, and that
block now draws Home from the UI model (`display.rs:1176-1181`), so the label
matches the screen; the stale line is the comment above it
(`display.rs:1194-1198`), which still calls the frame the reader's page.

## 15. Factory mode 3 preserves two addresses (2026-12-09)

In the stock kernel (SHA-256 8d4c01a89bd54ce12adfb9ab8b758a2003c077733c73f1178e64c54e52b74b5c), descriptor field +0x04 is a payload **physical address**, not a descriptor pointer (file offsets 0x19FC44/0x19FC50 for virtual/physical fields). The dispatcher reads the previous and current descriptors at 0x19A1A8–0x19A1BC, then calls op +0x14 (0x19A1C4); its callee writes those addresses into 0x24 and 0x28 (0x199E7C/0x199E8C).

Mode 3 uses jump-table entry 0x19A7DC + 3*4 → 0x19AA6C: LUT copy and frame trigger, **no late rewrite** of the address pair. Mode 9 jumps to 0x19A8C8 and overwrites the pair with a transform-buffer address and zero (0x19A8F8/0x19A90C), then calls full_win_mode_data_change at 0x19A92C. That transform selects the phase once at entry (0x199EF8–0x199F08); the index reset at 0x199FFC is a row boundary, not a phase boundary. A separate call selects the next phase. The mode-9 result does not apply to mode 3.

Offline ARM replay in Unicorn executed only the dispatcher and start routines against fake MMIO with a stub LUT callback. For mode 3 the start wrote 0x00=0xD4/0xD5 and preserved the two synthetic inputs. Mode 9 cleared 0x28 and reached the transform, where the replay stopped. This verifies the writes in the software model, not the physical DMA fetch or ink movement.

Board72 instead gives mode 3 the address of a phase-major code array and zero. The factory gives it two 4-bpp pool slots (268,800 bytes each, 600×896 at 4 bpp). At probe the factory fills the pool with 0xFF (0x19C188–0x19C190), queues a mode-5 frame, may queue a mode-1 logo, and conditionally fills another slot with 0xFF (0x19C7AC–0x19C7C8). The first descriptor can seed both slots (0x19C60C/0x19C614), and the previous slot is advanced after processing (0x19C764/0x19C768). This is not a license to assume the glass is white at the first mode-3 frame. The boot-animation copy computes each destination as base + (x + y * stride_pixels) / 2 (0x1A0780/0x1A07A8/0x1A07C0), giving 448 bytes per row when stride_pixels is 896. This is a producer reference, not proof of the compositor-to-panel rotation or pad bytes. Next compare a known asymmetric factory input and resolve initial history. Do not copy any numeric address from the replay to the board. No new image was written for this investigation.

## 16. The buffer is 896 rows; ours is 800 (2026-12-09)

The window register `0x2C` carries `0x02580380`: low half **896**, high half
**600** (`WinDsp::tb176fl`, `win2_low`/`win2_high`). Both this tree and the
factory write that value. The panel's own scan block (`0x30`) carries
`800 | 600 << 16` — the panel has 800 lines, the EBC's window 896.

The factory sizes its buffers from the **window**, not the panel:
`(600 × 896 + 3) >> 2 = 134 400` bytes of codes per phase, and
`600 × 896 / 2 = 268 800` bytes of 4-bpp pixels per queue slot
(`research/eink/wave3/EBC-REGISTER-VALUES.md` §1, §2). This tree sizes both
from the **panel**: `600 × 800 / 4 = 120 000` codes per phase and
`600 × 800 / 2 = 240 000` pixels.

So every phase slice this firmware stages is **14 400 bytes short** of the
window it programmed, and every pixel buffer is **28 800 bytes short**. With
the phase-major layout the code slices are packed back to back, so the window
the EBC scans for phase *n* extends 96 rows into phase *n+1*. Row width is the
same in both (300 bytes: 600 pixels, two per byte), so this is a row-count
mismatch, not a stride or rotation one.

`INFERRED`, and stated as such: that `0x2C`'s low half is the number of rows
the EBC scans. It is the reading that makes the factory's three sizes agree
with one word. It is **not** yet confirmed on the glass, and the last 96 rows
are outside the panel, so their codes need a defined value rather than
whatever follows in the heap.

**Next candidate, minimal and one-variable:** build the buffers at
`600 × 896`, pack the page into the first 800 rows, give the last 96 a defined
value chosen before the build, and leave every register, the clock, the LUT, the
pre-rail `0x04`, the GPIOs and `0x28` exactly as Board72 had them. Host tests
pin the new sizes and the row count; the board run is judged by a room-light
photograph, not by `frame=done`. Not built and not written in this pass.

## 17. Board73: 896 rows, and the same glass (2026-12-09)

**The write.** `board73-window-896`, sha256 `0692fffd…`, written once
under the owner's instruction of that day. A live pre-flight against a fresh
16 MiB backup passed; the post-write read-back verified all 660 pages, the
loader's digest `b452e5b4…` and its eight applicable rules, and all
14 073 856 bytes beyond the image were byte-identical to the backup.

**What changed.** Nothing but the buffer geometry: the source window, lane
array and phase-major code array are sized from the window's 896 rows
instead of the panel's 800. Registers, clock, LUT, pre-rail `0x04`, the
GPIOs and `0x28` are Board72's.

**The board.** `TB176FL_BOOT_OK`; `geometry=600x800 words=134400
codes=7257600/54ph`; `frame=done`, 637 ms, factory table
`crc=0x0aac1d35`; the photograph cue at 219.8 s and the whole summary at
339.7 s. The new geometry reached the controller.

**The glass did not change.** The webcam frame taken after the run
(`target/board73-photo/board73-glass.jpg`, not committed) is the same
factory USB-connection screen under the same streaks. Recorded as **no
visible change**, not as proof that no ink moved.

**What that says.** The row count was not the fault — or not the whole of it.
The factory trace in §15 says why: mode 3 never calls the host transform and
never stages a phase-major code array. It points `0x24`/`0x28` at two
**4-bpp framebuffer payloads** and feeds the LUT to the aperture. Board72 and
Board73 both filled a code array the mode-3 path does not read, and both
pointed `0x24` at it. Two independent negative images now agree with the
disassembly: this firmware has been driving the wrong buffer for the mode it
selects.

**The next candidate is therefore the two-address mode-3 path**, not another
size: two owned, aligned, non-overlapping 4-bpp payloads, the previous and
the current, written once in the factory's order with no late zero, the LUT
in the aperture, and everything else unchanged. That is a real change to the
driver's contract and is not started here.

## 18. Board74: the pair, and the glass moved at one edge (2026-12-09)

*Title corrected 2026-12-09: the section's own measurement is a **change**, not
"the same glass"; the original heading contradicted its evidence. The section
below is otherwise left as written.*

**The write.** `board74-mode3-pair`, sha256 `a8e926bb…`. Live pre-flight
against a fresh 16 MiB backup; post-write read-back verified all 660 pages,
the loader digest `00aae4fc…` and its eight applicable rules; the
14 073 856 bytes beyond the image unchanged.

**What changed.** Only the mode-3 addressing. The driver now writes
`0x24`/`0x28` **once** from two owned 268 800-byte 4-bpp payloads and does
not write the single address, the zero, or the frame-start address on that
path. Registers, clock, LUT, pre-rail `0x04` and the GPIOs are Board73's; the
previous payload starts white, as the factory's pool does.

**The board.** The frame completed: `frame done` at 341.6 s,
`refresh=636 ms`, `crc=0x0aac1d35`, 54 phases, `TB176FL_BOOT_OK` at
341.8 s. The pair is written once — the host test pins it, and the console's
29-write sequence matches the factory's mode-3 branch.

**The glass DID change — the first positive in this series.** Two pairs of
photographs agree, one from the owner's camera and one from the webcam
(`target/board74-photo/board74-glass.jpg`), and the two sets are 180° apart
in orientation, so the side is stated per set rather than guessed.

* The **page lost contrast**: the same "USB-подключение" text is now faint,
  and the old frame reads as partly erased rather than untouched.
* A **dark vertical band** appeared along one edge of the panel — the right
  edge in the owner's photographs, the left in the webcam's — and it was not
  there before.
* The webcam pair, measured over the panel area: the edge quarter darkened by
  −21, −42, −54 and −64 grey levels in the four quarter-height cells, a
  gradient that grows towards one end, while the middle columns moved by
  3–19.

That is ink, not a reflection. **After three images that completed frames and
moved nothing, the mode-3 address pair moved the glass** — the first
measurable disagreement with "the controller completes a frame the glass
ignores".

**What it costs to read.** A band at one edge plus a washed page is a
*geometry* signature, not a random one: it is what a payload whose rows are
shorter than the window's, or a source driver enabled along one edge,
produces. The one block never read on this board is the EBC's pin state for
the panel: the dumps cover ports 5 and 6, while GDOE, SDOE, GDCLK/GDSP/GDR1,
BORDER0/1, VCOM, SDSHR and SDCE0-2 sit on **port 0**. The mux field reading
`0` says the pads are GPIOs; it says nothing about their direction or level.
Both explanations are now cheap to tell apart, and neither needs a guess:
compare the packed payload's row length with the window's 300 bytes, and read
port 0.

**What is left.** Every digital element is now either measured or matched to
the factory: clock and duration, LUT fingerprint, image address pair,
buffer size and kind, rail readings, scan timing. What has **never** been
read on this board is the EBC pin block's own GPIO state: the dump covers
ports 5 and 6, and the panel's output enables sit on **port 0** (GDOE
`gpio0b7`, SDOE `gpio0d0`, GDCLK/GDSP/GDR1, BORDER0/1, VCOM, SDSHR,
SDCE0-2). The mux field reading `0` says the pins are GPIOs; it says nothing
about their direction or level.

**Next: a read-only image that prints port 0's DR/DDR/EXT beside the frame.**
No behavioural change, no register value altered — the measurement that says
whether the output enables are driven at all. Named, not built, in this pass.

**And the band is the new measurement to explain.** A left-edge band that
grows downwards is a *geometry* signature: it is what a payload whose rows
are shorter than the window's, or a source driver enabled on one edge,
produces. Both are now cheap to tell apart — the first by comparing the
packed payload's row length with the 300-byte row the window implies, the
second by the port-0 reading above.

## 19. Board75: the payload's packing, and port 0 at last (2026-12-09)

**The write.** `board75-payload-column-major`, sha256 `b0fd9be1…`; live
pre-flight against a fresh backup, post-write read-back over 660 pages, the
loader digest `24ffef5a…` and its rules, tail unchanged.

**What changed.** Only the packing. The payload is the factory's own frame:
**600 rows of 448 bytes**, one row per **page column**, 800 pixels along the
row and 48 pad bytes at its end — the geometry read out of the factory's own
arithmetic in §16. Board74 copied the page in row-major, which is why only a
strip of it landed. Host tests pin the column-major order, the pad, and the
refusal of a wrong-sized destination.

**The glass moved again, and differently.** Against Board74 the frame
changed across the whole page (mean difference 33): the bright left region
rose from 163 to 215 while the right edge fell from 176 to 124, and the page
text is fainter still. So the packing **does** reach the glass — the
evidence now says the picture is being driven, just not correctly.

**And port 0 was read for the first time:**

```text
panel: gpio0 dr=0x00000000 ddr=0x00000000 ext=0xFD00F03E
panel: iomux raw fields gdoe=Some(0) sdoe=Some(0)
```

`DDR = 0` means **every port-0 pin is an input**, and the mux field reads 0
— GPIO, not the EBC's function. GDOE (`gpio0b7`), SDOE (`gpio0d0`), GDCLK,
GDSP, GDR1, BORDER0/1, VCOM, SDSHR and SDCE0-2 are therefore **not connected
to the EBC's outputs at all** in this firmware, and nothing drives them.

That is the first measurement that explains a *complete* mechanism rather
than a symptom: the EBC can complete a frame, with the factory's table and
timing, while its gate and source signals never leave the SoC along those
pads. It also corrects the reading of `E-253`: the factory's *table* records
mode 0 for all 178 pins, but the factory's own boot log prints
`rk29_ebc io mux set ok!` (`E-352`) — it does mux the EBC's pins at run time,
and this tree never has.

**Next: set the EBC pin mux and its output directions from the factory's own
`ebc_io_init`, pin by pin, with the values taken from the factory's
instructions.** That is a register change on a measured defect, not a guess —
and it is the first candidate in this series whose absence is measured rather
than inferred. Not started in this pass.

*Corrected 2026-12-09 — §20: the mux half of that was executed
(`board76-ebc-pin-mux`, 28 fields set to function 1; the board read back
`gdoe=Some(1) sdoe=Some(1)`), and it was not enough — `DDR` stayed 0 and the
glass showed no visible change. The direction half and `0x28` remain. The
paragraph above is otherwise left as written.*

## 20. Board76: the mux applied, and the glass did not answer (2026-12-09)

**The write.** `board76-ebc-pin-mux`, archive `target/board76`,
`our-boot.bin` 2 703 360 B, sha256
`2a2337dfa5675c130010e8840c57e849089d74204cb44e7ef09ff2143ea2333a` — the exact
bytes written. The approval is the standing authorisation bound to that sha
(`research/device/prepared-images.json`, `board76-ebc-pin-mux`), the pre-flight
ran against a fresh 16 MiB backup of the boot partition, and the write itself
is `target/board76-session/write.log` (`rkflashtool`, partition `boot`, offset
`0x00008000`). The board was handed back with the reset verb alone
(`scripts/loader-reset.sh`, `target/board76-session/reset.log`): it writes no
flash byte and loads no image.

**Post-write read-back — PASS on every check**
(`target/board76-session/readback-verify.log`):

- every byte the image carries is on the device — 660 pages checked: 603 with
  content, 3 empty-and-erased, 54 empty-and-zero, 0 partially written;
- the loader's own digest over the board's bytes,
  `8f35963d…`, is the one the container stores (the full value is in the log);
- all 8 of the loader's own rules accept the container as the board holds it;
- the 14 073 856 bytes beyond the image lie outside this check — the 16 777 216 B read back were not compared past the image by this log.

**What changed — one variable.** Only the 28 EBC pad mux fields: set to
function 1, the factory's own EBC signal per its 178-pin table, in
`prepare_ebc`, with the applied count printed. Register `0xC0`, clocks, rails,
payload, addresses and packing are Board75's, unchanged.

**What the board printed.** The 400-second capture
(`target/board76-session/uart.log`) is read only through
`scripts/capture_lines.py` and `scripts/session-report.py` — never by searching
the raw log:

```text
[  77.239] panel: ebc pin mux=28 applied
[  79.054] panel: gpio0 dr=0x00000000 ddr=0x00000000 ext=0xFD00F03E
[  79.059] panel: iomux raw fields gdoe=Some(1) sdoe=Some(1)
[ 334.254] panel: hw=mmio mode=3 chunks=54 bytes=3456 nz=3361 crc=0x0aac1d35 frame=done refresh=636 ms waveform=container per-phase=11 ms over 54 phases
```

The mux moved: Board75 read `gdoe=Some(0) sdoe=Some(0)`, this board reads
`Some(1)` — the pads now carry the EBC's function, which is what `E-352` says
the factory does at run time. The port-0 GPIO `DDR` read-back stayed zero;
that is not a measurement of EBC output direction. The frame is unchanged — 54 phases at 11 ms,
`refresh=636 ms`, the factory container `crc=0x0aac1d35`, `nz=3361`.

**The boot completed.** `TB176FL-HANDOVER` at 15.791 s, `ui: screen=HOME` at
31.995 s, and `TB176FL_BOOT_OK` at 334.337 s — after the frame, not inside a
hang. The clock is the measured one, 74 882 160 Hz (±17 692 ppm).

**The glass.** The control photograph is
`target/board76-photo/board76-glass.jpg` (1920×1080). It was taken **later,
with the board already back in the loader** — not inside the print window,
whose cue fired at 214.312 s and whose 120 s wait expired before `frame done`
at 334.149 s. It is therefore a **control image of what the glass is holding**,
not a same-boot before/after pair, and **no optical delta is measured from it**.

What it shows: the factory Android screen — the "USB-подключение" caption, the
plug icon and the vendor USB text — still on the glass, the whole page reading
**upside down** (an orientation earlier photo sets also showed, so it is not a
new fact); dark **vertical streaks and bands**, glare along one edge, and **no
readable Home page**. So the mux change produced **no visible change** in this
control image. That is *no visible improvement*; it is **not** proof that zero
ink moved, and it does **not** establish that the glass is immutable.

**What is left.** Board76 renders the Home layout into its current payload;
the photo cue is not evidence that the hardware reproduced it. Separate GPIO
DDR read-back does not establish direction while a pin is assigned to EBC.
Mux function alone was insufficient for readable Home; the next candidate
tests the factory’s separate full-screen reset instead of treating white DMA
history as a measurement of the glass.

## 21. Board77: the OEM reset ran, the factory page left the glass, and Home did not paint (2026-12-09)

**The write.** `board77-oem-reset-before-home-r2`, archive
`target/board77-final`, `our-boot.bin` 2 703 360 B, sha256
`40ca74f923cbbcf2e714c98a70701a8fda30e8ec60d390580e4f5b63354d797a` — the exact
bytes written. The approval is the standing authorisation bound to that sha
(`research/device/prepared-images.json`); the first build of this image,
`board77-oem-reset-before-home` (`db58e93e…`), is **superseded and was never
written**. The pre-flight ran against a **live 16 MiB read-back** of the boot
partition, and that read-back is byte-identical to the hashed backup — both
`e5acc88fac735ac7114a3e5f3a374c1601d0c3726d3d53026a2977eb15914a7e`
(`target/board77-session/preflight-final.log`); the image sha, the loader's
rules, the kernel layout (`stack=0x616a7788`, reset vector is a branch), the
prepared-image approval, the stamp and the rollback backup all PASS there. The
write itself is `target/board77-session/write.log` (`rkflashtool`, partition
`boot`, sectors `0x8000..0x949f`). Its trailing
`premature end-of-file reached` is the same benign message Board76's write
carries; what settles the write is the read-back, not that line.

**Post-write read-back — PASS on every check**
(`target/board77-session/readback-verify.log`):

- every byte the image carries is on the device — **660 pages** checked:
  **605** with content, **3** empty-and-erased, **52** empty-and-zero,
  **0** partially written;
- the loader's own digest over the board's bytes, `88265244…`, is the one the
  container stores (the full value is in the log);
- **all 8** of the loader's own rules accept the container as the board holds
  it, and the **9th** — the conditional ramdisk placement rule — **is not
  applicable: there is no ramdisk**;
- the **14 073 856 bytes beyond the image are unchanged** (full 16 MiB
  read-back sha256 `2c3c17065897e20e9590d502d20647cb1503a1b962f86dd1a32087cd135cc3a3`).

**What changed — one variable.** The factory's own **complete panel reset
before the first Home frame** — mode 5, the stage the registry entry describes
as the factory's white pair. Nothing else in this section is claimed as changed.

**The console, read as lines only** (`scripts/capture_lines.py` +
`scripts/session-report.py` over `target/board77-session/uart.log`):

```text
[  15.100] TB176FL-HANDOVER r0=0x00000000 r1=0x00000b71 r2=0x60000800
[  30.584] ui: screen=HOME
[  74.768] panel: drive start
[  74.774] panel: ebc pin mux=28 applied
[  76.598] panel: iomux raw fields gdoe=Some(1) sdoe=Some(1)
[  78.751] panel: reset start mode=5 phases=157 prev=0x6137C0E4 cur=0x613BDAE4
[  78.791] panel: reset page=0 chunks=64 mode=5
[  79.582] panel: reset page=1 chunks=64 mode=5
[  80.371] panel: reset page=2 chunks=29 mode=5
[  80.714] panel: reset done mode=5 phases=157 pages=3 driven=true
[  80.717] panel: residue: PHOTO reset — the glass shows the reset stage; photograph it now
[  90.706] panel: residue: waiting 5000 ms for the photograph
```

The reset ran **whole and reported itself complete**: **157 phases** as
**64 + 64 + 29** chunks over **3 pages**, `driven=true`, done at **80.714 s**,
with the driver's own state word moving (`prev=0x6137C0E4` →
`cur=0x613BDAE4`). The handover at 15.100 s and `ui: screen=HOME` at 30.584 s
say the boot reached its layout stage; the clock reads 74 873 520 Hz.

**The glass changed at the reset, and it is not Home.**
`target/board77-session/baseline.jpg`
(before the write, 18:47) holds the factory Android page — the
"USB-подключение" caption, the plug icon, the vendor text — under dark
vertical bands and streaks along one side. `target/board77-session/reset.jpg`
was taken **at the cue**, 19:11:59.527→19:12:00.185, i.e. at the 80.717 s
invitation, in **this** boot (unlike §20's late control): the glass reads as a
**near-uniform white/light field**, glare over the lower corner, a faint
vertical tone near one edge, **no readable content at all**. So the factory
page is **visibly gone** and the panel answered the reset — a visible change
at the cue, in the same boot as the line that announces it.

It is **not** a Home page, and it must not be read as one: white is the reset
stage's own colour by design, so this photograph says the reset reached the
glass, **not** that the Home frame that follows was drawn. No pixel-level
delta is computed (contrast only), and none of this establishes that the glass
is immutable.

**The Home frame, and what the glass did with it.** The capture runs on to the
end of the boot (89 console lines). After the reset wait, the Home stage:

```text
[ 231.443] panel: codes addr=0x60C13F64 bytes=7257600 nonzero=3079457 crc=0x5889CA18
[ 231.449] panel: ebc top=0x000000D5 scan=0x00E16403 dsp=0xF0030000 irq=0x00006C28 img=0x6137C0E4/0x613BDAE4 buffer=0x60C13F64 wait=733914 ns=636988804
[ 231.463] ui: frame=home
[ 231.466] panel: residue: PHOTO home — the glass shows the home stage; photograph it now
[ 246.447] panel: frame done
[ 246.551] panel: hw=mmio mode=3 chunks=54 bytes=3456 nz=3361 crc=0x0aac1d35 frame=done refresh=636 ms waveform=container per-phase=11 ms over 54 phases
[ 246.563] panel: geometry=600x800 words=134400 irq=0x00000002 img=ok codes=7257600/54ph win=0x02580320
[ 246.635] TB176FL_BOOT_OK
```

The frame is the factory's own table and the factory's timing — 54 phases at
11 ms, `refresh=636 ms`, `crc=0x0aac1d35`, `nz=3361` — the code buffer is not
empty (`nonzero=3079457` of 7 257 600 bytes), and the boot **completed**
(`TB176FL_BOOT_OK` at 246.635 s, 12 milestones, heap 14 820 172 B used).

**Two register facts differ from the earlier boards** and are recorded, not
explained: the image pair printed here is `0x6137C0E4/0x613BDAE4` — exactly the
reset's own `prev`/`cur` words from 78.751 s — and it is **not** the code
buffer `buffer=0x60C13F64`; on board56 and board71 `img` *was* the buffer. With
it, the code and geometry words changed too (`bytes=7257600`,
`words=134400`, `crc=0x5889CA18`, against the earlier 6 480 000 / 120 000 /
`0x22DD0C83`). What the EBC read its codes from on this run is therefore not
established by this line, and the photograph below is the only reading of the
glass.

**The Home photograph — the marks came back, the page did not.**
`target/board77-session/home.jpg` was taken **at its own cue**, 19:14:30.366→
19:14:30.991, the 231.466 s invitation, in the same boot
(`photo-watch.log`). Against the reset frame's near-uniform white it shows
**dark horizontal dashed bands and tick rows across the upper part**, a **dark
vertical line near the right edge**, and a light lower field: the glass moved
again between the two cue-timed frames, so this boot's later stage is visible
on it. But there is **no legible USB label, no header, no list and no readable
Home page** — the marks are streaks and dashes, not a page.

Therefore: the factory page is gone, the reset left the glass blank, and the
Home stage **did not draw readable Home** — a visible change, not a readable
result. Contrast only: no pixel-level delta is computed, and the cause of the
bands is not identified by the photograph. The console's own
`the glass keeps the nothing stage` is a **label**, not a reading. None of this
establishes that the glass is immutable — it establishes that this image's
Home frame did not paint Home.
