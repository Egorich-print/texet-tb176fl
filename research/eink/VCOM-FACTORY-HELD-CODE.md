# The factory's own held VCOM code, read on this board (2026-12-02)

**Question.** The owner cannot measure VCOM with a multimeter (2026-11-30 …
2026-12-02: "напряжение не читается"), so the project's own **1500 mV**
default (`E-252`, `E-261`) is all the project had — an **unconfirmed**
number, and a panel-driving image may not be built with it. Is there another
number for **this** board that can be traced?

**Answer.** Yes — the **factory's own stack** answers the chip on **i2c-1**,
and its **held VCOM register** says what the factory itself programs on this
panel: **`VCOM1 = 0xAD` → code 173 → 1730 mV**. It is a **register read**,
not a meter reading of the rail — and the tree now says exactly that, in the
build input, in the stamp and in the console line.

---

## 1. What was read, and how (2026-11-30)

The factory's Android was restored into boot that day and its UART root
shell was used. Three register reads through the **factory's own working
I²C stack** (`/system/bin/i2c get id 1 addr 0x68 reg 0x..`) — no register
writes, no panel drive:

| register | value | meaning |
|---|---|---|
| `0x00` | `0x1C` | TMST — the chip's temperature byte |
| `0x03` | **`0xAD`** | **VCOM1** — the low eight bits of the code |
| `0x04` | `0x00` | VCOM2 — bit 8 of the code is clear |

The encoding is the factory's own (`research/eink/VCOM-WHERE-IT-LIVES.md` §1):
**code = `VCOM1 | ((VCOM2 & 1) << 8)`**, in units of **10 mV** ⇒ code **173**
⇒ **1730 mV**.

Raw captures: `research/device/uart/vcom-register-read-20261130.txt` and
`research/device/uart/factory-i2c1-vcom-and-mmio-confirmed-20261130.txt`
(the second shows the same read twice, with the controller's registers read
around it).

**⇒ this also settles a fact that was open for a month:** the chip **is**
once on this board, and the **i2c-1 bus is healthy in hardware** — the factory's
stack reads three registers off it in a row. ⇒ whatever keeps this kernel
from talking to the chip is **ours**, not the board's (`E-361`).

## 2. What this number is — and what it is not

* It is **the chip's own held register** on **this** board: the voltage the
  factory programmed the last time it drove the panel.
* It is **not** a multimeter reading of the VCOM-to-GND rail. The chip's
  register says what the chip was told to output; the rail is what came out.
  The two can differ, and the project's own vocabulary keeps them apart
  (`VCOM-MEASURED-VOLTAGE.md`).
* It is **not** the voltage the OEM's tool pushes per refresh: that one is
  computed in user space from the USB vendor CDB and is not a constant
  anywhere (`VCOM-WHERE-IT-LIVES.md` §1).
* It **is** inside the glass's own band: E Ink's ED060 datasheet (§6.2)
  states VCOM as **−2.5 … −0.3 V**, i.e. a magnitude of **300 … 2500 mV**
  (`E-304`) — and 1730 mV is the value the **factory** puts on **this**
  panel.

⇒ **1730 mV is the best number this project has ever had for this board**,
and it is better than the 1500 mV default in every way that matters: it is
the factory's own, it is traceable to a session and a day, and it is in
band.

## 3. What changed in the tree (2026-12-02)

The panel-driving image used to accept **one** kind of provenance — a meter
reading — and refuse everything else. It now accepts **two**, and says
which is which:

* `TEXET_VCOM_MEASURED` — a **meter reading of the rail**. Unchanged.
* `TEXET_VCOM_SOURCE` — **where the number came from**, for a value that is
  not a meter reading. Must begin with the date, like the measurement does.

Rules:

* they are **mutually exclusive** — a number has one provenance, and calling
  a register read "measured" would be a lie the console repeats;
* a voltage with **neither** is refused, by the build script and by the
  kernel (`firmware/kernel/src/vcom_hw.rs`) — the same fail-closed rule, in
  two places;
* the **panel's own band** still applies, and the chip's range still
  applies;
* an **empty** environment variable is **not** a value: the script exports
  only what it has, and the kernel reads an empty string as absent.

The **stamp** says which kind it is (`scripts/board-image-stamp.py`):

```json
"vcom": {
  "mv": 1730, "code": 173, "measured": null,
  "source": "2026-11-30 the factory's own held VCOM register …",
  "state": "a traced value, NOT a measurement of the rail — …"
}
```

and the console line on the rail reads `FROM <source> — NOT a measurement of
the rail`, where a real measurement reads `MEASURED <date>`.

## 4. What is still open

* **The rail itself is still unmeasured.** 1730 mV is what the chip was
  told; what the panel's back-plane actually carried is `UNKNOWN`.
* **I²C1 still does not answer for this kernel** (`E-361`). The factory's
  stack answers on the same bus and the same chip (§1), so the bus is fine
  and *our* path is not. Until that is fixed, no voltage is put on the glass
  by this kernel — the picture depends on the bus, not on the number.
* **The owner's meter still reads nothing.** The procedure this project used
  to ask for — the probe image holds the rail up for 30 s — has never been
  carried out, because the rail does not come up.

*Confidence vocabulary as in `research/EVIDENCE-INDEX.md`: `VERIFIED`,
`CORROBORATED`, `INFERRED`, `HYPOTHESIS`, `UNKNOWN`, `BLOCKED_HARDWARE`,
`REJECTED`.
