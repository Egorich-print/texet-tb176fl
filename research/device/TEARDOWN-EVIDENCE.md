# Teardown evidence — teXet TB-176FL (photos of the opened device)

**Date:** 2026-11-03 · **Source:** three photographs taken by the device owner after
disassembling the reader · **Status:** primary evidence, `VERIFIED` for what the
photos literally show, `INFERRED` where a deduction is needed.

This document supersedes the part-level guesses that were made from the factory
firmware alone. Where a previous claim is contradicted, the correction is listed
explicitly in §5 — the firmware-derived claims stay in the index, they are only
re-weighted.

---

## 1. Artefacts

The photographs are stored in the repository with all metadata stripped (no EXIF,
no GPS, no camera model) so they can be committed as evidence.

| File | Content | Resolution | SHA-256 |
|---|---|---|---|
| `research/device/teardown/photo1-soc-nand.jpg` | SoC + NAND + DRAM close-up | 1280×960 | `efcd1e5767d6a1f2650833f7008802b2d57d7c1d4e2abd3754f35fbf72fd5643` |
| `research/device/teardown/photo2-board-full.jpg` | Whole main board (stored landscape; the device is shown portrait) | 1280×960 | `00aeeb99aaf9630c8109a4ad12627748cc291e0354d96091701e66613a56c973` |
| `research/device/teardown/photo3-wifi-module.jpg` | Wi-Fi daughterboard | 1440×1920 | `8a2b4e4762b9a6c6c679dd47ac0c29a8a71e2625336d27c2a1ef25bd06244797` |

**Reproducibility.** Every transcription below can be re-derived with

```bash
tools/teardown-markings/extract-markings.sh     # → research/device/teardown/markings/*.jpg
```

The script crops, rotates and contrast-stretches the stored photos; it performs no
recognition, so the human reading of the marking stays auditable against the crop.

---

## 2. Component identification

### 2.1 SoC — Rockchip RK2906 `VERIFIED`

The SoC's laser mark reads, verbatim:

```
Rockchip   RK2906   APSB284   1347
```

* `RK2906` — the part number.
* `APSB284` — Rockchip's internal part/assembly code.
* `1347` — date code (2013, week 47), consistent with the board's `20130916` silkscreen.

Two independent lines now agree on this part:

1. **Top mark** (this document) — `RK2906`.
2. **GPU family in the factory kernel** — the image carries the **Vivante Galcore**
   driver parameter `galcore.baseAddress` (`VERIFIED`, image offset `0x4499f1`).
   RK2918 carries a **Mali-400**; RK2906 carries a **Vivante GC800**. The firmware's
   own GPU is therefore *not* RK2918's.

Public description: *"The RK2906 is basically a cost-reduced version of the RK2918,
also targeted at e-readers as of 2013"* — [Wikipedia, List of Rockchip products](https://en.wikipedia.org/wiki/List_of_Rockchip_products).

