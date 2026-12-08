# Known Limitations

Stated plainly, with the reason for each. Nothing here is a surprise: it is
the honest boundary between what has been built and what has been *proven*.

---

## 1. What has run on the physical device, and what has not

*Updated 2026-11-11:* this section used to say that **nothing** of ours had
run on the book. That stopped being true on 2026-11-10, and the difference
matters, so the boundary is now drawn where it actually is.

*Updated 2026-12-02:* the **twentieth** image was written and verified — the
newest product tree (the card's books, the reader's memory, the typographic
rules), scan variant — and the board left loader mode after the reset. Its
boot trace was **not captured**: no UART adapter was attached. The glass was
not driven, and cannot be until the rail's SCL fault is resolved and a VCOM is
measured (`E-383`).

*Updated 2026-12-02 (later the same day):* the **twenty-first** image replaced
it on the board — variant **panel**, the first one that drives the glass. Its
VCOM is **1730 mV**, the voltage the **factory's own** stack left in the
chip's held register on this board (read 2026-11-30 through the factory's
working I²C stack, `VCOM1=0xAD`); that number is a **register read, not a
meter reading of the rail** — the owner's multimeter does not read the
voltage — and the tree now says so in the build input, in the stamp and on
the console. The image was written, read back and verified byte for byte, and
the board left loader mode (`E-384`).

**Whether the glass showed anything is not established.** Two things are
missing at once: nobody has **looked at the screen** (no one was there to
look), and there is **no console** to read the boot trace with — the WCH
USB-TTL adapter that worked on 2026-11-30 is not connected. And the picture
depends on the **bus**, not on the number: **I²C1 does not answer for this
kernel** (`E-361`), while the **factory's** stack answers on the very same
bus and the very same chip — so the bus is healthy in hardware and the fault
is ours. Until that is fixed, no voltage reaches the glass from this kernel.

**Our kernel runs on the book.** The fifth, sixth, seventh and eighth images
were written to the `boot` partition, each read back byte-for-byte, and each
**booted on the device**: the eighth image's trace is archived in
`research/boot/live/our-kernel-boot8-20261111.txt` and ends with
`TB176FL_BOOT_OK` — the boot milestones all green (`STACK_READY`,
`BSS_READY`, `EXCEPTIONS_READY`, `MMIO_READY`, `MEMORY_READY`,
`DISPLAY_PROBE`, `UI_READY`), the console alive, the power key armed, the
reader holding a book, and the compositor planning a full refresh of the
whole panel.

**What has *not* run on the device since the rail failed is a frame on the
glass.** The E-Ink path executes — the EBC is programmed, the waveform
container is parsed, the codes are built — and on **2026-11-10** it drove a
frame to completion **once** (`img=ok`, `frame=done`, the vendor's own
waveform, `E-258`). The later probe sessions do not: `panel:
moved=0/480000`, because the VCOM rail did not come up (`E-291`,
`docs/MISSION-STATE.md` §44). Whether the glass showed the frame that night
is not established by the console.

*Updated 2026-12-02:* this section used to say the panel had **never** been
driven. `E-258` and `docs/audit/AUDIT-005.md` §3.4 say otherwise, so the
sentence is corrected rather than left to mislead the next reader. The device's own flash was read
through the Rockchip **LOADER** route (`rkflashtool`), and the factory
userland answered through a recovery **adbd** shell window
(`scripts/adb-snapshot.py`).

*Updated 2026-12-07:* the boundary above has moved again. The newest image was written to the board, read back byte for byte and booted to a live UI frame (`reports/board50-2026-12-07/REPORT.md`); a full frame completed on the board — `frame=done refresh=637 ms waveform=container` (`docs/MISSION-STATE.md` §135) — and the glass was photographed in light: it shows the factory USB screen, **no ink moved** (`research/device/panel/board71-glass-20261207.png`). Kernel boot, frame completion and what the glass shows are now three separate observations, and the panel fault's cause is **not established** (§135 keeps three candidates open). On the storage side the FAT32 crate now writes as well as reads (table below); still nothing has touched a real card.

| Claim | Actual status |
|---|---|
| "The kernel boots" | **True on the device** — images 5–8 booted on the book (2026-11-10/11), and on QEMU's `realview-pb-a8` (ARM Cortex-A8). |
| "The E-Ink driver works" | The driver **runs** on the device and programs the EBC. On **2026-11-10** a frame ran to completion with the vendor's own waveform (`img=ok`, `frame=done`, `E-258`); the VCOM-rail probe sessions that followed moved `0/480000` (`E-291`). On **2026-12-07** the board ran a full frame to completion again — `frame=done refresh=637 ms waveform=container` over the factory's own table (`docs/MISSION-STATE.md` §135, `reports/board50-2026-12-07/console-lines-board71.txt`) — and the glass was photographed in light: it shows the factory USB screen, **no ink moved** (`research/device/panel/board71-glass-20261207.png`, reproduced on board71). `moved=480000/480000` is a mask prediction, not a measurement (§135). Frame completion and what the glass shows are now separate observations; **the cause of the panel fault is not established** — §135 keeps three analogue-path candidates open. The register map is the factory's own (`research/eink/EPD-ABI-AND-MODES.md`). |
| "Touch works" | **Touch driver (CYTOPS)** exists (`E-170`, `E-185`) on `i2c-2` at `0x71`. Resolution 800x600, protocol A; the quarter-turn direction is **UNKNOWN**, so a host test pins both rotations through `TouchCalibration` to the Navigator. The driver is not wired into the firmware's input loop yet. |
| "Wi-Fi works" | No network driver. The controller was identified but no bare-metal driver exists. |
| "Storage works" | A **read-only NAND driver (`NandReader`)** exists (`crates/platform-rk29/src/nand_read.rs`) but is not connected to the kernel's storage layer, and its raw pages carry **no ECC yet** (`nand_read.rs` module docs). The FAT32 crate (`crates/fat32`) **reads and writes** on the host: format, mount, read, create, replace, rename, delete — a refused write poisons the volume until a fresh mount (`crates/fat32/src/write.rs`, "Failure model"). Still nothing has touched a **real card**: no SD host driver is connected, and the slot itself is `UNKNOWN` (C-09). The books come from the RAM image `assets/card.img` inside the kernel binary (`firmware/kernel/src/reader.rs`); see §10.1. |

`qemu-verified` and `hardware-required` are used consistently throughout the
repository to keep this distinction visible.

**What the device *has* answered.** The LOADER route reads the device's own
NAND: the partition table, the parameter block and the kernel came out of it
(`E-144`…`E-147`, `E-150`). The adb route reads `/proc` — the peripheral map,
the command line, the input devices and the power supply — but only in a
window that lasts ten to twenty seconds and only after a power cycle.

---

## 2. The register map is RK2918-flavoured; this board is an RK2906

*Update 2026-11-03 (teardown):* the SoC's top mark reads **RK2906**, and the
factory kernel's GPU is Vivante Galcore (RK2906's GC800) rather than RK2918's
Mali-400. RK2906 and RK2918 are **different dies**. So the peripheral map that
was extracted from the public RK2918 tree
(`research/rk29-reference/RK2918-PERIPHERAL-MAP.md`) is correct for that tree
and **unconfirmed for this board** — it must be re-derived from an RK2906 source
before use. The EBC entries remain the strongest evidence, because they were
cross-checked against the factory kernel's *own* board data (a device-side fact).

The write rules are unchanged:

* `firmware/kernel`'s `rk2918` feature is **off by default** and compiles only.
* The RK29 UART base (`0x11000000`) comes from public documentation, not from
  this device — it is labelled `PROVISIONAL` in the source. The board's console
  is in any case **UART1** (`console=ttyS1,115200n8n`) on the `TX/RX/3.3V/GND`
  test pads, not UART0.
