# What E Ink publishes, and what it settles for us (2026-11-11)

**Scope.** The panel is an E Ink **AMEPD** module — the container names it
`V220_C200_60_WN8231_ED060SCET1_B` (`E-209`). This note collects what is
**publicly** documented about that family, what it settles, and — just as
important — what it proves cannot be got without the device.

**Why this note exists.** The simulator's three missing numbers are the
rail's **voltage**, the refresh's **duration** and the glass's **residual
image**. Two of them were still open on the device alone, and this note
shows what the vendor's own published material does and does not add.

---

## 1. The sources, and what each one is

| # | source | what it is | how it was obtained |
|---|---|---|---|
| S1 | **E Ink `800-1101 Rev01`** — *AF 16 Tone Grayscale 5-Bit Waveform Flash File Product Specification* (2017-01-11, 5 pages) | E Ink's **own** description of the waveform file's structure and of the **standard update-mode taxonomy** with its typical times and ghosting ratings | a board vendor's product page (Waveshare) — E Ink publishes panel specifications **under NDA**, so a public copy is a third-hand excerpt. It **never names** our panel |
| S2 | **E Ink's ED060 family datasheets** — `ED060SCE`, `ED060SCM`, `ED060SCT` (600×800, 16 grey levels) | the panel's **geometry, the rails and the pinout**; VCOM is stated as *"recommended to be set in the range of the assigned value ± 0.1 V"*, and §6.2 *"Panel DC characteristics"* gives the common voltage itself — **−2.5 … −0.3 V**, typ **"Adjusted"** — i.e. the panel's **range** and the **sign**, but not the per-lot **value** (`E-304`) | public (`beyondinfinite.com`, Waveshare) |
| S2′ | **E Ink's own `ED060SCE-V1.pdf`** (24 pages, "E Ink Holdings Inc.", `P-511-614 (V:1) Ver:001`, sha256 `cd77ded0…f92f14`) — the **authoritative** document for the model the container names (`ED060SCET1`) | the same rows as S2, in E Ink's own words: §5-1 *"Connector type: AXT434124"*, §6-2 `Common voltage VCOM Min −2.5 Typ Adjusted Max −0.3 V`, §8-1 *"The module ED60SCE is applied at a maximum screen refresh rate of **85Hz**"* | public (`beyondinfinite.com`) |
| S3 | `github.com/developing-today/hardware-doc` — the e-paper subject guide (compiled 2026-08-30) | a community compilation that **quotes S1** and links the ED052TC4/TPS65186 records; it is a **secondary** source and says so | public |
| S4 | the **factory's own waveform container** (`research/eink/artifacts/waveform-tb176fl-board.rkf`) and the RK2906 OEM packet beside it | this board's container and a **second, different** panel's container | read off the device (`E-209`) and fetched from the OEM tools |

### 1a. Which of the sheets is **ours** (2026-11-11, `E-306`)

The project held **two** Waveshare sheets and had them the other way round.

| | `6inch-e-paper-datasheet.pdf` | `6inch_HD_e-Paper_Specification.pdf` |
|---|---|---|
| module | **600 × 800** — *this* panel (`E-043b`) | **1072 × 1448** — a different panel class |
| connector | `AXT434124`, 34 pins | `FH34S-34S-0.5SH(50)`, 34 pins |
| logic VDD | 3.0 … 3.6 V | 1.7 … 2.1 V |
| `VCOM` | **−2.5 … −0.3 V** (300 … 2500 mV) | −3.5 … −1.5 V |
| its own §"Refresh Rate" | *"The module **ED060SCT** is applied at a maximum screen refresh rate of 85Hz"* | *"The module is applied at a maximum screen refresh rate of 85Hz"* |

⇒ the **600 × 800** sheet is the right one, so **the VCOM band the project
uses is right** — and it is now cited to **E Ink's own** `ED060SCE-V1.pdf`
(S2′), which states the same rows. ⇒ the **naming slip is the vendor's**: the
Waveshare copy calls the module `ED060SCT`, E Ink's own sheet calls it
`ED060SCE` (and EPDiy lists **both** as 6-inch 600 × 800, 34-pin modules — so
they are siblings, and the *HD* sheet belongs to neither). ⇒ the *HD* sheet's
`−3.5 … −1.5 V` belongs to a **1072 × 1448** panel and must never be used for
ours.

---

## 2. The VCOM: it is **per-lot**, and it is **not** in our container

