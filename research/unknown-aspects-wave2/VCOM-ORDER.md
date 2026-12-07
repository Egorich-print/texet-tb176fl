# The VCOM rail in the panel's power path: the factory's order, and the voltage that stays unknown
# teXet TB-176FL — wave 2

Status: **research-grade, evidence-backed**. Nothing was flashed, no device
was touched, no factory image was modified.

Confidence labels follow `research/EVIDENCE-INDEX.md`: `VERIFIED` for bytes
read directly out of the recovered factory kernel, `CORROBORATED` where an
external datasheet confirms them, `INFERRED` where the code implies but does
not prove a value, and `UNKNOWN` where the fact cannot be settled without the
device, its schematic, or a measurement.

Companion documents: `research/unknown-aspects-wave2/VCOM-RAIL.md` (the rail's
own register-level behaviour), `research/unknown-aspects-wave2/TPS65185-REGS.md`
(the register residues), `research/unknown-aspects/TPS65185-POWER-CHAIN.md` (the
power chain), `research/eink/wave3/EBC-BRINGUP.md` (the panel's own
bring-up), `research/eink/wave3/EBC-IMAGE-BUFFER.md` (the frame's address).

---

## 1. Sources and how to read the offsets

The source is the recovered factory kernel
`research/device/rkflashtool/kernel-from-device.bin` (sha256 `8d4c01a8…`,
5 339 176 bytes — byte-identical to the `kernel_0.Image` the tools carve out
of `teXet_TB-176FL_firmware_v1.0.img`).

Every offset in this note is a **kernel-file offset**. The virtual address of
a function is `offset + 0xC0408000` (`research/kernel/BOARD-CONFIG.md` §1,
measured, not assumed).

---

## 2. The factory's order, read out of the binary

The panel's power path is `ebc_power_set` (file `0x19D18C`, VA `0xC05A518C`).
Its argument is the state (`mov r5, r1` at file `0x19D19C`); `cmp r5, #0` at
file `0x19D1D4` branches to the power-off path at file `0x19D334`, and falls
through to the power-up path otherwise.

### 2.1 Power **up** — the rail first

| # | what | file |
|---|---|---|
| 1 | `bl is_use_tps85185()` | `0x19D1FC` |
| 2 | `is_use_tps85185` is `mov r0, #1; bx lr` — **always 1** on this board | `0x19D538` |
| 3 | `mov r0, #1` — the "on" argument | `0x19D20C` |
| 4 | **`bl tps65185_power_set`** — the rail comes up (ENABLE `0x20`, then `0xAF`) | `0x19D244` |
| 5 | the board's own ops table is at `[r4 + 0x144]`; its slot `+0x08` is loaded | `0x19D248`, `0x19D250` |
| 6 | **`blx r3`** — the board's `power_on` hook | `0x19D32C` → `0x40094` |

The ops table is a table of board hooks at file `0x4E5440` (VA `0xC08ED440`):
slot `+0x08` is `0xC0448094` (file `0x40094`) = the factory's `ebc_power_on`,
and slot `+0x0C` is `0xC0448158` (file `0x40158`) = `ebc_power_off`.

`ebc_power_on` (file `0x40094`) is the panel's own power lines:

| # | what | file |
|---|---|---|
| 1 | the GRF's bus mux: `orr r2, r2, #0xC00000` | `0x400A0` |
| 2 | GPIO **152** (`0x98`, the CABC enable) → direction output, then **high** | `0x400D0`, `0x400DC` |
| 3 | GPIO **209** (`0xD1`, the e-paper VCOM control) → direction output, then **high** | `0x400F8`, `0x40104` |

⇒ **the rail comes up before the panel's power lines.** `VERIFIED`.

### 2.2 Power **down** — the rail first as well

| # | what | file |
|---|---|---|
| 1 | `bl is_use_tps85185()` → 1 | `0x19D344` |
| 2 | `mov r0, r5` — the "off" argument (`r5` is 0) | `0x19D350` |
| 3 | **`bl tps65185_power_set`** — the rail goes down (ENABLE `0x6F`, wait, `0x4F`) | `0x19D354` |
| 4 | the ops table's slot `+0x0C` is loaded | `0x19D358`, `0x19D364` |
| 5 | **`blx r3`** — the board's `power_off` hook | `0x19D370` → `0x40158` |
| 6 | **`bl ebc_clocks_disable`** — the clocks go last | `0x19D378` |

⇒ **the rail goes down before the panel's power lines.** `VERIFIED`.

### 2.3 The clocks

The EBC's bus clock is **not** part of `ebc_power_set`: it is opened in the
frame thread, `bl ebc_clocks_enable` at file `0x19AD74` — i.e. **before** the
whole power sequence — and closed at the very end of it (file `0x19D378`).

### 2.4 The order, in one line

```
up:    clocks → RAIL up → bus mux + panel power lines → frame
down:  RAIL down → bus mux + panel power lines → clocks off
```

The factory is **rail-first in both directions**. `VERIFIED`.

---

## 3. What this kernel does, and where the order is enforced

`firmware/kernel/src/vcom_hw.rs` is the kernel-side module: it owns the RK29
I²C controller behind `i2c-1` (physical `0x2005_4000`), the rail's two pins
on GPIO port 6, and the millisecond delay, and it drives the platform crate's
`Tps65185` with them.

The **order** is enforced in exactly one place —
`vcom_hw::drive_with_rail` — so that the code that runs on the board and the
code the host tests check cannot drift apart:

```
up:    RAIL up → VCOM programmed → clocks + bus mux + panel power lines → frame
down:  RAIL down → panel power lines → clocks off
```

* the **rail is up before the panel's power lines** — as the factory does;
* the **rail is down before them too** — as the factory does;
* the VCOM voltage is programmed **between** the two, because the bias must
  be there before the panel can move at all;
* the panel and the rail go down **whatever the frame did** — a failed frame
  must not leave the high-voltage rail up, and so must a failed bring-up.

⇒ **this kernel's order is the factory's order, on both edges.** The panel
is never left with the high voltage applied while its own supply is already
off.

The host tests that check this are `firmware/kernel/tests/vcom_hw.rs`: they
run the sequence against a recording fake and assert the order
(`rail up → vcom programmed → panel power → frame → rail down → panel power
down`), that a failed frame still takes both down, and that a failed bring-up
still takes the rail down.

### 3.1 The frame's address is physical — unchanged

The EBC reads the frame out of System RAM by DMA, and the address the driver
is given in `REG 0x24` is that buffer's **physical** address. This kernel is
linked at a physical address, so the factory's own `+0xA0000000` conversion
must **not** be applied here (`E-239`,
`research/eink/wave3/EBC-IMAGE-BUFFER.md` §0). Nothing in this change touches
that path: the frame's address is still the heap buffer's own address
(`firmware/kernel/src/display.rs`).

---

## 4. The rule behind the factory's order

`E-252` puts the rule as "the rail must go down before the GPIOs, **or the
panel is left with the high voltage on**". Read as a rule about the
*panel's* high voltage, it is a physical statement: the bias must not still
be applied while the panel's own supply is already off.

**This kernel follows the factory's order on both edges** (§3): the rail is
taken down **before** the panel's power lines move, so the panel is never
left with the bias on and its supply off.

What stays open is not *which* order is used — it is the factory's order —
but whether that order is *safe on this panel*: nothing in the recovered
artefacts settles it, and no capture of the rail collapsing against the
panel's supply exists. The factory's is the only order that has ever run on
this board, and it is the reference. The cost of waiting too long in either
direction is a slower refresh; the cost of the wrong order is a panel that
latches a partial image.

Two facts of the factory's own teardown are settled and are copied here:

* in the normal path the rail is stopped by the **ENABLE** writes alone
  (`0x6F`, then `0x4F`) — GPIO 217 goes low only in the suspend path (file
  `0x40244`);
* the EBC's bus clock is closed **last** (`ebc_clocks_disable`, file
  `0x19D378`).