* No driver in this repository writes to any RK29 register.

Writing drivers against guessed addresses is exactly how a device gets
bricked, so this is a deliberate wall, not an oversight. **The wall now has a
door:** one 3.3 V USB-TTL adapter on those four pads yields `/proc/iomem`,
`/proc/mtd` and `dmesg` from the device itself, which converts most of this
section into measured fact.

---

## 3. The E-Ink panel is still a black box

Recovered from the factory ROM (`VERIFIED`):

* the panel is driven through `/dev/graphics/fb0`;
* an "EPD mode" extension exists (`requestEpdMode(int)` ioctl);
* a partial-write path exists (`"write partial (%d of %d)"`);
* the frontlight is a sysfs LED (`/sys/class/leds/lcd-backlight/brightness`).

Recovered since 2026-10-31 (MISSION-002, `VERIFIED` — see
`research/eink/EPD-ABI-AND-MODES.md`): the EBC register block
(`0x10114000`, IRQ 47), the ioctl ABI (`0x7000–0x7003`), the 13-mode
dispatch, the waveform container (per-mode temperature tables, records,
16-level × u32 phase tables), the temperature source (TPS65185), and
`WAV_ADDR` = the EBC waveform buffer.

**Still** open (`UNKNOWN` / `BLOCKED_HARDWARE`):

* the panel's **timings** — the *names* of the 13 refresh modes are known
  (`EPD_AUTO` … `EPD_A2`, `CORROBORATED` by Rockchip's public `ebc-dev` ABI,
  `E-097`), but the names were not read off this device. The **duration of a
  phase** is now measured on the board (`E-295`) — but only the panel image
  can measure it, so it is `BLOCKED_HARDWARE` until that image runs;
* the panel's **residual** — the absolute value the simulator's residue model
  approximates is a property of **this film**, and the only way to it is a
  **photograph of this board's own glass**. The path to that photograph now
  exists (`E-298`), and it measures **all three** modes in one visit
  (`E-299`): the calibration pattern is four stages, the panel image drives
  them all, and each one leaves the glass in the state its photograph needs.
  The numbers themselves are still `BLOCKED_HARDWARE`;
* whether the *device's own* waveform is the OEM `waveform.rkf`. That file
  was re-fetched, **passes the factory kernel's own validation** (magic
  `rkf:v` at `+8`, the `Einks` tag at `+0x1C`, and the trailing CRC-32
  computed with the kernel's own algorithm), and **all 70 of its records
  decode** — but it is not on the device: the waveform container is in
  **neither** the device's 4 GB of NAND (`E-150`) **nor** the update package,
  so it must live on a **SPI NOR flash on the panel module**;
* the vendor `zip` record compression — **recovered**: the codec is fully
  specified and implemented in `crates/platform-rk29/src/lutcodec.rs`, pinned
  against Python reference vectors;
* the panel's **VCOM voltage** — the **assigned** value is `UNKNOWN`: E Ink's
  ED060 family datasheet states the common voltage and the border supply as
  `Min −2.5  Typ "Adjusted"  Max −0.3 V` (§6.2 "Panel DC characteristics"),
  so the rail is **negative** and its magnitude is **300 … 2500 mV**, and
  the typ column says *"Adjusted"* — the value is assigned **per lot** and
  published nowhere (`E-296`, `E-304`). The project's own candidate is
  **1500 mV**, an **unconfirmed default** inside that band; a
  **panel-driving** image is refused at compile time outside 300 … 2500 mV,
  and `scripts/build-board-image.sh` refuses the same build before it
  starts. ⇒ the **meter** is still the only *measurement* of the rail, and
  it is `BLOCKED_HARDWARE` until the owner's probe image runs;

  *Updated 2026-11-11 (`E-309`):* **why the probe image of 2026-11-11 failed
  to bring the rail up is now known — and it was not the I²C driver.* The
  console's own words were `ctrl=0x0c` (the controller is driving),
  `st=0x01` (busy), `ev=0x00` (no event), **no NACK**: the address phase
  started and never ended, because the clock never rose. Every step of our
  I²C path was then compared with the factory's own code, instruction
  against instruction — the gate, the divider, the pads' mux, the address,
  the chip's power edge, the transaction's shape, the arming order, the GPIO
  registers — and **they are the same**. What was missing was the *board's*
  state: the factory's boot **powers the panel's rail** (GPIO 186 low at
  0.563 s) and sets the EBC's bus mux (0.895 s) **before** the chip answers
  (1.105 s), and the VCOM probe called the factory's bring-up from the
  *panel* path only — so it asked a chip that was not in the state the
  factory's chip was in. The probe now establishes that state first
  (`bringup::boot_state_ops`). Whether the panel's rail is what powers the
  TPS65185 — or whether the **ACT8931**, the main PMIC the factory programs
  and we never touch, is — is the next experiment. The full comparison is in
  `research/eink/VCOM-I2C-THE-FACTORY-PATH.md`;

  *Updated 2026-11-11 (`E-310`):* **the fix is now a *step of the sequence*
  and the order is checked on the host.** The board's power state used to be
  applied while the rail was *built*, which put it and the chip's first
  question in different places — so nothing could say *"the chip was asked
  before the board was in the state the factory's chip was in"*, which is
  exactly the question that cost a visit to the book. It is now
  `vcom_hw::BoardState` / `vcom_hw::BoardPower`, established by the probe,
  the hold and the panel drive **immediately before** `rail.power_on()` (the
  call that first addresses the chip), and two host tests pin the order. The
  writes are the same three, and the chip is still addressed only after the
  state — what changed is that the fix can no longer rot silently.
  **⇒ and the honest remainder:** the fix is still **not on silicon**. The
  rail's voltage is `BLOCKED_HARDWARE` until the owner's probe image runs,
  and the next visit is what tests it. Two of the simulator's own documents
  also said more than the code does — that the residual image *"reaches the
  scheduler"* — and now say what is true: the ghost belongs in the **picture**
  (the CLI prints `ghost pixels : N`), and the plan stays the **device's**
  plan;

  *Updated 2026-11-11 (`E-322`):* **the bus ran at 748 kHz — a second cause,
  found in the same capture, and a nominal that the board itself had already
  contradicted.* The failed probe's capture carries the board's own clock
  line: `rate=74856240 Hz … nominal=36000000 Hz dev=1079340 ppm` — the tree
  the **loader** left ticks at **74 856 240 Hz**, **2.08×** the factory's
  nominal 36 MHz. The I²C divider is computed from that source, so the
  divider `0x21` was **360 kHz on paper and 748 562 Hz on the wire** — past
  the TPS65185's Fast mode (400 kHz) — and the capture shows that very
  divider in the controller's register (`en=0x61`). ⇒ the source is now the
  tree's **measured** rate, and the target is **100 kHz** instead of the
  board's 400 kHz: the divider's search then lands the bus in **[50 kHz,
  118 kHz] for any source from 1 MHz to 1.2 GHz**, so a source that is wrong
  by a factor of four still leaves the bus in standard mode. The probe names
  the source it used and says whether it is **measured** or the nominal. ⇒
  **the honest remainder is the same as before:** the fix is on the board
  only when the next image runs, and the rail's voltage is still
  `BLOCKED_HARDWARE`;

  *Updated 2026-11-12 (`E-324`):* **the standing fallback is demoted — and the
  next question costs one multimeter reading, not another image.** The
  **ACT8931** was the alternative candidate ("the factory programs it at
  0.306 s and our kernel never touches it"). Its **whole recipe** is now
  readable out of the factory's own code (`act8931_set_init`):
  `act_ldo1` 2.50 V, `act_ldo2` 1.80 V, `act_ldo3` and `act_dcdc1` 3.00 V,
  `act_dcdc2` 1.50 V, **`vcore` 1.25 V** — and `act_ldo4` enabled and then
  disabled. ⇒ **and none of those rails can feed the E-Ink PMIC:** the
  TPS65185's supply is **3 … 6 V** (TI `SLVSAQ8G` Rev. G §7.2) with an
  undervoltage lockout at **2.9 V**, so 2.5 / 1.8 / 1.5 / 1.25 V are all
  *below* it and the two 3.0 V rails are not the board's 3.3 V. ⇒ the board's
  silkscreened **`3.3V`** pad — the only exposed net inside the chip's range —
  is the question, and it is **one reading**: 3.3 V there means the chip has
  its supply and the silence is the bus's; 0 V means the chip has no power at
  all and the cause is the supply switch (`papyrus-pwr`, GPIO 217). The full
  note is `research/hardware/ACT8931-POWER-RECIPE.md`;

  *Updated 2026-11-12 (`E-325`):* **the bus's speed is no longer a bet.** The
  probe walks a short ladder — 100 kHz, the factory's own 400 kHz, 200 kHz,
  50 kHz — until the chip answers, resetting the controller before each
  attempt (a timed-out transfer leaves it busy), and prints the rate that
  answered. ⇒ a wrong guess about the speed cannot cost the visit, and the
  rate that answers becomes a fact about this board;
* the exact userspace call sites of `requestEpdMode`.

✅ **The panel's part number is known** (updated 2026-11-10): this board's
own container names the panel **`ED060SCET1`** (600×800 portrait, the
"Pearl" family — `PANEL_CODE` = `V220_C200_60_WN8231_ED060SCET1_B`, `E-209`).

The refresh *scheduler* in `crates/eink-core` uses the generic vocabulary of
this panel class (`Full`, `Partial`, `FastMono`, and the
`Full`/`Partial`/`Fast` waveform profiles). Those names describe intent, not
a confirmed teXet capability.

The panel's **temperature is an assumption, not a measurement** (updated
2026-11-11, `E-300`): this firmware has no temperature sensor, so the
refresh is planned for the project's nominal **22 °C**
(`NOMINAL_PANEL_TEMPERATURE_C`). The number is not cosmetic — the band it
falls into decides how many phases the refresh runs: at 22 °C the `0xD1`
GC16 row runs **54** phases, at 20 °C it runs **57**. The kernel and the
simulator used to name *different* temperatures (the plan 20 °C, the drive
22 °C — in the same boot), so the model could predict a refresh the device
does not perform. There is now **one** constant for the whole project, and
the kernel's own test checks that the plan it builds and the model agree.

