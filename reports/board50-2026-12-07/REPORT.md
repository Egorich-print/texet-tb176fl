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
