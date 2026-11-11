# The VCOM voltage is a build-time input (2026-11-10)

*Updated 2026-11-11 (`E-304`):* the project's own candidate changed — 4700 mV
→ **1500 mV** — because 4700 mV is **outside the range the glass may be
driven with**, and a panel-driving build now refuses any voltage outside that
range.*

**Question.** The factory's VCOM voltage is `UNKNOWN` (`E-252`, `E-264`): it
is not a constant in the factory kernel — the OEM's `encrypt` ioctl computes
it from user space, and the five named presets are GPIO request names, not
millivolt values. Our kernel programs a hard-coded **1500 mV**, labelled as
an **unconfirmed default** — it used to program **4700 mV**, and that was
wrong: the chip could hold it, the **panel cannot take it** (`E-304`). The
fifth image is a **probe**: it brings the rail up, programs the VCOM code,
reads the chip back and holds the rail for a measurement, so the owner can
put a meter on the pad and **measure** the voltage. The **sixth** image is
the one that drives the glass — and it may only do so with a **measured**
voltage. How does that measurement reach the kernel, and how is a
panel-driving image kept from being built with an unconfirmed one?

**Answer.** The voltage is a **build-time input**, and the build **fails
closed** — in the kernel and in the script, on **two separate grounds**: a
number nobody can trace, and a number the glass cannot take.

* The kernel reads the millivolts from the environment **while it is
  compiled** (`option_env!` in `firmware/kernel/src/vcom_hw.rs`): the
  variable is `TEXET_VCOM_MV`, and `TEXET_VCOM_MEASURED` carries the
  provenance of the number (a date, a note). The measurement is therefore a
  **constant in the image** — there is nothing to configure on the device
  and nothing to forget.
* **Without** the variables the image keeps the project's own **unconfirmed
  default** (1500 mV) — which is what the **probe** image needs, because
  measuring the voltage is its whole job.
* **With** them the console's voltage line says **`MEASURED <what>`** and
  names the measurement; a chip that holds another code than the one that
  was written is **not** at the measured voltage, so no measurement is
  claimed for it and the line says `UNCONFIRMED`.
* A value the chip **cannot hold** is refused **while the crate is
  compiled**: not a whole number of the chip's 10 mV steps, zero, or outside
  the part's range (10 – 5110 mV) is a **build error**, never a rounding.
  A voltage **without** its measurement is refused the same way: a number
  nobody can trace is not a measurement.
* **The chip's range is not the panel's, and the panel's is the one that
  binds.** E Ink's ED060 family datasheet, §6.2 "Panel DC characteristics",
  states the panel's common voltage and border supply as
  `Min −2.5  Typ "Adjusted"  Max −0.3 V`: the back-plane is **negative**,
  and its **magnitude** is **300 … 2500 mV**. The TPS65185's amplifier is
  wider (**0 … −5.11 V**, codes 0…511), so *"the chip can hold it"* says
  nothing about *"the glass may take it"* — and 4700 mV was exactly that
  confusion: programmable, and **−4.70 V** on the common back-plane
  (`E-304`). ⇒ a **panel-driving** image is refused **at compile time**
  outside 300 … 2500 mV, and `scripts/build-board-image.sh` refuses the same
  build before it starts.
  **⚠ Corrected 2026-11-11 (`E-306`): the sheet behind that citation, read
  again.** The file the project holds as "E Ink's ED060 family datasheet" is
  **Waveshare's** copy for the **600 × 800** module — the right one — and it
  states the same row; but **E Ink's own** document for the model is
  `ED060SCE-V1.pdf` (§6-2: `Common voltage VCOM Min −2.5 Typ Adjusted Max
  −0.3 V`), and that is what the band is now cited to. The sheet the project
  called "the sibling 6inch HD / ED060SCT" is a **1072 × 1448** module with
  `−3.5 … −1.5 V` — **not this panel**, and its band must never be used here.
  **The number does not change.**
* A **panel-driving** image — the configuration that puts the bias on the
  glass, i.e. `panel-hw` **without** `vcom-probe` — **cannot be built at
  all** without a measured voltage: the kernel refuses the build
  (`firmware/kernel/src/vcom_hw.rs`), and `scripts/build-board-image.sh`
  refuses it before it starts. The two refusals ask **different questions**:
  the first *"do we know where this number came from?"*, the second *"may
  this glass take it?"* — a number must pass both.

**The two variants.** `scripts/build-board-image.sh` takes
`BOARD_VARIANT`:

| variant | features | what it does | what it needs |
|---|---|---|---|
| `probe` (**default**) | `rk2918,ebc-window,atag-block,panel-hw,vcom-probe` | the rail is measured, the **glass is not touched**; the rail is held at the **chip's own code** when that code is inside the panel's range, and at the project's **1500 mV** candidate otherwise | nothing |
| `panel` | `rk2918,ebc-window,atag-block,panel-hw` | the **panel is driven for real** | `TEXET_VCOM_MV` **and** `TEXET_VCOM_MEASURED` |

```sh
# the fifth image — the probe (the default)
bash scripts/build-board-image.sh

# the sixth image — the panel, with the measured voltage
TEXET_VCOM_MV=1500 TEXET_VCOM_MEASURED=2026-11-10 \
  BOARD_VARIANT=panel bash scripts/build-board-image.sh
```

The panel variant **refuses to build** without both variables, and it
prints the voltage and the measurement it is using, so the build log says
which voltage went onto the panel. The number on the left of that command is
the **meter's** reading — it is the *shape* of the command, not a
measurement — and it has to land inside the panel's own range
(300 … 2500 mV) as well, or the build is refused (`E-304`).

**Status: the mechanism is in place; the measurement is not.** The voltage
has still not been measured — that is the owner's next step, with the fifth
image. Everything above is the *mechanism* for the sixth image, and it is
checked: the kernel's host tests run twice, once with the project's own
default and once with a measurement, so the "measured" wording is covered
by a test (`scripts/check-kernel-tests.sh`).

**The fifth image's bytes do not move.** *(As of 2026-11-10:)* the probe
image built from this tree **was** byte-for-byte the approved fifth image:
`b632d4a8…837c3`. The
measurement machinery is **compile-time only** — the constants, the parsing
and the guard emit no code — and the console line was kept **inline** in
`vcom_probe` for a second reason: a helper function of its own changes the
compiled code by twenty bytes even where the branch folds away, and the
approved image's bytes are worth more than the tidiness (`E-272`).

⚠ **…but this tree no longer builds those bytes (2026-11-11, `E-304`).**
The byte-for-byte property was a property of the *measurement* machinery
alone, and that machinery has not moved — but the kernel now prints the
chip-held line and the panel-range line, and holds the **1500 mV** candidate
instead of 4700 mV, so the probe this tree builds is a **different** image
from `b632d4a8…837c3`. The **archived** fifth image is untouched; only the
claim that this tree reproduces it is out of date.