⚠ **The order is one function** — `vcom_hw::drive_with_rail` — so that it
can be read, changed and checked in one place. The host tests are the
contract: they fail if the order moves.

⇒ the three documents that used to disagree with the code now agree with it:
`research/unknown-aspects-wave2/VCOM-RAIL.md` §6 ("the factory's order is
the one to copy: **the VCOM rail first, the pins after**"),
`crates/platform-rk29/src/vcom.rs` (the module's own header: "the order for
our own tear-down is [`VcomRail::power_off`] **first**") and `E-252` ("the
rail must go down before the GPIOs") all describe the order the kernel now
runs.

---

## 5. The voltage: `UNKNOWN`

**The factory's VCOM voltage is not a constant in the factory kernel.** The
chain was followed to its end:

| # | what | file | label |
|---|---|---|---|
| 1 | `tps65185_vcom_set(level)` — the only writer of the VCOM registers | `0x1A4424` | VERIFIED |
| 2 | it has exactly **one** caller — in the **USB mass-storage gadget's SCSI command handler** (the `fsg` code), *not* in an ioctl path (`E-264`) | `0x2798FC` | VERIFIED |
| 3 | the level is computed there from **two user-space u16s**: `ldrh sl, [r0]` (×10) + `ldrh r0, [sb]` (×1000), then `rsb r0, sl, #0` | `0x2798D8`–`0x2798F8` | VERIFIED |
| 4 | so `level = -(volts * 1000 + tenths * 10)` mV — the argument carries **whole volts and tenths** | `0x2798F8` | VERIFIED |
| 5 | the driver's own arithmetic: `papyrus_set_vcom_voltage` computes `(-level) / 10` and splits it into VCOM1 (low byte) and VCOM2 (bit 8) | `0x1A3C90` | VERIFIED |
| 6 | the five named levels are **GPIO request names**, not millivolts: `gpio_request(217, "vcom_voltalge1")`, `gpio_request(209, "vcom_voltalge2")`, and three more | `0x28C2B0`, `0x28C2C8`, `0x28C2E0`, `0x28C2F8`, `0x28C310` | VERIFIED |
| 7 | the strings those requests carry | `0x483C14`, `0x483C23`, `0x483BB6`, `0x483BC5`, `0x483BD4` | VERIFIED |
| 8 | the printk that names the ioctl: `vcom 0219 encrypt is IOCTL_VCOM_VOLTAGE_STATE=%d` | `0x483B66`, `0x483B70` | VERIFIED |

The OEM's `encrypt` device (`0x3D`) drives the five presets from **user
space**; the per-preset millivolts are simply not in the kernel image. The
`setVcomVoltage` string at file `0x3E0CD0` is a `__func__` label of the
ioctl's own printk, not a voltage.

⇒ **The voltage the factory uses for a full refresh is `UNKNOWN`.**

**And the negative is now exhaustive (`E-264`).** The value does not merely
escape this note's method — it escapes the **device**: the only caller of
`tps65185_vcom_set` is the USB mass-storage gadget's SCSI handler, and the
two `u16`s come out of a **vendor CDB pushed by the USB host**
(`CDB[5] = 0xF3`; `A` = u16 LE at `CDB[6..7]`, `B` = u16 LE at `CDB[8..9]`;
`mV = −(A×10 + B×1000)`). The full 162 MB factory image, the complete 145 MB
`system` ext3, all 123 system `.so`, all DEX and all 27 APKs hold **no VCOM
value anywhere**. ⇒ **a measurement on the rail is the only way to settle
it**, which is what the `vcom-probe` mode (`E-261`) exists for; the OEM's
PC-side tool is the only other holder of the number.

### 5.1 What the kernel uses instead

The voltage is a **parameter** (`vcom_hw::VCOM_MV_DEFAULT`, in millivolts),
and the **arithmetic** around it is the factory's own:

* the register code is the voltage in units of 10 mV, nine bits wide —
  `vcom_code(1500) = 150`, VCOM1 `0x96`, VCOM2 `0x00` (bit 8 clear; the
  factory sets VCOM2's bit 6 on every program, so the byte on the wire is
  `0x40`);
* the part's amplifier spans codes 0 – 511, i.e. 0 – 5.11 V
  (`CORROBORATED`, datasheet) — **that is the chip's range, not the panel's**;
* the factory's signed argument and the millivolt form agree:
  `vcom_code(-1500) == vcom_code_from_mv(1500) == 150`.

The **default of 1500 mV is not a factory-verified value.** It is an
**unconfirmed candidate**, and it is labelled as one everywhere it appears —
in the constant's own documentation (`vcom_hw::VCOM_MV_DEFAULT`), at the call
site (`firmware/kernel/src/panel_hw.rs`) and in the platform crate's header
(`crates/platform-rk29/src/vcom.rs`). A wrong VCOM voltage can damage a
panel, so the default must not be trusted before it is measured, and no code
path presents it as verified.

**⇒ and it used to be 4700 mV, which was wrong (`E-304`).** E Ink's ED060
datasheet (§6.2 *"Panel DC characteristics"*) states the common voltage as
**−2.5 … −0.3 V**, typ **"Adjusted"** — the glass's own band is a magnitude
of **300 … 2500 mV**, and the rail is **negative**. 4700 mV was **outside**
that band: the chip would have put **−4.70 V** on the glass's common
back-plane. ⇒ **nobody had checked it against the panel**, because the
chip's own range (0 … 5.11 V) is **wider** than the panel's — a value the
chip can hold looks plausible until the datasheet is read. The old figure
was this project's own notes' number, never the factory's (see the chain
above), and it is **withdrawn** as the project's candidate.

**⇒ the second fail-closed rail.** A **panel-driving** build (the `panel-hw`
feature without `vcom-probe`) is now **refused at compile time** if its
voltage is outside **300 … 2500 mV** — `PANEL_VCOM_MV_MIN` /
`PANEL_VCOM_MV_MAX` in `firmware/kernel/src/vcom_hw.rs` — and the same
refusal happens **before anything is compiled** in
`scripts/build-board-image.sh`, where it is readable in the log. The two
rails ask different questions: the first asks **"do we know where this number
came from?"** (a panel-driving image needs a **measured** voltage, not the
default), the second asks **"may this glass take it?"** — the second is what
catches a measurement of the **wrong thing**, because the owner's meter reads
the **rail**, which is the chip's output, and the chip can push more than the
glass may take. ⇒ a number must pass both.