**The driver kept a third one — and it was the one that chose the table.**
The driver reads the waveform *record* of the band its temperature falls
into, and its temperature was a **default of 20 °C** that nobody set (the
kernel never called `set_temperature`). On the board the plan would have
named the 22 °C band while the driver read the 20 °C one — a different
record, 57 phases against 54 — and staged the first 54 phases of it. A
longer table still *fits* the buffer, so **nothing would have refused**:
the panel would have been driven with a waveform the plan never described,
and the phases that finish the GC16 drive missing, which on E Ink means a
panel that never quite cleans. The driver's temperature is now an
**argument**, and the driver **refuses** a table whose phase count differs
from the plan's.

*Updated 2026-11-11 (`E-296`):* what E Ink **publishes** about this family
was collected in `research/eink/EINK-PUBLIC-SPEC.md`, and it settles two
things and sharpens a third:

* **the geometry and the rails** are corroborated against the ED060 family's
  own datasheets — 600×800, 16 grey levels, `VNEG` −15 V, `VGG` +22 V, 0…50 °C;
* **the VCOM is per-lot and it is not in our container** — *proved*, not
  assumed: the two words after the panel code are byte-identical in this
  board's container and in a **different** panel's container, so they are
  constants of the format, not a voltage. E Ink's own model puts the value
  in the panel's own flash (an SPI EEPROM on the FPC) and the datasheet says
  only *"the **assigned** value ± 0.1 V"*;
* **the vendor's own table of update modes** — INIT 2000 ms, DU 260 ms,
  GC16 450 ms (*very low* ghosting), GL16 450 ms (*medium*), A2 120 ms
  (*medium*) — is a **cross-check** for the simulator's cost model, and
  E Ink's ordinal ghosting scale is the closest public thing to the residual
  the model approximates. It is **not** a specification for this glass.

