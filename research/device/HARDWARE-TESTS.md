# Hardware tests — teXet TB-176FL

Mission §20.5 asks for a **separate set of future tests** — twelve
categories that can only be run against the physical device — and for them
to remain `NOT RUN — HARDWARE REQUIRED` until then.

This is that set. The machine-readable form is
[`hardware-tests.json`](hardware-tests.json); `scripts/check-hardware-tests.py`
enforces the policy mechanically, and the gate runs it.

## The rule

> A hardware test that has not run on the physical device is
> `NOT RUN — HARDWARE REQUIRED`. It never claims a result, and a result
> without an evidence ID is not a result.

The checker enforces this, not this document:

* a test may claim `PASS`, `FAIL` or `PARTIAL` **only** if it carries at
  least one evidence ID from `research/EVIDENCE-INDEX.md`;
* a test that claims no result may carry **no** evidence;
* every evidence ID and every question the manifest names must exist in the
  index.

So the suite cannot quietly drift into claiming things that were never
measured, and it cannot quietly lose the trail of what was measured.

## The twelve tests

| ID | category | what it establishes | how | status | evidence |
|---|---|---|---|---|---|
| `H-001` | UART | the console's real parameters; the ATAG block (DRAM size, kernel load address); `dmesg` | 3.3 V USB-TTL into the console pads (`E-091`), 115200 8N1 | PASS | `E-178`, `E-179`, `E-180` |
| `H-002` | timer | the CPU, bus and peripheral clock frequencies | `/sys/devices/system/clocks`, `/proc/cpuinfo`, timed against the monotonic clock | NOT RUN | — |
| `H-003` | RAM | the DRAM's real size and base; **this board's** peripheral map | `/proc/iomem`, cross-checked against the ATAG and the DRAM part (`E-092`) | PASS | `E-181`, `E-182`, `E-183` |
| `H-004` | storage | the NAND's geometry (page, OOB, blocks) and the MTD layout in force | `/proc/mtd`, `dmesg`. **Read only** — nothing is written to the flash | PASS | `E-146`, `E-187`, `E-188` |
| `H-005` | Wi-Fi | whether the RTL8188EUS enumerates and associates, and the driver behind it | the module is on the board (`E-045`); bring up `wlan0` and read the driver's logs | NOT RUN | — |
| `H-006` | touch | the digitiser's real part number, resolution and report rate | `/proc/bus/input/devices` and the controller's own id — the flex's marking is illegible (`E-094`) | PARTIAL | `E-170`, `E-184`, `E-185` |
| `H-007` | display | the panel's part number, the controller's type and register map, and the refresh modes and their timings | the controller is on the **panel module**, not the main board (`E-095`): open the module, or carve the EPDC driver out of `/system`, or capture SPI/I²C during an update. The timings need a logic analyser. **2026-11-08: the waveform no longer needs the module** — the LUT is parsed from RAM at `0x6BE00000` (`E-190`) | PARTIAL | `E-172`, `E-189`, `E-190`, `E-191` |
| `H-008` | frontlight | the PWM channel, the brightness levels, the wiring | the sysfs backlight driver, stepped in small increments and observed — never driven directly | PARTIAL | `E-175`, `E-192` |
| `H-009` | VPU | which codec the engine decodes; whether the Vivante GC800's video path is usable for H.264 | the VPU's registers and interrupts from the running device, then a timed decode of a known stream | NOT RUN | — |
| `H-010` | suspend/resume | whether the board suspends at all, what it resumes into, whether the panel survives it | `/sys/power` and the driver's logs; suspend with the panel idle; time the resume. The E-Ink safe state (§19.2) must hold across it | PARTIAL | `E-195`, `E-192` |
| `H-011` | battery | the battery's capacity, the charger's behaviour, the rails' voltages | `/sys/class/power_supply`; the TPS65185 is on the board (`E-047`); the rails need a meter | PARTIAL | `E-192` |
| `H-012` | USB FEL | whether the Rockchip loader accepts this board and what it can read | HOLD "enter main menu" and plug USB **directly** into the Mac (no hub) to reach the loader (VID `0x2207`); then `rkflashtool` in read-only mode only — `v`, `n`, `p`, `r`. **Never** `w`, `e`, `P`, `M` or `B`: see `docs/flashing/IRREVERSIBLE-FAILURES.md` | PASS | `E-205`, `E-206`, `E-226`, `E-228`, `E-230` |
| `H-013` | display | whether this board's own E-Ink waveform container can be read out of the device, and which panel it names | enter the loader with `reboot bootloader` at the root shell (`E-205`), then read the ID block with the read-only `i` door — 96 raw NAND pages of 528 bytes; strip the spare area, verify with the kernel's own rule and read the panel code at +0x2C | PASS | `E-209` |
| `H-014` | display | the voltage the panel's **high-voltage bias** actually runs at, and whether the rail can be brought up over I²C at all | the `vcom-probe` board build (`E-261`) opens the `i2c-1` clock gate, brings the TPS65185 rail up (`ENABLE 0x20` → `0xAF`), programs the candidate code (the project's own **1500 mV**, or the code the chip already holds when that one is inside the panel's band), reads the chip's own VCOM registers back, holds the rail up for ~30 s and takes it down again — **without touching the panel** (no EBC write, no GPIO). During that window the owner reads the VCOM net with a multimeter in **DC volts** against the board's GND, on the TPS65185's own VCOM output — **never VGH/VGL**. The rail reads **negative**: the panel's common voltage is **−2.5 … −0.3 V** (E Ink's ED060 datasheet §6.2), so the number that goes into the next image is the reading's **magnitude**, and a value outside **300 … 2500 mV** may not drive the panel (`E-304`). The factory takes this voltage from user space, so the repository does not carry it (`E-252`). **And if the chip does not answer at all, measure the board's silkscreened `3.3V` pad against the `GND` pad beside it, first:** the E-Ink PMIC's supply is **3 … 6 V** (TI TPS65185, §7.2, lockout 2.9 V) and that pad is the only exposed net in the chip's range — **3.3 V** there means the PMIC has its supply (the silence is the bus's or the chip's state), **0 V** means it has no power at all (the cause is the supply switch, `papyrus-pwr` GPIO 217) (`E-324`). The probe also walks a short speed ladder and prints the rate that answered (`E-325`) | NOT RUN | — |