Rockchip's own DDR support list places **RK2906** on the `rk29` platform with
**DDR2 / DDR3 / DDR3L** support, reference circuit `RK2906_PMIC_REF_V20_0418`
([Firefly mirror of the Rockchip DDR support list](https://forum.t-firefly.com/uploads/short-url/jBp0kkMQoN433eppwvmKrn54F8S.pdf)).

> **Consequence:** RK2906 and RK2918 are *different dies*. Every peripheral address
> that was taken from the public RK2918 tree (`research/rk29-reference/RK2918-PERIPHERAL-MAP.md`)
> is now **RK2918-flavoured evidence** and must be re-derived from an RK2906 source
> before anything is written to a register (ADR 0009 unchanged: still off by default).

### 2.2 NAND — Micron 4 GB (32 Gbit) x8 MLC, TSOP-48 `VERIFIED`

Top mark of the TSOP package (Micron logo present):

```
29F32G08CBACA          (second line: WP, C, 8NNZ, I-7)
```

Decoded against Micron's own part-numbering guide
([Non-DRAM part numbering guide](https://e2e.ti.com/cfs-file/__key/communityserver-discussions-components-files/791/numnand.pdf)):

| Field | Value | Meaning |
|---|---|---|
| `29F` | NAND flash family | |
| `32G` | 32 Gbit | **= 4 GB** |
| `08` | 8-bit bus | x8 organisation |
| `C` | 2-bit/cell | MLC |
| `B` | classification | SLC/MLC, 2 die, 1 CE#, 1 I/O |
| `A` | mark / die / voltage | 3.3 V |
| `WP` | package code | **48-pin TSOP-I (CPL)** — printed separately on the package |

This matches the published family `MT29F32G08CBADBWPR` — *"32Gb, Asynchronous/Synchronous
NAND, 48-pin TSOP, x8"*
([datasheet mirror](https://www.farnell.com/datasheets/3761294.pdf)).

**Therefore the physical NAND is a 4 GB x8 MLC NAND.** The earlier
"Hynix NAND" inference (from Hynix read-retry strings inside the decrypted
`FlashBoot`, `research/rk29-reference/NAND-STORAGE.md`) is **retracted**: those
strings are generic Rockchip SDK loader code and say nothing about the part that
is actually soldered on this board.

**Bonus consistency check.** The factory `mtdparts` table ends at `0x24c000`
sectors = 1.15 GiB and defines `user` as *the rest of the device*. With a 4 GB
NAND that leaves ≈ 2.85 GB for the book library — exactly the shape of an e-reader.
The partition table in the `PARMw` cmdline is therefore consistent with **this**
board, not only with the SDK template.

### 2.3 DRAM — WINS VP5TQ2G1635FFP-F9, 256 MiB DDR3

| Item | Value | Confidence |
|---|---|---|
| Package | square BGA, ~96-ball FBGA, fine ball grid visible | `VERIFIED` (photo) |
| Top mark | **`VP5TQ2G1635FFP-F9`** (second line: a lot/date code) | `VERIFIED` (transcription, re-read at 900 % with local contrast) |
| Part | **WINS `VP5TQ2G1635FFP-F9`** — 2 Gbit, 128M×16, **DDR3**, 96-ball | `CORROBORATED` — the same device is listed in Rockchip's own DDR support list as **√ validated for RK290x/RK2918** (reference circuit `RK2906_PMIC_REF_V20_0418`) |
| Size | **256 MiB** (2 Gbit) | `VERIFIED` — the part number states the density |
| Role | the system DRAM | `VERIFIED` (role) — RK2906 has no integrated DRAM and no other memory package is on the board |

The part number closes the loop with the firmware-side arithmetic:

1. The factory kernel reserves the platform resource `"ebc buf"` at
   `0x6BE00000..0x6BEFFFFF` (`VERIFIED`), so DRAM must cover ≥ `0x6BF00000`,
   i.e. **≥ 192 MiB** above the `0x60000000` base.
2. Rockchip's DDR support list states that RK2906 packages **lack address pin A15**
   and therefore *cannot* use 512M×8 DDR3 — the ceiling is 256M×8 = **256 MB**.
3. The fitted part is `128M×16` (a 256 MB organisation, **not** a 512M×8 part), so
   the A15 restriction does not apply to it.
4. Exactly one square BGA memory package exists on the board.

So the earlier "`≥ 192 MiB, likely 256 MiB`" inference is now a **measured part**:
256 MiB, DDR3, 128-bit wide — and a part Rockchip validated for exactly this SoC
family.

> The first pass at this crop misread the marking as `VP5T0291339NF-P-F9`; the
> `Q`/`G`/`6`/`F` glyphs only resolve with a stronger contrast stretch. The
> corrected reading is the one that matches a catalogue part, and it was
> re-verified independently before being written here.

### 2.4 Wi-Fi — Realtek RTL8188EUS `VERIFIED`

The blue daughterboard carries:

```
RTL8188EUS
D6J83P1
GD39        ← date code: 2013, week 39
TAIWAN
```

plus a `24.000` MHz crystal, an `SL` inductor, an `A15HB` transistor, an `ANT`
test point with a coax pigtail, and a gold `EARF` antenna element.

`RTL8188EUS` is the **USB** 2.0 member of the RTL8188E family (the SDIO variant is
`RTL8188ETV`), 802.11n 1×1. This upgrades the firmware-derived claim `E-045`
("RTL8188EU(S) USB dongle", `CORROBORATED`) to `VERIFIED`, and confirms the
firmware's `rtl8188e_iol_efuse_patch` strings belong to the fitted part.

> **Open discrepancy.** The main board silkscreen reads `BK6024L` — a **Beken**
> part number — right next to the RF module, yet the module that is actually
> soldered in carries a **Realtek** chip. Either the silkscreen names the PCB /
> assembly variant of a board family that shipped with different RF options, or the
> silkscreen is simply out of date. The physical chip wins; the reason for the
> silkscreen is `UNKNOWN`.

### 2.5 Main board identity `VERIFIED`

Silkscreen, verbatim:

```
IDIG P020 -V1.1
BK6024L
20130916
E35 3925        ← UL file number E353925
94V-0           ← UL flammability rating
```

### 2.6 UART test pads — `TX  RX  3.3V  GND` `VERIFIED`

Four gold-plated test pads on the board edge, silkscreened `TX`, `RX`, `3.3V`,
`GND`. The factory kernel command line is

```
console=ttyS1,115200n8n
```

(`PARMw` block, `E-027` `VERIFIED`), so these pads are the **boot console**.

This is the single most useful thing the teardown produced: it replaces the
"no data service on the LAN" dead end with a first-class access path.

### 2.6b The **signal pads** on the right edge — `VCOM  GND  SW-  SW+  VBAT+  MIC  VLED+  3.3V  2G  1.5V` `VERIFIED` (the silkscreen) / `UNKNOWN` (what `VCOM` carries)

A **second** column of round test pads, on the **right** edge of the main
board — a different set from the UART's four (§2.6, on the *left* edge).
Read off the teardown photo
(`markings/vcom-signal-pads.jpg`, a crop of `photo2-board-full.jpg`), the
silkscreen names them, top to bottom:

```text
VCOM  GND      ← the pair the multimeter wants
SW-   SW+
VBAT+ MIC
VLED+ 3.3V
2G    1.5V
```

⇒ **the column is a list of signals to measure against the board's ground** —
that is what `3.3V`, `1.5V`, `VBAT+` and `VLED+` are, and why a `GND` pad
sits beside them. So the board **has a named `VCOM` pad**, and the rail's
voltage could be read there without opening anything or identifying a chip.

⚠ **But what that pad carries is `UNKNOWN` — and the two candidates are
different in kind:**

| the pad could be | what a meter would read | the label |
|---|---|---|
| the **TPS65185's VCOM output** — the bias rail the glass needs | **−0.3 … −2.5 V** (the rail is **negative**, E Ink's ED060 §6.2) | `INFERRED` — the label and the column's purpose fit a rail |
| the **EBC's `EBC_VCOM` control line** — a SoC GPIO (`GPIO0b5`, `E-102`) | **0 V or 3.3 V** — a logic level | `INFERRED` — the board has a GPIO by that name, and the EBC's own control pin is called `EBC_VCOM` |

⇒ **the reading settles it, and the project's own tooling refuses the wrong
one.** The rail is negative and the control line is not: a reading of
−0.3 … −2.5 V *is* the rail, and anything else is not. And
`scripts/vcom-from-meter.py` **refuses** every reading outside
**300 … 2500 mV** — so a probe on the wrong pad cannot become the next
image's voltage: it is refused, loudly, with the reason.

⇒ **the fallback is unchanged** and stays the recommendation of
`research/unknown-aspects-wave2/VCOM-VOLTAGE-AND-I2C-CLOCK.md` §4.2: the
**TPS65185's own VCOM output pin** is the point that is *knowable* without a
schematic, because the IC is the only endpoint of that net that is on the
board and identifiable. The pad is the **cheapest first try**; the chip's pin
is the **certain** one.

### 2.7 Touch panel `VERIFIED` (flex), controller `UNKNOWN`
An orange flex marked `-01A-V2` with a chip-on-flex controller (marking not
legible) and its own component designators `C2 C3 C4 C5`, `R1`, `R2`, `D1`, `L1`
— the classic capacitive-touch electrode network. The factory image names a
**Cypress CYTTSP** controller (`E-046`, `CORROBORATED`); the COG on this flex is
probably that part, but the marking could not be read, so it stays `UNKNOWN`.

### 2.8 E-Ink panel, battery, crystals

| Item | Observation | Confidence |
|---|---|---|
| E-Ink panel interface | orange flex from the board to the panel, with a white assembly label (legible fragment `1.73` in photo 2, `3.7V` on a neighbouring label in photo 1) | `VERIFIED` (presence), label meaning `UNKNOWN` |
| E-Ink controller | **not visible** — it lives on the panel module, which was not opened | unchanged (`UNKNOWN`, `Q-003`) |
| Battery | LiPo pouch cell, red/black leads soldered to the board, a third grey wire | `VERIFIED` |
| Crystal on the main board | `24.000` | `VERIFIED` |
| Crystal on the RF board | `24.000` | `VERIFIED` |
| Antenna | `ANT` pad + coax pigtail, `EARF` element on the RF board | `VERIFIED` (text) |

---

## 3. What the teardown settles

| Previously open question | Status after the teardown |
|---|---|
| Exact SoC | **CLOSED** — RK2906 (`VERIFIED`, top mark + GPU family cross-check) |
| Physical NAND | **CLOSED** — Micron 4 GB x8 MLC TSOP-48 (`VERIFIED`) |
| DRAM | **CLOSED** — WINS `VP5TQ2G1635FFP-F9`, 2 Gbit = **256 MiB** DDR3 (128M×16, 96-ball); a Rockchip-validated RK290x part |
| Register map | still open — but the **UART console** is now a practical way to read `/proc/iomem` |
| E-Ink controller | still open — the controller is on the panel module, not on this board |
| Wi-Fi | **CLOSED** — RTL8188EUS on USB (`VERIFIED`) |
| Board identity | **CLOSED** — `IDIG P020 V1.1`, 2013-09-16 |

---

## 4. Consequences for the firmware work

1. **The RK2918 peripheral map must be re-derived.** `research/rk29-reference/RK2918-PERIPHERAL-MAP.md`
   is a tree of the *wrong die*. The EBC entries (`0x10114000`, IRQ 47) are still
   the best evidence available because they were cross-checked against the factory
   kernel's own board data; every other address is RK2918-flavoured and needs an
   RK2906 source (RK2906 TRM / kernel tree) before use.
2. **The `rk2918` cargo feature is compile-only and stays off** (ADR 0009). Its
   contents are now explicitly labelled "RK2918-tree addresses, unverified on
   RK2906".
3. **The E-Ink work is unaffected** by the SoC change: the EBC driver, ioctl ABI
   (`0x7000–0x7003`), the 13 refresh modes and the LUT codec were all recovered
   from the factory kernel itself, not from a public tree.
4. **The DRAM at 256 MiB** matches the firmware's own arithmetic (the EBC waveform
   buffer is 1 MiB at `0x6BE00000`, i.e. the 190th MiB of DRAM) and the
   `WAV_ADDR` story (`E-024`) is unaffected.

---

## 5. Corrections to the evidence base

| ID | Previous claim | New status |
|---|---|---|
| `E-002b` | Physical part "RK2918-class silicon (RK2908/RK2918), `INFERRED`" | **REJECTED** → the part is **RK2906**, `VERIFIED` |
| `E-009` | "single ARM Cortex-A8 core (ARMv7-A)" `CORROBORATED` | **CONFIRMED** — single Cortex-A8 core. The SDK defconfig builds for an A8-class core (`CONFIG_VFP=y`, `CONFIG_VFPv3=y`, `CONFIG_NEON=y`, no `CONFIG_VFPv4`), which excludes A7. See `research/device/RK2906-SOFTWARE-RECON.md` §1.4 |
| `E-008b` | Physical NAND `UNKNOWN`; "Hynix inferred" from the loader | **CLOSED** — Micron **4 GB** x8 MLC TSOP-48, `VERIFIED`; the Hynix inference is retracted |
| `E-029b` | DRAM ≥ 192 MiB, "likely 256 MiB", exact total `UNKNOWN` | **CLOSED** — 256 MiB, `VERIFIED` from the part number (`VP5TQ2G1635FFP-F9`, 2 Gbit DDR3) |
| `E-045` | Wi-Fi RTL8188EU(S), `CORROBORATED` | **VERIFIED** — RTL8188EUS on USB |
| `E-048` | RK2918 peripheral base addresses "tree-`VERIFIED`" | now **RK2918-flavoured**, must be re-derived for RK2906 |

---

## 5b. The console attempt of 2026-11-05 — what it showed

The UART route was tried with a USB-TTL adapter on the four pads, with the
adapter **powered from the board's own `3.3V` pad** (so the levels and the
ground are the board's, and the `3.3V` jumper of the adapter on `3.3V`).
The adapter enumerates on the Mac and its activity light comes on when the
book powers on — **the board transmits on that line**.

What the capture did *not* get, however, is any byte:

* at **115200** (the kernel's `console=ttyS1,115200n8n`) — nothing, over a
  window that covered two boot cycles;
* at **1500000** (the SDK's debug UART, which the Bluetooth chip shares) —
  nothing;
* at 921600 and every other speed a Rockchip board is configured with —
  nothing.

Two things must be read together with that:

* the **adapter then disappeared from the USB bus** mid-session (`Device not
  configured`, and no `/dev` node afterwards), so at least the later windows
  were reading a port that was going away;
* the earlier cycles in the USB log are **not** evidence of a spontaneous
  reboot loop — the owner was pressing `Reset` at the time, because the
  screen looked frozen. The "reboot every 30-60 s" reading is therefore
  **withdrawn**: what the capture saw was the book going in and out of the
  loader under manual control.

⇒ The console route is still open, and the next attempt is one command:
`scripts/uart-sweep.py` tries ten speeds, reopening the port for each (an
adapter that is unplugged and plugged back in comes back as a new node, and
a capture that does not survive that silently reports nothing).

---

## 6. Recommended next step — the UART console

Nothing else in this document unlocks as much as the four pads. With a 3.3 V
USB-TTL adapter (`TX`→`RX` pad, `RX`→`TX` pad, `GND`→`GND`; the `3.3V` pad is
only for a reference or for powering a 3.3 V device — **do not feed the board from
it**) the reader's own boot log becomes readable at 115200 8N1:

* `dmesg` → actual DRAM size, NAND geometry/ID, detected peripherals, panel size;
* `/proc/iomem` → the **real** peripheral map of *this* board, which replaces the
  RK2918 tree guess;
* `/proc/mtd` → the device's own partition table (and whether the `mtdparts`
  string in the factory cmdline is really the one in force);
* the loader/`FlashBoot` output → the real `wav_addr` and the NAND read-retry path;
* if the vendor userland starts a shell on `ttyS1` (Rockchip SDK images often do),
  a full userspace with `busybox`, and the E-Ink `/dev/ebc` node.

That route needs no ADB, no USB driver, no network service — the three things that
are currently unavailable on this device.

A helper is included:

```bash
scripts/uart-console.sh                       # auto-detect the adapter
scripts/uart-console.sh /dev/cu.usbserial-0001 # or name the port explicitly
```

It sets 115200 8N1 raw mode and writes the capture to `research/device/uart/`
(git-ignored — the captures are device data, not repository content).

**Safety.** The reader must be on battery or its own charger while the serial
adapter is attached, and the adapter must be **3.3 V** — feeding 5 V into
`3.3V`/`RX` risks the SoC. Do not power the board from the adapter's VCC.

**Adapter choice (2026-11-08).** The adapter must be **powered from the Mac's
USB**, not from the book's `3.3V` pad: that rail collapses during a reboot and
takes the adapter's receiver down exactly while the console talks — the most
likely reason the first capture returned nothing. The CH341A/CH340/FT232RL/
CP2102 families all work at 3.3 V logic; the level is set by the *module*, so
measure the adapter's TX idle level before it touches the book's RX pad.
Full wiring, level check and macOS node names:
`research/device/UART-ADAPTER-SELECTION.md`.
