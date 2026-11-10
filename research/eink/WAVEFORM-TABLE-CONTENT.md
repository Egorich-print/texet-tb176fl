# What the board's own waveform tables actually drive (2026-11-10)

**Companion:** `research/eink/EBC-PHASE-TABLE.md` (the six record formats),
`research/eink/WAVEFORM-MODE-MAP.md` (the mode → path dispatch),
`research/eink/VENDOR-LUT-CODEC.md` (the codec).

**Sources:** this board's own container
(`research/eink/artifacts/waveform-tb176fl-board.rkf`, `E-209`) and Rockchip's
RK2906 OEM reference packet (`waveform-rk2906-oem.rkf`, `E-204`). Neither is
committed — they are third-party binaries — so the *facts* are pinned in
`crates/platform-rk29/src/waveform.rs` (`BOARD_TABLE_SHAPES`, `E-280`) and the
tables are re-measured by the test
`the_board_tables_have_the_shape_we_pinned` whenever the artefact is present.

---

## 1. The finding

The container does not hold one waveform per mode. It holds **five tables**
(the rows), and the thirteen modes pick among them by the driver's dispatch
(`ModePath::for_mode_id`, replayed under Unicorn). Measuring what each of
those tables *drives* — not how many phases it runs — changes the picture
completely:

| mode | vendor name | table | phases at 22 °C | grey levels driven | code 1 / code 2 |
|---:|---|---|---:|---:|---|
| 0 | `EPD_AUTO` | `0xD1`, merged with `0x191` (slot 5) | 54 | **16** | 5826 / 5902 |
| 1 | `EPD_OVERLAY` | `0xD1` | 54 | **16** | 5970 / 5970 |
| 2 | `EPD_FULL_GC16` | **`0x111` (default)** | 10 | **2** | 9 / 9 |
| 3 | `EPD_FULL_GL16` | `0xD1` | 54 | **16** | 5970 / 5970 |
| 4 | `EPD_FULL_GLR16` | `0xD1` | 54 | **16** | 5970 / 5970 |
| 5 | `EPD_FULL_GLD16` | `0x91` (RST form) | 157 | **16** | 15360 / 15360 |
| 6 | `EPD_FULL_GCC16` | `0x191` (gray-2 form) | 22 | **16** | 204 / 198 |
| 7 | `EPD_PART_GC16` | `0xD1` | 54 | **16** | 5970 / 5970 |
| 8 | `EPD_PART_GL16` | `0xD1` | 54 | **16** | 5970 / 5970 |
| 9 | `EPD_PART_GLR16` | `0xD1` | 54 | **16** | 5970 / 5970 |
| 10 | `EPD_PART_GLD16` | `0x151` | — | — | **empty on this board** (`E-209`) |
| 11 | `EPD_PART_GCC16` | `0xD1` | 54 | **16** | 5970 / 5970 |
| 12 | `EPD_A2` | **`0x111` (default)** | 10 | **2** | 9 / 9 |

The Rockchip OEM reference packet — a **different** panel, but the same
vendor's file format — shows the **same structure**: modes 2 and 12 drive two
levels there as well (10 phases, 9/9), mode 7 drives all sixteen (54 phases,
6039/6039). So this is a property of the **file**, not of this board.

### The default row is a two-level waveform

The `0x111` row's table is `phases × 64` bytes — sixteen grey levels, each
with a u32 of sixteen 2-bit lane codes — and it is almost empty:

```
phase 0..8:  grey 0  → lane 15 → code 2
             grey 15 → lane  0 → code 1
             grey 1..14 → nothing
phase 9:     nothing at all
```

Two of the sixteen levels carry a code. That is an **A2-style** waveform: it
asks the panel for black or white and nothing between — which is exactly what
`EPD_A2` (mode 12) is for, and **not** what a sixteen-grey full refresh is
for.

### The consequence: a black pixel gets no drive code out of it

Under the driver's own lane array (the lane word the factory derives — all
zeros, `E-143`), the black code sits in a lane the black pixels are not in.
Running the project's own `apply_phase_table` over the board's own table:

| mode | phases | a black pixel gets a drive code in |
|---|---:|---|
| 2 (`EPD_FULL_GC16`) | 10 | **0 of 10 phases** |
| 7 (`EPD_PART_GC16`) | 54 | **46 of 54 phases** |
| 12 (`EPD_A2`) | 10 | **0 of 10 phases** |

