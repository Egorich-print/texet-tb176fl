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
   the variant map in `scripts/build-board-image.sh`. What a porter must still
   edit by hand is the board's own numbers — `regs::EBC_BASE`, the VCOM pins
   on GPIO port 6, `TIMER3_BASE`, the RAM window — and they are scattered as
   constants rather than gathered into one port description. That is the next
   structural improvement worth making, and it is cheap: one `board.rs` per
   board, and the kernel takes it as a parameter.