⇒ and the device can now tell us one thing the container cannot: the
TPS65185 keeps its registers across a power cycle, so **the last voltage
this unit was told to use** is readable — the kernel reads it *before* it
writes its own code and prints it (`chip held code=0 (0 mV) before this
kernel wrote anything`). It says what the chip was **told**, not what it puts
out: the meter still decides. And when that held code is inside the panel's
own range, the probe **keeps** it instead of overwriting it with the
project's candidate — the console says so (`keeping the chip's own code 150
(1500 mV) — it is inside the panel's range (−2.5 … −0.3 V), so it is the
voltage this unit was told to use`, `E-304`).

---

## 4. The ghosting model is artificial

*Updated 2026-10-31 (MISSION-002 P3):* the residue model is now a
phase-count curve, `residue = floor + span / phases`, derived from the
recovered waveform structure (phases × 16 grey levels) and calibrated on
the two points the old hand-tuned model carried. It exists so the scheduler
can be exercised — ghosting accumulates, a full refresh clears it — and it
is **not** a physical simulation. Its timing
(`full_refresh_ms = 1200`) is a placeholder, not a measurement: do not quote
it as a panel characteristic.

*Updated 2026-11-11 (`E-303`):* the placeholder used to be **three** numbers
— 1200, 180 and 90 — which said a partial refresh is six times faster than a
full one. That is true of E Ink panels in general and **false of this board**:
the full and the partial refresh read the **same** waveform row (`0xD1`, 54
phases at 22 °C, `E-280`, `E-298`), so they run the same number of phases and
cost the same; the fast monochrome pass reads the default row and runs **ten**
phases. **⇒ the estimate is now one anchor shaped by the phase counts the
plan actually runs**, so the *relation* between the modes is the board's own
even before the price of a phase is measured. The absolute number is still a
placeholder — and says so.

*Updated 2026-11-11:* the measurement that would replace those placeholders
was **blocked on the kernel's own clock**, and the reason was measured, not
guessed: the kernel's delay was a **calibrated spin** (the factory's "13
iterations per microsecond", times a safety factor of 16), and on this CPU
that spin was **~208× too long** — on the eighth image's boot a **40 ms**
pause took **8.3 s**, and the bring-up spent ~72 s of a 100 s boot in spin
loops. A refresh duration measured then would have been a measurement of our
own calibration error.

*Updated 2026-11-11 (later, `E-295`):* **the clock exists now**, and the
block is gone. The kernel measures the board's **timer 3** against the
console's bit rate (`research/boot/CLOCK.md`), the delays go through it, and
the refresh's duration is measured **between the `GO` word and the frame-done
bit** — the interval the driver was already waiting out, which is the
panel's own work. The console prints `refresh=<ms> ms` and
`per-phase=<ms> ms over <n> phases`; without a clock it prints
`refresh=unmeasured`, because a zero would be a claim and an absence is not.

*Updated 2026-11-11 (`E-306`):* the placeholder's **absolute** is no longer a
typed-in number either. The panel's own datasheet states its **declared**
refresh rate — **85 Hz** (E Ink's `ED060SCE` §8-1) — and the waveform's
phases are applied at that rate, so the estimate is now the plan's **own
phase count** over the panel's **own rate**, scaled by the **driven area**
(the EBC is given one x/y/w/h window): a full refresh on this board is
**635 ms**, a quarter-panel partial **158 ms**, the fast monochrome pass
(ten phases) **117 ms**. That is a **prediction from a published rate**, and
the tools say so in words (`estimated time : 635 ms (a prediction from the
panel's declared 85 Hz — …)`). It is **falsifiable**: the board's own
measurement (`E-295`) confirms or refutes it, and wins.

**What is still missing is the number, not the mechanism:** the book has
been hung in `EXCEPTION_HALT` since 2026-11-11 03:00, so the price of a
phase has never been read off the glass. Until it is, the simulator's
duration is the panel's **declared rate** turned into a prediction — and
every tool says so in words
(`estimated time : 635 ms (a prediction from the panel's declared 85 Hz — …)`).
The measured price lives in one place
(`texet_platform_rk29::waveform::measured_phase()`) with its provenance
beside it, and it is `None` until the panel is measured.

*Updated 2026-12-07 (`board51-waveform`):* **the interval is measured now, and
it does not yet settle the price of a phase.** The board's own console reports
`refresh=28676 ms` over **54 phases** and prints `per-phase=531 ms`. That is a
real measurement of the interval between `panel: frame start` and
`panel: frame done`, and it **contradicts the 635 ms prediction by 45×**.

What it does **not** establish: that a phase costs 531 ms **on the glass**. The
interval is what *our* driver waited — the EBC's frame-done bit, polled through
the kernel's own clock — so the 28.7 s could be the panel's cadence, our wait's
granularity, or a per-phase settle the driver inserts. `measured_phase()`
therefore stays `None`: printing 531 ms as the panel's price would be exactly
the mistake this file exists to prevent (a nominal number printed as a measured
one). The next measurement has to be **inside** the frame — the EBC's own
phase/done interrupts counted against the clock — before either number is used
to correct the simulator.

*Updated 2026-11-11 (`E-298`):* the **residue** is in the same state, one
step further along. The residue model is still a **calibration** — three
constants with the right *order* and no measurement behind them — but the
**path to the measurement now exists**: the driver carries the page's
**previous tone** for a differential refresh (the semantics were established
in `E-281`/`E-282`; only the driver was behind), and the panel image drives
a **calibration pattern** whose photograph carries the whole measurement — a
clean ladder of sixteen patches as the calibration, and sixteen inverted
patches whose residual is what the drive left of the old tone. The measured
value goes into `texet_eink_simulator::MEASURED_RESIDUE_PARTIAL` with its
provenance, exactly as the measured per-phase price goes into
`MEASURED_PHASE_MS`; both are `None` until the hardware answers, and every
tool says so in words.

*Updated 2026-11-11 (`E-299`):* **the two residues that the photograph could
not reach are now reached too** — in the same visit. The calibration pattern
is **four stages** instead of one picture, and the panel image drives them
all: the fast monochrome stage (its waveform is a two-level one, so it moves
exactly the clean ladder's black and white patches — `moved=26600/480000`),
the full stage, and the differential stage. Each of the three leaves the
glass in the state its **own** photograph needs, and the experiment waits
120 s between them so the camera has a window. The measured values go into
`MEASURED_RESIDUE_PARTIAL`, `MEASURED_RESIDUE_FULL` and
`MEASURED_RESIDUE_FAST_MONO`, each with its provenance, and
`GhostingModel::residue_is_measured(mode)` says which one is a measurement
and which is still the project's own calibration.

⇒ **the residue model is one visit and three photographs away from being a
measurement** — and the order protects the number worth the most: the
partial stage is driven **last**, and the glass keeps its state, so a
photograph taken late still measures it.

**What the photographs still do not settle:** what the **two codes** mean
(which polarity darkens) and the **per-phase amplitudes** — the table's
balance counts codes, and a waveform whose effect lives in the amplitudes is
invisible to it (`E-282`). The photograph measures the *outcome*, which is
why it is the measurement and the balance is not.

*Updated 2026-11-11 (`E-307`):* the balance is now a **number per pair**, not
a bit — the drive's **length** in pulses, pinned for the three modes the
compositor drives and re-measured from the artefact whenever it is present.
Across the **sixteen pairs the residual experiment measures** the board's own
table pushes with anything from **two** pulses to **twenty-one**, so the
simulator's **one constant per mode** stands against a drive whose length
differs tenfold. ⇒ the photograph is now a **test** of the model, not only a
source for it: the plan carries the model's predicted tone for every
measured patch, the reader compares, and a disagreement says out loud that the
residue is **not** one constant for this panel — the table then says how hard
each pair was pushed, and the model can be given a per-pair residue. What
stays unknown is the same as before: the codes' meaning and the amplitudes.

*Updated 2026-11-04:* the **per-mode phase counts are no longer
`BLOCKED_HARDWARE`** — they were read out of the recovered OEM waveform
blob, which decodes completely: path 1 runs 101…75 phases, paths 2 and 3
119…51, path 4 49…18, the default path 22…10. What is still a placeholder
is the *duration* of a phase: the counts are real, the milliseconds are
not.

*Updated 2026-11-09 (`E-209`):* those numbers came from the **OEM reference
file — a panel of the wrong geometry (the 1024-pixel-wide family)**, not this
board's. **This board's own container was
recovered** (38 680 bytes, CRC `0x054AB46B` verified) and it names the panel
`ED060SCET1` (600×800 portrait). Its phase counts **replaced** the OEM's in
`crates/platform-rk29/src/waveform.rs` → `VENDOR_PHASE_COUNTS`: path 1 runs
119…73 phases, path 2 119…51, path 4 49…15, the default path 22…10 — and
**path 3 is empty** (every band declares 0 phases), so the mode that reads it
(`EPD_PART_GLD16`) has no waveform on this board at all. The placeholder that
remains is still the *duration* of a phase.

*Updated 2026-11-08 (`E-193`):* **the phase count must not be compared across
waveform families.** The driver's dispatch puts the compositor's *full*
refresh (`EPD_FULL_GC16`, mode 2) on the **default** table (20 phases at 3 °C,
10 at 22 °C; 22 is the count of the coldest band, 0…2 °C) and its *partial*
refresh (`EPD_PART_GC16`, mode 7) on the `0xD1`
table (85 at 3 °C, 54 at 22 °C; 119 is its coldest band's count) — so the model
as written claims a full
refresh leaves **more** residual than a partial one. The numbers are measured
and the dispatch is verified; what is wrong is the *comparison*: the phase
count is a property of a vendor waveform table, not an aggressiveness scale,
and `residue = floor + span / phases` is only meaningful **within one
family**. The simulator's ghosting figures are therefore usable for
"does this refresh clear the residue" inside a family, and **not** for
comparing a full update with a partial one across families. The stale row
labels that produced the confusion (the copy index mistaken for the mode id)
were corrected in `crates/platform-rk29/src/waveform.rs`.

*Updated 2026-11-10:* **the model was rewritten, because the comparison was
the defect.** The residue now belongs to the **refresh mode** — the intent,
and with it the waveform family the mode reads — and the phase count refines
it **within that mode's own family** (`residue × reference / phases`, the
reference being that family's own count at 22 °C). So a full refresh leaves
`0.02`, a partial `0.10` and a fast monochrome drive `0.55` — the order is
the model's point, the values are **not** measurements (the two legacy
anchors are kept; the partial's is the geometric mean of them). A colder
panel runs more phases and lands cleaner, and **no family's count is ever
compared with another's**. The model also stopped claiming things it cannot:
the fast monochrome pass (`EPD_A2`) is now **two-level** — its waveform
asks for black or white, so a grey target is quantised before it is driven —
and the glass's content is readable through
`PanelBackend::visible_content`, so a caller can *measure* the residual
image instead of guessing at it.

*Updated 2026-11-10 (`E-280`):* **the order now has a structural basis, and
the firmware's mode choice changed with it.** The board's own waveform tables
were measured for the first time — not how many phases they run, but **what
they drive**: the `0x111` default row drives **two of the sixteen** grey
levels (black and white), and the `0xD1` GC16 row drives **all sixteen**. The
compositor's *full* refresh used to read the default row — a two-level
waveform, out of which a black pixel gets **no drive code at all** under the
driver's own lane array — so it could not show grey, let alone clean the
panel. The full refresh now reads the sixteen-level row
(`EPD_FULL_GL16`, mode 3), the partial keeps the same row (mode 7) and the
fast monochrome pass keeps the two-level one (mode 12), which is what
`EPD_A2` is for. In the simulator, the two-level property is **read out of
the board's table** rather than assumed from the mode's name, and the full
and partial refreshes are one family — so what separates them is **how much
of the panel was driven**, not a third unrelated constant.

⚠ **The lane array is still a simplification.** The driver builds it from
zeros because the factory derives it (`E-143`) and because the RST row's
table is a broadcast (`E-141`). The tables the compositor drives are **not**
broadcasts, so the zero lane array is a property of the test fixture and not
a promise about the codes — and what the DSP *means* by the two codes is
still `UNKNOWN`.

*Updated 2026-11-10 (`E-281`, `E-282`):* **the model now asks the board's own
tables which pixels a refresh moves.** The tables are indexed by (target
grey, the pixel's *current tone*), and the imbalance of the two polarities
says where the drive cancels out — on the diagonal of the GC16 row, and
everywhere but the two binary flips in the two-level row. So the simulator
keeps the page's previous tones (the source buffer the driver carries, the
lane array) and a pixel the waveform leaves alone **keeps its tone, ghost
included**: a partial refresh leaves the ghost of an unchanged pixel behind,
and the fast monochrome pass flips only what changed. The full refresh is
the one that has to clean, so it drives every pixel as if it were at the far
end of the scale — the strongest drive the table has for that target.

⚠ **Two things the new model does not settle.** The **balance** is measured
as the *count* of the two polarities; the amplitude of each phase is the
DSP's business, so a waveform whose effect lives in the amplitudes is
invisible to the measure — the RST row (mode 5) balances out everywhere
although it is a broadcast that resets the panel. And the **absolute**
residue a drive leaves is still a calibration: `0.02` for a strong drive,
`0.10` for a differential one, and the fast monochrome anchor moved from
`0.55` to `0.02` because its premise — a single-phase drive — was measured
and found false (this board's `EPD_A2` runs ten phases, nine of them
pushing one way).

⚠ **The plan still does not see the residual image, on purpose.** The device
refreshes the framebuffer's changed region — the glass cannot be read back —
so a simulator that planned against the residual would predict a **different**
refresh than the book performs. The residual belongs in the picture, not in
the plan (`crates/eink-compositor`, `the_plan_ignores_the_residual_image`).

*Updated 2026-11-10:* the preview's layout is now the **book's**: the margin
is **our** reader's own margin (24 px, `ReaderSettings::default`), not the
preview's 8 — so `pages` and `region` are the numbers the book produces.
`--margin` tightens it when a denser preview is wanted. (The **factory**
reader's own margin is 32 px, `research/simulator/factory-reader-resources.json`;
the preview follows *our* reader, which is the one the kernel draws with.)

*Updated 2026-11-12:* the preview's **page area** is now the device's too. It
used to lay the book out over the whole 600×800 panel, while the device lays
it out in the reader screen's page panel — 584×736 at (8,56), below the 48 px
system header. The preview's column was 16 px wider, so the lines broke
differently and a page held one line more (measured on the same document: 18
text lines against 17). The preview now takes the rectangle from the
interface model — the same one the device takes it from — so it cannot drift
apart, and the rectangle is pinned by a test (`E-348`).

---

## 5. Document format coverage

| Format | State |
|---|---|
| TXT | Working |
| Markdown | Working — a deliberate CommonMark subset (headings, paragraphs, lists, fenced code, quotes, rules, inline emphasis/strong/code/link) |
| JSON | Working — a minimal parser with an explicit nesting limit; the block mapping is simple and documented |
| EPUB | **Working (2026-10-31)** — a bounded pipeline in `crates/document-formats/src/epub/`: ZIP reader (stored + raw-DEFLATE, pinned against zlib reference vectors), minimal XML pull-parser, OPF (title/creator/language/manifest/spine) and an XHTML subset (headings, paragraphs, lists, quotes, em/strong/code, img/hr) → DocumentIR. Not supported: DRM, CSS, images rendering, NCX/nav page lists, exotic XHTML. Verified against a real deflate-compressed fixture. |
| FB2 | **Working** — an XML parser with `windows-1251` decoding, nested sections and the paragraph/emphasis model → DocumentIR. Not supported: binary attachments, exotic entities. |
| CSV | **Working** — RFC 4180, bounded, in the adversarial suite; the first format to use the real table layout. |
| PNG | **Working** — all colour types → the panel's 4 bpp grey, alpha over the white paper; Adam7 is refused with a clear error; reuses the EPUB inflate. |
| JPEG | **Working (2026-11-12)** — a hand-written **baseline** decoder (SOF0: Huffman, dequantisation, the inverse transform, the zig-zag, restart markers) in `crates/document-formats/src/jpeg.rs`; progressive, arithmetic-coded and 12-bit files are **refused** with a clear error rather than decoded wrongly; the chroma planes are decoded (the entropy stream needs them in step) and dropped, because the panel is grey. A JPEG is a **fixed-layout** document — the page *is* the picture's pixels. Checked against the **system's own decoder** (CoreGraphics), constant by constant and pixel by pixel (`E-342`). |
| DOCX | **Working (2026-11-05)** — a bounded pipeline in `crates/document-formats/src/docx.rs`: the same ZIP reader and XML pull-parser the EPUB path uses, pointed at `word/document.xml`. Paragraphs, headings (resolved through `word/styles.xml` by style id *and* by outline level), bullet and numbered lists (distinguished through `word/numbering.xml`), tables and run emphasis. Not supported: tracked changes, text boxes, equations, and the old binary `.doc`, which is a different format and not a ZIP. |
| ODT | **Working (2026-12-07)** — a bounded pipeline in `crates/document-formats/src/odt.rs`: the same ZIP reader and XML pull-parser the DOCX path uses, pointed at `content.xml`. Paragraphs, headings (`text:outline-level`, or a `Heading_N` style name), lists (ordered only when the style name says so), tables and emphasis; `meta.xml` gives title, author and language. `styles.xml` is **not** read, so a style matters only when its name says something; images, links and footnotes are not supported. Nested lists are flattened; past the span cap, text joins the last span instead of being dropped. Elements are matched by prefixed names (`text:p`), so a renamed-prefix package reads empty; flat `fodt` is not accepted. |
| HTML | **Working (2026-12-07)** — a tolerant single-pass reader in `crates/document-formats/src/html.rs`, deliberately *not* the XML pull-parser: real pages carry unclosed tags, boolean attributes and markup inside `script`, which an XML parser refuses. Headings, paragraphs, lists (nested lists flattened into the outer one), quotes, `pre`, rules, images, links, tables (colspan honoured, rowspan ignored), inline emphasis, a `windows-1251` sniff over the first 4 KiB with a strict-UTF-8 fallback, and a fixed set of named entities plus numeric ones; unknown entities stay literal. Not supported: CSS, frames, `iframe`, forms, and anything that needs a layout engine. |
| RTF | **Working (2026-12-07)** — a bounded single-pass reader in `crates/document-formats/src/rtf.rs`, deliberately not the XML pull-parser: RTF is a control-word language, and a real file carries font, colour and stylesheet tables before a single paragraph. Paragraphs, soft breaks, inline bold/italic/underline, the three text encodings it carries (ASCII, `\'hh` as windows-1251 under `\ansicpg1251` and latin-1 otherwise, `\uN` unicode with the fallback byte skipped), and `\title`/`\author`/`\lang` properties. Headers/footers and `\*`-destinations (generator strings, comments) are skipped wholesale. **Tables are read** (2026-12-07): a row is opened by `\trowd`, its column count is the number of `\cellx` words, `\cell` closes a cell and `\row` the row, and the row that carries `\trhdr` becomes the table's header. A file with `\cell` but no row definition still reads as prose — the fallback is exactly the old behaviour — and text inside a row never leaks into the paragraphs around it. What is **not** read: the `\cellx` **widths** (the columns are laid out equally — the document model carries no column widths yet) and cell borders or shading. **Lists are read too** (2026-12-07): a list item carries its marker in its own `{\listtext …}` group just before the paragraph, and the reader captures that group instead of skipping it. A marker whose first character is a digit is a numbered item, anything else a bullet — which is what makes LibreOffice's symbol-font bullets (`\u-3947`) come out as an unordered list rather than as prose. Consecutive items of the same kind join one `Block::List`, and a change of kind starts a new one. Not read: the **nesting level** (a sub-list's items arrive in the same flat list), the markers' own font (the layout draws its own bullet or number), and `\listtable` — so a **numbered** list whose marker the writer emits as a symbol glyph reads as bullets. This project's own fixture is exactly that case: all four of its items carry the same glyph, and the two "numbered" ones come out as bulleted items. The text is right; the kind of the marker on those two is the writer's, not the document's. |
| PDF, DOC, XLS, XLSX | Not implemented. The IR and renderer interfaces exist for them; the parsers do not. |

Fixed-layout formats (PDF) are deliberately *not* routed through the reflowable
DocumentIR — see ADR 0003. Their renderer does not exist yet.

**A picture is now scaled to the page — and what it costs is said here.**
Both picture formats are *fixed-layout*: the page **is** the picture's pixels,
so it goes onto the glass without another pass. Since 2026-11-12 the reader
**fits** the picture to the page instead of putting it in the corner: the whole
page is used, the aspect ratio is kept and the picture is centred in what is
left (`crates/text-layout/src/lib.rs`, `fit_rect`). The raster **samples** it
there — a triangle filter in integer arithmetic, so an enlargement
interpolates between the neighbours and a reduction averages instead of
aliasing (`crates/eink-raster/src/lib.rs`, `E-344`).

What this costs, said plainly:

* the picture's own size no longer reaches the glass pixel for pixel — it is
  resampled, so a hard edge becomes a ramp of one destination pixel and the
  panel's **sixteen** levels quantise it into visible steps. That is the
  panel's own depth, not a defect, but on a synthetic test picture with hard
  edges it looks like a staircase;
* a picture is **never enlarged beyond the page**, and it is never cropped
  either: the whole picture is always visible;
* the source is resampled in the panel's **four-bit** grey, so the picture is
  quantised before it is scaled — the panel has no more levels to give.

The renderer's contract is unchanged (ADR 0003): a fixed-layout document still
keeps its own page, and a **text** page keeps its own geometry — only a
picture page is fitted to the page area.

**⇒ how far the outside checks reach (2026-11-12).** Three things in the
parsers are now checked against an implementation nobody here wrote: the
**JPEG** decoder against the system's own (`CoreGraphics`, `E-342`), the
**DEFLATE** reader against **zlib's** published vectors, and the
**Windows-1251** table against **Python's own codec**
(`scripts/check-cp1251-reference.py`, `E-347`). Everything else — the ZIP
container, the XML pull-parser, the OPF/XHTML mapping, DOCX's styles and
numbering, CSV, JSON, Markdown — is still checked against **ourselves**: the
test and the code share one implementation, so a wrong constant inside that
implementation is invisible to them. "The tests pass" is not the claim here;
"the test **can** fail" is. The next parser to deserve an outside oracle is
the XML pull-parser: a second, independent XML reader would see what ours
misses.

---

## 6. Typography

The face is a **bitmap subset of DejaVu Sans Mono 12 px**, renamed "Texet
Mono" (`docs/THIRD-PARTY-LICENSES.md`), covering ASCII, Latin-1, **Cyrillic**
and the typographic marks the document formats emit (dashes, quotes, the
bullet, the ellipsis, the euro sign, the **rouble sign** and the numero
sign). It replaced a Menlo-based ASCII-only face that drew every Russian
letter as a box — on a reader whose formats, search and encodings are all
Cyrillic-aware.

**The panel is sixteen-level grey — and the text now uses all of them.**
The driver's own frame format is **4 bits per pixel** (`PixelFormat::Gray4`,
greys 0…15 packed four to a word), and the `0xD1` waveform row the
compositor's full and partial refreshes use drives **all sixteen levels**
(`crates/platform-rk29/src/mode.rs`, `E-280`). The owner's photographs of the
device agree: the library screen shows grey-shaded covers, and the bare
panel shows a continuous-tone picture.

*Updated 2026-12-02:* **our text is anti-aliased now.** The face carries a
pre-generated 4-bit coverage atlas at every scale the reader uses — the
body sizes 1–4 and the heading sizes 6 and 8 (`font_aa.rs` +
`font_aa.bin`, generated from the same sha-pinned TTF by
`tools/gen-font-aa.py`), and the rasteriser blends each glyph's coverage
between the background and the ink on the panel's own sixteen levels. A
picture on the same page (`DrawOp::Image`) still reaches the glass as real
tones; the difference is that a letter now uses the same levels. The bitmap
table remains the **metric** source — coverage is clipped to the advance it
reserved — so pagination did not move. A scale outside that set (an
arbitrary future size) falls back to the bitmap face; the reader never asks
for one.

The console's `THRESHOLD` and `DITHER` view modes are **not** the panel
being two-level: they model how a grey target is driven by the
**two-level** waveform (`0x111`, mode 12 `EPD_A2`) — the fast monochrome
path. `GRAYSCALE` is the faithful view of the sixteen-level path.

This is also why the golden corpus is compared with **zero** tolerance: the
renderer is fully deterministic (a fixed bitmap face with a fixed coverage
atlas, integer metrics, no floating point), so any differing pixel is a real
change.

**Bold is a thickened stroke, not a heavier face.** A bitmap face has no bold
weight to draw, so a bold run is the **same glyph with its strokes thickened
by one base pixel** — a *fake bold*, which is what the factory reader does
(`Paint.setFakeBoldText(true)`,
`research/simulator/FACTORY-READER-RESOURCES.md` §4.3). It used to be a
**no-op**: the cell was filled with the opposite tone and the glyph was
drawn in the ink, which on a white page is exactly the plain text, byte for
byte — and the test that pinned it only asked for "some black and some
white", which every page has (`E-285`). The **knock-out** that replaced the
no-op — the glyph in white inside a filled black cell — was legible only
under a magnifier: a word became one solid black band, and at the body's
scale a Russian word was a blob (`E-334`). The test now asks for the bold frame to *differ* from the plain one, to
**never lighten** a stroke, to carry more ink in total, and to keep the
letter's counter — with anti-aliasing, the extra ink can be a partial pixel,
so the sum of coverage is the honest measure.

What is still missing:

* **It is a bitmap with six rasterised scales.** The body sizes 1–4 and
  the heading sizes 6 and 8 each have a real anti-aliased atlas, rendered
  from the outline at 12 × scale pixels. The text size is therefore still an
  *integer scale*, not a smooth slider — there is no glyph between the
  steps.
* **The face has grey levels now**, at every scale the reader uses: the
  text uses the panel's sixteen tones. The factory reader has always
  anti-aliased (`E-288`: its profile
  sets the preference to `true`, and all 29 shipped faces are outline
  fonts), so this closes a known difference rather than measuring one: the
  remaining gap is the face and the metrics, not the edges.
* **Our typography is not the factory's**, and the factory's numbers are
  known (`research/simulator/factory-reader-resources.json`, all `VERIFIED`):

  | | the factory reader | ours |
  |---|---|---|
  | body text | **29 px**, a scalable outline face (default family *Serif*) | an **integer scale** of a 12 px bitmap face |
  | margins | **32 px** | 24 px |
  | line box | the face's own `descent − ascent + leading` | the face's cell height plus a fixed 4 px leading |
  | page indicator | `"%d/%d"` | none |
  | anti-aliasing | on | on, at every scale the reader uses |

  **⇒ the simulator predicts *our* reader exactly** — it runs the same
  renderer crate the kernel does, so a page in the preview is the page our
  device would draw — and **not** the factory reader's page. That is a
  deliberate boundary, not a silent one: the numbers above say exactly how
  far the two are apart, and the seam where a scalable face would go is
  named (a `TextMeasurer` and a glyph source).
* **No shaping and no kerning**, so Latin, Cyrillic and mixed-script text
  all use the same naive advance. Nothing in the pipeline needs more yet.
* **No hinting**, so the small sizes are not optically optimised.
* **The rouble sign was missing** until 2026-11-10: it came out as the
  fallback box in every Russian price. It is in the face now, and the face
  is regenerated from the **sha-pinned** DejaVu release by
  `tools/gen-font.py`, which reproduces the committed table byte for byte —
  so a coverage change is a reviewable diff, not a mystery.

The rasteriser is the seam where a scalable face would go: a `TextMeasurer`
and a glyph source are the only two things that would change.

---

**Not done (2026-12-02).** Hyphenation and justification: both are named in
`docs/PRODUCT-ROADMAP.md` Phase 3, and neither is implemented. Hyphenation
needs a pattern set, and every Russian set in circulation carries its own
licence (the classic ru patterns are LPPL 1.2+, and LibreOffice's Russian set
has no named licence at all) — a decision for the owner, not a silent import.
The facts are written down in `research/typography/HYPHENATION-SOURCES.md`. Justification without hyphenation produces rivers in a narrow
column, so it waits for the same decision. What *is* done: anti-aliased text
at every scale, first-line rules for headings, lists and quotes, a paragraph
that does not end on a line of one word (C-34), and a heading that keeps its
first lines with it rather than being stranded at the foot of a page (C-38).

## 7. Media

* `crates/media-core` defines the pipeline and a mock backend. **No decoder
  is implemented.**
* Hardware video decode is **confirmed at source level** (2026-10-31): the
  RK29xx VCODEC window holds Hantro VEPU/VDPU cores with H.264/VP8 decode;
  see `research/media/RK29-VPU-REVERSE.md`. No bare-metal decoder exists.
* Software AV1/H.264 on a single Cortex-A8 is not assumed to be feasible in
  real time; the honest assessment and the reduced-mode options are in
  `research/media/AV1-FEASIBILITY.md`.
* The `PlaybackPolicy` defaults are deliberately pessimistic (2 fps, frame
  dropping, 400 ms minimum panel interval).

---

## 8. Networking

* `crates/network-core` provides the device trait, a loopback device and the
  capability/tiling logic. **There is no TCP/IP stack and no Wi-Fi driver.**
* The streaming protocol (`crates/streaming-protocol`) is a wire format with
  an encoder, a decoder and validation — it has been exercised host-side
  only.
* The full-screen frame at 4 bits per pixel is 240 KiB, which exceeds the
  per-message payload budget, so frames must be **tiled**. The tiling helper
  exists and is tested, and the **sender exists too** — `crates/remote-render`
  tiles a frame to the device's own budget and pushes the rectangles as
  rectangle updates over a `NetworkDevice`, and the receiver parses them off
  the wire and assembles them back into a frame. The round trip is
  byte-identical. What does **not** exist is a **real network device**: the
  loopback's 2 KiB frame limit was the binding constraint in the tests, so the
  tiling budget has never been checked against the actual link.

---

## 9. The desktop companion

Tauri v2 + Svelte 5 (runes) + TypeScript. It is a development console: it
calls the same domain crates as the firmware and must never be imported by
firmware code.

The **native shell runs** — it was launched and screenshotted on 2026-11-04
(`BACKEND: LIVE`, the 600×800 preview drawing a real page through the real
paginator, rasteriser and scheduler). Getting there took fixing three
things that had never been exercised: there was no binary target at all, the
bundle identifier carried a space, and the backend resolved the repository
root one directory too high, so the native shell offered no documents and
drew a blank panel while the browser (which serves the mock) looked fine.
That last one is now pinned by a test.

What is *still* unverified is the console's own behaviour on hardware: it
simulates the panel, so every timing it reports is the scheduler's
placeholder policy, not the panel's. See
`apps/desktop-companion/README.md` for the exact state.

### 9.1 The session glass is a model of a glass, not a measurement of one

The console now keeps **one** panel for the whole session
(`apps/desktop-companion/src-tauri/src/lib.rs`, `SessionPanel`), so the ghost
accumulates the way the device's does: the second refresh is planned against
what the driver last wrote, while the glass keeps what the refresh actually
left. That makes the ghosting simulation real — but it makes it a **model of
the model's own residue curve**, and the limits of §4 apply to it in full:

* the residue a refresh leaves is the **calibration** (`0.02` / `0.10` /
  `0.02`), not a measurement — the *shape* comes from the board's own tables
  (`E-282`), the absolute value does not;
* which pixels a refresh moves is the board's own table's answer (`E-282`),
  but the **amplitudes** behind the codes are `UNKNOWN`, and a waveform
  whose effect lives in the amplitudes is invisible to a count of codes;
* the glass is the **model's** glass: it is not read back from a panel, and
  the companion has no idea what a real teXet screen shows after three page
  turns.

What the session glass *does* buy is the thing the mission asks for: a
**sequence** of updates and its visible consequence, on the host, without a
device.

### 9.2 The data volume is arithmetic, not a measurement of the board's heap

The console now prints what a refresh costs **in memory**: the drive codes
(one byte per source word, per phase), the source window and the lane array
(`E-283`). Those numbers are the device's own arithmetic — the same function
the kernel takes its refusal threshold from — but they are **not** a
measurement of the board running out of memory: the heap's size and its
bump allocator are the kernel's own configuration, and what the controller
does with the staged buffer is `UNKNOWN`.

### 9.3 The exported frames are frames of the model

The export writes the **glass** and the **target** as PGM files into
`~/.texet/frames/` (`TEXET_FRAMES_DIR` overrides the directory). They are the
two pictures the console works with, unchanged — useful as **test frames**
for comparing a run against the golden frames the compositor is checked
against (`crates/eink-simulator/tests/golden_frames.rs`). They are frames of
the *model*: the target is the reader's real screen, the glass is the model's
idea of a panel.

### 9.4 The register map shows bytes, not meanings

The console's **REGISTERS** view shows the EBC's register map: 18 registers,
their addresses, when the factory writes each of them, and the 31 writes our
own driver makes. What it shows is **the project's own knowledge**, and two
things in it are not what a reader may take them for:

* **the bits' meanings are still unknown.** The offsets, the values and the
  moments are `VERIFIED` — they are read off the factory kernel's own
  instructions — but what bit 27 of `0x08` or bit 0 of `0x00` *do* is
  `UNKNOWN`. The rows marked `INFERRED` are exactly those where the bytes are
  known and the fields are not (`0x0C`…`0x1C`, `0x20`, `0x2C`…`0x38`);
* **the map is not a capture.** The sequence the console shows is the
  *driver's* recording, pinned in `tests/golden/panel-sequence.txt` — what
  our code writes, not what the board was seen writing. No byte of the
  factory's sequence has been read off the controller on the physical board;
  that remains `BLOCKED_HARDWARE`.

The map's **absences** are deliberate (ADR 0009): an offset nobody has
verified does not appear. The border registers are the one exception, and
they are named on purpose — the factory's function that clears them exists
but is never called, and a map that hid them would hide that difference too.

### 9.5 The IMAGES view shows what is *prepared*, not what is *on the board*

The console's **IMAGES** view lists the prepared board images: what each one
is for, its status, the voltage it carries **and whether that voltage was
measured**, the source it was built from, and the files it describes. What it
does **not** show is the board's own flash:

* **the list is the project's record, not the device.** The manifest
  (`research/device/prepared-images.json`) says which images this project has
  built; nothing here reads the NAND back, so an image that is on the device
  but not in the manifest does not appear, and an image in the manifest that
  was never written still does. The **status** field is the record's word, and
  it is the owner's hands that make it true; *(corrected 2026-11-12,
  `E-352`: since that day it is the **agent's** hands — the write and its
  approval are the agent's, under the standing authorisation in
  `research/device/write-authorisation.json` — so the record's word is made
  true by the write itself, and the read-back that follows it is what makes
  the record trustworthy)*;
* **the voltage in an image is a compile-time constant**, not a reading. The
  project's own candidate is **1500 mV** (`E-252`, `E-261`, `E-304`) — the
  **unconfirmed** default, and the probe's whole job is to measure the real
  one. The archived probes still carry the older **4700 mV** candidate,
  which is **outside** the range the glass may be driven with (−2.5 … −0.3 V
  — E Ink's ED060 family datasheet, §6.2 "Panel DC characteristics"), and a
  **panel-driving** image is now refused at compile time outside 300 … 2500
  mV — `scripts/build-board-image.sh` refuses the same build before it
  starts. The eighth image will carry a **measured** voltage, and only then
  does the panel get excited;
* **the console does not re-hash the archives.** The gate's check
  (`scripts/check-prepared-images.py`) and the write's preflight do that, in
  Python, where the hashing already is — so the "the file on the disk is the
  one the stamp names" property is machine-checked rather than displayed. The
  view says *whether the file is there*, not *whether it is the right file*.

---

## 10. Things that are deliberately not built yet

To keep the first vertical slice honest, the following were *not* added
because nothing depends on them yet: a VFS, IPC, the rest of a widget
toolkit (its first primitives are in `crates/ui-kit`), a font cache, a full
TCP stack, a GPU driver.

(The **refresh scheduler** is *not* in that list: it is the centre of
`crates/eink-core` — `SchedulerPolicy`, `RefreshPlan`, the failure path to a
safe state — and it is driven by the compositor and measured by the benchmark
suite.)

Adding them before there is a working path would have produced architecture
without evidence.

### 10.1 The book comes from RAM, not from the NAND

The reader is real — `crates/ram-fs` is the bounded store, `crates/reader-app`
is the application, and the kernel opens a book, paginates it at the panel's
geometry and drives the EBC with the page (`scripts/run-qemu-smoke.sh`
asserts the numbers). What it is *not* is a **flash** reader:

* the store is RAM, and the card it fills from is an **image inside the
  kernel binary** (`assets/card.img`, built by `scripts/make-card.py` from
  `assets/card/`) — a sample, not a library, and not a card in a slot;
* a read-only NAND driver (`NandReader`) exists but is not yet integrated into the kernel's VFS; the RK2906 command set is partially understood but ECC is unknown, and writing to the flash is forbidden by the mission rules anyway;
* a read-only **FAT32 reader** exists (`crates/fat32`, 2026-12-02): it mounts a volume from a
  `BlockDevice`, lists 8.3 and long names, and reads a file's chain — with the FAT read
  once, a directory capped at 1 MiB, a file at 32 MiB, and a loop refused by Floyd's
  tortoise and hare before its bytes are trusted. Its tests build a synthetic image on the
  host. What it has never done is read a real card: no SD host driver is connected, the
  slot's physical presence is still `UNKNOWN` (C-09), and a stale long-name checksum falls
  back to the 8.3 name rather than being trusted;
* the card can be **written** on the host (`crates/fat32/src/write.rs`: create, replace, rename,
  free, flush — under an 8.3 name, in a directory that already exists), which is what the
  state file will use. It has written to an image in RAM and to nothing else: there is no
  directory creation, no long-name writing, no SD host, and the board's card is a constant in
  the program;
* the reader's **memory is saved to the card on the host** (`crates/reader-app/src/persist.rs`:
  two slots written alternately, a generation and a checksum per slot, the newest valid one wins),
  which is what makes positions and settings survive a remount. The **kernel saves once, at boot,
  as a probe** — and reads it back off the remounted bytes (C-28) — but it has **no input loop**:
  a reader's own page turn on the board is not saved, and the boot still starts from whatever the
  image holds, which is always a fresh card;
* a **cover** is read, scaled and drawn: an EPUB's cover becomes a 45×60 four-bit thumbnail (EPUB 2
  and EPUB 3, C-32) and the library paints it in the book's row. The repository's card carries one
  the card carries two (an EPUB from `scripts/make-epub.py` and an FB2 from `scripts/make-fb2.py`),
  so the golden Library frame shows both covers. A book whose cover names a binary it does not
  carry simply has none, and a cover that will not decode is no cover;
* a book is shown under the **title its bytes declare**, which costs a whole-document parse at 
  import: a book over 2 MiB keeps its file name as its label, and a book that was never imported
  (or was refused for room) has no title at all;
* the **card scan** has a host number and no device number: `import-scan` imports a generated
  100-book card (553 984 bytes) in about 5 ms on this machine (4.35–5.09 across runs), and the gate holds it to the plan's
  10 s. The books are synthetic ~5 KB markdown files and the card is an image in RAM, so the
  scenario measures the storage path's shape, not a real library's parse cost (C-31);
* a **malformed book file** is refused, not fatal (C-36): random buffers and bit-flipped EPUB/FB2/PNG
  copies are in the format crate's tests, and the document parsers return an error where a panic
  would have been easier;
* a **damaged card** is refused or read without a panic (C-35): random images, bit-flipped
  volumes and volumes with whole damaged sectors are in the crate's tests, and the fuzzers assert
  they actually mount and read rather than passing on an empty run;
* a **card that will not mount** is handled by the application — the screen says so and the shelf keeps
  its books — but the board's boot still treats a failure to mount its own compiled-in image as a
  build defect and stops, which is a different case from a card being pulled;
* the **Files screen** browses the tree the import recorded (Settings → CARD), but it is a
  **snapshot**: a card changed after the boot is not re-read until the next import, and there
  is no refresh action yet;
* the application can **fill its shelf from a card image**: `ReaderApp::import_card` mounts the
  image, walks four directories deep, keeps the reflowable documents, skips dot-files and
  pictures, and copies what the bounded store will take (reporting the rest as refused). What
  it has not done is read a card out of a slot — the image comes from memory, because there is
  no SD host driver to ask;
* a book is opened **whole**, so the whole document is in memory at once.
  That is the right shape for the formats the project reads (they are all
  bounded by the parsers), and it is the shape the NAND driver will have to
  change when one arrives;
* the reader's memory (`crates/reader-state`) is in RAM too, so the position
  is lost across a power cycle.

None of this is a claim that the device stores books. It is a claim that
everything *above* the flash — parse, paginate, find, draw — works on bare
metal.