So the mode this kernel called *full* (`EPD_FULL_GC16`, mode 2) could not
darken a black pixel at all: the panel was never told to. The mode it called
*partial* could.

The pinned vector for the default row makes this a **regression test**
without the vendor blob:
`the_two_level_table_gives_a_black_pixel_no_drive_code`
(`crates/platform-rk29/src/waveform.rs`).

---

## 2. The balance of the drive (`E-282`)

Which codes a table holds says *what the panel is told*. It does not say
*whether the pixel ends up somewhere else* — and that second question has
the answer in the same table, in the **balance** of the two polarities.

A waveform drives a pixel by pushing the glass up in some phases and down in
others. Where the two cancel, the pixel **does not move**: it keeps its
tone, ghost included. Counting the two polarities per (target, carried
tone) pair gives the imbalance, and the `0xD1` GC16 row — the row the
compositor's full and partial refreshes read — comes out as a clean
structure (54 phases at 22 °C, the number is `count(code 1) − count(code 2)`;
rows are the target grey, columns the carried tone, `0` is white, `15` is
black):

```
      lane:  0   1   2   3   4   5   6   7   8   9  10  11  12  13  14  15
g 0:         0  -3  -4  -6  -8  -8  -9  -9 -11 -11 -11 -15 -18 -18 -19 -21
g 1:         3   0  -1  -3  -5  -5  -6  -6  -8  -8  -8 -12 -15 -15 -16 -18
g 2:         4   1   0  -2  -4  -4  -5  -5  -7  -7  -7 -11 -14 -14 -15 -17
g 3:         6   3   2   0  -2  -2  -3  -3  -5  -5  -5  -9 -12 -12 -13 -15
g 4:         8   5   4   2   0   0  -1  -1  -3  -3  -3  -7 -10 -10 -11 -13
g 5:         8   5   4   2   0   0  -1  -1  -3  -3  -3  -7 -10 -10 -11 -13
g 6:         9   6   5   3   1   1   0   0  -2  -2  -2  -6  -9  -9 -10 -12
g 7:         9   6   5   3   1   1   0   0  -2  -2  -2  -6  -9  -9 -10 -12
g 8:        11   8   7   5   3   3   2   2   0   0   0  -4  -7  -7  -8 -10
g 9:        11   8   7   5   3   3   2   2   0   0   0  -4  -7  -7  -8 -10
g10:        11   8   7   5   3   3   2   2   0   0   0  -4  -7  -7  -8 -10
g11:        15  12  11   9   7   7   6   6   4   4   4   0  -3  -3  -4  -6
g12:        18  15  14  12  10  10   9   9   7   7   7   3   0   0  -1  -3
g13:        18  15  14  12  10  10   9   9   7   7   7   3   0   0  -1  -3
g14:        19  16  15  13  11  11  10  10   8   8   8   4   1   1   0  -2
g15:        21  18  17  15  13  13  12  12  10  10  10   6   3   3   2   0
```

Three things fall out of it, and they are the whole of the differential
behaviour of this panel:

1. **The diagonal is zero.** A pixel that is already at its target is
   **not moved** — the drive cancels out. That is why a differential update
   leaves the ghost of an unchanged pixel behind: the panel is never told to
   move it. (And the sign always follows `target − carried`, so the
   imbalance says which way the pixel goes.)
2. **The greys collapse into eleven states** — `{0} {1} {2} {3} {4,5} {6,7}
   {8,9,10} {11} {12,13} {14} {15}`. To this waveform a pixel at 4 and a
   pixel at 5 are the same state, and neither moves the other.
3. **The imbalance grows with the distance** between the target and the
   carried tone, up to `±21` at the extremes. So the **strongest** drive
   for a target is the far end of the scale from it: lane 15 for a target
   of 0…7, lane 0 for a target of 8…15.

The two-level row (`0x111`, mode 12 `EPD_A2` and mode 2) is the same
picture with two numbers in it:

```
g 0:  …  -9 at lane 15 only
g15:  …   +9 at lane 0 only
g 1…14:  nothing at all
```

A **complete** binary flip: nine of the ten phases push one way, the tenth
is empty. Nothing else in that table moves anything.

