# Board83: where the work stands, and how to continue without the book

**Date:** 2026-12-10, ~14:45 MSK. These notes describe the Board83 checkpoint. See the [latest Home report](../reports/home-2026-12-12/REPORT.md)
before continuing. Raw captures and proprietary waveform files stay local.

## What is proven

- The vendor's own mode-1 image layout, read out of `gralloc.rk29board.so`
  (`0x4DD4` -> NEON `0x1D30`, stride at `0x1EDC`): 600 rows of 448 B, 800 px of
  content and 48 B of pad per row, straight, page column `x` at row `599 - x`,
  low nibble for an even `y`. `pack_mode1_payload` implements exactly this and
  a unit test pins it.
- The vendor's pair: `ebc_register_update` writes `0x24` = history and `0x28` =
  pending before its per-mode switch (`0x19A1A8`-`0x19A1C4`).
- The payload the *CPU wrote* is byte-exact: the host renders the same frame,
  packs it, and its CRC equals the number the board prints (`0x259A2CFF` for
  Home, `0x85240654` for the diagnostic pattern). That is a statement about the
  buffer in memory, **not** about what the DSP read.
- The delivery chain works: build, register, approval bound to the exact
  sha256, backup, live compare, preflight, one hand-typed `w boot`, full
  read-back with the loader's own digest and all eight rules, boot to
  `TB176FL_BOOT_OK`, RockUSB round trip, front light, UART.

## What is refuted

- **Every tiling of the 600 x 448 slot is spent.** Board79 (448 B, `row = x`),
  Board80 (300 B, transposed) and Board83 (448 B, `row = 599 - x`) all leave
  the glass without a page; the payload of each is proven.
- **VCOM at the traced 1730 mV does not draw the pattern.** The diagnostic
  frame (four quadrants 0/8/15/3) is invisible at that voltage in good light: a
  uniform blank field. **Corrected 2026-12-11:** only step 0 was driven — steps
  1–6 were refused by the one-shot drive HAL — so the sweep itself is *not*
  ruled out, and "VCOM cannot help" is not established.
- ~~The earlier photographs were misread; no revision has shown a pixel move.~~
  **Overturned 2026-12-11, 03:15.** With a lamp on, one boot of the *same*
  image (no write) gives a clean optical pair: the mode-5 reset leaves a
  uniform **light** field (mean 169.5) and the mode-1 frame that follows turns
  it **dark** (mean 103.3, retained 115.2). The ink moves under our control;
  what is missing is the right *data* on the glass, not the drive.

## What is open (the questions the emulator must answer)

1. What the DSP consumes: which of `0x24`/`0x28` it displays, and how
   `REG 0x2C = 896 | (600 << 16)` divides lines from pixels per line.
2. Whether the 96-pixel tail of each 896-pixel line is clocked out or skipped.
3. Whether the TPS65185 `ENABLE` word gates a rail the glass needs: our frames
   run at `0x3F`, where `power_on` wrote `0xAF`; the factory keeps `0xAF` and
   its power-off clears `0x40` (`0x6F`) then `0x20` (`0x4F`). Our
   `finish_vcom_program` toggles GPIO 217 - a power edge that clears the part's
   registers (`E-291`) - and nothing rewrites the mask before the frame.

## Where the evidence is

| what | where |
|---|---|
| flash state, 16 MiB, current | `target/board83-session/run4/boot-full.bin` (sha256 `11a09dec…9011`) |
| loader area, 16 MiB from sector 0 | `target/board83-session/run4/loader-area.bin` (`6e920274…a9c5`) |
| write/read-back runs | `target/board82-check.r0VnPb/`, `target/board83-session/run1..run3/` |
| UART logs (all boots) | the same run directories, `uart.log` |
| photographs | `run1/`, `run2/`, `run3/photos/` (`00-reset`, `01-home`, `02-vcom-1730`) |
| the exact frame bytes | `target/board83-session/frame-gray4.bin`, `payload.bin`, `diag-payload.bin` |
| the factory kernel | `research/device/rkflashtool/kernel-from-device.bin` (`8d4c01a8…b74b5c`) |
| the factory userland | `research/factory-firmware/extracted/carved/system.img` |
| the waveform | `research/eink/artifacts/` (not in git; recovered from the book) |

## The durable copy

Everything the book produced — five boot-partition states, the loader area, six
UART captures, the photographs, the payloads and these documents — was copied on
2026-12-10 to `~/Backups/2026-12-10-board83-final/` (82 MiB, 51 files) with
`SHA256SUMS.txt`. `target/` is one `cargo clean` away from gone; that copy is
not.

## The next step that needs no book

