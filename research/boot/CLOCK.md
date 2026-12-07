# The board's clock — what the factory does, what we can measure, and what is still unknown

**Date:** 2026-11-11
**Scope:** the teXet TB-176FL's time base — the RK29 timers, the CRU gates
that clock them, the CPU's cycle counter, and the UART as a calibration
reference.

**Status:** the clock and the measurement are **built**
(`crates/platform-rk29/src/clock.rs`, `firmware/kernel/src/clock.rs`,
`firmware/kernel/tests/clock.rs`).

> ### ⚠ Nothing was measured on the hardware
>
> The book was **hung for the whole of this session** — a data abort,
> `EXCEPTION_HALT` — so it could not be power-cycled, and **no number in
> this note was measured on the board**.
>
> Every figure below is one of three things, and each says which:
>
> * **VERIFIED** — read out of a recovered binary (with the file offset) or
>   out of a recorded capture (with the line). The 36 MHz, the 300 MHz, the
>   register offsets, the control values, the gate id and the 208× delay
>   are all of this kind.
> * **NOMINAL** — a value the factory's own clock tree says, used only as a
>   cross-check. The 36 MHz and the 300 MHz are *also* of this kind when
>   they are the tree's numbers rather than a measurement.
> * **UNKNOWN** — not established, and said so.
>
> The **rate this kernel will actually run at does not exist yet**: it is
> whatever `measure()` finds on the first boot that gets far enough to
> print the line, and §5.4 says what that line must look like.

> The evidence classes used here are the repository's own:
> **VERIFIED** (read out of a recovered binary or a recorded capture, with
> the offset or the line), **INFERRED** (follows from VERIFIED facts, with
> the reasoning), **HYPOTHESIS** (a guess that is stated as one), and
> **UNKNOWN** (not established).

---

## 1. The problem, measured

The kernel had **no tick source**. Every delay was a spin loop calibrated
with the *factory's* `LOOPS_PER_USEC 13` — a number that belongs to the
factory's own loop body, on a CPU clock nobody ever measured.

The eighth image's console capture measures what that cost
(`research/boot/live/our-kernel-boot8-20261111.txt`, the timestamps are the
**host's**):

| between | gap | what the kernel was doing |
|---|---|---|
| `[120.556]` → `[128.892]` | **8.34 s** | `REPORT_PACE_MS` — a **40 ms** pause (`firmware/kernel/src/vcom_hw.rs:757`) |
| `[161.255]` → `[166.018]` | 4.76 s | a 20 ms pause |
| `[25.477]` → `[97.871]` | **72.4 s** | the panel's bring-up |

**VERIFIED.** 8.34 s for a nominal 40 ms is **208.5×** too long — and
`208 = DELAY_SAFETY_FACTOR (16) × LOOPS_PER_USEC (13)` exactly. The
safety factor and the factory's calibration together are the whole error.

Two things break because of it:

1. **the simulator's refresh timings** — the durations it prints
   (`full_refresh_ms = 1200` and friends) are placeholders, because the
   real duration of a phase was never measured. The plan is to measure it
   from the console markers (`panel: frame start` → `panel: frame done`),
   but the driver's own inter-phase delays are *inside* that duration, so a
   wrong delay makes the measurement a measurement of our own bug;
2. **the boot** — ~72 s of a 100 s boot was spin loops.

---

## 2. What the factory's own timer driver does

The factory kernel was recovered to `/tmp/texet-work/` (`kernel_0.Image` +
`System.map`). Its timer driver is readable, and it is the **only**
description of these registers that exists. Every offset below is read out
of it; reproduce with

```text
tools/kernel-recover/disasm.py rk29_timer_init 0x200
```

(the file offset of a symbol is its virtual address minus `0xC0408000`).

### 2.1 The blocks

| block | physical | the factory uses it for |
|---|---|---|
| timer 0 | `0x2003_8000` | the **boot-reason hand-over** — the loader reads its counter (loader file `0x00C6C`) |
| timer 1 | `0x2003_A000` | the loader's tick timer |
| timer 2 | `0x2004_4000` | the kernel's **clock event** |
| timer 3 | `0x2004_8000` | the kernel's **clocksource** |

**VERIFIED** — the factory kernel's iomap table (`rk29_io_desc`, file
`0x1E908`) and the public RK2918 tree's `RK29_TIMER0..3_PHYS`
(`research/rk29-reference/RK2918-PERIPHERAL-MAP.md:126–136`).