**S1's model.** A waveform file carries, among others, the **AMEPD part
number**, a **frame rate**, and — at offset `0x19` — a **VCOM offset**, with
the instruction *"User should set the Vcom to VCOM stored in the module flash
plus the VCOM_OFFSET"*. **S3 §1.2, §5.2**: the VCOM lives in the **panel's
own flash** (an SPI EEPROM on the FPC) and the waveform carries an offset to
it; *"the right value is a property of the individual panel lot"*.

**⇒ the consequence for us.** The voltage is **not** in the Rockchip data
packet the loader stages — it is in the panel module's own storage, and that
storage is **not reachable on this board**: the ED060SCE's own connector
(`AXT434124`, 34 pins) has **no SPI pins at all** — no SCL, no NCS, no SDI,
no SDO (the datasheet's §5.1 pin table, read in full). ⇒ the module's flash
is not brought out on this panel's FPC, so no program here can read it, with
any driver (`E-305`). The project's own conclusion stands (`E-252`,
`E-264`): the number comes from the device or from a meter — and of the
three places E Ink names, only two are reachable at all.

**⇒ and we can now *prove* the container does not carry it.** The two
containers in S4 have **identical** bytes where a per-panel voltage would
have to be:

```text
waveform-tb176fl-board.rkf   0000  14 97 00 00 d0 0a 00 00 72 6b 66 3a …
waveform-rk2906-oem.rkf      0000  30 13 01 00 d0 0a 00 00 72 6b 66 3a …
                                size  hdr  "rkf:v1.0.108/16/13" / "…108/21/12"
…
ED060SCET1_B  1f 00 00 00  02 00 00 00  ← the same in both
ED060XC5_CTC  1f 00 00 00  02 00 00 00  ← the same in both
```

The two containers name **different panels** (`ED060SCET1_B` and
`ED060XC5_CTC`) and differ in the size, in the header word and in the
version string — but the two words after the panel code (`0x1F` and `0x02`)
are **identical**. A per-panel voltage would have to differ; a constant does
not. **⇒ the words after the panel code are constants of the container
format, not a VCOM.**

**⇒ what the device can still tell us.** The TPS65185 keeps its registers
across a power cycle of the SoC — it sits on the battery's rail — so what is
in its VCOM registers is **the last voltage this unit was told to use**. The
factory programs it in exactly one place, from the OEM's user-space ioctl
(`E-264`), so a non-zero code means somebody programmed this unit.
**⇒ the kernel now reads those registers *before* it writes its own code**
(`firmware/kernel/src/vcom_hw.rs`), and the console says what the chip held.

⚠ **What that is, and what it is not.** It says what the chip was **told**,
not what it **puts out** — the register is a number in the chip, the rail is
a voltage on a pad. The **meter** still decides (`E-252`, `H-014`). And a
code that was already there may be the factory's voltage *or* a leftover of
an earlier run of this project's own image; the console says both.

**S2's contribution.** The ED060 family datasheet states the panel's rails —
`VNEG` **−15 V**, `VGG` **+22 V**, `VDD` 3.3 V, and *"Vcom is recommended to
be set in the range of the assigned value ± 0.1 V"*. The word is
**"assigned"**: the datasheet assigns it per lot and does not publish it.
**⇒ the geometry and the rails are now corroborated against the panel's own
family datasheet** (600×800, 16 levels, 0…50 °C operating, the same outline
and pixel pitch as the ED060SCT) — and the **assigned** VCOM is confirmed to
be the one number the datasheet does not give.

**⇒ and §6.2 does give the VCOM's *band* — and its sign (`E-304`).** §6.2
*"Panel DC characteristics"* states the common voltage and the border supply
as one row (verbatim):

```text
Border supply   VCOM   Min −2.5   Typ "Adjusted"   Max −0.3   V
Common voltage  VCOM   Min −2.5   Typ "Adjusted"   Max −0.3   V
ICOM  Max 0.25 mA
Asymmetry source  VAsym = VPOS + VNEG, Min −800, Typ 0, Max 800 mV
```

