# The board's power recipe — what the factory programs, and what it means for the rail's silence

**Date:** 2026-11-12 · **Status:** `VERIFIED` (the recipe, read out of the
factory's own binary) / `CORROBORATED` (the chip's supply range, from the
part's datasheet) / `UNKNOWN` (which net reaches which pin on this PCB).

This note closes the "what does the factory actually do to the PMIC?"
question, and with it the standing fallback candidate: **the ACT8931**, the
main PMIC, which the factory programs at boot and our kernel never touches
(`E-309`).

---

## 1. The recipe

`act8931_set_init` (VA `0xC0448688`, kernel file `0x400688`) is the only
place the factory programs the ACT8931. It does the same six steps for each
rail, by name, through the regulator framework:

```
regulator_get(name) → regulator_enable → regulator_set_voltage(min, max)
    → regulator_get_voltage → regulator_set_mode(NORMAL) → regulator_put
```

**Note the order: the rail is enabled *before* its voltage is set.** And the
voltages are **constants in the factory's own `.rodata`** — not datasheet
guesses:

| # | rail | voltage | mode | end state |
|---|---|---|---|---|
| 1 | `act_ldo1` | **2.50 V** | 8 (normal) | on |
| 2 | `act_ldo2` | **1.80 V** | 8 | on |
| 3 | `act_ldo3` | **3.00 V** | 8 | on |
| 4 | `act_ldo4` | **3.00 V** | 8 | **off** (enabled, then disabled) |
| 5 | `act_dcdc1` | **3.00 V** | 8 | on |
| 6 | `act_dcdc2` | **1.50 V** | 8 | on |
| 7 | **`vcore`** | **1.25 V** | 8 | on |

⇒ **the seventh rail is named `vcore`** — the board's own name for the SoC's
core rail, and **1.25 V** is exactly the top of the SoC's DVFS table
(`E-175`: 1.249 V at 1008 MHz). So the recipe is the *board's* power state,
and it is legible: a core rail at 1.25 V, I/O and DDR rails at 1.5/1.8 V, and
three rails at 2.5/3.0 V.

The recipe is re-derivable from the binary in one command:

```bash
python3 tools/kernel-recover/act8931_rails.py
# the factory's ACT8931 power-up recipe (from …/kernel_0.Image, va 0xc0448688)
#
# rail            voltage  mode  end state
# act_ldo1         2.50 V     8  on
# act_ldo2         1.80 V     8  on
# act_ldo3         3.00 V     8  on
# act_ldo4         3.00 V     8  off
# act_dcdc1        3.00 V     8  on
# act_dcdc2        1.50 V     8  on
# vcore            1.25 V     8  on
```

The tool walks the function's own instructions (it is a small ARM
interpreter: the literal pool, the calls, the argument registers), so the
table above is not a transcription — it is what the code does.

---

## 2. The decisive cross-check — and the ACT is **not** the chip's supply

The E-Ink PMIC's own supply range is on its datasheet: **TI TPS65185,
`SLVSAQ8G` (Rev. G, 2017-09-21), §7.2 "Recommended Operating Conditions"**:

| parameter | min | typ | max |
|---|---|---|---|
| Input voltage at `VIN`, `VIN_P`, `VIN3P3` | **3 V** | 3.7 V | 6 V |
| Undervoltage lockout (`VIN` falling) | | **2.9 V** | |

⇒ **now compare the two lists.** Of the seven rails the factory programs,
**only `act_ldo3` and `act_dcdc1` (3.0 V) are inside the chip's range at
all** — and 3.0 V sits **100 mV above the chip's own undervoltage lockout**.
Every other rail the factory sets — **2.5 V, 1.8 V, 1.5 V, 1.25 V** — is
**below** the lockout: a TPS65185 fed from any of them would be *off*.

⇒ **the ACT8931 is therefore very unlikely to be what powers the TPS65185**,
and the standing fallback (`E-309`'s "the alternative candidate is the
ACT8931") is **demoted**. What feeds the chip is a **3 … 6 V** rail that the
ACT's programmable outputs do not provide.

⇒ and the board says which one: its pad column carries a silkscreened
**`3.3V`** (`E-323`) — **the only exposed pad inside the chip's range**. So
the chain is:

```
the loader leaves the board powered  →  the TPS65185's VIN (3.3 V?) is up
      →  the chip answers on i2c-1 …
```

and the supply is switched by **`papyrus-pwr` (GPIO 217)** — the edge the
factory's own probe drives (`low → 110 ms → high`) and our probe drives too
(`E-252`).

**⇒ this gives the owner a free diagnostic, and it costs nothing:** if the
console never prints `chip id=0x65`, **measure the `3.3V` pad against the
`GND` pad next to it**:

| the `3.3V` pad reads | what it means |
|---|---|
| **≈3.3 V** | the E-Ink PMIC **has** its supply ⇒ the silence is the bus or the chip's state (speed, mux, board state) |
| **≈0 V** | the chip has **no power at all** ⇒ the cause is the supply switch, not the I²C path |

That reading turns "the probe was silent" into a **named cause**, with a
meter and no disassembly.

---

## 3. What stays open

* **Which net reaches which pin on this PCB.** The silkscreen gives the
  *names* of the rails; the *topology* between them and the chip is not in
  the tree and not in the firmware. `UNKNOWN` — and the multimeter reading
  above is how it gets closed.
* **Whether the 3.3 V rail is switched.** If it is switched by a GPIO, the
  factory's `papyrus-pwr` edge (GPIO 217) may be that switch; the board's
  own answer is the reading.
* **The chip's own sequencing registers.** The factory *caches* the
  UPSEQ0/1 and DWNSEQ0/1 values (`0xE1`, `0x55`, `0x1B`, `0xC0`) in its
  private struct but **never writes them to the chip** (`E-309` §5.4 and
  `research/unknown-aspects-wave2/VCOM-RAIL.md` §5.1, step 3) ⇒ the chip
  runs on its **own defaults**, and so does our probe. *(This corrects the
  earlier reading of that item: the factory does **not** program them.)*
* **The rest of the pad column.** Re-read at higher magnification, the
  outer column reads `3.3V`, `2.0V`, `+1.5V`, `+2.0`(?) and `1.5V`; the
  `3.3V` is certain, the others are not (the photo's resolution). This
  corrects `E-323`'s reading of the fourth label as `2G`.

---

## 4. Reproducing

```bash
# the factory's own power-up recipe, from the recovered kernel
python3 tools/kernel-recover/act8931_rails.py
python3 tools/kernel-recover/act8931_rails.py --json

# the function itself
python3 tools/kernel-recover/disasm.py c0448688 0x1e4
```

Cross-refs: `E-309`, `E-252`, `E-323`, `E-175`, `E-304`;
`docs/hardware/POWER-TREE.md`; `research/eink/VCOM-I2C-THE-FACTORY-PATH.md`;
TI TPS65185 `SLVSAQ8G` Rev. G, §7.2 and §8.1.