⚠ **Timer 0 is not ours.** Its counter is where the boot reason crosses the
reset into the loader, and the loader reads it on every start
(`research/boot/LOADER-HANDOVER-FAILURE.md`).

### 2.2 The register map

Read out of the factory's driver:

| offset | what | evidence (factory file) |
|---|---|---|
| `0x00` | the **count register** — the value the counter starts from | `rk29_timer_init` (`0x4D90`) writes `0xFFFF_FFFF` here for free-running; `rk29_timer_set_next_event` (`0x34414`) writes the deadline here |
| `0x04` | the **running count** | `rk29_timer_read` (`0x3448C`) reads `0xfed48004` = timer 3's base `+ 0x04` |
| `0x08` | the **control** register | `rk29_timer_init` (`0x4D90`) writes `0xfed48008` = base `+ 0x08` |
| `0x0C` | the **status** register | `rk29_timer_clockevent_interrupt` (`0x34450`) reads `0xfed4400c` = timer 2's base `+ 0x0C` |

**VERIFIED** (the offsets and the accesses).

### 2.3 The count runs **downwards**

`rk29_timer_read` (file `0x3448C`) is three instructions:

```text
c043c48c  ldr   r3, [pc, #0xc]     ; pool = 0xfed48fff
c043c490  mov   r1, #0
c043c494  ldr   r0, [r3, #-0xffb]  ; 0xfed48004 — the running count
c043c498  mvn   r0, r0             ; *** inverted ***
c043c4a0  bx    lr
```

and `rk29_update_sched_clock` (file `0x34508`) adds the **difference** of
the inverted value to a 64-bit accumulator (`rsb r0, r0, r5`, `umull`,
`ldrd`/`adds`/`adc`). For that difference to be positive over time, the
inverted value must rise — so the **raw** count must **fall**.

**VERIFIED.** The raw count is a **down-counter**; `~count` is the
monotonically rising 32-bit value, and it wraps every `2^32` ticks.

### 2.4 The control values

The factory writes three values into `+0x08`:

| value | where | what it is doing |
|---|---|---|
| **6** | `rk29_timer_init` (`0x4D90`), `rk29_timer_set_next_event` (`0x34414`), `rk29_timer_set_mode` (`0x34564`) | written **first**, before the count register |
| **5** | `rk29_timer_init` (`0x4D90`), after the `0xFFFF_FFFF` preload | the **free-running** mode |
| **3** | `rk29_timer_set_next_event` (`0x34414`), `rk29_timer_set_mode` (`0x34564`), after the deadline | the **one-shot** mode |

**VERIFIED** (the values and the sequence). The **meaning of the bits is
`UNKNOWN`** — nothing in the recovered binaries names them. The kernel
therefore reproduces the *sequence* and the *values* exactly, and never
writes a bit pattern the factory did not write.

The factory puts a `dsb sy` between the writes (file `0x4D90`); the kernel
does the same.

### 2.5 The free-running sequence, verbatim

```text
[base+0x08] = 6            ; dsb sy
[base+0x00] = 0xFFFFFFFF   ; dsb sy
[base+0x08] = 5            ; dsb sy
```

This is what `crates/platform-rk29/src/clock.rs` does.

---

## 3. Which clock the timers run at — and how we know

### 3.1 The factory does **not** hard-code a rate

`rk29_timer_init` asks the **clock framework** for it:

```text
c040cd9c  bl clk_get          ; the "timer3" clock
c040cda8  mov r0, #0
c040cdac  bl clk_get          ; the "pclk_periph" clock
c040cdb8  bl clk_set_parent   ; timer3's parent := pclk_periph
c040cdc0  bl clk_enable       ; open the gate
...
c040cdf4  bl clk_get_rate     ; <-- the rate comes from here
c040ce10  bl clocks_calc_mult_shift
```

**VERIFIED** (file `0x4D90`; the two names are the factory's own strings,
files `0x457A44` and `0x457A4B`). The rate is a **runtime** value — the
driver has no constant for it.

### 3.2 The CRU's clock gate

The factory's generic gate writer `gate_mode` (file `0x34930`) is the
decode itself:

```text
c043c930  ldrb  r3, [r0, #0x44]   ; the clock's gate id
c043c934  cmp   r3, #0x75
c043c940  asr   r0, r3, #5
c043c944  and   r3, r3, #0x1f
c043c948  lsl   r0, r0, #2
c043c94c  add   r0, r0, #0x5c     ; register = (id >> 5) * 4 + 0x5C
c043c954  cpsid i
c043c974  bicne r3, ip, r1, lsl r3 ; *** clear the bit to ENABLE ***
c043c978  orreq r3, ip, r1, lsl r3 ;     set the bit to disable
```