⇒ **the panel's VCOM is negative, and its magnitude is 300 … 2500 mV.** The
typ column says **"Adjusted"**: the value is **assigned per lot** and
published nowhere. The sibling 6-inch HD sheet (the `ED060SCT` family) gives
the same row as **−3.5 … −1.5 V** — so the family publishes **negative**
common voltages, in the **0.3 … 3.5 V** band depending on the variant.
`CORROBORATED` (E Ink's own published row).

**⇒ what §6.2 settles, and what it still does not.** It settles the **sign**
(negative) and the **band the glass can take** (a magnitude of
**300 … 2500 mV**). It does **not** settle the **assigned value** — the one
number the lot was built for — which stays `UNKNOWN`, and the **meter**
(`H-014`) still decides. The sheet's own note — *"Vcom is recommended to be
set in the range of assigned value ± 0.1 V"* — is a tolerance **around** the
assigned value, not a substitute for it. The sheet's power-up order is
*"1. VSS → VDD → VNEG → VPOS (Source driver) → VCOM"*: the common voltage
comes up **last**, after the source driver's rails.

⚠ **and that band is the *panel's*, not the chip's.** The TPS65185's own VCOM
amplifier spans **0 … −5.11 V** (codes 0…511, units of 10 mV) — **wider**
than the panel's band. ⇒ **a voltage the chip can hold is not a voltage the
glass may be driven with**, and the two ranges must not be confused
(`E-304`). The project now acts on this: the candidate is **1500 mV** (the
old **4700 mV** was outside the panel's band, and the chip's wider range is
why it was never caught), and a **panel-driving** build refuses any voltage
outside **300 … 2500 mV** (`firmware/kernel/src/vcom_hw.rs`,
`scripts/build-board-image.sh`).

---

## 3. The update modes: E Ink's own table of times and ghosting

**S1, at 25 °C and an 85 Hz frame rate** (quoted by S3 §6.1, which marks it
`[DOC-EINK]`):

| mode | transitions | ghosting | intended use | typical |
|---|---|---|---|---:|
| **INIT** | anything → white | n/a | erase completely; use when memory does not match the optical state | **2000 ms** |
| **DU** | any grey → black or white only | Low | monochrome menus, text entry, pen | **260 ms** |
| **GC16** | 16 greys → 16 greys | **Very low** | high-quality images — the reference full update | **450 ms** |
| GL16 | 16 → 16 | Medium | text on white | 450 ms |
| GLR16 / GLD16 | + states 29/31 | Low | text on white, reduced flash | 450 ms |
| **A2** | black/white only | Medium | fast page flipping, animation, at reduced contrast | **120 ms** |
| DU4 | any grey → 4 greys | Medium | anti-aliased menu text | 290 ms |

**⇒ what it gives the simulator.** Two things, both **cross-checks** and
neither a substitute for a measurement on *this* glass:

1. **A vendor's typical duration per mode** — 450 ms for the GC16/GL16
   family, 120 ms for A2, 2000 ms for the erase. The project's measured
   per-phase price (`E-295`) can be compared against them: the ratio is the
   only thing that transfers, because the *phases* differ between waveform
   families and across the film generations (`E-193`).
2. **E Ink's own ghosting scale, in words**: GC16 *very low*, DU *low*,
   GLR16/GLD16 *low*, GL16/A2/DU4 *medium*. It is **ordinal**, not a number
   — but it is the vendor's own ordering of the modes, and it is the closest
   public thing to the "residual image" the simulator's residue model
   approximates.

**⇒ what it does *not* give.** The absolute residue. The ghosting rating is
a word, and the value behind it is a property of the film and the lot.

### 3a. The 85 Hz is **the panel's own** rate — and the typical times are counted in it

**The rate is not only in S1.** The panel's own datasheet states it (§8-1 of
E Ink's `ED060SCE-V1.pdf`: *"The module ED60SCE is applied at a maximum screen
refresh rate of 85Hz"*), and both sheets measure their power figures *"using
85Hz waveform"* — so the 85 Hz belongs to the **waveform**, not to the glass
(`E-306`).

**⇒ and S1's typical times are given *at* that rate** — which makes them
countable:

| mode | S1's typical | passes at 85 Hz | this board's own row |
|---|---:|---:|---|
| GC16 | 450 ms | 38.25 | `0xD1`, **54** phases at 22 °C |
| A2 | 120 ms | **10.2** | `0x111`, **10** phases at 22 °C |
| INIT | 2000 ms | 170.1 | — |

⇒ **one waveform phase is one full-panel pass** (`INFERRED`, `E-306`): the
phases are applied at the declared rate, so a refresh of `n` phases takes
`n / 85` seconds. The A2 row is the sharpest check — E Ink's own typical time
for it is **120 ms**, and this board's fast monochrome row has **ten** phases,
which at 85 Hz is **117.6 ms**.

⇒ **what that buys the simulator.** A *prediction* instead of a typed-in
placeholder: the plan's own phase count over the panel's own declared rate,
scaled by the driven area (`EBC` window, `E-174`). It is **falsifiable** —
the board's measurement (`E-295`) confirms or refutes it, and wins.

**⇒ E Ink's own guidance on the white flash**, which explains a behaviour
every e-reader shows (S1, quoted by S3 §6.1): *"The use of a white image in
the transition from 4-bit to 1-bit images will reduce ghosting and improve
image quality for A2 updates"*, and *"It is also recommended to use a white
image after a sequence of A2 updates"* — followed by a **GC16**. **⇒ the
white flash on a Kindle every few page turns is specified by the
manufacturer, not a bug** — and it is the same escalation the project's
scheduler already performs by count (`max_partials_before_full`).

---

## 4. The panel's physics, in one paragraph

**S3 §1** (a community source, but the physics is not in dispute): the film
is a layer of microcapsules between a front electrode and a patterned back
electrode; a field moves charged pigment, and the viscous fluid keeps it
there — that **bistability** is why a static image costs nothing to hold. A
pixel is therefore addressed by a **sequence of pulses over time**, not by a
voltage: *"the waveform … depends on the starting level, the target level,
the film temperature and the panel lot"*. **Particle migration takes hundreds
of milliseconds**, which is why every duration above is in the hundreds of
milliseconds and none of them is a bus-transfer time.

**⇒ and the waveform is per-lot**, which is why the project's own container
(this reader's, recovered from its NAND) is worth more than the RK2906
reference packet's: the reference packet names a **different panel**
(`ED060XC5`, 1024×758) and its tables describe that one (`E-209`, `E-204`).

---

## 5. What this note settles, and what it does not

| question | before | after |
|---|---|---|
| is the VCOM in our waveform container? | `UNKNOWN` | **No** — the two candidate words are identical in two different panels' containers (`§2`); the datasheet now bounds the value, but only its **band**, not the lot's (`§2`, `E-304`) |
| what does the ED060 family's datasheet say about VCOM? | — | §6.2: the common voltage is **−2.5 … −0.3 V**, typ **"Adjusted"** — the panel's **range** (a magnitude of **300 … 2500 mV**) and its **sign**; the **assigned** per-lot value is still published nowhere (`§2`, `E-304`) |
| what did the factory last tell this unit's TPS65185? | `UNKNOWN` | **readable** — the kernel reads it before writing its own code (`§2`) |
| what are E Ink's typical update times per mode? | — | **450 / 120 / 2000 ms** for the GC16-GL16 family, A2 and INIT (`§3`) |
| what is E Ink's own ghosting scale? | — | ordinal per mode: GC16 *very low* … A2 *medium* (`§3`) |
| the **absolute** residue of this glass | `BLOCKED_HARDWARE` | **still `BLOCKED_HARDWARE`** — a film's property, and the photo is the only way (`E-252`, `H-014`) |
| the **absolute** duration of this glass | `BLOCKED_HARDWARE` | **still `BLOCKED_HARDWARE`** — but now **measurable** on the device in one visit (`E-295`) |

---

## 6. The sources, for the record

* E Ink `800-1101 Rev01` — *AF 16 Tone Grayscale 5-Bit Waveform Flash File
  Product Specification*, 2017-01-11, 5 pages — public copy:
  `https://waveshare.com/w/upload/c/c4/E-paper-mode-declaration.pdf`
  (⚠ a board vendor's upload pool; the document carries E Ink's own NDA
  notice on its first page and **does not name our panel**).
* E Ink `ED060SCE` technical specification (§6.2 *"Panel DC
  characteristics"* — the VCOM row) —
  `https://www.beyondinfinite.com/lcd/Library/E-Ink/ED060SCE-V1.pdf`;
  `ED060SCM` — `…/ED060SCM-V0.3.pdf`; the Waveshare `ED060SCT` copy —
  `https://files.waveshare.com/upload/7/7c/6inch-e-paper-datasheet.pdf`.
* `github.com/developing-today/hardware-doc` — `guides/hardware/e-paper-displays.md`
  and `vendors/e-ink/README.md` (the secondary source for the table in §3
  and for the NDA boundary).
* This project's own artefacts: `research/eink/artifacts/README.md`,
  `research/eink/EPD-ABI-AND-MODES.md`, `research/unknown-aspects-wave2/VCOM-VOLTAGE-AND-I2C-CLOCK.md`.

**On the evidence labels.** Everything quoted from S1 and S2 is a **vendor's
own published statement** about *a* panel or *a* waveform family. It is
`CORROBORATED` for the taxonomy and the geometry, and it is **not** a
specification for this reader's glass. The project's own labels are in
`research/EVIDENCE-INDEX.md` (`E-296`).
