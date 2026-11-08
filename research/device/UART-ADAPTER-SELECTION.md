# Choosing and wiring the USB-TTL adapter for the console pads (2026-11-08)

**Question.** The console route (§6 of `TEARDOWN-EVIDENCE.md`) is still open
because the first capture produced **zero bytes**. The board exposes four pads
— `TX`, `RX`, `3.3V`, `GND` — and the SoC's UART is a **3.3 V** peripheral.
Would a **CH341A** adapter work, or is its 5 V logic a blocker?

**Answer.** The chip is **not** a 5 V-only part: the CH341 family runs from
**5 V or 3.3 V**, and its I/O swing follows its own supply (`VIO` range is
`−0.5 V … VCC+0.5 V`). A CH341A therefore *can* drive a 3.3 V UART — but the
level is set by the **module**, not by the chip, and the module must be powered
from the **Mac's USB**, never from the book's `3.3V` pad. That last point is
what the first attempt got wrong.

---

## 1. The board side (fixed facts)

| Fact | Value | Source |
|---|---|---|
| Console | `ttyS1`, **115200 8N1** | `console=ttyS1,115200n8n` in the `PARMw` block (`E-027`) |
| SoC pins | TX = `GPIO2a5` (`uart1sout`), RX = `GPIO2a4` (`uart1sin`) | kernel GPIO mux table (`E-172`) |
| Pads | `TX` `RX` `3.3V` `GND`, gold-plated, board edge | `TEARDOWN-EVIDENCE.md` §2.6 |
| Logic level | **3.3 V** (RK2906 SoC I/O) | `3.3V` pad silkscreen + SoC family |

The `3.3V` pad is the SoC's own rail. It is **not** a supply input for the
adapter and must never receive 5 V.

## 2. The adapter side — what the chips actually do

| Chip | Supply | I/O swing | Note |
|---|---|---|---|
| **CH341A / CH341 / CH340** | **5 V *or* 3.3 V** | follows `VCC` (`VIO` = `−0.5 V … VCC+0.5 V`) | at 3.3 V operation the datasheet requires `V3` tied to `VCC`, and states that the circuits connected to it must not exceed 3.3 V |
| FT232RL | 5 V, `VCCIO` selectable 5 V / 3.3 V | follows `VCCIO` | `VCCIO` jumper is the level switch |
| CP2102 | 5 V, `VIO` pin | `VIO` can be tied to 3.3 V | inputs are 5 V tolerant |

Sources: WCH `CH341DS1` / `CH340DS1` datasheets (bitsavers mirror), the
Apple/ESP-IDF adapter notes; the numbers above are the datasheet's own.

### The module, not the chip, decides

Two real-world CH341A boards behave differently:

* a plain USB-TTL module with a **3V3/5V jumper**: the jumper feeds the chip's
  `VCC`, so TX swings at 3.3 V when the jumper is on 3V3 — correct for this
  board;
* a **CH341A ZIF programmer board**: the yellow jumper selects the supply, and
  with it removed the I/O pins are commonly left at **+5 V** (documented in the
  eevblog thread on exactly this hazard). TX must then be measured before it
  ever touches the book's RX pad.

**So: measure, do not assume.**

## 3. The wiring that works

```text
   Mac USB ──────────┐
     │               │  (adapter's own VCC: from the Mac, NOT from the book)
  [ CH341A ]        │
     │  TX ─────────┼── 1 kΩ ──┐
     │  RX ◀───────────────────── board RX pad   (adapter TX → book RX)
     │  GND ────────────────────── board GND pad
     └─────────────────────────── (book TX pad → adapter RX, direct)
```

* **adapter TX → book RX pad**, **adapter RX → book TX pad**, **adapter GND → book GND pad**;
* **adapter VCC comes from the Mac's USB**; the book's `3.3V` pad stays **unconnected**;
* the book runs on its own battery or charger — **never** powered from the adapter.

Why the Mac must power the adapter: the board's `3.3V` rail **collapses during
a reboot** (it is switched). An adapter fed from that rail browns out at exactly
the moment the console is talking — the most likely reason the first capture
saw nothing at every speed. Feeding the adapter from the Mac removes that
failure mode entirely.

### Level check before connecting

With the adapter plugged into the Mac and nothing else attached, measure the
adapter's **TX** pin with a multimeter (idle = high):

| Measured TX idle | Action |
|---|---|
| ≈ 3.3 V | connect directly |
| ≈ 5 V | **mandatory divider** in the TX→RX line — see below — or a level shifter |

The divider that works on any 5 V-logic adapter:

```text
  adapter TX ──┬── 1 kΩ ──┬── book RX pad
               │          │
               └── 2 kΩ ──┴── GND
```

`5 V × 2/(1+2) = 3.33 V` at the board's input, and the CH340's CMOS output
drives the 3 kΩ load easily at 115200. Equivalent values are fine (4.7 kΩ
series / 10 kΩ to GND gives 3.4 V).

**A CH341A board with no 3.3 V option always needs this divider**: with the
chip at 5 V its TX idles at 5 V, so the 5 V reaches the book's RX pad through
the TX wire — not through VCC. Leaving VCC unconnected is *not* enough.

Do **not** feed the book's `3.3V` pad from the adapter's `3V3` pin to "make it
3.3 V": that re-creates the brown-out (the adapter dies when the book's rail
collapses at reboot) and back-feeds the board's rail. The divider is the fix;
the 3V3 pin stays unconnected.

The board's TX (3.3 V) into the adapter's RX is always fine — the CH340's
input threshold is 2.0 V maximum (`VIL`), so 3.3 V is read correctly.

## 4. macOS specifics

Apple ships a **CH34x driver in macOS since Mojave (10.14)** — no driver to
install. The device node is named by the driver in use:

| Driver | Node |
|---|---|
| Apple's built-in CH34x | `/dev/cu.usbserial-XXXX` |
| WCH's own driver | `/dev/cu.wchusbserialXXXX` |
| Silicon Labs | `/dev/cu.SLAB_USBtoUART` |

The repository's UART helpers used to look for `cu.usbserial*`, `cu.SLAB*` and
`cu.usbmodem*` only — a CH341A under WCH's driver would have been **invisible**
to the auto-detect. All four helpers now also glob `cu.wchusbserial*`:

* `scripts/uart-console.sh`
* `scripts/uart-console-watch.py`
* `scripts/uart-sweep.py`
* `scripts/uart-loopback.py`

Use the **`/dev/cu.*`** (callout) node; the `/dev/tty.*` node blocks in
`open()` waiting for carrier detect, which a UART never asserts.

## 5. What to run

```bash
scripts/uart-console-watch.py            # background, reopens the port when it vanishes
scripts/uart-console-watch.py --poke     # also send a CR to wake a shell
scripts/uart-sweep.py                    # ten speeds, 25 s each, reopening per speed
```

The console speed is **not** a guess — 115200 8N1 (`E-027`). The sweep exists
only because the first attempt proved the *port* unreliable, not the speed.

## 6. Still open after all this

* Whether the pads actually carry the boot log — the capture has never returned
  a byte. The wiring fix above removes the most likely electrical cause; it is
  not proof.
* If the console stays silent, the next hypothesis is the **pin mapping**
  (board `TX` pad ↔ SoC `uart1sout` is inferred from the mux table, not
  measured) — the two pads can simply be swapped in the cable.
* A shell on `ttyS1` is not guaranteed: it depends on the vendor userland
  starting one. `dmesg` output on the console would still be enough to close
  the DRAM / NAND / peripheral questions.