**VERIFIED**: `register = (id >> 5) * 4 + 0x5C`, `bit = id & 0x1F`, and the
gate is **active low** (a cleared bit = the clock runs). The same polarity
`E-241` records for `hclk_ebook` and `E-260` for `i2c-1`.

The **timer 3** gate id is **69**. Two independent sources agree:

| clock | id | where | the tree's enum |
|---|---|---|---|
| `uart1` | 64 | the factory's clock object, file `0x4E1B50` `+0x44` | `CLK_GATE_UART1` |
| `timer3` | **69** | file `0x4E2870` `+0x44` | `CLK_GATE_TIMER3` (by position) |
| `i2c1` | 76 | file `0x4E31D0` `+0x44` | `CLK_GATE_I2C1` — already `VERIFIED` as `E-260` |

**VERIFIED** (the ids) / **CORROBORATED** (the public RK2918 tree's
`cru_clk_gate` enum, `cru.h:19–139`, whose 64+ block runs UART1–3, TIMER1–3,
GPIO1–6, I²C1–3, SPI0/1, WDT, SARADC, PWM, VIP).

⇒ **timer 3's clock is bit 5 of `CLKGATE2_CON`** (`CRU + 0x64`), opened by
**clearing** that bit.

### 3.3 The nominal rate

The factory kernel's **own boot log** prints the whole clock tree
(`research/boot/live/factory-boot-20261109.txt`, line 31):

```text
Clocking rate (apll/dpll/cpll/gpll/core/aclk_cpu/hclk_cpu/pclk_cpu/
aclk_periph/hclk_periph/pclk_periph): 300/135/300/288/300/150/75/37/144/72/36 MHz (20110909).
```

**VERIFIED**: `core` (the CPU clock) = **300 MHz**, `pclk_periph` =
**36 MHz**.

`pclk_periph` = 36 MHz is independently confirmed by `E-260`: the VCOM's
I²C bus runs at 360 kHz off `pclk_periph`, with the divider the board
actually held (`0x21`).

**timer 3's nominal rate is therefore 36 MHz** — `INFERRED`: timer 3's
parent is `pclk_periph` (§3.1), and a clock with no recalculate function
inherits its parent's rate verbatim (the factory's `__clk_recalc`, file
`0x352D8`; the same statement is `VERIFIED` for `i2c1` in
`crates/platform-rk29/src/i2c.rs`). Timer 3's clock object carries only the
generic gate operation — no recalculate — so it takes its parent's rate.

**The CPU's nominal rate is 300 MHz** — the cycle counter's nominal rate
(`VERIFIED`, same log line).

### 3.4 ⚠ The nominal rate is **not** what this kernel will run at

The factory's log is the **factory kernel's** boot: the factory's
`rk29_clock_init` configured the CRU's tree, and its `pclk_periph` was
36 MHz afterwards. **Our kernel never runs that code** — the loader hands
over to us directly — so the tree is whatever the **loader** left, and
whether the loader programs the peripheral clock tree at all is
**`UNKNOWN`** (the recovered loader's CRU writes are recorded in
`research/boot/RESET-VERB-SEMANTICS.md`; a CLKSEL write has not been
identified in them).

⇒ This is exactly why the rate is **measured** and never assumed. The
nominal 36 MHz is used only as a **cross-check** in the boot line, and the
line labels it `nominal=`.

### 3.5 ⚠ The tree's rate was **measured** — and it is not the nominal (2026-11-11)

> **A dated correction, added to §3.4 rather than written into it.** §3.4
> says the loader's tree is `UNKNOWN`. That was true when it was written; it
> is no longer true, and the difference matters to the I²C bus.

**The measurement** — the board's own boot, `research/boot/live/probe-fail-clock-20261111.txt`
(the capture of the failed probe run; the second boot in it printed the
line):

```text
clock: source=timer3 ref=uart115200 rate=74856240 Hz (+/-14468 ppm spread over 16 bytes) nominal=36000000 Hz dev=1079340 ppm
clock: check sleep(100 ms) elapsed=100.276169 ms error=2761 ppm
```