And the `0x191` row (mode 6) is the same two flips with more phases (22),
while the `0x91` RST row (mode 5) balances out **everywhere** — its codes
cancel — although that row is a **broadcast** that resets the panel
(`E-141`). That is the limit of the measure: it counts the codes, and a
reset waveform's effect lives in the per-phase **amplitudes**, which the
two-bit code cannot show. Read the row as "the codes balance", not as "the
panel does not reset".

### What is pinned

* the **drive masks** (which pairs carry a code at all) —
  `BOARD_DRIVE_PAIRS`, `waveform_drives()`;
* the **balance** (which pairs cancel out) — `BOARD_STILL_PAIRS`,
  `waveform_moves()`;
* the **strongest lane** for a target — `strongest_lane()`.

Both tables are re-measured from the board's own container whenever the
artefact is present (`the_board_tables_have_the_shape_we_pinned`,
`the_board_tables_balance_the_pairs_we_pinned`).

---

## 3. What was changed

### The firmware's choice of mode

The compositor's three modes are mapped to the vendor's thirteen ids by
`firmware/drivers/src/mode_map.rs`, and that mapping is the **firmware's**
choice, not the hardware's. It now reads:

| compositor mode | vendor mode | table | why |
|---|---|---|---|
| `Full` | **`EPD_FULL_GL16` (3)** | `0xD1`, 16 levels | a full refresh must be able to show grey and to clean the panel |
| `Partial` | `EPD_PART_GC16` (7) | `0xD1`, 16 levels | the same waveform, driven over a region |
| `FastMono` | `EPD_A2` (12) | `0x111`, 2 levels | the two-level waveform is what A2 is for |

The full refresh used to read mode 2, whose table is the two-level one.

**What did not change:** the *dispatch* — which mode reads which row — is the
driver's own and was verified by replay under Unicorn (`E-193`). This
document does not touch it. What changed is **which mode the firmware asks
for**, and the reason is the table's content, measured above.

### The simulator

* the fast monochrome pass's **two-level** property is no longer an
  assumption in the simulator: it is read out of the board's own table
  (`texet_eink_simulator::levels_driven`), and the target is quantised
  because the waveform drives two levels — not because the mode is called
  "fast mono";
* the full and the partial refresh now read the **same** family, so what
  separates them in the model is **how much of the panel was driven** — and
  that is now stated in the model instead of being implied by three
  unrelated constants;
* **and the board's own tables now decide which pixels a refresh moves**
  (`E-282`). The simulator keeps the page's previous tones — the *source
  buffer* the driver carries, the lane array (`E-281`) — and asks the
  table's balance whether the pixel moves at all. A pixel the waveform
  leaves alone keeps its tone, ghost included, so a partial refresh leaves
  the ghost of an unchanged pixel behind exactly as the device does. The
  full refresh is the one that has to clean, so it drives every pixel **as
  if it were at the far end of the scale** (`strongest_lane()`), which is
  the strongest drive the table has and the only one that moves every
  pixel.

---

## 4. What is still open

* **What the two codes mean.** The DSP's meaning of the bytes is still
  `UNKNOWN`; the counts above are counts, not names. Which of the two
  darkens is not established.
* **The lane word.** The driver builds the lane array from zeros because the
  factory derives it (`E-143`) and because the RST row's table is a broadcast
  (`E-141`). The board's own tables for the modes we drive are **not**
  broadcasts, so `E-141`'s scope was too broad — it was established on the
  RST row (mode 5) and generalised. Whether the *factory's* real tables (the
  factory can also load a waveform from SPI, `epd_lut_from_spi_init`) are
  broadcasts is not settled here; the container's are not.
  **What the balance settles** (`E-281`, `E-282`): the table's second index
  is the **carried tone** of the pixel, so the array the driver builds must
  carry the page's previous tones — and the eighth image has to carry the
  **opposite extreme** for a full refresh, or a full refresh cannot clean a
  pixel that did not change.
* **The phase amplitudes.** The balance above counts the codes; the
  amplitude of each phase is the DSP's business. Where a waveform's effect
  comes from the amplitudes rather than from the code counts — the RST row's
  reset — the measure is blind, and says so.
* **The refresh time.** The phase counts are real; the duration of a phase is
  not (`BLOCKED_HARDWARE`).
* **The glass.** What the panel does with the codes is the glass's business
  (`BLOCKED_HARDWARE`).
