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

## 2. What was changed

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
  unrelated constants.

---

## 3. What is still open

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
* **The refresh time.** The phase counts are real; the duration of a phase is
  not (`BLOCKED_HARDWARE`).
* **The glass.** What the panel does with the codes is the glass's business
  (`BLOCKED_HARDWARE`).