**VERIFIED** (the capture, with its SHA-256 in the file's header):

| what | value | label |
|---|---|---|
| **timer 3's rate in our tree** | **74 856 240 Hz** | `VERIFIED` — measured against the console's 115200 baud, with the sleep self-check at 2761 ppm |
| the factory's nominal for the same clock | 36 000 000 Hz | `VERIFIED` (the factory's boot log) |
| the **deviation** | **1 079 340 ppm** — the tree's rate is **2.08×** the nominal | `VERIFIED` (the line's own `dev=`) |
| the **I²C controller's source** (`pclk_periph`) | `UNKNOWN` — but **37–75 MHz** | `INFERRED` (timer 3's parent is `pclk_periph` in the *factory's* tree, §3.1; the relation between timer 3 and `pclk_periph` in the *loader's* tree is not known) |

⇒ **three things follow.**

1. **The loader does leave a peripheral clock running** — §3.4's question is
   answered: the tree is not the factory's, but it is *a* tree, and its
   peripheral domain ticks at **74.86 MHz** as timer 3 sees it.
2. **The nominal 36 MHz is wrong for this board's tree.** Anything computed
   from it is off by a factor of two — and the I²C divider was exactly that
   (§5, `E-322`).
3. **The measurement is good enough to be a source.** The 16-byte burst's
   spread is ±14 468 ppm (1.4 %) and the sleep self-check is 2761 ppm
   (0.28 %) — so the number is a clock, not a coincidence.

### 3.6 The **general PLL**'s word is readable — and it explains the 2.08× (2026-12-07)

The loader's tree is not a mystery any more. `GPLL_CON` (`CRU + 0x0C`) and
`MODE_CON` (`CRU + 0x10`) are ordinary registers, and the factory's own rate
function (`general_pll`, file `0x35198`) is
`24 MHz × (FBDIV + 1) / (POSTDIV + 1) / 2^OD`, with the fields at bits 9:3,
14:10 and 2:1. When `MODE_CON`'s general field (bits 3:2) is not `NORMAL`, the
same function returns the oscillator's rate instead — the PLL is bypassed.

The board's own measurement — **74 856 240 Hz** on timer 3 — is 0.2 % under
**1.2 GHz ÷ 16 = 75 MHz**, which is exactly what `FBDIV = 99, POSTDIV = 1,
OD = 0` gives. So the loader runs the general PLL at **1.2 GHz** and the
peripheral domain at a sixteenth of it. That narrows the `pclk_periph` row in
§3.5 to **75 MHz**, and it is why the factory's 36 MHz nominal is wrong for
this tree.

`crates/platform-rk29/src/clock.rs` now carries the formula (`pll_rate_hz`),
the mode decode (`general_pll_rate_hz`) and the CRU offsets;
`bringup::program_ebook_clock` reads them at run time, so the rate is computed
from the board's own word and never assumed. The same word is what
`dclk_ebook` is divided from (`CLKSEL16_CON`, bits 17:13 —
`research/eink/wave3/EBC-BRINGUP.md` §1).

---

## 4. The CPU's cycle counter

### 4.1 The encodings

| register | encoding | source |
|---|---|---|
| **`PMCCNTR`** (the Cycle Count register) | `MRC p15, 0, <Rd>, c9, c13, 0` | the Cortex-A8 TRM §3.2.48 ("c9, Cycle Count Register"); the ARMv7-A architecture reference gives the same (opc1 = 0, CRn = `c9`, CRm = `c13`, opc2 = 0) |
| **`PMCR`** (the control register) | `MRC/MCR p15, 0, <Rd>, c9, c12, 0` | the Cortex-A8 TRM §3.2.42 ("c9, Performance Monitor Control Register") — bit 0 enables the counters, bit 2 resets the cycle counter, bit 5 would make it count every 64th cycle |
| `CNTFRQ` | `MRC p15, 0, <Rt>, c14, c0, 0` | the ARMv7-A architecture reference (opc1 = 0, CRn = `c14`, CRm = `c0`, opc2 = 0) |

**VERIFIED** (the encodings, from the ARM manuals — not guessed).

### 4.2 The Cortex-A8 **does** have the cycle counter