`docs/EMULATOR-PLAN.md`: a staged, host-only emulator of the original firmware
that answers the three questions above from the archived binaries, so the next
board revision is chosen by evidence instead of by tiling again.
## Stage 1 (static trace) — done 2026-12-10

- **The pair's second word is an argument.** Only `ebc_image_addr_set`
  (`0x199E8C`) stores a non-zero `0x28`; `ebc_frame_start` writes zero at three
  sites and `ebc_auto_tast_function` repeats it. Mode 1 takes the pair.
- **`0x24` is read back only by the controller's self-test** (`0x19B3B4`,
  `0x19B528`, `0x19B684`); `0x28` is never read.
- **No code writes `0x3F` to the TPS65185 ENABLE in the paths traced.** Six
  writes, all the factory's (`0x20|r2`, `0xAF`, `0x6F`, `0x6F & ~0x20`), and no
  `0x3F` constant near an I²C write. Scope: the EBC driver region and the
  papyrus functions — this is not proof that no other path writes it, and it
  says nothing about what the rail bits do in silicon.

Full report with offsets: `target/board83-session/stage1-trace.md`, produced by
`tools/kernel-recover/trace_ebc_contract.py`.

## Two facts from the archived logs that were never written down

- **The EBC's pins are on their peripheral function, not GPIO.** `gpio0` reads
  `dr=0x00000000 ddr=0x00000000 ext=0xFD00F03E` while the iomux fields read
  `gdoe=Some(1) sdoe=Some(1)`: function 1 is the EBC's own GDOE/SDOE, so the
  zero DDR is not a fault — but it does mean the pins are driven by the
  controller and cannot be probed through the GPIO block.
- **`dclk_ebook` is not at the factory's rate.** `CRU CLKSEL16 = 0x0230F01C`
  decodes as source 2 (`general_pll`) and divider field 7 (÷8), where the
  factory writes field `0x0D` (÷14). **Corrected 2026-12-11:** the timer's
  74.8 MHz reading is the timer's own clock, *not* a measurement of the general
  PLL, so the resulting pixel rate is unknown; what stands is the divider and
  source mismatch, and that a full frame takes far longer than the panel's own
  timing suggests.
## The factory's own boot log, compared (2026-12-10)

`research/boot/live/factory-boot-20261109.txt` (397 lines) carries exactly two
relevant lines: `rk29_ebc io mux set ok!` (the GRF mux is set, as ours does) and
`sched_clock: 32 bits at 36MHz`. Our kernel measures its timer at **74.8 MHz
against a 36 MHz nominal** — the console prints `dev=1079060 ppm`, a 2× error.
That is not a measurement artefact alone: it says our clock tree is programmed
to a different rate than the firmware the panel was qualified with, which is the
same family of defect as `CLKSEL16`'s divider (÷8 where the factory writes ÷14).
A slow EBC clock makes a frame take longer, not vanish — but it is the one place
where our software is demonstrably not the factory's.

## The 03:15 observation (no write; the same sweep image)

