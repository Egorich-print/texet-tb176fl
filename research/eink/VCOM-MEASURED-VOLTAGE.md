# The VCOM voltage is a build-time input (2026-11-10)

**Question.** The factory's VCOM voltage is `UNKNOWN` (`E-252`, `E-264`): it
is not a constant in the factory kernel — the OEM's `encrypt` ioctl computes
it from user space, and the five named presets are GPIO request names, not
millivolt values. Our kernel programs a hard-coded **4700 mV**, labelled as
an **unconfirmed default**. The fifth image is a **probe**: it brings the
rail up, programs the VCOM code, reads the chip back and holds the rail for
a measurement, so the owner can put a meter on the pad and **measure** the
voltage. The **sixth** image is the one that drives the glass — and it may
only do so with a **measured** voltage. How does that measurement reach the
kernel, and how is a panel-driving image kept from being built with an
unconfirmed one?

**Answer.** The voltage is a **build-time input**, and the build **fails
closed** in two places.

* The kernel reads the millivolts from the environment **while it is
  compiled** (`option_env!` in `firmware/kernel/src/vcom_hw.rs`): the
  variable is `TEXET_VCOM_MV`, and `TEXET_VCOM_MEASURED` carries the
  provenance of the number (a date, a note). The measurement is therefore a
  **constant in the image** — there is nothing to configure on the device
  and nothing to forget.
* **Without** the variables the image keeps the project's own **unconfirmed
  default** (4700 mV) — which is what the **probe** image needs, because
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
* A **panel-driving** image — the configuration that puts the bias on the
  glass, i.e. `panel-hw` **without** `vcom-probe` — **cannot be built at
  all** without a measured voltage: the kernel refuses the build
  (`firmware/kernel/src/vcom_hw.rs`), and `scripts/build-board-image.sh`
  refuses it before it starts.

**The two variants.** `scripts/build-board-image.sh` takes
`BOARD_VARIANT`:

| variant | features | what it does | what it needs |
|---|---|---|---|
| `probe` (**default**) | `rk2918,ebc-window,atag-block,panel-hw,vcom-probe` | the rail is measured, the **glass is not touched** | nothing |
| `panel` | `rk2918,ebc-window,atag-block,panel-hw` | the **panel is driven for real** | `TEXET_VCOM_MV` **and** `TEXET_VCOM_MEASURED` |

```sh
# the fifth image — the probe (the default)
bash scripts/build-board-image.sh

# the sixth image — the panel, with the measured voltage
TEXET_VCOM_MV=4700 TEXET_VCOM_MEASURED=2026-11-10 \
  BOARD_VARIANT=panel bash scripts/build-board-image.sh
```

The panel variant **refuses to build** without both variables, and it
prints the voltage and the measurement it is using, so the build log says
which voltage went onto the panel.

**Status: the mechanism is in place; the measurement is not.** The voltage
has still not been measured — that is the owner's next step, with the fifth
image. Everything above is the *mechanism* for the sixth image, and it is
checked: the kernel's host tests run twice, once with the project's own
default and once with a measurement, so the "measured" wording is covered
by a test (`scripts/check-kernel-tests.sh`).

**The fifth image's bytes do not move.** The probe image built from this
tree is **byte-for-byte** the approved fifth image: `b632d4a8…837c3`. The
measurement machinery is **compile-time only** — the constants, the parsing
and the guard emit no code — and the console line was kept **inline** in
`vcom_probe` for a second reason: a helper function of its own changes the
compiled code by twenty bytes even where the branch folds away, and the
approved image's bytes are worth more than the tidiness (`E-272`).