The Cortex-A8 TRM documents the performance monitor: the **Cycle Count
Register** ("the purpose of the Cycle CouNT (CCNT) Register is to count the
number of clock cycles since the register was reset") and four event
counters. So the counter exists and is read with the encoding above.

**VERIFIED** (the manual). Whether *this* SoC's core answers the access is
still `UNKNOWN` until the board runs — and the kernel's measurement
**detects** it: a counter that does not advance is reported
(`the counter did not advance`), never turned into a number.

⚠ **Writing `PMCR` can trap** on a core without the PMU (an undefined
instruction → the kernel's exception handler → a halt). The kernel tries
the **timer first** and only touches `PMCR` if the timer did not work, so
the risk is confined to the case where the timer is already unusable.

### 4.3 `CNTFRQ` is **not** usable here

`CNTFRQ` is the **generic timer**'s frequency register, and the generic
timer is an ARMv7-A feature the **Cortex-A8 does not implement** (it
arrived with the Cortex-A9/A15 MPCore; on a Cortex-A8 `c14` is the debug
block). The kernel therefore **does not read `CNTFRQ`** — the cycle
counter's rate is **measured**, like the timer's.

**INFERRED** (the Cortex-A8's coprocessor map has no generic timer).

### 4.4 The cycle counter is the **second** choice, not the first

The counter counts **processor clock cycles**, so its rate is the **CPU
clock** — and the public RK2918 tree has a `cpufreq` driver
(`research/rk29-reference/RK2918-PERIPHERAL-MAP.md:271–280`), so the CPU
clock can change under a running kernel. The **timer** runs off the CRU's
tree and does not move when the CPU's clock does.

⇒ The kernel tries **timer 3** first and the cycle counter only as a
fallback.

---

## 5. The UART as the calibration reference

### 5.1 What is verified about the console

| fact | value | evidence |
|---|---|---|
| the console's rate and framing | `115200 8N1` | the factory's command line `console=ttyS1,115200n8n` (`research/boot/live/factory-boot-20261109.txt`, line 38) |
| the console's port | **UART1**, physical `0x2006_0000` | the loader's `rk29usbplug` computes `GRF + 0x58000` and writes characters through it (`E-223`) |
| the status register | `base + 0x7c`, **bit 1** = "the transmitter is ready" | the loader's own console writer polls exactly this register and exactly this bit (loader file `0x1d8`–`0x1e0`) |
| the divisor | **13** | the loader writes it for 115200 8N1 (`firmware/kernel/src/uart.rs`) |

**VERIFIED.**

### 5.2 The method

One byte at 115200 baud in 8N1 is **ten bit times** — 86.805 µs at the
nominal rate. The measurement:

1. writes **two** warm-up bytes, so that the transmitter is *busy* when the
   burst starts and no unknown delay (the console still finishing an
   earlier line) lands inside the measurement;
2. writes a **burst of 16** bytes, reading the counter **before and after
   every byte** — so each byte's interval is measured on its own and the
   spread between them is the jitter;
3. computes `rate = ticks × 115200 / (bytes × 10)`.

Each byte of the burst waits for its predecessor to leave the transmitter,
so the burst is `bytes` byte times long.

### 5.3 ⚠ The premise — and how it fails **loudly**

The measurement assumes the "transmitter ready" bit means **the shift
register is empty** — that a byte really does take ten bit times to leave.

If the bit instead means "the holding register has room" (the classic
16550 `THRE`) or "the transmit FIFO is not full" (this UART **has** a
FIFO — its control register is at `+0x88`), then:

* the burst does not block at all,
* the measured rate collapses towards zero,
* and the measurement **refuses the result**: a rate outside
  `[1 MHz, 1 GHz]` is reported as `the measured rate is not plausible`,
  and a counter that did not move at all as `the counter did not advance`.

**The measurement therefore cannot silently be wrong.** It either produces
a rate inside the plausible band, or it says that it could not measure
one, and the boot line then says `rate=UNKNOWN`.

**Which of the two the bit is on this board is `UNKNOWN`.** The factory's
own UART driver was not disassembled for this note — the loader's writer
(the only UART code read so far) polls the bit *before* writing, which
does not distinguish the two.

### 5.4 How the ambiguity can be settled on the next board run

Two independent ways, both outside the kernel:

1. **The host's own timestamps.** The capture has them
   (`research/boot/live/our-kernel-boot8-20261111.txt`). The calibration
   writes 18 known bytes; the gap between the first and the last of them
   on the **host's** clock must be **18 × 86.8 µs** if the premise holds,
   and ~0 if it does not. That is a check the owner can do by eye on the
   next capture.
2. **The boot line itself.** It prints the measured rate and the factory's
   nominal 36 MHz with the deviation in ppm. A measured rate within a few
   per cent of 36 MHz means the premise held; a measured rate of ~11 kHz
   means it did not (and the kernel will have said so rather than
   printing it as a rate).

### 5.5 The error budget of the reference

| contribution | size | class |
|---|---|---|
| the divisor's rounding: 13 at 24 MHz gives 115 384.6 baud, not 115 200 | the measured rate is **0.16 % low** | `INFERRED` (the divisor is `VERIFIED`; the 24 MHz input clock is the tree's) |
| the poll granularity: the "ready" observation is late by up to one poll of the status register | ≲ 0.05 % of a byte time | `INFERRED` (the CPU's clock is 300 MHz per the factory's log; this kernel's was not measured) |
| the per-byte overhead: the loop's own cost between two bytes | same order | `INFERRED` |
| the **measured** spread of the per-byte intervals | reported as `spread_ppm` in the boot line | `VERIFIED` (measured) |

The spread is the part the kernel can *see*; the other three are stated
here rather than claimed in the line.

---

## 6. Measured vs nominal — the rule this code follows

> **A number that was not measured is never printed as if it were.**

The boot line is:

```text
clock: source=timer3 ref=uart115200 rate=36012345 Hz (+/-250 ppm spread over 16 bytes) nominal=36000000 Hz dev=3 ppm
```

* `rate=` is **always** a measured value.
* `nominal=` is the factory's own tree value (§3.3) and is always
  labelled.
* `dev=` is the difference between the two, in ppm.
* If the measurement failed, the line is
  `clock: source=timer3 ref=uart115200 rate=UNKNOWN (the counter did not advance)`
  — and it contains **no** number that could be mistaken for a
  measurement. (There is a host test for exactly that:
  `a_failed_measurement_never_prints_a_rate`.)

The clock's own **check** is separate and reports its error too:

```text
clock: check sleep(100 ms) elapsed=100.000028 ms error=0 ppm
```

The check re-derives the elapsed time from the counter's own ticks,
independently of the arithmetic the sleep used. It verifies the clock's
**arithmetic**; the **rate** is what the calibration against the console
established.

---

## 7. What the next board run must show

The clock's whole point is that it is **measured**. The first boot that
reaches the console must print, and what it prints is the acceptance
criterion:

```text
clock: source=timer3 ref=uart115200 rate=<a number> Hz (+/-<n> ppm spread over 16 bytes) nominal=36000000 Hz dev=<n> ppm
clock: check sleep(100 ms) elapsed=<a number> ms error=<n> ppm
```

| what it says | what it means |
|---|---|
| `rate=` is within a few per cent of `nominal=36000000` | the timer is clocked by `pclk_periph` and the UART premise (§5.3) held |
| `rate=` is far from the nominal, but a real number | the tree is different from the factory's — the **measured** value is the right one and the nominal is only a hint |
| `rate=UNKNOWN (the counter did not advance)` | the timer is not clocked: the gate is shut, or the clock source is not what this kernel expects. The **cycle counter** is then tried, and the line says so |
| `rate=UNKNOWN (the measured rate is not plausible)` | the console's "transmitter ready" bit does **not** mean "the shift register is empty" (§5.3) — the burst did not block. The reference has to change |
| `error=` is a few hundred ppm | the sleep's own quantisation: one tick of the counter |
| `error=` is large | the arithmetic is wrong — that is a bug, and it is in this module |

And the **host's** timestamps on the same capture must show the 18
calibration bytes spread over ~1.5 ms — seventeen byte times between the
first byte's start bit and the last one's (17 × 86.8 µs). If they are all
in one instant, the premise did not hold and the second row of the table
above is the one that applies.

## 8. What is still `UNKNOWN`

| # | question | why it is open | how it will be closed |
|---|---|---|---|
| 1 | Does the console's status bit 1 mean "the shift register is empty"? | the loader's writer does not distinguish it (§5.3) | the next capture: 18 bytes on the wire, timed by the host (§5.4) |
| 2 | What rate does timer 3 actually run at **in our boot**? | the factory's tree is set by the factory's `rk29_clock_init`, which never runs in our RAM boot (§3.4) | the boot line's `rate=` — a measurement, not a guess |
| 3 | Is the **CLKSEL** field that selects `pclk_periph`'s source identified? | the factory's clock tree is compiled in; its `struct clk` for timer 3 carries only the gate id | the tree's `cru.h` clock-source enum vs the CRU's `CLKSEL0..17_CON` (`CRU + 0x14..0x58`) — a mapping that has not been made |
| 4 | Does the **loader** program the peripheral clock tree? | no CLKSEL write has been identified in the recovered loader | the loader's own disassembly, as for the reset verb |
| 5 | Does this SoC's core answer `PMCCNTR`? | the Cortex-A8 TRM says yes; the silicon has not been asked | the fallback path — if the timer is unusable, the cycle counter is tried and the answer is in the line |
| 6 | What do the timer's control bits mean? | the factory writes the *values* `6`, `5` and `3`; nothing names the bits (§2.4) | a datasheet, or an experiment that changes one bit at a time |
| 7 | Does the CPU clock change at runtime? | the public tree has a `cpufreq` driver (§4.4) | the clock line over a long run — a cycle-counter-based clock would drift; a timer-based one would not |

---

## 9. The one-line change in `vcom_hw.rs` — **made** (2026-11-11)

**⇒ it is done.** `BoardDelay::sleep_ms` now calls `crate::clock::sleep_ms`,
and `main.rs` brings the clock up right after the console milestone:

```rust
let clock_report = texet_kernel::clock::bring_up(&mut console);
boot.mark(
    Milestone::TimerReady,
    Some(if clock_report.is_up() {
        "clock=up"
    } else {
        "clock=down:the nominal spin remains"
    }),
);
```

The change it replaced:

```rust
// firmware/kernel/src/vcom_hw.rs — inside `impl Delay for BoardDelay`
fn sleep_ms(&mut self, ms: u32) -> Result<(), Self::Error> {
    crate::clock::sleep_ms(ms as u64);   // <-- the one line
    Ok(())
}
```

`crate::clock::sleep_ms` uses the installed clock when there is one and
falls back to the **nominal spin** when there is not — so the line is safe
to make before the clock is brought up.

And in `main.rs`, one line brings the clock up and prints the line:

```rust
crate::clock::bring_up(&mut console);
```

---

## 10. The files

| file | what it holds |
|---|---|
| `crates/platform-rk29/src/clock.rs` | the timer blocks, the register map, the control values, the CRU gate decode, the nominal rates |
| `firmware/kernel/src/clock.rs` | the counter abstraction, the measurement, the clock, the cycle counter, the installed clock, the boot line |
| `firmware/kernel/tests/clock.rs` | the host tests: the rate conversion, the tick arithmetic, the measurement against a fake board, the error bounds, and the "never print an unmeasured rate" rule |

---

## 11. The API

Everything below is `pub` in `firmware/kernel/src/clock.rs` unless the
platform crate is named.

### The clock

```rust
// A counter the clock can read.
pub trait Counter {
    /// The counter's **raw** 32-bit value. It rises within its range and
    /// wraps when it runs out.
    fn raw(&self) -> u32;
}

// The kernel's clock: a counter and the rate it was measured at.
pub struct Clock<C: Counter> { /* … */ }

impl<C: Counter> Clock<C> {
    pub fn new(counter: C, source: Source, rate_hz: u64) -> Self;
    pub const fn source(&self) -> Source;
    pub const fn rate_hz(&self) -> u64;
    /// The counter's value as a 64-bit number that only grows.
    pub fn ticks(&mut self) -> u64;
    /// The nanoseconds since the clock was created.
    pub fn now_ns(&mut self) -> u64;
    /// Sleeps until the counter has advanced by `ticks`.
    pub fn sleep_ticks(&mut self, ticks: u64);
    /// Sleeps for `us` microseconds.
    pub fn sleep_us(&mut self, us: u64);
    /// Sleeps for `ms` milliseconds.
    pub fn sleep_ms(&mut self, ms: u64);
    /// Sleeps for `ms` and checks the clock against the counter.
    pub fn self_check(&mut self, ms: u64) -> Check;
}
```

`Clock::new` takes the rate as an argument on purpose: the rate is what
[`measure`] produced, and the caller is the one that measured it. Nothing
in `Clock` guesses.

### The installed clock (the whole kernel)

```rust
/// Brings the clock up, measures it against the console, installs it and
/// prints the boot line.
pub fn bring_up(uart: &mut impl Uart) -> Report;

/// The nanoseconds since the installed clock was created (0 without one).
pub fn now_ns() -> u64;

/// Sleeps for `ms` milliseconds (the nominal spin without a clock).
pub fn sleep_ms(ms: u64);

/// Sleeps for `us` microseconds (the nominal spin without a clock).
pub fn sleep_us(us: u64);

/// The clock's own check — a `ms` sleep, verified against the counter.
pub fn self_check(ms: u64) -> Option<Check>;
```

### The measurement

```rust
/// Where the clock's ticks come from.
pub enum Source { Timer3, CycleCounter }

impl Source {
    pub const fn name(self) -> &'static str;
    /// The **nominal** rate of this source, from the factory's boot log.
    pub const fn nominal_hz(self) -> u64;
}

/// What one calibration found.
pub struct Calibration {
    pub source: Source,
    /// The **measured** rate, in Hz.
    pub rate_hz: u64,
    /// The spread of the per-byte intervals, in parts per million.
    pub spread_ppm: u64,
    pub bytes: u32,
}

/// Why a measurement could not be used.
pub enum MeasureError {
    CounterStalled,
    Implausible(u64),
}

impl MeasureError {
    pub const fn reason(self) -> &'static str;
}

/// Measures the counter against the console's bit rate.
pub fn measure<C: Counter, U: Uart>(
    counter: &C,
    uart: &mut U,
    source: Source,
) -> Result<Calibration, MeasureError>;

/// The counter's rate in Hz, from the ticks a burst of bytes took.
pub const fn rate_hz_from_burst(ticks: u64, bytes: u32) -> u64;

/// The nanoseconds `ticks` ticks are worth at `rate_hz`.
pub fn ticks_to_ns(ticks: u64, rate_hz: u64) -> u64;

/// The deviation of a measured rate from a nominal one, in parts per million.
pub fn deviation_ppm(measured_hz: u64, nominal_hz: u64) -> i64;
```

### The pieces

```rust
/// Extends a wrapping 32-bit counter to a monotonic 64-bit one.
pub struct Extender { /* … */ }

impl Extender {
    pub const fn new() -> Self;
    pub fn extend(&mut self, raw: u32) -> u64;
}

/// What the clock's own check found.
pub struct Check {
    pub requested_ns: u64,
    pub elapsed_ns: u64,
    /// The error, in parts per million — negative when the sleep was short.
    pub error_ppm: i64,
}

/// What the bring-up found.
pub enum Report {
    Up {
        source: Source,
        rate_hz: u64,
        spread_ppm: u64,
        bytes: u32,
        nominal_hz: u64,
        skipped: Option<(Source, MeasureError)>,
    },
    Down { source: Source, error: MeasureError },
}

impl Report {
    pub const fn is_up(&self) -> bool;
    pub fn write_line(&self, out: &mut impl Write) -> fmt::Result;
}
```

### The platform crate

```rust
// crates/platform-rk29/src/clock.rs
pub const TIMER0_BASE: u32;   // 0x2003_8000 — the loader's, not ours
pub const TIMER1_BASE: u32;   // 0x2003_A000
pub const TIMER2_BASE: u32;   // 0x2004_4000 — the factory's clock event
pub const TIMER3_BASE: u32;   // 0x2004_8000 — the factory's clocksource
pub const TIMER_SIZE: u32;

pub const TMR_COUNT: u16;           // 0x00 — the value the counter starts from
pub const TMR_RUNNING_COUNT: u16;   // 0x04 — it counts down
pub const TMR_CTRL: u16;            // 0x08
pub const TMR_STATUS: u16;          // 0x0C

pub const CTRL_ARM: u32;            // 6
pub const CTRL_FREE_RUNNING: u32;   // 5
pub const CTRL_ONE_SHOT: u32;       // 3
pub const FREE_RUNNING_COUNT: u32;  // 0xFFFF_FFFF

pub const CRU_BASE: u32;                    // 0x2000_0000
pub const CRU_CLKGATE2_OFFSET: u16;         // 0x64
pub const TIMER3_CLOCK_GATE_ID: u8;         // 69
pub const TIMER3_CLOCK_GATE_BIT: u32;       // 1 << 5
pub const fn gate_register_offset(id: u8) -> u16;
pub const fn gate_bit(id: u8) -> u32;

pub const PCLOCK_PERIPH_HZ: u64;   // 36_000_000 — nominal
pub const TIMER3_NOMINAL_HZ: u64;  // 36_000_000 — nominal
pub const CORE_CLOCK_HZ: u64;      // 300_000_000 — nominal

pub struct Timer { /* … */ }

impl Timer {
    pub fn new(window: MmioWindow) -> Self;
    pub fn start_free_running(&self);
    pub fn raw_count(&self) -> u32;
    pub fn ticks(&self) -> u32;
}
```