---

## 6. What stays unknown, and the one measurement that would settle it

| # | unknown | the single measurement that settles it |
|---|---|---|
| 1 | **the VCOM voltage the factory uses for a full refresh** (§5) | one scope capture of the VCOM pin while user space walks the five presets through the `encrypt` ioctl (`IOCTL_VCOM_VOLTAGE_STATE`) — the capture's plateaus give the five voltages, and the preset a full refresh uses is the one in force during a full update |
| 2 | whether the factory's order (rail first on both edges) is safe on **this** panel (§4) | one power-off capture with the VCOM scope, comparing the rail's collapse with the panel's supply |
| 3 | the settle delay of the power-off path (0 ms as the board has it, 100 ms as the factory's fallback) | the same capture, reading the gap between the two ENABLE writes and the rail's collapse |
| 4 | the meaning of INT_STATUS1 bit 0 and of VCOM2 bit 6 | the TPS65185 datasheet's register 7 and 4 descriptions, against a scope on the VCOM pin |
| 5 | the controller's `"i2c"` clock — its rate and the gate that opens it | a scope on the SCL line, and the CRU's gate register read while the controller runs |

The kernel's **own** gap is item 5's second half: this kernel has no clock
framework, so the controller's source rate is a **parameter**
(`vcom_hw::I2C_SOURCE_HZ_DEFAULT`, 37 MHz `INFERRED`) and **nothing opens the
`"i2c"` clock's gate**. The CRU register and bit that open it are **not
known**, and `ADR-0009` forbids an unconfirmed MMIO write — so the driver
**fails closed**: `vcom_hw::VcomHw::board` returns
`VcomHwError::I2cClockNotRunning` and never writes to the controller
(`vcom_hw::VcomHw::require_i2c_clock`). That is open work, not a settled
fact, and it is written down in the module's own header.

The consequence is stated plainly: **while the clock gate is unknown, the
panel is not driven at all.** The panel's high-voltage bias cannot be opened,
and driving an E-Ink panel without its bias is worse than not driving it.

The delay is a second gap of the same kind: the kernel has **no tick source**
(the boot trace records `Milestone::TimerReady` as *pending*), so
`vcom_hw::BoardDelay` is a calibrated spin and not a clock read. Its
duration is `INFERRED` — the SDK's constant of 13 iterations per microsecond
is `VERIFIED`, but this SoC's clock was never measured.

---

## 7. Reproducing this

```bash
python3 tools/kernel-recover/disasm.py c05a518c 0x320   # ebc_power_set (both paths)
python3 tools/kernel-recover/disasm.py c05a5538 0x20    # is_use_tps85185 -> 1
python3 tools/kernel-recover/disasm.py c0448094 0xc4    # ebc_power_on (board hook)
python3 tools/kernel-recover/disasm.py c0448158 0x140   # ebc_power_off (board hook)
python3 tools/kernel-recover/disasm.py c05a2d50 0x50    # ebc_thread: ebc_clocks_enable
python3 tools/kernel-recover/disasm.py c0694180 0x2a0   # enc_app_ioctl: the vcom_voltalge* requests
python3 tools/kernel-recover/disasm.py c06818d8 0x60    # the ioctl's level arithmetic
```

The kernel's own host tests are `firmware/kernel/tests/vcom_hw.rs`; they run
against a recording fake and assert the order and the voltage arithmetic.

Cross-refs: `E-043b`, `E-112`, `E-169`, `E-171`, `E-184`, `E-239`, `E-240`,
`E-241`, `E-252`, `E-255`, `E-257`, `E-304`, `Q-003`, `Q-007`, `C-6`, `C-7`,
`C-21`.

---

## 8. What the part says on this board (2026-12-07)

The factory's order above is what the kernel **sends**. What the part **holds
afterwards** was measured for the first time on 2026-12-07, by reading the chip
back through the same two-message read the factory uses
(`board57-rail`):

```
panel: rail revid=0x65 enable=0x00 vcom1=0xAD vcom2=0x00 power_good=0x00
```

* `revid = 0x65` — the part answers; the bus and the address are right.
* `vcom1 = 0xAD` — the VCOM code **is** in it (0xAD = 173, the traced value).
* `enable = 0x00` — the rail-enable mask is **zero**.
* `power_good = 0x00` — the part's own word for "the rails are down" (`E-405`:
  `0xFA` is good).

These are bus reads, not the driver's cached images: `read_registers` reads every
field through `read_reg`.

**The datasheet agrees with the factory on what should happen.** `ENABLE` bit 7
is `ACTIVE`, the bit that *executes* the power-up sequence (`UPSEQ0`/`UPSEQ1`
order the rails and their delays), and `0xAF` carries it — so the two writes this
kernel sends are the two the part needs. Pulling `WAKEUP` high with `PWRUP` low
puts the device in standby with its I²C live; that is what `power_edge` does.

**So the mask is written and then not there, and the two possible reasons are
distinguishable:**

1. the write never lands (the part refuses `ENABLE` in this state); or
2. the part **clears** the mask because its own sequence aborted — in which case
   a rail failed, and `INT_STATUS1`/`INT_STATUS2` say so.

`board63-rails` reads the part at **three** moments (after `power_on`, after the
VCOM program, after the panel's power lines) with both status registers beside
each reading, asserts the mask again at the last two, and gives the power-up
sequence a **second 50 ms window** before calling the rails down — a reading
taken 10 ms after `ACTIVE` is a false "down". A bulleted list of what that run
must decide is in `docs/MISSION-STATE.md` §131.