`target/board84-check/run1/`: `baseline.jpg` (mean 79.9), `photos/00-reset.jpg`
(**169.5**, uniform light), `photos/01-home.jpg` (**103.3**, dark, vertical
streaks), `photos/02-vcom-1730.jpg` (102.4), `retained.jpg` (115.2). UART on
`/dev/cu.wchusbserial120` (the adapter's port name changed): reset 157 phases,
`PHOTO reset`; Home 54 phases, `crc_cur` as recorded; `PHOTO home`.

**What it means.** A frame whose payload is mostly paper turns the glass dark.
If the nibble decided the tone, most of the page would stay light. So the DSP is
driving every pixel from one state to the other — which is what a *differential*
waveform does when it believes the glass is black and the target is white, or
what any waveform does when the buffer it reads is not the buffer we filled.

**The first candidate, and why it is new.** The factory adds `0xA0000000` to the
address before storing it in `0x24` (`ebc_frame_start`, `0x19A82C`); this kernel
writes the physical address alone, with a comment saying the conversion must
not be applied twice. A reset works either way — its waveform clears the glass
whether or not the buffer is readable — but an image frame cannot: if the EBC
reads through the offset, our buffer is 2.5 GB away, reads as zeros, and every
pixel is driven to black. That is the picture we now have.

**The address hypothesis does not survive its own trace (03:35).** The pair
takes its two words from the descriptors' `+4` fields (`0x19A1B8`/`0x19A1BC`),
and that field is written from a function argument (`str r6,[r7,#4]` at
`0x19FC50`, `r6` = `r0` of the allocator at `0x19FB18`) — the pool's physical
base. The `add r1, r1, #0xA000_0000` belongs to `ebc_frame_start`, whose
caller passes a **kernel virtual** address (`r1 = [info+0xB4]` is not one; the
conversion is that function's own), so it must not be carried into the pair.
A cache explanation is out too: `sctlr = 0x00c50078` — MMU and D-cache off,
and no barrier is missing on that path.

**What the glass now shows.** The diagnostic frame — four quadrants 0/8/15/3 —
drives the whole panel to a milky dark field with vertical streaks; the
quadrant means are 88/90/131/106, i.e. lighting, not content. So the frame
does drive, and the data does not arrive: the DSP is not rendering our buffer,
or is reading one tone for every pixel.

**The next experiment, two runs, one variable each.** An **all-paper payload**
(`0xFF` everywhere, same code otherwise): if the glass stays paper, the buffer
is read and the tone is honoured — and the failure is the tiling; if it goes
dark, the buffer is not read (or the tone is inverted). The second run then
settles which: an **all-ink payload** (`0x00`) — paper after it means the tone
is inverted, dark again means the buffer is not the one being read.

## Where the software-side inquiry stands

Every point that can be checked offline now matches the factory: the 28-write
register sequence, the pair and its roles, the payload tiling and its bytes, the
`ENABLE` values written, the absence of any `0x3F` write, the mux, the pin
functions. What differs is the **clock programming**; what remains unexplained is
why the glass never moves at all. That question is now either a hardware model
(Stage 3 of `docs/EMULATOR-PLAN.md`) or the book.
## The night run, 03:15–05:40 (six writes, all verified)

| image | payload | glass mean | what it says |
|---|---|---|---|
| reset (mode 5) | — | 161–169 | the clear works, every run |
| `portrait` (Board86) | the page, 91 % paper | 132.6 | the page's tone lands |
| `paper` (Board85) | 0xFF everywhere | 140.7 | the buffer is read |
| `ink` (Board85) | 0x00 everywhere | 99.9 | the tone is honoured |
| `diag1`, columns | quadrants 0/8/15/3 | 103.3 | quadrants never appear |
| `rows` (Board88) | the page, row by row | 115.8 | a dark band at the right |
| `rowsdiag` (Board89) | quadrants, row by row | 92.7 | quadrants never appear |

All six went through the same chain: gate PASS, registry entry, approval bound
to the exact sha256, backup, live compare, preflight, one hand-typed `w boot`,
read-back with the loader digest and all eight rules.

**What the numbers say.** The glass responds, the buffer is read, and the tone
is honoured *in aggregate* — paper is the lightest payload, ink the darkest.
But no layout produces *structure*: the four quadrants never appear as four
quadrants in either tiling. Losing structure while keeping the mean is what a
permutation does — the right nibbles, in the wrong places. So the remaining
question is the exact address arithmetic the DSP applies to the buffer, not
the tone, the drive or the rail.

**What was tried and is now refuted for certain** (each with a photograph under
a lamp, not in the dark): the column-major tiling (600 lines of 896 px), the
row-major tiling (896 lines of 600 px), a pure-paper payload, a pure-ink
payload, and the diag pattern in both tilings.

**The VCOM sweep still does not run to completion.** Its second frame is
refused with `the frame was never driven` while the first is fine; the
re-entrant HAL fixed the earlier `already driven once`, so the next blocker is
one level up, in the frame path's own state. Until it runs, VCOM stays
unmeasured — only 1730 mV has ever been tried.
## Why the sweep cannot run, and the 1670 mV point (2026-12-11, 05:00)

**The blocker has a name.** The second frame in one boot is refused with
`the frame was never driven` — which `panel_hw.rs:638` prints when the probe's
`mode` is `None`, i.e. when `home_in_mode_one` could not even plan the frame.
The reason is the heap: the boot log reads `heap used: 14783047 bytes` of the
16 MiB, and `drive_panel_experiment` builds a **fresh** set of frame buffers
(6.48 MB of drive codes, the window, the lane array, two payloads) for every
run. A second run cannot allocate them, so the mode is never set. The factory's
own allocator never frees, so this is structural, not a leak.
=> A sweep and any repeated drive need the buffers **reused** across frames, or
one image per voltage. Until then VCOM has exactly two measured points.

**The 1670 mV point.** The product page at 1730 mV reads 132.6 on the glass;
the same page at 1670 mV reads **126.5** (reset 169.2 → 166.1 in both). So
60 mV of VCOM moves the glass by six levels and changes nothing qualitatively:
the streaks stay, the page does not appear. VCOM is contrast, not structure.

**What the photographs cannot settle yet.** A correlation of the photographs
against the rendered page (illumination-flattened, 48×72) gives −0.10 at both
voltages and −0.11 for the reset frame — i.e. the metric does not separate a
page from a blank, and is reported here as **inconclusive**, not as a negative.