## Which open questions each settles

| Question | Settled by |
|---|---|
| `Q-001` NAND geometry and partition layout | `H-001`, `H-004`, `H-012` |
| `Q-002` this board's peripheral base addresses | `H-001`, `H-003` |
| `Q-003` the panel's part number, controller, register map | `H-007` |
| `Q-004` the refresh modes and their timings | `H-007` |
| `Q-005` the frontlight's PWM channel and levels | `H-008` |
| `Q-006` the touch controller and its report rate | `H-006` |
| `Q-007` the battery, the charger, the rails | `H-011`, `H-014` |

`H-002`, `H-005`, `H-009` and `H-010` settle no open question in the index —
they establish facts nothing else has.

## The capture session

The order matters, because the cheapest evidence unlocks the rest:

1. **`H-001` first** — the console gives `/proc/iomem`, `/proc/mtd`,
   `/proc/cpuinfo` and `dmesg` in one session, which settles `Q-001` and
   `Q-002` and is the precondition for most of the others. The book's
   console pads are `TX/RX/3.3V/GND` (`E-091`).
2. **`H-004` from the same session** — `/proc/mtd` needs no extra hardware.
3. **`H-006`, `H-008`, `H-011` from the same session** — they are reads of
   sysfs and proc.
4. **`H-012` needs a different cable and a button** — and it is the one
   that can produce the *whole* flash image. It is also the one that can
   destroy it, which is why the read-only verbs are the only ones in the
   runbook.
5. **`H-007` needs the panel module open** — or a logic analyser. It is the
   deepest question and the one that decides whether this reader can ever
   drive the panel for real.

Everything in `research/device/BRING-UP-RUNBOOK.md` is the *procedure*; this
file is the *checklist*, and `hardware-tests.json` is the machine-readable
form the gate checks.
