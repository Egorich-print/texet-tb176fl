//! Waveform-container parser (structure only).
//!
//! The container lives in the 1 MiB window at
//! [`crate::regs::WAVEFORM_WINDOW_BASE`], populated by the bootloader. The
//! format below is the recovered structure — see
//! `research/eink/EPD-ABI-AND-MODES.md` §7 for the per-claim evidence.
//!
//! What this parser can and cannot do:
//!
//! * ✅ validate the `rkf:v` magic (bytes 8–12, `epd_lut_from_spi_init`);
//! * ✅ enumerate the per-mode temperature-boundary tables (0-terminated
//!   byte lists at `0x91 + 0x40·k`) and the u32 offset tables that sit
//!   `0x1D` bytes below each of them (`epd_lut_data_get`);
//! * ✅ walk the waveform records (`{u32 size; u8 data[size]}`);
//! * ❌ decompress records — the vendor `zip_decode` algorithm is an open
//!   item (`research/eink/EPD-ABI-AND-MODES.md` §9). A record's decoded
//!   form (phases × 16 grey levels × u32) is known; its bytes are not.
//!
//! No field here is guessed: an offset that the disassembly did not show is
//! not in this module.

extern crate alloc;

use alloc::vec::Vec;

/// The magic bytes at header offsets 8..12 — `'r' 'k' 'f' ':' 'v'`.
pub const MAGIC: [u8; 5] = *b"rkf:v";

/// Where the magic sits in the header (the first 8 bytes are not consumed
/// by the recovered check sequence).
pub const MAGIC_OFFSET: usize = 8;

/// Where the vendor tag sits in the blob (`epd_lut_analying` @`0xC05A0EA0`).
pub const TAG_OFFSET: usize = 0x1C;

/// Where the 256 u32 weights sit in the blob (the de-XOR loop @`0xC05A0F2C`).
pub const WEIGHTS_OFFSET: usize = 0x6D0;

/// The largest payload the kernel accepts (`epd_lut_analying` rejects a size
/// field above `0x40000`).
pub const MAX_SIZE: usize = 0x4_0000;

/// The temperature boundaries the vendor waveform uses, in °C.
///
/// The driver clamps the panel temperature to `0..=49` (`epd_lut_data_get`
/// @`0xC05A0908`) and picks the record whose band covers it. **The boundaries
/// are the bands' *bottoms***: the band index is the number of boundaries that
/// are `<= temp` (see [`band_index`]), so band 0 covers **0…2 °C**, band 1
/// covers **3…5 °C**, and the last band covers **43…49 °C** — the clamp at
/// 49 °C is what ends it. Bands 0…10 are 3 °C wide, bands 11 and 12 are 5 °C
/// wide.
///
/// Which of the two readings the *vendor* intended — bottom or top — is
/// still `UNKNOWN` (`E-215`): it needs `epd_lut_data_get`'s scan re-read at
/// the instruction level. This reader follows the code, which is `VERIFIED`.
pub const TEMPERATURE_BANDS: [i32; 13] = [3, 6, 9, 12, 15, 18, 21, 24, 27, 30, 33, 38, 43];

/// The panel temperature the project **assumes** when nothing says otherwise.
///
/// **It is an assumption, not a measurement.** The board has no temperature
/// sensor in this firmware — the panel's own temperature is `UNKNOWN` — so
/// the refresh is planned for this number and the waveform record is read
/// out of the band it falls into (see [`band_index`]).
///
/// **It has to be ONE number for the whole project**, because the band it
/// selects decides how many phases the refresh runs: at 22 °C the `0xD1` GC16
/// row runs **54** phases, at 20 °C it runs **57**. The kernel plans with it,
/// the simulator models with it, and the two must not drift apart — a model
/// that predicted 54 phases for a refresh the device runs in 57 would
/// mispredict both the refresh's duration and its residue.
///
/// 22 °C is the project's nominal: it is the band the board's own tables are
/// read at across the research (`research/eink/WAVEFORM-TABLE-CONTENT.md`),
/// the band the calibration anchors use, and the band the QEMU model's
/// synthetic tables were cut for — so at this temperature the plan and the
/// drive agree down to the phase.
pub const NOMINAL_PANEL_TEMPERATURE_C: i32 = 22;

/// The **real phase counts** of the vendor waveform, one row per waveform
/// path and one column per temperature band (14 bands, see
/// [`TEMPERATURE_BANDS`]).
///
/// Measured from **this board's own** container — the one the loader stages
/// into the EBC window at `0x6BE00000`, recovered from the device's NAND on
/// 2026-11-09 (`E-209`). The phase count is the `u8` every record carries at
/// its own offset (`ldrb r6, [r3, r2]` @`0xC05A0960`), and the driver scales
/// it by 64 into the final LUT buffer (`lsl r6, r6, #6` @`0xC05A0998`). The
/// rows follow the driver's mode paths — `Mode1` (temp table `0x91`), `Mode2`
/// (`0xD1`), `Mode3` (`0x151`), `Mode4` (`0x191`) and the default path
/// (`0x111`) — and **which mode reads which row is the driver's business**,
/// pinned by [`ModePath::for_mode_id`] (replayed under Unicorn). **The row
/// labels below are the paths, not the mode families**: `EPD_FULL_GC16` (mode
/// 2) reads the *default* row, while `EPD_PART_GC16` (mode 7) reads the
/// *Mode2* row. An earlier reading of this table mistook the copy index for
/// the mode id and mislabelled every row (corrected 2026-11-04 in
/// `research/eink/EPD-ABI-AND-MODES.md` §7.2, and again on 2026-11-08 after
/// the live-device review found the stale labels still in the code).
///
/// These are hardware *facts* (how many phases the panel is driven through),
/// not vendor code — the same class of data as the register map. The
/// provenance is `research/eink/VENDOR-LUT-CODEC.md` §11; the test
/// `the_vendor_phase_table_matches_the_real_blob` pins every cell against
/// the blob itself.
///
/// **What the rows are, and what they are not.** A row is a *waveform table*
/// of the container (its own temperature-band list and records), not a
/// refresh mode. Which mode reads which row is the driver's business and is
/// pinned by [`ModePath::for_mode_id`]; what is *inside* a row is the
/// waveform file's business, and the numbers here are the **RK2906 reference
/// file's** — this reader's own waveform may hold different waveforms in the
/// same tables.
///
/// ⚠️ **The phase count is not a proxy for "how aggressive the waveform is".**
/// It is comparable *within* one row, and the rows are different vendor
/// waveform families with different structure — `EPD_FULL_GC16` runs 10
/// phases at 22 °C while `EPD_PART_GC16` runs 54. Any model that turns
/// "phases" into a residue by a single monotone law is therefore only
/// meaningful inside one family (see `docs/KNOWN-LIMITATIONS.md` and
/// `E-193`).
///
/// **Whose panel?** These numbers come from **this board's own** container —
/// the one the loader stages into the EBC window — recovered from the
/// device's NAND on 2026-11-09 (`E-209`). Its panel code is
/// **`V220_C200_60_WN8231_ED060SCET1_B`** (`PANEL_CODE` below), i.e. the
/// **`ED060SCET1`** panel of the V220 **C200** family — the 800×600 "Pearl"
/// panel this reader actually has (`E-043b`). The older numbers, taken from
/// Rockchip's RK2906 OEM packet (`ED060XC5`, **1024×758**, `E-204`), described
/// a *different* panel and were replaced by these on 2026-11-09.
///
/// What they buy: the ghosting model can no longer guess. The tables hold
/// between **10** and **157** phases, and the count *changes with the panel
/// temperature*, which no structural model could express. Which mode reads
/// which table is [`ModePath::for_mode_id`]'s business; the numbers above
/// are **this board's own container's**.
pub const VENDOR_PHASE_COUNTS: [[u8; 14]; 5] = [
    // Mode1 — temp table 0x91 — read by mode 5 (EPD_FULL_GLD16)
    [
        119, 111, 110, 120, 96, 143, 157, 157, 153, 101, 81, 73, 73, 73,
    ],
    // Mode2 — temp table 0xD1 — read by modes 0 (EPD_AUTO), 1 (EPD_OVERLAY),
    //        3 (EPD_FULL_GL16), 4 (EPD_FULL_GLR16), 7 (EPD_PART_GC16),
    //        8 (EPD_PART_GL16), 9 (EPD_PART_GLR16), 11 (EPD_PART_GCC16)
    [119, 85, 76, 76, 68, 62, 57, 54, 51, 51, 59, 68, 68, 68],
    // Mode3 — temp table 0x151 — read by mode 10 (EPD_PART_GLD16)
    // ⚠️ EMPTY in this board's container: the path's records are a zeroed
    // region, so every band declares 0 phases (E-209). The OEM reference
    // file had a full Mode3 row here; this panel ships none.
    [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    // Mode4 — temp table 0x191 — read by mode 6 (EPD_FULL_GCC16)
    [49, 42, 38, 38, 29, 25, 22, 22, 22, 18, 17, 15, 15, 15],
    // Default — temp table 0x111 — read by modes 2 (EPD_FULL_GC16) and 12 (EPD_A2)
    [22, 20, 18, 18, 15, 12, 10, 10, 10, 10, 10, 10, 10, 10],
];

/// The panel code this board's own container carries at header offset `+0x2C`
/// — the ASCII string the vendor writes there, `V220_C200_60_WN8231_ED060SCET1_B`
/// (`E-209`).
///
/// `V220` — the FPL platform; `C200` — the controller variant; `60` — the
/// vendor's own field; `WN8231` — the waveform set; **`ED060SCET1`** — the
/// panel itself (6.0", SCE controller, `T1` revision); `B` — a trailing
/// variant byte. The container ends the string with `0x1F`.
pub const PANEL_CODE: &str = "V220_C200_60_WN8231_ED060SCET1_B";

/// The panel model out of [`PANEL_CODE`] — `ED060SCET1`, a **800×600** SCE
/// panel, the "Pearl" family this reader carries (`E-043b`, `E-209`).
pub const PANEL_MODEL: &str = "ED060SCET1";

/// The payload length this board's container declares at `+0` — `0x9714`
/// bytes. The loader prints it as `wav = 9714` **in hex** (`E-194`); the
/// decimal value is 38 676, plus four bytes of trailing CRC-32.
pub const BOARD_CONTAINER_SIZE: usize = 0x9714;

/// The container's own version string, at `+0x0C`: `v1.0.108/16/13`.
pub const BOARD_CONTAINER_VERSION: &str = "v1.0.108/16/13";

/// The **EBC window's** physical base — where the loader stages the container
/// before it hands over to the kernel (`E-210`).
///
/// The board's resource table names this range `ebc buf`
/// (`0x6BE00000`–`0x6BEFFFFF`), the factory kernel ioremaps it, and the
/// loader has already put this board's **complete** container there by the
/// time any kernel runs — twice (`0x6BE00000` and `0x6BE40000`). A kernel
/// booted by this loader therefore needs **no NAND reader at all**: it parses
/// the container in place.
pub const EBC_WINDOW_BASE: usize = 0x6BE0_0000;

/// The second copy of the container in the window, 256 KiB higher (`E-210`).
pub const EBC_WINDOW_COPY: usize = EBC_WINDOW_BASE + 0x4_0000;

/// The band index for a panel temperature, exactly as the driver computes it
/// (`epd_lut_data_get` @`0xC05A091C`): the number of boundaries that are
/// `<= temp`, clamped into the table.
pub const fn band_index(temp_c: i32) -> usize {
    let mut index = 0usize;
    let mut i = 0usize;
    while i < TEMPERATURE_BANDS.len() {
        if TEMPERATURE_BANDS[i] <= temp_c {
            index = i + 1;
        } else {
            break;
        }
        i += 1;
    }
    index
}

/// The vendor tag at blob+0x1C.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Magic {
    /// `"Einks"` — the seed pair is `(0xAA55AA55, 0x55AA55AA)`.
    Einks,
    /// `"OED"` — the same 16-byte 55AA region, phase-shifted by four bytes.
    Oed,
}

/// The two-word XOR seed pair that obfuscates the weight table.
pub const fn seed_pair(magic: Magic) -> (u32, u32) {
    match magic {
        Magic::Einks => (0xAA55AA55, 0x55AA55AA),
        Magic::Oed => (0x55AA55AA, 0xAA55AA55),
    }
}

/// The measured phase counts of the three refresh kinds the compositor
/// drives, at one panel temperature.
///
/// The vendor has five `EPD_FULL_*` and five `EPD_PART_*` waveform families.
/// The compositor's three-mode vocabulary maps onto the **GC16** family
/// (`EPD_FULL_GL16`, mode 3) for a full refresh and `EPD_PART_GC16` (mode 7)
/// for a partial one, with `EPD_A2` (mode 12) for the fast monochrome pass.
///
/// **The full and the partial refresh now read the *same* waveform table**
/// (the `0xD1` GC16 path — **85** phases at 3 °C and **54** at 22 °C; **119**
/// is its coldest band's count), so the two are comparable by phase count
/// after all. The full refresh used to read `EPD_FULL_GC16` (mode 2), which
/// reads the *default* path (temp table `0x111` — **20** phases at 3 °C and
/// **10** at 22 °C) — and that table turned out to be a **two-level**
/// waveform, driving black and white only (`E-280`).
///
/// The phase count is a property of the vendor's *waveform table*, not a
/// measure of how clean an update is — see the warning on
/// [`VENDOR_PHASE_COUNTS`] and `E-193`. The other families are not
/// equivalent in cost either, so the exact family remains the HAL's choice at
/// run time; this is the representative the compositor plans with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VendorPhaseCounts {
    /// Phases a full refresh runs.
    pub full: u8,
    /// Phases a partial (differential) refresh runs.
    pub partial: u8,
    /// Phases the fast monochrome pass runs.
    pub fast_mono: u8,
}

/// The phase counts of the compositor's three refresh modes at a panel
/// temperature, from the measured [`VENDOR_PHASE_COUNTS`] table.
///
/// **The full refresh reads the same waveform family as the partial one.**
/// It used to read the *default* row (`0x111`), and that row turned out to
/// hold a **two-level** waveform — the board's own table drives only black
/// and white there (`E-280`) — so a "full" refresh on it could not show grey
/// at all, let alone clean the panel. The full refresh therefore reads the
/// `0xD1` GC16 row (`EPD_FULL_GL16`, mode 3), which drives all sixteen levels;
/// the fast monochrome pass keeps the default row (`EPD_A2`, mode 12), whose
/// two-level waveform is exactly what that mode is for.
pub fn compositor_phase_counts(temp_c: i32) -> VendorPhaseCounts {
    VendorPhaseCounts {
        full: vendor_phase_count(3, temp_c).unwrap_or(0),
        partial: vendor_phase_count(7, temp_c).unwrap_or(0),
        fast_mono: vendor_phase_count(12, temp_c).unwrap_or(0),
    }
}

// ---------------------------------------------------------------------------
// The measured cost of a phase
// ---------------------------------------------------------------------------

/// The **measured** cost of one phase of this board's GC16 waveform, in
/// milliseconds — `None` until the panel has been measured.
///
/// This is the number the simulator's timings were missing: the phase count
/// was the board's own (`E-280`), but the *duration* of a phase was a
/// placeholder, because the kernel had no time base to measure it with. The
/// kernel has one now ([`crate::clock`]), and the measurement is taken on the
/// board between the `GO` word and the frame-done bit (`E-295`).
///
/// ⚠ **It is `None` until the panel is driven with a clock.** When it is
/// `None`, every duration the simulator prints is the policy's placeholder —
/// and says so.
///
/// When the measurement arrives, **this constant and
/// [`MEASURED_PHASE_PROVENANCE`] change together**, and the provenance names
/// the image, the capture and the temperature the number came from. A number
/// without its provenance is a guess.
///
/// ⇒ **two sources, one quantity.** The number is the price of one phase of
/// this board's own GC16 table, and it can be read two ways — the
/// **provenance says which**. The **board's own** line
/// (`per-phase=<N> ms over <P> phases`) is measured between the `GO` word and
/// the frame-done bit (`E-295`). And if the board's clock **could not be
/// measured** (`clock: … rate=UNKNOWN`), the board cannot measure it at all:
/// then the number is the **host's own** measurement over the same capture —
/// the same interval bracketed from outside by the console's markers
/// (`scripts/refresh-timing.py`) — which is the same quantity to within the
/// capture's own resolution, and systematically a little longer, because the
/// console's two marker lines sit inside the bracket.
pub const MEASURED_PHASE_MS: Option<u32> = None;

/// Where [`MEASURED_PHASE_MS`] came from — or why there is none.
pub const MEASURED_PHASE_PROVENANCE: &str =
    "not measured: the panel has never been driven with a clock on the board (E-295)";

/// The measured cost of one phase, and where it came from.
pub fn measured_phase() -> (Option<u32>, &'static str) {
    (MEASURED_PHASE_MS, MEASURED_PHASE_PROVENANCE)
}

// ---------------------------------------------------------------------------
// The panel's declared rate
// ---------------------------------------------------------------------------

/// The panel's **declared** frame rate, in hertz.
///
/// `VERIFIED` (`E-306`) — E Ink's own specification for this panel's model
/// (`ED060SCE`, the family the container's `ED060SCET1` belongs to), §8-1
/// *"Refresh Rate"*: *"The module ED60SCE is applied at a maximum screen
/// refresh rate of 85Hz."*  The sibling vendor copy of the same sheet says the
/// same, and both sheets measure their power figures *"using 85Hz waveform"* —
/// so the number belongs to the **waveform**, not to the glass.
///
/// ⇒ **what it is not.** It is not the speed at which the *image* appears: an
/// electrophoretic panel settles over seconds, and this number says nothing
/// about that. It is the rate at which the waveform's passes reach the panel.
pub const PANEL_DECLARED_REFRESH_HZ: u32 = 85;

/// The time one **full-panel pass** takes at the declared rate, in
/// milliseconds — `1000 / 85 = 11.76 ms` per pass.
///
/// `INFERRED` (`E-306`): one *phase* of the waveform is one full-panel pass of
/// the source data — the panel's frame is presented once per phase, and the
/// phases are applied at the declared rate.  The cross-check that makes the
/// step plausible: E Ink's own published update times for this family
/// (`800-1101 Rev01` §3) are **450 ms** (GC16), **120 ms** (A2) and
/// **2000 ms** (INIT), and those are **38.25**, **10.2** and **170.1** passes
/// at 85 Hz — near-integers, and the A2 one lands on the **ten phases** this
/// board's own fast monochrome row really has.
///
/// ⚠ **It is a prediction, not a measurement.** The board's own number wins
/// as soon as it exists ([`MEASURED_PHASE_MS`]); this is what the simulator can
/// say before that, and it is what the board's measurement will confirm or
/// refute.
pub fn declared_pass_ms(phases: u8) -> u32 {
    u32::from(phases) * 1000 / PANEL_DECLARED_REFRESH_HZ
}

/// The shape of one mode's waveform table on this board.
///
/// The table is `phases × 64` bytes: sixteen grey levels, each with a u32 of
/// sixteen 2-bit lane codes. What the table *does* — which levels it drives
/// and with which polarity — is a fact about the board's own waveform, and it
/// is what tells a two-level waveform from a greyscale one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TableShape {
    /// Phases the table runs at 22 °C.
    pub phases_at_22c: u8,
    /// How many of the sixteen grey levels carry a drive code.
    pub levels_driven: u8,
    /// How many drive codes the table holds, by code value.
    ///
    /// The two codes are the two polarities the controller drives; **which**
    /// of them darkens is still `UNKNOWN` (the DSP's meaning of the bytes),
    /// so they are counted, not named.
    pub code_one: u16,
    pub code_two: u16,
}

/// The shape of every mode's table on **this board's** container, at 22 °C.
///
/// Measured from the board's own waveform (`E-209`) on 2026-11-10 (`E-280`).
/// The vendor container is third-party and is **not committed**, so the facts
/// are pinned here as numbers; the test
/// `the_board_tables_have_the_shape_we_pinned` checks them against the blob
/// whenever it is present.
///
/// The two facts that matter to the firmware:
///
/// * the **default** row — read by `EPD_FULL_GC16` (mode 2) and `EPD_A2`
///   (mode 12) — drives **two** of the sixteen levels: black and white. It
///   is a *two-level* waveform, and a black pixel gets **no drive code at
///   all** out of it under the driver's own lane array;
/// * the **`0xD1`** row — read by eight modes, including `EPD_PART_GC16`
///   (mode 7) and `EPD_FULL_GL16` (mode 3) — drives **all sixteen** levels,
///   with a symmetric mix of the two polarities. That is a greyscale
///   waveform, and it is the one a greyscale panel needs.
pub const BOARD_TABLE_SHAPES: [(u8, TableShape); 13] = [
    // EPD_AUTO — the 0xD1 row, merged with the 0x191 record (slot 5).
    (
        0,
        TableShape {
            phases_at_22c: 54,
            levels_driven: 16,
            code_one: 5826,
            code_two: 5902,
        },
    ),
    // EPD_OVERLAY — the 0xD1 row, decoded directly.
    (
        1,
        TableShape {
            phases_at_22c: 54,
            levels_driven: 16,
            code_one: 5970,
            code_two: 5970,
        },
    ),
    // EPD_FULL_GC16 — the **default** row: a two-level waveform.
    (
        2,
        TableShape {
            phases_at_22c: 10,
            levels_driven: 2,
            code_one: 9,
            code_two: 9,
        },
    ),
    // EPD_FULL_GL16 — the 0xD1 row: all sixteen levels.
    (
        3,
        TableShape {
            phases_at_22c: 54,
            levels_driven: 16,
            code_one: 5970,
            code_two: 5970,
        },
    ),
    // EPD_FULL_GLR16 — the 0xD1 row.
    (
        4,
        TableShape {
            phases_at_22c: 54,
            levels_driven: 16,
            code_one: 5970,
            code_two: 5970,
        },
    ),
    // EPD_FULL_GLD16 — the 0x91 row, expanded from the RST form.
    (
        5,
        TableShape {
            phases_at_22c: 157,
            levels_driven: 16,
            code_one: 15360,
            code_two: 15360,
        },
    ),
    // EPD_FULL_GCC16 — the 0x191 row, expanded from the gray-2 form.
    (
        6,
        TableShape {
            phases_at_22c: 22,
            levels_driven: 16,
            code_one: 204,
            code_two: 198,
        },
    ),
    // EPD_PART_GC16 — the 0xD1 row.
    (
        7,
        TableShape {
            phases_at_22c: 54,
            levels_driven: 16,
            code_one: 5970,
            code_two: 5970,
        },
    ),
    // EPD_PART_GL16 — the 0xD1 row.
    (
        8,
        TableShape {
            phases_at_22c: 54,
            levels_driven: 16,
            code_one: 5970,
            code_two: 5970,
        },
    ),
    // EPD_PART_GLR16 — the 0xD1 row.
    (
        9,
        TableShape {
            phases_at_22c: 54,
            levels_driven: 16,
            code_one: 5970,
            code_two: 5970,
        },
    ),
    // EPD_PART_GLD16 — the 0x151 row: **empty** on this board (E-209).
    (
        10,
        TableShape {
            phases_at_22c: 0,
            levels_driven: 0,
            code_one: 0,
            code_two: 0,
        },
    ),
    // EPD_PART_GCC16 — the 0xD1 row.
    (
        11,
        TableShape {
            phases_at_22c: 54,
            levels_driven: 16,
            code_one: 5970,
            code_two: 5970,
        },
    ),
    // EPD_A2 — the **default** row: the same two-level waveform as mode 2.
    (
        12,
        TableShape {
            phases_at_22c: 10,
            levels_driven: 2,
            code_one: 9,
            code_two: 9,
        },
    ),
];

/// The shape of a mode's table on this board, if its container has one.
pub fn board_table_shape(mode_id: u8) -> Option<TableShape> {
    BOARD_TABLE_SHAPES
        .iter()
        .find(|(id, _)| *id == mode_id)
        .map(|(_, shape)| *shape)
}

/// For each target grey, the **current tones** the waveform drives at all.
///
/// One row per target grey; each row is a bit mask over the sixteen current
/// tones. A set bit means: *a pixel whose target is this grey and whose
/// current tone is this one is driven by the waveform*; a clear bit means it
/// is not — the panel is not told to move it, so it keeps its tone.
///
/// **This is what makes the table a (target, current tone) table** — and the
/// two-level row proves it (`E-281`). Measured on this board's own container:
///
/// * the **GC16** rows drive **every** pair — all sixteen targets, all
///   sixteen current tones (`0xFFFF`): a greyscale waveform resets the panel
///   and then shades it, so a pixel that is already at its target is driven
///   too (with a net of zero);
/// * the **two-level** row drives only two transitions: a **black** target is
///   driven when the pixel is currently **white** (`0x8000`), a **white**
///   target when it is currently **black** (`0x0001`), and the fourteen
///   grey targets are **never** driven (`0x0000`). That is exactly what
///   `EPD_A2` is for: drive what changed, leave the rest alone.
///
/// The vendor container is third-party and not committed, so the facts are
/// pinned here; the test `the_board_tables_drive_the_pairs_we_pinned`
/// re-measures them whenever the artefact is present.
pub const BOARD_DRIVE_PAIRS: [(u8, [u16; 16]); 13] = [
    // EPD_AUTO — the 0xD1 row, merged with the 0x191 record.
    (0, [0xFFFF; 16]),
    // EPD_OVERLAY — the 0xD1 row.
    (1, [0xFFFF; 16]),
    // EPD_FULL_GC16 — the **default** row: the two-level waveform.
    (
        2,
        [
            0x8000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000,
            0x0000, 0x0000, 0x0000, 0x0000, 0x0001,
        ],
    ),
    // EPD_FULL_GL16 — the 0xD1 row.
    (3, [0xFFFF; 16]),
    // EPD_FULL_GLR16 — the 0xD1 row.
    (4, [0xFFFF; 16]),
    // EPD_FULL_GLD16 — the 0x91 row.
    (5, [0xFFFF; 16]),
    // EPD_FULL_GCC16 — the 0x191 row: the extremes, and the greys only from
    // the extremes.
    (
        6,
        [
            0x8000, 0x8001, 0x8001, 0x8001, 0x8001, 0x8001, 0x8001, 0x8001, 0x8001, 0x8001, 0x8001,
            0x8001, 0x8001, 0x8001, 0x8001, 0x0001,
        ],
    ),
    // EPD_PART_GC16 — the 0xD1 row.
    (7, [0xFFFF; 16]),
    // EPD_PART_GL16 — the 0xD1 row.
    (8, [0xFFFF; 16]),
    // EPD_PART_GLR16 — the 0xD1 row.
    (9, [0xFFFF; 16]),
    // EPD_PART_GLD16 — the 0x151 row: **empty** on this board.
    (10, [0x0000; 16]),
    // EPD_PART_GCC16 — the 0xD1 row.
    (11, [0xFFFF; 16]),
    // EPD_A2 — the **default** row: the same two-level waveform as mode 2.
    (
        12,
        [
            0x8000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000,
            0x0000, 0x0000, 0x0000, 0x0000, 0x0001,
        ],
    ),
];

/// The drive pairs of a mode's table on this board, if its container has one.
pub fn board_drive_pairs(mode_id: u8) -> Option<[u16; 16]> {
    BOARD_DRIVE_PAIRS
        .iter()
        .find(|(id, _)| *id == mode_id)
        .map(|(_, pairs)| *pairs)
}

/// Whether a mode's waveform drives a pixel at all.
///
/// `target` is the grey the page asks for, `current` the tone the glass
/// shows. A pixel the waveform does not drive is **not** told to move, so it
/// keeps its tone exactly — no ghost is added to it.
///
/// `VERIFIED` for the two-level row, `INFERRED` for the rest: the table's
/// second index is the pixel's *current tone* (`E-281` — the two-level row
/// drives a black target only from white and a white target only from
/// black), and the masks are the board's own tables.
pub fn waveform_drives(mode_id: u8, target: u8, current: u8) -> bool {
    let Some(pairs) = board_drive_pairs(mode_id) else {
        return false;
    };
    if target > 15 || current > 15 {
        return false;
    }
    pairs[target as usize] & (1 << current) != 0
}

/// For each target grey, the **current tones the waveform leaves where they
/// are** — the pairs whose drive balances out.
///
/// This is a different fact from [`BOARD_DRIVE_PAIRS`], and the difference
/// matters. The drive mask says *the panel is told something* about a pixel;
/// this mask says *the pixel ends up where it started*. A waveform drives a
/// pixel by pushing the glass up in some phases and down in others, and the
/// **balance** of those two polarities is what moves it: where they cancel,
/// the pixel does not move.
///
/// Measured on this board's own container at 22 °C (`E-282`), the balance is
/// a clean structure:
///
/// * the **`0xD1` GC16 row** (every mode the compositor's full and partial
///   refreshes read) leaves a pixel alone **when it is already at its
///   target** — the diagonal balances out — and moves it otherwise. That is
///   the differential behaviour of an E-Ink panel in one number: an
///   unchanged pixel is not touched, so **its ghost survives**;
/// * the greys are not all distinct in this waveform: the levels collapse
///   into eleven distinguishable states — `{0} {1} {2} {3} {4,5} {6,7}
///   {8,9,10} {11} {12,13} {14} {15}` — so a pixel at 4 and a pixel at 5 are
///   the same state to this waveform and neither moves the other;
/// * the **two-level row** (`EPD_A2`, mode 12, and `EPD_FULL_GC16`, mode 2)
///   balances out everywhere except the two binary flips: black from white
///   and white from black. A grey target is never moved at all;
/// * the **`0x191` row** (mode 6) balances out everywhere except the two
///   extreme lanes — the same two flips, with more phases.
///
/// ⚠ **The balance is measured as the difference of the counts of the two
/// polarities**, and that is a *proxy*: the amplitude of each phase is the
/// DSP's business and is not in the two-bit code. The proxy is exact where
/// the codes are balanced by design (the diagonal), and it is blind where
/// the waveform's effect comes from the amplitudes — the **`0x91` RST row**
/// (mode 5) is such a case: its codes balance everywhere, although that row
/// is a **broadcast** that resets the panel (`E-141`). Read the row's answer
/// as "the *codes* balance", not as "the panel does not reset".
///
/// The vendor container is third-party and not committed, so the facts are
/// pinned here; the test `the_board_tables_balance_the_pairs_we_pinned`
/// re-measures them whenever the artefact is present.
pub const BOARD_STILL_PAIRS: [(u8, [u16; 16]); 13] = [
    // EPD_AUTO — the 0xD1 row, merged with the 0x191 record.
    (
        0,
        [
            0x0000, 0x0002, 0x0004, 0x0008, 0x0030, 0x0030, 0x00C0, 0x00C0, 0x0700, 0x0700, 0x0700,
            0x0800, 0x3000, 0x3000, 0x4000, 0x0000,
        ],
    ),
    // EPD_OVERLAY — the 0xD1 row.
    (
        1,
        [
            0x0001, 0x0002, 0x0004, 0x0008, 0x0030, 0x0030, 0x00C0, 0x00C0, 0x0700, 0x0700, 0x0700,
            0x0800, 0x3000, 0x3000, 0x4000, 0x8000,
        ],
    ),
    // EPD_FULL_GC16 — the **default** row: the two-level waveform.
    (
        2,
        [
            0x7FFF, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF,
            0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFE,
        ],
    ),
    // EPD_FULL_GL16 — the 0xD1 row.
    (
        3,
        [
            0x0001, 0x0002, 0x0004, 0x0008, 0x0030, 0x0030, 0x00C0, 0x00C0, 0x0700, 0x0700, 0x0700,
            0x0800, 0x3000, 0x3000, 0x4000, 0x8000,
        ],
    ),
    // EPD_FULL_GLR16 — the 0xD1 row.
    (
        4,
        [
            0x0001, 0x0002, 0x0004, 0x0008, 0x0030, 0x0030, 0x00C0, 0x00C0, 0x0700, 0x0700, 0x0700,
            0x0800, 0x3000, 0x3000, 0x4000, 0x8000,
        ],
    ),
    // EPD_FULL_GLD16 — the 0x91 row: a broadcast, and its codes balance
    // everywhere (the reset's effect is in the amplitudes, not in the codes).
    (
        5,
        [
            0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF,
            0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF,
        ],
    ),
    // EPD_FULL_GCC16 — the 0x191 row: only the two extreme lanes move.
    (
        6,
        [
            0x7FFF, 0x7FFE, 0x7FFE, 0x7FFE, 0x7FFE, 0x7FFE, 0x7FFE, 0x7FFE, 0x7FFE, 0x7FFE, 0x7FFE,
            0x7FFE, 0x7FFE, 0x7FFE, 0x7FFE, 0xFFFE,
        ],
    ),
    // EPD_PART_GC16 — the 0xD1 row.
    (
        7,
        [
            0x0001, 0x0002, 0x0004, 0x0008, 0x0030, 0x0030, 0x00C0, 0x00C0, 0x0700, 0x0700, 0x0700,
            0x0800, 0x3000, 0x3000, 0x4000, 0x8000,
        ],
    ),
    // EPD_PART_GL16 — the 0xD1 row.
    (
        8,
        [
            0x0001, 0x0002, 0x0004, 0x0008, 0x0030, 0x0030, 0x00C0, 0x00C0, 0x0700, 0x0700, 0x0700,
            0x0800, 0x3000, 0x3000, 0x4000, 0x8000,
        ],
    ),
    // EPD_PART_GLR16 — the 0xD1 row.
    (
        9,
        [
            0x0001, 0x0002, 0x0004, 0x0008, 0x0030, 0x0030, 0x00C0, 0x00C0, 0x0700, 0x0700, 0x0700,
            0x0800, 0x3000, 0x3000, 0x4000, 0x8000,
        ],
    ),
    // EPD_PART_GLD16 — the 0x151 row: **empty** on this board.
    (10, [0xFFFF; 16]),
    // EPD_PART_GCC16 — the 0xD1 row.
    (
        11,
        [
            0x0001, 0x0002, 0x0004, 0x0008, 0x0030, 0x0030, 0x00C0, 0x00C0, 0x0700, 0x0700, 0x0700,
            0x0800, 0x3000, 0x3000, 0x4000, 0x8000,
        ],
    ),
    // EPD_A2 — the **default** row: the same two-level waveform as mode 2.
    (
        12,
        [
            0x7FFF, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF,
            0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFE,
        ],
    ),
];

/// The balance of a mode's table on this board, if its container has one.
///
/// One row per target grey; each row is a bit mask over the sixteen current
/// tones. A set bit means: *a pixel whose target is this grey and whose
/// current tone is this one is driven, but the drive balances out — the
/// pixel stays where it is*.
pub fn board_still_pairs(mode_id: u8) -> Option<[u16; 16]> {
    BOARD_STILL_PAIRS
        .iter()
        .find(|(id, _)| *id == mode_id)
        .map(|(_, pairs)| *pairs)
}

/// The **balance** of the three modes the compositor drives, at the nominal
/// band (22 °C — band 7, 54 phases for the `0xD1` row and 10 for the
/// `0x111` row).
///
/// One row per **target** grey; each row the imbalance per **carried** tone:
/// how many more drive pulses push the pixel towards the target than away
/// from it, over the whole waveform. The sign is positive when the target is
/// the lighter one, negative when it is the darker one, and **zero** when the
/// waveform does not move that pixel at all — which is the same fact
/// [`BOARD_STILL_PAIRS`] carries, but as a number instead of a bit.
///
/// Why the number matters. The two boolean masks say *which* pairs a refresh
/// moves; the balance says **how hard**. The residual measurement reads
/// sixteen patches, and the board's own table pushes those sixteen pairs
/// with anything from **two** pulses to **twenty-one** (`E-307`) — so a
/// residue that comes back different from patch to patch is a statement about
/// the panel, not about the model's constant.
///
/// ⚠ **The balance counts the codes; the amplitude of a pulse is not in the
/// two-bit code.** A pair with a large balance is pushed *longer*, not
/// necessarily *harder*, and the panel's response to a longer push is the
/// panel's own business (`E-282`'s named limit). Read the number as *the
/// drive's length*, not as *the drive's strength*.
///
/// The vendor container is third-party and not committed, so the facts are
/// pinned here; the test `the_balance_we_pinned_is_the_containers_own`
/// re-measures them whenever the artefact is present.
pub const BOARD_BALANCE: [(u8, [[i8; 16]; 16]); 3] = [
    // EPD_FULL_GL16 — the 0xD1 row: 54 phases at 22 C.
    (
        3,
        [
            [
                0, -3, -4, -6, -8, -8, -9, -9, -11, -11, -11, -15, -18, -18, -19, -21,
            ],
            [
                3, 0, -1, -3, -5, -5, -6, -6, -8, -8, -8, -12, -15, -15, -16, -18,
            ],
            [
                4, 1, 0, -2, -4, -4, -5, -5, -7, -7, -7, -11, -14, -14, -15, -17,
            ],
            [
                6, 3, 2, 0, -2, -2, -3, -3, -5, -5, -5, -9, -12, -12, -13, -15,
            ],
            [8, 5, 4, 2, 0, 0, -1, -1, -3, -3, -3, -7, -10, -10, -11, -13],
            [8, 5, 4, 2, 0, 0, -1, -1, -3, -3, -3, -7, -10, -10, -11, -13],
            [9, 6, 5, 3, 1, 1, 0, 0, -2, -2, -2, -6, -9, -9, -10, -12],
            [9, 6, 5, 3, 1, 1, 0, 0, -2, -2, -2, -6, -9, -9, -10, -12],
            [11, 8, 7, 5, 3, 3, 2, 2, 0, 0, 0, -4, -7, -7, -8, -10],
            [11, 8, 7, 5, 3, 3, 2, 2, 0, 0, 0, -4, -7, -7, -8, -10],
            [11, 8, 7, 5, 3, 3, 2, 2, 0, 0, 0, -4, -7, -7, -8, -10],
            [15, 12, 11, 9, 7, 7, 6, 6, 4, 4, 4, 0, -3, -3, -4, -6],
            [18, 15, 14, 12, 10, 10, 9, 9, 7, 7, 7, 3, 0, 0, -1, -3],
            [18, 15, 14, 12, 10, 10, 9, 9, 7, 7, 7, 3, 0, 0, -1, -3],
            [19, 16, 15, 13, 11, 11, 10, 10, 8, 8, 8, 4, 1, 1, 0, -2],
            [21, 18, 17, 15, 13, 13, 12, 12, 10, 10, 10, 6, 3, 3, 2, 0],
        ],
    ),
    // EPD_PART_GC16 — the **same** 0xD1 row: nothing at the controller tells
    // the two apart but what the driver carries (E-298).
    (
        7,
        [
            [
                0, -3, -4, -6, -8, -8, -9, -9, -11, -11, -11, -15, -18, -18, -19, -21,
            ],
            [
                3, 0, -1, -3, -5, -5, -6, -6, -8, -8, -8, -12, -15, -15, -16, -18,
            ],
            [
                4, 1, 0, -2, -4, -4, -5, -5, -7, -7, -7, -11, -14, -14, -15, -17,
            ],
            [
                6, 3, 2, 0, -2, -2, -3, -3, -5, -5, -5, -9, -12, -12, -13, -15,
            ],
            [8, 5, 4, 2, 0, 0, -1, -1, -3, -3, -3, -7, -10, -10, -11, -13],
            [8, 5, 4, 2, 0, 0, -1, -1, -3, -3, -3, -7, -10, -10, -11, -13],
            [9, 6, 5, 3, 1, 1, 0, 0, -2, -2, -2, -6, -9, -9, -10, -12],
            [9, 6, 5, 3, 1, 1, 0, 0, -2, -2, -2, -6, -9, -9, -10, -12],
            [11, 8, 7, 5, 3, 3, 2, 2, 0, 0, 0, -4, -7, -7, -8, -10],
            [11, 8, 7, 5, 3, 3, 2, 2, 0, 0, 0, -4, -7, -7, -8, -10],
            [11, 8, 7, 5, 3, 3, 2, 2, 0, 0, 0, -4, -7, -7, -8, -10],
            [15, 12, 11, 9, 7, 7, 6, 6, 4, 4, 4, 0, -3, -3, -4, -6],
            [18, 15, 14, 12, 10, 10, 9, 9, 7, 7, 7, 3, 0, 0, -1, -3],
            [18, 15, 14, 12, 10, 10, 9, 9, 7, 7, 7, 3, 0, 0, -1, -3],
            [19, 16, 15, 13, 11, 11, 10, 10, 8, 8, 8, 4, 1, 1, 0, -2],
            [21, 18, 17, 15, 13, 13, 12, 12, 10, 10, 10, 6, 3, 3, 2, 0],
        ],
    ),
    // EPD_A2 — the default row: the two-level waveform. Nine of its ten phases
    // push one way; only the two binary flips are driven at all (E-280).
    (
        12,
        [
            [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, -9],
            [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
            [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
            [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
            [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
            [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
            [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
            [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
            [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
            [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
            [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
            [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
            [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
            [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
            [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
            [9, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        ],
    ),
];

/// The balance of a mode's table on this board, at the nominal band.
pub fn board_balance(mode_id: u8) -> Option<[[i8; 16]; 16]> {
    BOARD_BALANCE
        .iter()
        .find(|(id, _)| *id == mode_id)
        .map(|(_, matrix)| *matrix)
}

/// The **drive length** of one `(target, carried)` pair, in pulses.
///
/// The positive side pushes the pixel towards the lighter end of the scale,
/// the negative side towards the darker one, and **zero** means the waveform
/// does not move that pixel at all — it keeps its tone, ghost included
/// (`E-282`).
///
/// `None` when the mode has no table on this board.
pub fn drive_pulses(mode_id: u8, target: u8, carried: u8) -> Option<i32> {
    let matrix = board_balance(mode_id)?;
    if target > 15 || carried > 15 {
        return None;
    }
    Some(i32::from(matrix[target as usize][carried as usize]))
}

/// Whether a mode's waveform actually **moves** a pixel.
///
/// `target` is the grey the page asks for, `current` the tone the driver
/// carries for the pixel (the lane array, `E-281`). A pixel the waveform
/// leaves where it is is **not** told to move: it keeps its tone exactly,
/// ghost included.
///
/// This is the simulator's movement criterion, and it is what makes a
/// differential update behave like one: an unchanged pixel is not moved, so
/// the ghost a partial refresh leaves **survives** until a refresh that does
/// move it.
///
/// `VERIFIED` for the two-level row, `INFERRED` for the rest (the balance is
/// the count difference of the two polarities — see [`BOARD_STILL_PAIRS`] for
/// what that proxy can and cannot show).
pub fn waveform_moves(mode_id: u8, target: u8, current: u8) -> bool {
    let Some(pairs) = board_still_pairs(mode_id) else {
        return false;
    };
    if target > 15 || current > 15 {
        return false;
    }
    pairs[target as usize] & (1 << current) == 0
}

/// How many of a frame's pixels the board's own table **predicts** the
/// refresh moves.
///
/// `source` is the packed source window (four greys per 16-bit word) and
/// `lanes` the lane array the driver carries for it — both in the EBC's
/// packing, so pixel `i` is nibble `i % 4` of word `i / 4` in each, and the
/// two agree about which pixel is which.
///
/// This is the **mask's** answer to "how much of the panel should this
/// refresh move", and it is what the **full** refresh's lane array is built
/// to make maximal: a pixel whose drive balances out keeps its tone — ghost
/// included — so a refresh that changes little is predicted to move few
/// pixels, and the image would come out half-drawn.
///
/// The count is the **table's** answer, not the glass's: it says what the
/// waveform does with the (target, carried tone) pair the driver looked up,
/// **whatever the staged codes say** (§135). Board70 printed this count at
/// its maximum — 480000/480000 — and moved no ink; whether the glass moved
/// is the photograph's answer, not this number's. The bytes the driver
/// stages are the same table's answer, read out one phase at a time.
pub fn moved_pixels(source: &[u16], lanes: &[u16], mode_id: u8) -> u32 {
    if source.len() != lanes.len() {
        return 0;
    }
    let mut moved = 0u32;
    for (word, lane_word) in source.iter().zip(lanes.iter()) {
        let greys = crate::ebc::PixelWord::from_bits(*word).unpack();
        for (pixel, grey) in greys.iter().enumerate() {
            let lane = ((lane_word >> (4 * pixel)) & 0xF) as u8;
            if waveform_moves(mode_id, *grey, lane) {
                moved += 1;
            }
        }
    }
    moved
}

/// How many pixels the **staged drive codes** would move.
///
/// The codes are the driver's own output: one byte per source word, per
/// phase, four 2-bit codes per byte. A pixel moves when the two polarities
/// do not cancel over the phases — the balance the board's own table was
/// measured by (`E-282`), and the same count [`balance_of`] makes.
///
/// This reads the **bytes the driver wrote**, so it answers "what was the
/// panel handed" for whichever waveform drove it: the board's own container
/// carries the whole picture, while the synthetic fallback — a broadcast,
/// every lane carrying the same code — carries **none** of it. But the
/// device's own log never calls this (§135: the on-device report prints the
/// mask prediction and a non-zero byte count, which says only that the
/// buffer is not empty), and staged bytes are still not glass: board70
/// staged a factory-identical table and moved no ink. The observation of
/// the glass is the photograph's.
///
/// `words` is the number of source words (four pixels each); `phases` is how
/// many phases the buffer holds.
pub fn moved_pixels_from_codes(codes: &[u8], phases: usize, words: usize) -> u32 {
    if words == 0 || phases == 0 || codes.len() < words * phases {
        return 0;
    }
    // One signed counter per pixel: the balance of the two polarities.
    let mut balance = alloc::vec![0i8; words * 4];
    for phase in 0..phases {
        let slice = &codes[phase * words..(phase + 1) * words];
        for (word, byte) in slice.iter().enumerate() {
            for (pixel, slot) in balance[word * 4..word * 4 + 4].iter_mut().enumerate() {
                let delta = match (byte >> (2 * pixel)) & 0x3 {
                    1 => 1i8,
                    2 => -1i8,
                    _ => 0i8,
                };
                *slot += delta;
            }
        }
    }
    balance.iter().filter(|b| **b != 0).count() as u32
}

/// The balance of the compositor's three refresh modes' tables.
///
/// The full and the partial refresh read the **same** family (the `0xD1`
/// GC16 row, sixteen levels); the fast monochrome pass reads the default
/// row, which is a **two-level** waveform.
pub fn compositor_still_pairs() -> ([u16; 16], [u16; 16], [u16; 16]) {
    (
        board_still_pairs(3).unwrap_or([0xFFFF; 16]),
        board_still_pairs(7).unwrap_or([0xFFFF; 16]),
        board_still_pairs(12).unwrap_or([0xFFFF; 16]),
    )
}

/// The lane that carries the **strongest** drive for a target grey.
///
/// Measured on the `0xD1` GC16 row: the imbalance grows with the distance
/// between the target and the lane, so the strongest drive for a target is
/// the **far end of the scale** from it (`E-282`). For the greys the two ends
/// are within a pulse of each other and the scale's middle splits them: a
/// target of 0…7 is driven hardest from lane 15, a target of 8…15 from
/// lane 0.
///
/// **What the full refresh uses it for.** A refresh that carries the page's
/// own previous tone cannot move a pixel that did not change — the
/// waveform's balance cancels out — so such a refresh would leave that
/// pixel's ghost behind forever. The full refresh is the one that has to
/// clean the panel, so it drives every pixel **as if it were at the far end
/// of the scale**: the strongest drive the table has for that target, and
/// a drive that moves every pixel.
///
/// This is a **policy**, and the firmware's eighth image has to make the
/// same one (`docs/flashing/RECOVERY-PLAN.md`).
pub const fn strongest_lane(target: u8) -> u8 {
    if target <= 7 { 15 } else { 0 }
}

/// The shape of the compositor's three refresh modes' tables.
///
/// The full and the partial refresh read the **same** family (the `0xD1`
/// GC16 row, sixteen levels); the fast monochrome pass reads the default
/// row, which is a **two-level** waveform.
pub fn compositor_table_shapes() -> (TableShape, TableShape, TableShape) {
    (
        board_table_shape(3).unwrap_or(TableShape {
            phases_at_22c: 0,
            levels_driven: 0,
            code_one: 0,
            code_two: 0,
        }),
        board_table_shape(7).unwrap_or(TableShape {
            phases_at_22c: 0,
            levels_driven: 0,
            code_one: 0,
            code_two: 0,
        }),
        board_table_shape(12).unwrap_or(TableShape {
            phases_at_22c: 0,
            levels_driven: 0,
            code_one: 0,
            code_two: 0,
        }),
    )
}

/// The vendor's CRC-32, as the factory kernel computes it.
///
/// Table-driven, MSB-first, polynomial `0x04C10DB7` (the pool literal at
/// `0xC05A06DC` reads `b7 0d c1 04`), **init 0**, **no final inversion**.
///
/// Measured against the kernel's own code under Unicorn: the implementation
/// in `tools/kernel-recover/validate_lut_blob.py` agrees bit-for-bit over
/// lengths from 0 to 64 KiB.
pub fn crc32_vendor(data: &[u8]) -> u32 {
    let mut table = [0u32; 256];
    for (i, slot) in table.iter_mut().enumerate() {
        let mut value = (i as u32) << 24;
        for _ in 0..8 {
            value = if value & 0x8000_0000 != 0 {
                (value << 1) ^ 0x04C1_0DB7
            } else {
                value << 1
            };
        }
        *slot = value;
    }
    let mut crc = 0u32;
    for byte in data {
        let index = ((crc >> 24) ^ u32::from(*byte)) & 0xFF;
        crc = table[index as usize] ^ (crc << 8);
    }
    crc
}

/// A phase table's **content**, measured.
///
/// The console can say how many bytes went into the EBC's own memory, but not
/// what they were: 640 zero bytes and 640 real bytes look the same from the
/// outside. These three numbers say which it was — and they are the ones that
/// tell the factory's real table from the run of zeros the old rule produced
/// (`E-273`).
///
/// The CRC is the **vendor's own** CRC-32 (`crc32_vendor`), so the number the
/// board prints can be compared with the number the host computes from the
/// same bytes — no second algorithm, no second opinion.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TableFingerprint {
    /// How many bytes the table holds.
    pub bytes: u32,
    /// How many of them are not zero.
    pub nonzero: u32,
    /// The vendor's CRC-32 over the table's bytes.
    pub crc: u32,
}

/// Measures a decoded phase table.
///
/// This is what the board's console reports after it has staged the table, so
/// that the log can tell the factory's table from a run of zeros.
pub fn fingerprint(table: &[u8]) -> TableFingerprint {
    TableFingerprint {
        bytes: table.len() as u32,
        nonzero: table.iter().filter(|byte| **byte != 0).count() as u32,
        crc: crc32_vendor(table),
    }
}

/// The vendor tag of a blob, if it has one.
pub fn magic(blob: &[u8]) -> Option<Magic> {
    if blob.get(TAG_OFFSET..TAG_OFFSET + 5) == Some(b"Einks") {
        Some(Magic::Einks)
    } else if blob.get(TAG_OFFSET..TAG_OFFSET + 3) == Some(b"OED") {
        Some(Magic::Oed)
    } else {
        None
    }
}

/// How many phases a vendor refresh mode runs at a panel temperature.
///
/// `mode_id` is the factory dispatcher's mode (0…12, see
/// [`crate::mode::ModeId`]); `temp_c` is the panel temperature in °C. The
/// answer comes from the measured [`VENDOR_PHASE_COUNTS`] table — the same
/// count the driver reads out of the waveform record.
///
/// Returns `None` for a mode id outside the verified range.
pub fn vendor_phase_count(mode_id: u8, temp_c: i32) -> Option<u8> {
    crate::mode::ModeId::new(mode_id)?;
    let path = ModePath::for_mode_id(mode_id);
    Some(VENDOR_PHASE_COUNTS[path.phase_row()][band_index(temp_c)])
}

/// A parsed vendor waveform container.
///
/// The container holds, for every refresh mode and every temperature band, a
/// compressed record that decodes into the phase table the panel is driven
/// with. Parsing it means: check the header the way the kernel does, build
/// the Huffman tree from the de-obfuscated weights, decode every record and
/// expand it into its phase table.
#[derive(Debug, Clone)]
pub struct WaveformBlob {
    /// The phase tables, indexed by mode id and temperature band.
    tables: Vec<[Option<Vec<u8>>; 14]>,
}

/// Parse the container out of the bytes at the **EBC window's** base.
///
/// The bytes are the window's own: the loader has already staged this board's
/// container there (`E-210`), so a kernel only has to copy them somewhere
/// readable and hand them over. The size field at `+0` bounds the copy, and
/// the kernel's own checks ([`WaveformBlob::parse`]) decide whether the
/// container is usable.
pub fn parse_window(window: &[u8]) -> Option<WaveformBlob> {
    if window.len() < 4 {
        return None;
    }
    let size = u32::from_le_bytes([window[0], window[1], window[2], window[3]]) as usize;
    if size > MAX_SIZE || size + 4 > window.len() {
        return None;
    }
    WaveformBlob::parse(&window[..size + 4])
}

impl WaveformBlob {
    /// The number of temperature bands the container holds.
    pub const BANDS: usize = 14;

    /// Parses a container, or returns `None` if it does not satisfy the
    /// kernel's own checks.
    ///
    /// The checks are the ones `epd_lut_analying` performs: the size field
    /// (`u32` at +0) must not exceed `0x40000`, the magic must be `rkf:v`
    /// at +8, the vendor tag at +0x1C must be `Einks` or `OED`, and the
    /// trailing CRC-32 at +size must match the vendor's CRC over the first
    /// `size` bytes.
    pub fn parse(blob: &[u8]) -> Option<Self> {
        if blob.len() < 0x24 {
            return None;
        }
        let size = u32::from_le_bytes([blob[0], blob[1], blob[2], blob[3]]) as usize;
        if size > MAX_SIZE || size + 4 > blob.len() {
            return None;
        }
        if blob.get(MAGIC_OFFSET..MAGIC_OFFSET + 5) != Some(b"rkf:v") {
            return None;
        }
        magic(blob)?;
        let stored =
            u32::from_le_bytes([blob[size], blob[size + 1], blob[size + 2], blob[size + 3]]);
        if stored != crc32_vendor(&blob[..size]) {
            return None;
        }
        let (weights, _) = weights(blob)?;
        let tree = crate::lutcodec::build_tree(&weights);

        let mut tables: Vec<[Option<Vec<u8>>; Self::BANDS]> = Vec::new();
        for mode_id in 0..=12u8 {
            let view = ModeView::for_mode_id(blob, mode_id);
            let slot = LutSlot::for_mode_id(mode_id);
            let mut row: [Option<Vec<u8>>; Self::BANDS] = [const { None }; Self::BANDS];
            for band in 0..Self::BANDS {
                // the lower boundary of the band (band 0 covers 0..=2 °C,
                // band 13 covers 43..=49 °C)
                let temp = if band == 0 {
                    0
                } else {
                    TEMPERATURE_BANDS[band - 1]
                };
                let Some(record) = view.record_for_temp(temp) else {
                    continue;
                };
                let Some(stream) = record.stream(blob) else {
                    continue;
                };
                let mut intermediate = Vec::new();
                // The **slot** decides the record's format — its decode
                // length and its expansion. The mode id reaches it through
                // the factory's dispatch table (`E-273`).
                let phases = record.phase_count();
                if crate::lutcodec::decode(
                    stream,
                    &tree,
                    slot.decode_len(phases),
                    &mut intermediate,
                )
                .is_err()
                {
                    continue;
                }
                let Some(mut table) = slot.expand(&intermediate, phases) else {
                    continue;
                };
                // Slot 5's **second** record: the `0x191` table is walked
                // again and its codes are merged into the first table's words
                // (`0xC05A0C48`–`0xC05A0D44`).
                if let Some(secondary_base) = slot.secondary_temp_base() {
                    let secondary = ModeView::for_temp_base(blob, secondary_base);
                    let Some(record) = secondary.record_for_temp(temp) else {
                        continue;
                    };
                    let Some(stream) = record.stream(blob) else {
                        continue;
                    };
                    let mut merged = Vec::new();
                    let phases = record.phase_count();
                    if crate::lutcodec::decode(stream, &tree, phases * 8, &mut merged).is_err() {
                        continue;
                    }
                    if !merge_gray2(&mut table, &merged, phases) {
                        continue;
                    }
                }
                row[band] = Some(table);
            }
            tables.push(row);
        }
        Some(WaveformBlob { tables })
    }

    /// The phase table for a refresh mode at a panel temperature.
    pub fn phase_table(&self, mode_id: u8, temp_c: i32) -> Option<&[u8]> {
        let row = self.tables.get(mode_id as usize)?;
        row.get(band_index(temp_c))?.as_deref()
    }
}

/// Apply one phase's LUT to the framebuffer — the host side of the EBC's
/// pixel path (`full_win_mode_data_change` @`0xC05A1EA8`).
///
/// The factory driver does this transformation **on the host** and hands the
/// result to the EBC's DSP, so a bare-metal backend has to do it too.
///
/// * `source` — the framebuffer as 16-bit words, **four 4-bit greys per
///   word**. The factory reads them with `ubfx`/`and` at
///   `0xC05A1F40`–`0xC05A1F4C`: A at bits 8…11, B at 4…7, C at 12…15,
///   D at 0…3 — that is, **from the low nibble up: D, B, A, C**;
/// * `lanes` — one 16-bit word per source word, with a 4-bit value per
///   pixel at **the same nibble positions** (`0xC05A1F54`–`0xC05A1F8C`:
///   A at 8…11, B at 4…7, C at 12…15, D at 0…3). There is **no permutation
///   between the two arrays** — they agree pixel for pixel. What the value
///   *means* is `INFERRED`: most likely the pixel's position in the panel's
///   16-pixel DSP group (it fits the `2 × field` shift), but per-slot
///   timing values fit equally well. The kernel never names it, so the
///   caller supplies panel data;
/// * `table` — the phase's table: sixteen u32 words, one per grey level
///   (the level's u32 holds its 2-bit code in each of the sixteen lanes);
/// * `out` — **one byte per source word**, holding the four 2-bit drive
///   codes **in the source's own pixel order** — D in bits 0…1, B in 2…3,
///   A in 4…5, C in 6…7 (`orr r6, r7, r2, lsl #6` @`0xC05A1FAC`).
///
/// The factory's arithmetic is `code = (table[grey] >> (2 × lane)) & 3`:
/// the grey picks the word, the lane picks the 2-bit field inside it.
///
/// Returns `false` when the buffers do not line up.
pub fn apply_phase_lut(source: &[u16], lanes: &[u16], table: &[u8], out: &mut [u8]) -> bool {
    if source.len() != lanes.len() || source.len() != out.len() || table.len() < 64 {
        return false;
    }
    for i in 0..source.len() {
        let word = source[i];
        let coord = lanes[i];
        // The four pixels, **from the low nibble up: D, B, A, C** — the
        // order the factory reads them in, and the order it writes them back
        // into the output byte.
        let greys = [
            word & 0xF,
            (word >> 4) & 0xF,
            (word >> 8) & 0xF,
            (word >> 12) & 0xF,
        ];
        // The lane array uses the same nibble positions, pixel for pixel.
        let lane_index = [
            coord & 0xF,
            (coord >> 4) & 0xF,
            (coord >> 8) & 0xF,
            (coord >> 12) & 0xF,
        ];
        let mut packed = 0u8;
        for (pixel, (grey, lane)) in greys.iter().zip(lane_index.iter()).enumerate() {
            let level_word = u32::from_le_bytes([
                table[(*grey as usize) * 4],
                table[(*grey as usize) * 4 + 1],
                table[(*grey as usize) * 4 + 2],
                table[(*grey as usize) * 4 + 3],
            ]);
            let code = (level_word >> (2 * lane)) & 3;
            packed |= (code as u8) << (2 * pixel);
        }
        out[i] = packed;
    }
    true
}

/// Apply the **whole phase table** to a frame — the factory's host-side
/// transformation, once per phase.
///
/// The factory's `full_win_mode_data_change` (@`0xC05A1EA8`) walks the
/// phases and the output index is **reset at every phase boundary**
/// (`movlt ip, #0` @`0xC05A1FFC`), so its output buffer holds one byte per
/// source word **per phase**: `phases × source.len()` bytes. The EBC's DSP
/// reads the slice of the phase it is driving, and the phase table has the
/// matching shape — `phases × 64` bytes, one 64-byte block per phase
/// (`rst_format_change`).
///
/// The lane array is one word per source word (not per phase).
///
/// Returns `false` when the buffers do not line up.
pub fn apply_phase_table(
    source: &[u16],
    lanes: &[u16],
    table: &[u8],
    phases: usize,
    out: &mut [u8],
) -> bool {
    if source.len() != lanes.len() || out.len() < source.len() * phases {
        return false;
    }
    if table.len() < phases * 64 {
        return false;
    }
    for phase in 0..phases {
        let phase_table = &table[phase * 64..phase * 64 + 64];
        let slice = &mut out[phase * source.len()..(phase + 1) * source.len()];
        if !apply_phase_lut(source, lanes, phase_table, slice) {
            return false;
        }
    }
    true
}

/// Expand a decoded record into the driver's final LUT buffer — the port of
/// `rst_format_change` @`0xC05A06E0`.
///
/// The intermediate form is `(phases + 3) / 4` bytes; the driver reads it as
/// `u32` groups (one group covers 16 phases). Each group holds sixteen 2-bit
/// fields, one per grey level, and the driver **broadcasts each field into
/// all sixteen 2-bit lanes of a word**:
///
/// ```text
/// v = (group_word >> (2 * level)) & 3
/// word = v | v<<2 | v<<4 | … | v<<30
/// ```
///
/// The layout is `[group][level][phase]`: one 64-byte block per grey level,
/// holding that level's word for the group's 16 phases.
///
/// The buffer here is `phases * 64` bytes — what the driver allocates
/// (`kmalloc(count*64)`). The factory's own `rst_format_change` always writes
/// a whole group (16 × 64 = 1024 bytes per group, the tail of the last
/// group included); for the phases that are actually driven the bytes are
/// identical, and this reader simply stops at `phases * 64`.
///
/// Returns `None` when the intermediate is too short for the phase count.
pub fn expand_rst(intermediate: &[u8], phases: usize) -> Option<alloc::vec::Vec<u8>> {
    let groups = phases.div_ceil(16);
    // The intermediate is read as u32 — one word per group of **16** phases
    // — so it is `4 * ceil(phases / 16)` bytes. (The kernel's own decoder
    // reads `(count + 3) / 4` bytes, which is smaller; the missing bytes are
    // unused, and the vendor's encoder made sure they never mattered. Here
    // they are simply zero.)
    if intermediate.is_empty() {
        return None;
    }
    let mut out = alloc::vec![0u8; phases * 64];
    for group in 0..groups {
        let base = group * 4;
        let mut bytes = [0u8; 4];
        for (i, slot) in bytes.iter_mut().enumerate() {
            if let Some(b) = intermediate.get(base + i) {
                *slot = *b;
            }
        }
        let word = u32::from_le_bytes(bytes);
        for level in 0..16 {
            let v = (word >> (2 * level)) & 3;
            let mut lane = 0u32;
            let mut shift = 0u32;
            while shift < 32 {
                lane |= v << shift;
                shift += 2;
            }
            let bytes = lane.to_le_bytes();
            let block = group * 1024 + level * 64;
            for phase in 0..16 {
                let off = block + phase * 4;
                if off + 4 > out.len() {
                    continue;
                }
                out[off..off + 4].copy_from_slice(&bytes);
            }
        }
    }
    Some(out)
}

/// Expand a decoded record into the driver's final LUT buffer — the port of
/// `gray2_data_change` @ `0xC05A0768`.
///
/// The intermediate is **eight bytes per phase** (`lsl r7, r6, #3` @
/// `0xC05A0B4C`): two u32 words per phase. The factory walks the phases and
/// writes **64 bytes per phase** — sixteen u32 words, one per lane:
///
/// ```text
/// w0 = intermediate[phase * 8 .. phase * 8 + 4]      (little endian)
/// w1 = intermediate[phase * 8 + 4 .. phase * 8 + 8]
/// word[lane] = ((w0 >> (2 * lane)) & 3) | (((w1 >> (2 * lane)) & 3) << 30)
/// ```
///
/// — the factory's own arithmetic, read instruction by instruction: `asr
/// r8, r6, r3` with `and r8, r8, #3` takes the field of `w0`, `asr sl, r5,
/// r3` with `orr r8, r8, sl, lsl #30` puts the field of `w1` into the top
/// pair of the same word, and the store advances by four bytes
/// (`add r0, r0, #4`) sixteen times per phase.
///
/// **What the two codes mean is still `UNKNOWN`** — this is a faithful port
/// of the instruction sequence, not an interpretation of the DSP's format.
/// Only mode 6 (`EPD_FULL_GCC16`) reads this slot.
///
/// Returns `None` when the intermediate is too short for the phase count.
pub fn expand_gray2(intermediate: &[u8], phases: usize) -> Option<alloc::vec::Vec<u8>> {
    if phases == 0 || intermediate.len() < phases * 8 {
        return None;
    }
    let mut out = alloc::vec![0u8; phases * 64];
    for phase in 0..phases {
        let base = phase * 8;
        let mut low = [0u8; 4];
        let mut high = [0u8; 4];
        low.copy_from_slice(&intermediate[base..base + 4]);
        high.copy_from_slice(&intermediate[base + 4..base + 8]);
        let w0 = u32::from_le_bytes(low);
        let w1 = u32::from_le_bytes(high);
        for lane in 0..16usize {
            let word = ((w0 >> (2 * lane)) & 3) | (((w1 >> (2 * lane)) & 3) << 30);
            let off = phase * 64 + lane * 4;
            out[off..off + 4].copy_from_slice(&word.to_le_bytes());
        }
    }
    Some(out)
}

/// Merge a second record's codes into a decoded table — the port of slot 5's
/// second stage (`0xC05A0CF8`–`0xC05A0D44`).
///
/// Slot 5 decodes the `0xD1` record into the table and then reads a
/// **second** record from the `0x191` table. The second record's
/// intermediate holds **eight bytes per phase** — two u32 words — and for
/// each of its phases the factory rewrites the first table's **64 bytes**
/// (sixteen u32 words): the word's **bottom pair** (bits 0-1) and its **top
/// pair** (bits 30-31) are **replaced** by the second record's codes, and
/// bits 2-29 are left alone:
///
/// ```text
/// word = (word & !0xC000_0003) | ((w0 >> (2 * lane)) & 3) | (((w1 >> (2 * lane)) & 3) << 30)
/// ```
///
/// — `bic r8, r8, #0xc0000003` clears the two pairs and the two `orr`s put
/// the new codes in.
///
/// The factory walks **the second record's** phase count (`cmp ip, r6`), so
/// a table whose second record has fewer phases is merged only in part —
/// exactly as the factory does it.
///
/// Returns `false` when the intermediate is too short or the table is
/// smaller than the merge needs.
pub fn merge_gray2(table: &mut [u8], intermediate: &[u8], phases: usize) -> bool {
    if phases == 0 || intermediate.len() < phases * 8 {
        return false;
    }
    for phase in 0..phases {
        let src = phase * 8;
        let dst = phase * 64;
        if dst + 64 > table.len() {
            return false;
        }
        let mut low = [0u8; 4];
        let mut high = [0u8; 4];
        low.copy_from_slice(&intermediate[src..src + 4]);
        high.copy_from_slice(&intermediate[src + 4..src + 8]);
        let w0 = u32::from_le_bytes(low);
        let w1 = u32::from_le_bytes(high);
        for lane in 0..16usize {
            let off = dst + lane * 4;
            let mut bytes = [0u8; 4];
            bytes.copy_from_slice(&table[off..off + 4]);
            let mut word = u32::from_le_bytes(bytes);
            word &= !0xC000_0003;
            word |= (w0 >> (2 * lane)) & 3;
            word |= ((w1 >> (2 * lane)) & 3) << 30;
            table[off..off + 4].copy_from_slice(&word.to_le_bytes());
        }
    }
    true
}

/// The 256 de-obfuscated weights at blob+0x6D0, plus the tag that decides
/// which seed pair de-obfuscates them.
///
/// The kernel XORs `blob[0x6D0 + 4·i]` with `seed[i & 1]` before it builds
/// the Huffman tree (`epd_lut_analying` @`0xC05A0F2C`–`0xC05A0F44`).
pub fn weights(blob: &[u8]) -> Option<([u32; 256], Magic)> {
    let tag = magic(blob)?;
    let (seed0, seed1) = seed_pair(tag);
    let mut out = [0u32; 256];
    for (i, slot) in out.iter_mut().enumerate() {
        let off = WEIGHTS_OFFSET + 4 * i;
        let raw = blob.get(off..off + 4)?;
        let seed = if i & 1 == 0 { seed0 } else { seed1 };
        *slot = u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]) ^ seed;
    }
    Some((out, tag))
}

/// Temperature-table bases per mode path, verbatim from the
/// `epd_lut_data_get` disassembly. Modes 5/6 share the tables of 2/4, and
/// modes outside 1–6 use the default path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModePath {
    Mode1,
    Mode2,
    Mode3,
    Mode4,
    Default,
}

impl ModePath {
    /// The row of [`VENDOR_PHASE_COUNTS`] that belongs to this path.
    pub const fn phase_row(self) -> usize {
        match self {
            ModePath::Mode1 => 0,
            ModePath::Mode2 => 1,
            ModePath::Mode3 => 2,
            ModePath::Mode4 => 3,
            ModePath::Default => 4,
        }
    }

    /// The temperature-boundary table base for this path.
    pub const fn temp_base(self) -> usize {
        match self {
            ModePath::Mode1 => 0x91,
            ModePath::Mode2 => 0xD1,
            ModePath::Mode3 => 0x151,
            ModePath::Mode4 => 0x191,
            ModePath::Default => 0x111,
        }
    }

    /// The u32 offset-table base for this path.
    ///
    /// The driver computes the record address as
    /// `ldr r2, [blob, (band + base) << 2]` (`epd_lut_data_get` @`0xC05A0958`),
    /// i.e. `base` is a **word index** and the byte offset is four times it.
    /// The relation to the temperature table is `base = temp_base − 0x1D`.
    pub const fn offset_base(self) -> usize {
        self.temp_base() - 0x1D
    }

    /// The waveform path the driver selects for a refresh-mode id.
    ///
    /// The driver dispatches through **two** tables, and the mode id reaches
    /// the waveform only through both of them:
    ///
    /// 1. the mode id picks a block in the 13-entry jump table at
    ///    `0xC05A21E4`, and that block supplies the **LUT slot** `r1`
    ///    (`mov r1, #imm`): 0→5, 1→2, 2→6, 3→2, 4→2, 5→1, 6→4, 7→2, 8→2,
    ///    9→2, 10→3, 11→2, 12→6;
    /// 2. the slot picks one of six copies of the selection code
    ///    (`sub r6, r6, #1` @`0xC05A08B0` then `cmp r6, #5` /
    ///    `ldrls pc, [pc, r6, lsl #2]` @`0xC05A08CC`), and each copy carries
    ///    its **own** temperature-band table.
    ///
    /// Both dispatches were replayed under Unicorn to get this table; the
    /// earlier reading in `research/eink/EPD-ABI-AND-MODES.md` §7.2 had
    /// mistaken the copy index for the mode id, and was wrong for every mode
    /// but one.
    pub const fn for_mode_id(id: u8) -> Self {
        match id {
            5 => ModePath::Mode1,
            0 | 1 | 3 | 4 | 7 | 8 | 9 | 11 => ModePath::Mode2,
            10 => ModePath::Mode3,
            6 => ModePath::Mode4,
            // modes 2 (EPD_FULL_GC16) and 12 (EPD_A2)
            _ => ModePath::Default,
        }
    }
}

/// The factory's **six** LUT formats — the "slots" of `epd_lut_data_get`.
///
/// The driver does not have one record format: it has **six**, and it picks
/// one at run time by a slot number. `epd_lut_data_get` (`0xC05A0840`, file
/// `0x198840`) selects the block with `sub r6, r6, #1` (`0x1988B0`) and
/// `ldrls pc, [pc, r6, lsl #2]` (`0x1988D0`), and **each block has its own
/// temperature table, its own decode length and its own expansion**:
///
/// | slot | block | temperature table | decoded | expansion |
/// |---|---|---|---|---|
/// | 1 | `0xC05A08F0` | `0x91` | `(phases + 3) / 4` bytes | [`expand_rst`] |
/// | 2 | `0xC05A09D0` | `0xD1` | `phases * 64` bytes | none |
/// | 3 | `0xC05A0A58` | `0x151` | `phases * 64` bytes | none |
/// | 4 | `0xC05A0AD8` | `0x191` | `phases * 8` bytes | [`expand_gray2`] |
/// | 5 | `0xC05A0BA0` | `0xD1` | `phases * 64` bytes | none |
/// | 6 | `0xC05A0D54` | `0x111` | `phases * 64` bytes | none |
///
/// The slot comes from the **mode id** through the thirteen-entry dispatch
/// table at file `0x19A1E4` (`ebc_register_update`, `0xC05A2130`): each
/// mode's block loads the slot into `r1`, and the slot is what the LUT call
/// receives.
///
/// **Only mode 5 uses the RST form.** Modes 2 and 12 — the modes this board
/// drives — use slot 6 and decode the table **directly**. Applying slot 1's
/// rule to them yields three bytes and an all-zero table, which is what this
/// driver used to stage into the controller's DSP aperture
/// (`research/eink/EBC-PHASE-TABLE.md`, `E-273`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LutSlot {
    /// Slot 1 — `0xC05A08F0`: the RST form.
    Slot1,
    /// Slot 2 — `0xC05A09D0`: direct.
    Slot2,
    /// Slot 3 — `0xC05A0A58`: direct.
    Slot3,
    /// Slot 4 — `0xC05A0AD8`: the gray-2 form.
    Slot4,
    /// Slot 5 — `0xC05A0BA0`: direct.
    Slot5,
    /// Slot 6 — `0xC05A0D54`: direct.
    Slot6,
}

/// What the factory does with a decoded record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LutExpansion {
    /// The decoded bytes **are** the phase table.
    None,
    /// `rst_format_change` @ `0xC05A06E0` — see [`expand_rst`].
    Rst,
    /// `gray2_data_change` @ `0xC05A0768` — see [`expand_gray2`].
    Gray2,
}

impl LutSlot {
    /// The slot the factory dispatches a refresh-mode id to.
    ///
    /// The map is the thirteen-entry jump table at file `0x19A1E4`
    /// (`ebc_register_update` @ `0xC05A2130`), read instruction by
    /// instruction: the table's entries are the per-mode blocks, and each
    /// block loads the slot into `r1`.
    ///
    /// | mode | 0 | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 | 11 | 12 |
    /// |---|---|---|---|---|---|---|---|---|---|---|---|---|---|
    /// | slot | 5 | 2 | 6 | 2 | 2 | 1 | 4 | 2 | 2 | 2 | 3 | 2 | 6 |
    ///
    /// A mode id outside 0…12 falls into the default path, exactly as
    /// [`ModePath::for_mode_id`] does.
    pub const fn for_mode_id(id: u8) -> Self {
        match id {
            0 => Self::Slot5,
            5 => Self::Slot1,
            6 => Self::Slot4,
            10 => Self::Slot3,
            1 | 3 | 4 | 7 | 8 | 9 | 11 => Self::Slot2,
            // modes 2 (EPD_FULL_GC16) and 12 (EPD_A2), and anything outside
            // the range the factory knows
            _ => Self::Slot6,
        }
    }

    /// The temperature-boundary table this slot scans.
    ///
    /// The relation to the offset table is `word_base = temp_base − 0x1D`.
    pub const fn temp_base(self) -> usize {
        match self {
            Self::Slot1 => 0x91,
            Self::Slot2 | Self::Slot5 => 0xD1,
            Self::Slot3 => 0x151,
            Self::Slot4 => 0x191,
            Self::Slot6 => 0x111,
        }
    }

    /// The number of bytes the factory decodes out of this slot's record.
    ///
    /// * slot 1 — `add r7, r6, #3` + `asr r7, r7, #2` @ `0xC05A0964`;
    /// * slot 4 — `lsl r7, r6, #3` @ `0xC05A0B4C`;
    /// * slots 2, 3, 5, 6 — `lsl r6, r6, #6` @ `0xC05A0A50` / `0xC05A0DD8`.
    pub const fn decode_len(self, phases: usize) -> usize {
        match self {
            Self::Slot1 => phases.div_ceil(4),
            Self::Slot4 => phases * 8,
            Self::Slot2 | Self::Slot3 | Self::Slot5 | Self::Slot6 => phases * 64,
        }
    }

    /// The expansion the factory applies to the decoded record.
    pub const fn expansion(self) -> LutExpansion {
        match self {
            Self::Slot1 => LutExpansion::Rst,
            Self::Slot4 => LutExpansion::Gray2,
            Self::Slot2 | Self::Slot3 | Self::Slot5 | Self::Slot6 => LutExpansion::None,
        }
    }

    /// The slot's **second** record, if it has one.
    ///
    /// Slot 5 reads **two** records: it decodes the `0xD1` record into the
    /// table (`phases * 64`) and then walks the `0x191` table **again**
    /// (`0xC05A0C48`), decodes that record as `phases * 8` bytes
    /// (`0xC05A0CE4`) and merges its codes into the first table's words
    /// (`0xC05A0CF8`–`0xC05A0D44`). Only mode 0 (`EPD_AUTO`) dispatches to
    /// slot 5.
    pub const fn secondary_temp_base(self) -> Option<usize> {
        match self {
            Self::Slot5 => Some(0x191),
            _ => None,
        }
    }

    /// Turns a decoded record into the phase table the controller is driven
    /// with — the factory's own sequence: decode, then expand.
    ///
    /// Returns `None` when the record declares no phases (there is no
    /// waveform to stage) or when the decoded bytes do not have the length
    /// the slot's expansion expects.
    pub fn expand(self, intermediate: &[u8], phases: usize) -> Option<alloc::vec::Vec<u8>> {
        if phases == 0 {
            return None;
        }
        match self.expansion() {
            LutExpansion::None => {
                if intermediate.len() != phases * 64 {
                    return None;
                }
                Some(alloc::vec::Vec::from(intermediate))
            }
            LutExpansion::Rst => expand_rst(intermediate, phases),
            LutExpansion::Gray2 => expand_gray2(intermediate, phases),
        }
    }
}

/// A parsed header: magic plus the three version bytes the checksum runs
/// over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WaveformHeader {
    /// Version byte A (header offset 13, weighted ×100 in the checksum).
    pub version_a: u8,
    /// Version byte B (header offset 15, weighted ×10 in the checksum).
    pub version_b: u8,
    /// Version byte C (header offset 17, weighted ×1 in the checksum).
    pub version_c: u8,
}

impl WaveformHeader {
    /// Parses the header from the start of a waveform blob.
    ///
    /// Returns `None` if the blob is too short or the `rkf:v` magic is
    /// missing.
    ///
    /// The checksum is *not* enforced here. The rule is
    /// `100·A + 10·B + (C − 0x14D0) == 0x65` (i.e. `100·A + 10·B + C == 5429`).
    /// The constant `0x14D0` was **re-derived from the raw instruction
    /// encodings** (`tools/kernel-recover/derive_lut_checksum.py`): the two
    /// `sub r3, r3, #imm` instructions in `epd_lut_from_spi_init` contribute
    /// `0x14C0` (`0x53 ROR 26`) and `0x10`.
    ///
    /// The rule was then **confirmed by disassembly** (2026-11-04,
    /// `tools/kernel-recover/verify_lut_paths.py`): the SPI path compares the
    /// header bytes 8..12 against `r`,`k`,`f`,`:`,`v` one by one, loads the
    /// checksum byte from offset `0x11` and the two version digits from
    /// `0x0D`/`0x0F`, and evaluates `100·A + 10·B + (C − 0x14D0) == 0x65`.
    ///
    /// **Provenance caveat that matters for this board.** That check lives in
    /// the *SPI-flash* initialiser only. This reader stores its flash in NAND,
    /// so the driver takes `epd_lut_from_nand_init`, which contains **no**
    /// checksum constant and never validates the decimal checksum — the shared
    /// `epd_lut_analying` only checks the `Einks`/`OED` magic at `+0x1C`, the
    /// LUT size (`<= 0x40000`) and inverts the 16-bit words. A checksum
    /// mismatch on a NAND-stored waveform is therefore **not** by itself proof
    /// of corruption, and this parser keeps the checksum informational rather
    /// than rejecting on it.
    ///
    /// What is still open is which *bytes* carry `A`, `B` and `C`: the rule
    /// has multiple byte solutions, and the loader's copy step is what maps
    /// the stack slots onto the file offsets. The waveform blob is not in the
    /// factory update image, so pinning that mapping needs the device
    /// (`research/eink/EPD-ABI-AND-MODES.md` §7.1a, §9).
    pub fn parse(blob: &[u8]) -> Option<Self> {
        if blob.len() < 0x12 {
            return None;
        }
        if blob[MAGIC_OFFSET..MAGIC_OFFSET + 5] != MAGIC {
            return None;
        }
        Some(WaveformHeader {
            version_a: blob[13],
            version_b: blob[15],
            version_c: blob[17],
        })
    }

    /// The recovered checksum rule, exposed for cross-checking a real blob
    /// once one is available. See the `parse` caveat.
    pub const fn checksum_matches(&self) -> bool {
        100 * self.version_a as u32 + 10 * self.version_b as u32 + self.version_c as u32 == 5429
    }
}

/// A mode's view of the blob: the temperature bands and where each band's
/// waveform record starts.
#[derive(Debug, Clone, Copy)]
pub struct ModeView<'a> {
    blob: &'a [u8],
    temp_base: usize,
}

impl RecordRef {
    /// The number of bytes the factory decodes from this record — **the slot
    /// decides**, not the record.
    ///
    /// Slot 1 decodes `(phases + 3) / 4` bytes (`add r7, r6, #3` + `asr r7,
    /// r7, #2` @ `0xC05A0964`), slot 4 decodes `phases * 8` (`lsl r7, r6, #3`
    /// @ `0xC05A0B4C`), and the direct slots decode `phases * 64` (`lsl r6,
    /// r6, #6` @ `0xC05A0DD8`). `E-273`.
    pub const fn decoded_len(&self, slot: LutSlot) -> usize {
        slot.decode_len(self.phase_count())
    }

    /// The phase count this record declares — the `u8` the driver reads with
    /// `ldrb` and then scales by 64 (`lsl r6, r6, #6` @`0xC05A0998`) into the
    /// final LUT buffer.
    pub const fn phase_count(&self) -> usize {
        self.size as usize
    }

    /// The compressed stream of a record: everything after its four-byte
    /// header (`epd_lut_data_get` @`0xC05A0988`).
    ///
    /// The record does not store the stream's length; the decoder stops on
    /// its own once [`RecordRef::decoded_len`] bytes have been produced.
    pub fn stream<'a>(&self, blob: &'a [u8]) -> Option<&'a [u8]> {
        blob.get(self.offset + 4..)
    }
}

/// One waveform record: a compressed blob whose decoded form is the mode's
/// phase table. The record bytes are decoded by [`crate::lutcodec`]: build
/// the tree from [`weights`] and run [`crate::lutcodec::decode`] over
/// [`RecordRef::stream`] with the length the **slot** prescribes
/// ([`RecordRef::decoded_len`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecordRef {
    /// Offset of the record's head within the blob.
    pub offset: usize,
    /// The record's **phase count** — the low byte of the head word, which
    /// the driver reads with `ldrb` and then scales by 64 (`lsl r6, r6, #6`
    /// @ `0xC05A0998`) into the final LUT buffer. The same byte is the basis
    /// of the slot's decode length, so it is a phase count and **not** a
    /// compressed size — the two real containers agree (the OEM reference's
    /// first record declares 101 phases, this board's declares 10).
    pub size: u8,
}

impl<'a> ModeView<'a> {
    /// Builds the view for a refresh-mode id (0–12).
    pub fn for_mode_id(blob: &'a [u8], id: u8) -> Self {
        ModeView {
            blob,
            temp_base: ModePath::for_mode_id(id).temp_base(),
        }
    }

    /// Builds the view for a **temperature table base**.
    ///
    /// The factory's slots do not all read the table their mode's path
    /// names: slot 5 reads the `0xD1` table and then the `0x191` one.
    pub fn for_temp_base(blob: &'a [u8], temp_base: usize) -> Self {
        ModeView { blob, temp_base }
    }

    /// The temperature boundary table: a 0-terminated byte list, at most 50
    /// entries (`epd_lut_data_get` clamps temperature to 0..=49).
    ///
    /// Returns `None` if the table is missing its terminator within the
    /// verified span.
    pub fn temp_bands(&self) -> Option<&'a [u8]> {
        let base = self.temp_base;
        let span = self.blob.get(base..base + 50)?;
        let end = span.iter().position(|&b| b == 0)?;
        Some(&span[..end])
    }

    /// The record reference for a temperature (clamped to the table, as the
    /// driver clamps 0..=49). `None` if the tables or the record are not
    /// addressable.
    pub fn record_for_temp(&self, temp: i32) -> Option<RecordRef> {
        let bands = self.temp_bands()?;
        // Index = number of boundary bytes <= temp (the driver's scan loop
        // walks the boundary table while `temp >= table[i]`).
        let mut idx = 0usize;
        for (i, &b) in bands.iter().enumerate() {
            if (temp >= 0) && b as i32 <= temp {
                idx = i + 1;
            } else {
                idx = i;
                break;
            }
        }
        let ob = (self.temp_base - 0x1D) * 4;
        let off_words = self.blob.get(ob..ob + (idx + 1) * 4)?;
        let record_off = u32::from_le_bytes([
            off_words[idx * 4],
            off_words[idx * 4 + 1],
            off_words[idx * 4 + 2],
            off_words[idx * 4 + 3],
        ]) as usize;
        let size_byte = *self.blob.get(record_off)?;
        Some(RecordRef {
            offset: record_off,
            size: size_byte,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::eprintln;
    use std::vec;
    use std::vec::Vec;

    include!("waveform_vectors.rs");

    /// Builds a minimal blob with the recovered layout: header, one mode
    /// path (mode 1: offsets at 0x74, temp table at 0x91), and one record.
    fn sample_blob() -> Vec<u8> {
        let mut blob = vec![0u8; 0x200];
        blob[MAGIC_OFFSET..MAGIC_OFFSET + 5].copy_from_slice(&MAGIC);
        // version bytes such that the checksum rule holds: 53*100 + 12*10 + 9
        blob[13] = 53;
        blob[15] = 12;
        blob[17] = 9;
        // mode-1 offset table: the driver's word base is 0x74, so the u32
        // entries live at byte 0x1D0 — one entry pointing at 0x100
        blob[0x1D0..0x1D4].copy_from_slice(&0x100u32.to_le_bytes());
        // mode-1 temp table at 0x91: boundaries [20, 40], 0-terminated
        blob[0x91] = 20;
        blob[0x92] = 40;
        blob[0x93] = 0;
        // record at 0x100: size byte 0x40, then compressed bytes
        blob[0x100] = 0x40;
        blob
    }

    #[test]
    fn header_magic_and_checksum_rule() {
        let blob = sample_blob();
        let header = WaveformHeader::parse(&blob).unwrap();
        assert!(header.checksum_matches());
        // non-matching version bytes
        let mut bad = blob.clone();
        bad[13] = 0;
        assert!(!WaveformHeader::parse(&bad).unwrap().checksum_matches());
        // missing magic
        let mut nomagic = blob;
        nomagic[MAGIC_OFFSET] = b'x';
        assert!(WaveformHeader::parse(&nomagic).is_none());
    }

    #[test]
    fn temp_bands_parse_until_terminator() {
        let blob = sample_blob();
        // mode 5 is the one the driver sends to the Mode1 table (0x91)
        let view = ModeView::for_mode_id(&blob, 5);
        assert_eq!(view.temp_bands(), Some(&[20u8, 40][..]));
    }

    #[test]
    fn record_selection_follows_the_boundary_scan() {
        let blob = sample_blob();
        // mode 5 is the one the driver sends to the Mode1 table (0x91)
        let view = ModeView::for_mode_id(&blob, 5);
        // temp 5 → below the first boundary → index 0 → offset 0x100
        let cold = view.record_for_temp(5).unwrap();
        assert_eq!(cold.offset, 0x100);
        assert_eq!(cold.size, 0x40);
        // temp 30 → above boundary[0] → index 1 → second offset word (0 here)
        let warm = view.record_for_temp(30).unwrap();
        assert_eq!(warm.offset, 0);
        // another mode uses a different path (Mode3, band table 0x151) —
        // untouched in this blob
        let m10 = ModeView::for_mode_id(&blob, 10);
        assert_eq!(m10.temp_bands(), Some(&[][..]));
    }

    #[test]
    fn mode_paths_map_like_the_driver() {
        assert_eq!(ModePath::for_mode_id(5), ModePath::Mode1);
        assert_eq!(ModePath::for_mode_id(1), ModePath::Mode2);
        assert_eq!(ModePath::for_mode_id(10), ModePath::Mode3);
        assert_eq!(ModePath::for_mode_id(6), ModePath::Mode4);
        assert_eq!(ModePath::for_mode_id(9), ModePath::Mode2);
        assert_eq!(ModePath::for_mode_id(12), ModePath::Default);
        assert_eq!(ModePath::Mode1.offset_base(), 0x74);
        assert_eq!(ModePath::Mode2.offset_base(), 0xB4);
        assert_eq!(ModePath::Default.temp_base(), 0x111);
    }

    /// The factory dispatches each mode to one of **six** slots — and only
    /// mode 5 uses the RST form. The map is the dispatch table at file
    /// `0x19A1E4` (`ebc_register_update` @ `0xC05A2130`), read instruction by
    /// instruction (`E-273`).
    #[test]
    fn the_slot_map_matches_the_factory() {
        assert_eq!(LutSlot::for_mode_id(0), LutSlot::Slot5);
        assert_eq!(LutSlot::for_mode_id(1), LutSlot::Slot2);
        assert_eq!(LutSlot::for_mode_id(2), LutSlot::Slot6);
        assert_eq!(LutSlot::for_mode_id(3), LutSlot::Slot2);
        assert_eq!(LutSlot::for_mode_id(4), LutSlot::Slot2);
        assert_eq!(LutSlot::for_mode_id(5), LutSlot::Slot1);
        assert_eq!(LutSlot::for_mode_id(6), LutSlot::Slot4);
        assert_eq!(LutSlot::for_mode_id(7), LutSlot::Slot2);
        assert_eq!(LutSlot::for_mode_id(8), LutSlot::Slot2);
        assert_eq!(LutSlot::for_mode_id(9), LutSlot::Slot2);
        assert_eq!(LutSlot::for_mode_id(10), LutSlot::Slot3);
        assert_eq!(LutSlot::for_mode_id(11), LutSlot::Slot2);
        assert_eq!(LutSlot::for_mode_id(12), LutSlot::Slot6);
    }

    /// The slot and the mode path are two readings of the same dispatch, and
    /// they must agree on **which** temperature table the record comes from —
    /// otherwise the record and its format would come from different places.
    #[test]
    fn the_slot_and_the_mode_path_agree() {
        for id in 0..=12u8 {
            assert_eq!(
                LutSlot::for_mode_id(id).temp_base(),
                ModePath::for_mode_id(id).temp_base(),
                "mode {id}"
            );
        }
    }

    /// The decode lengths the factory's own instructions prescribe.
    #[test]
    fn the_decode_lengths_match_the_factory() {
        // slot 1: (phases + 3) / 4 — `add r7, r6, #3` + `asr r7, r7, #2`
        assert_eq!(LutSlot::Slot1.decode_len(10), 3);
        assert_eq!(LutSlot::Slot1.decode_len(157), 40);
        // slot 4: phases * 8 — `lsl r7, r6, #3`
        assert_eq!(LutSlot::Slot4.decode_len(10), 80);
        // the direct slots: phases * 64 — `lsl r6, r6, #6`
        assert_eq!(LutSlot::Slot2.decode_len(10), 640);
        assert_eq!(LutSlot::Slot3.decode_len(10), 640);
        assert_eq!(LutSlot::Slot5.decode_len(10), 640);
        assert_eq!(LutSlot::Slot6.decode_len(10), 640);
    }

    /// **The regression this change exists for.** The board's own record for
    /// mode 2 at 22 °C — the default path, slot 6 — decodes into the
    /// factory's 640-byte table, byte for byte.
    ///
    /// The fixture is vendor-derived and pinned in `waveform_vectors.rs`; the
    /// container itself is not committed.
    #[test]
    fn the_board_record_decodes_into_the_factorys_table() {
        let tree = crate::lutcodec::build_tree(&BOARD_MODE2_WEIGHTS);
        let mut out = Vec::new();
        crate::lutcodec::decode(
            &BOARD_MODE2_STREAM,
            &tree,
            LutSlot::Slot6.decode_len(10),
            &mut out,
        )
        .expect("the record decodes with the recovered codec");
        assert_eq!(out.len(), 640);
        assert_eq!(out.as_slice(), &BOARD_MODE2_TABLE[..]);
        // and it is not the zeros: 18 bytes carry a code
        assert_eq!(out.iter().filter(|&&b| b != 0).count(), 18);
    }

    /// Counts what a table drives: how many **distinct** of the sixteen grey
    /// levels carry a code, and how the codes split between the two values
    /// across the whole table.
    fn shape_of(table: &[u8]) -> (usize, u16, u16) {
        let mut driven = [false; 16];
        let mut one = 0u16;
        let mut two = 0u16;
        for block in table.chunks(64) {
            for grey in 0..16usize {
                let word = u32::from_le_bytes([
                    block[grey * 4],
                    block[grey * 4 + 1],
                    block[grey * 4 + 2],
                    block[grey * 4 + 3],
                ]);
                if word == 0 {
                    continue;
                }
                driven[grey] = true;
                for lane in 0..16 {
                    match (word >> (2 * lane)) & 3 {
                        1 => one += 1,
                        2 => two += 1,
                        _ => {}
                    }
                }
            }
        }
        (driven.iter().filter(|d| **d).count(), one, two)
    }

    /// The **balance** of a decoded table: for each target grey, the mask of
    /// current tones whose drive cancels out (`E-282`).
    ///
    /// The balance is the difference of the counts of the two polarities
    /// across the whole waveform, and a pair balances when that difference
    /// is zero.
    fn balance_of(table: &[u8]) -> [u16; 16] {
        let mut still = [0u16; 16];
        for grey in 0..16usize {
            for lane in 0..16 {
                let mut one = 0i32;
                let mut two = 0i32;
                for block in table.chunks(64) {
                    let word = u32::from_le_bytes([
                        block[grey * 4],
                        block[grey * 4 + 1],
                        block[grey * 4 + 2],
                        block[grey * 4 + 3],
                    ]);
                    match (word >> (2 * lane)) & 3 {
                        1 => one += 1,
                        2 => two += 1,
                        _ => {}
                    }
                }
                if one == two {
                    still[grey] |= 1 << lane;
                }
            }
        }
        still
    }

    /// The **signed** balance of a table — the drive length per pair, with
    /// the sign of the direction the drive pushes.
    ///
    /// The same counting as [`balance_of`], but the difference instead of the
    /// equality: a positive balance pushes towards the lighter end of the
    /// scale, a negative one towards the darker one.
    fn signed_balance_of(table: &[u8]) -> [[i8; 16]; 16] {
        let mut out = [[0i8; 16]; 16];
        for (grey, row) in out.iter_mut().enumerate() {
            for (lane, cell) in row.iter_mut().enumerate() {
                let mut one = 0i32;
                let mut two = 0i32;
                for block in table.chunks(64) {
                    let word = u32::from_le_bytes([
                        block[grey * 4],
                        block[grey * 4 + 1],
                        block[grey * 4 + 2],
                        block[grey * 4 + 3],
                    ]);
                    match (word >> (2 * lane)) & 3 {
                        1 => one += 1,
                        2 => two += 1,
                        _ => {}
                    }
                }
                *cell = (one - two) as i8;
            }
        }
        out
    }

    /// **The board's own table for the default row is a two-level waveform.**
    ///
    /// It is pinned in this file (`BOARD_MODE2_TABLE`), so the fact does not
    /// need the vendor blob: of the sixteen grey levels, only **black and
    /// white** carry a drive code (`E-280`).
    ///
    /// This is the table `EPD_FULL_GC16` (mode 2) and `EPD_A2` (mode 12)
    /// read — the fast monochrome waveform. It is **not** a greyscale
    /// waveform, and it is not the one a full refresh may use.
    #[test]
    fn the_default_row_drives_two_levels_only() {
        let (levels, one, two) = shape_of(&BOARD_MODE2_TABLE);
        assert_eq!(levels, 2, "only black and white carry a code");
        assert_eq!((one, two), (9, 9), "nine phases drive each way");
    }

    /// **The consequence: a black pixel gets no drive code out of that
    /// table.** The two-level table holds the black code in a single lane,
    /// and under the driver's own lane array (the lane word the factory
    /// derives — `E-143`) a black pixel is not in that lane — so the panel
    /// is never told to darken it.
    ///
    /// This is the reason the full refresh may not read the default row
    /// (`E-280`): it is not a "cleaning greyscale update", it is a waveform
    /// that does not darken.
    #[test]
    fn the_two_level_table_gives_a_black_pixel_no_drive_code() {
        let phases = 10usize;
        // one source word, four black pixels
        let source = [0u16; 1];
        // the lane array the driver builds today: all zeros
        let lanes = [0u16; 1];
        let mut codes = vec![0u8; source.len() * phases];
        assert!(apply_phase_table(
            &source,
            &lanes,
            &BOARD_MODE2_TABLE,
            phases,
            &mut codes
        ));
        for (phase, code) in codes.iter().enumerate() {
            assert_eq!(
                *code, 0,
                "phase {phase}: a black pixel must be driven, but the two-level table \
                 gives it no code"
            );
        }
    }

    /// The board's own tables have the shape we pinned (`E-280`).
    ///
    /// The vendor container is third-party and not committed, so this test
    /// **skips** when the artefact is absent — and the facts themselves are
    /// pinned in [`BOARD_TABLE_SHAPES`].
    #[test]
    fn the_board_tables_have_the_shape_we_pinned() {
        let Some(blob) = board_blob() else {
            eprintln!("skipped: the vendor waveform artefact is not present");
            return;
        };
        let parsed = WaveformBlob::parse(&blob).expect("the board's container parses");
        for (mode, shape) in BOARD_TABLE_SHAPES {
            let Some(table) = parsed.phase_table(mode, 22) else {
                assert_eq!(shape.phases_at_22c, 0, "mode {mode}: no table");
                continue;
            };
            assert_eq!(
                table.len() / 64,
                usize::from(shape.phases_at_22c),
                "mode {mode}: phases"
            );
            let (levels, one, two) = shape_of(table);
            assert_eq!(
                levels,
                usize::from(shape.levels_driven),
                "mode {mode}: levels"
            );
            assert_eq!(one, shape.code_one, "mode {mode}: code 1");
            assert_eq!(two, shape.code_two, "mode {mode}: code 2");
        }
    }

    /// The **balance** of every mode's table — the pairs the waveform drives
    /// to a standstill (`E-282`).
    ///
    /// This is the fact the simulator's movement criterion rests on, so it is
    /// re-measured from the board's own container whenever the artefact is
    /// present.
    #[test]
    fn the_board_tables_balance_the_pairs_we_pinned() {
        let Some(blob) = board_blob() else {
            eprintln!("skipped: the vendor waveform artefact is not present");
            return;
        };
        let parsed = WaveformBlob::parse(&blob).expect("the board's container parses");
        for (mode, still) in BOARD_STILL_PAIRS {
            let Some(table) = parsed.phase_table(mode, 22) else {
                assert_eq!(still, [0xFFFF; 16], "mode {mode}: no table");
                continue;
            };
            assert_eq!(still, balance_of(table), "mode {mode}: balance");
        }
    }

    /// The **balance** the project pins must be the container's own.
    ///
    /// The masks say which pairs a refresh does not move; the balance says
    /// how long the drive is for every pair. Both are read out of the same
    /// bytes, so a drift in either shows up here.
    #[test]
    fn the_balance_we_pinned_is_the_containers_own() {
        let Some(blob) = board_blob() else {
            eprintln!("skipped: the vendor waveform artefact is not present");
            return;
        };
        let parsed = WaveformBlob::parse(&blob).expect("the board's container parses");
        for (mode, pinned) in BOARD_BALANCE {
            let Some(table) = parsed.phase_table(mode, 22) else {
                panic!("mode {mode}: the container has no table at 22 C");
            };
            assert_eq!(
                pinned,
                signed_balance_of(table),
                "mode {mode}: the balance we pinned is not the container's"
            );
        }
    }

    /// The pinned balance must agree with the pinned masks — and with itself.
    ///
    /// Three properties, all of them the container's own:
    ///
    /// * the **zero** cells are exactly the pairs the mask calls "still" —
    ///   the two statements are the same fact, one as a number and one as a
    ///   bit, and they must not drift apart;
    /// * the **sign** of every pair the waveform *does* move follows
    ///   `target − carried`: a drive pushes the pixel towards the tone it is
    ///   asked for. The pairs it does not move balance out — that is the
    ///   diagonal, plus the greys this waveform cannot tell apart;
    /// * the matrix is **antisymmetric**: the drive for (a → b) is the mirror
    ///   of the drive for (b → a).
    #[test]
    fn the_pinned_balance_agrees_with_the_pinned_masks() {
        for (mode, matrix) in BOARD_BALANCE {
            let still = board_still_pairs(mode).expect("the mode has a mask");
            for (target, row) in matrix.iter().enumerate() {
                for (carried, cell) in row.iter().enumerate() {
                    let value = i32::from(*cell);
                    assert_eq!(
                        value == 0,
                        still[target] & (1 << carried) != 0,
                        "mode {mode}: target {target}, carried {carried} — the \
                         balance and the mask disagree about whether the \
                         waveform moves the pixel"
                    );
                    if value != 0 {
                        assert_eq!(
                            value.signum(),
                            (target as i32 - carried as i32).signum(),
                            "mode {mode}: target {target}, carried {carried} — \
                             the sign does not follow the target"
                        );
                    }
                    assert_eq!(
                        value,
                        -i32::from(matrix[carried][target]),
                        "mode {mode}: target {target}, carried {carried} — the \
                         matrix is not antisymmetric"
                    );
                }
            }
        }
    }

    /// The fast monochrome pass drives **two** pairs and no others.
    ///
    /// Its waveform is the two-level one (`E-280`): black out of white and
    /// white out of black, with nine of the ten phases pushing one way. The
    /// balance says the same thing as a number — every other pair is zero,
    /// and the two that are driven are driven by nine pulses.
    #[test]
    fn the_fast_pass_drives_two_pairs_and_nine_pulses_each() {
        let matrix = board_balance(12).expect("the fast pass has a table");
        let mut driven = Vec::new();
        for (target, row) in matrix.iter().enumerate() {
            for (carried, cell) in row.iter().enumerate() {
                if *cell != 0 {
                    driven.push((target, carried, *cell));
                }
            }
        }
        assert_eq!(driven, vec![(0, 15, -9), (15, 0, 9)]);
    }

    /// The simulator's movement criterion must agree with **the bytes the
    /// driver would actually send**.
    ///
    /// `waveform_moves()` says a pair is moved when the table's imbalance is
    /// not zero; the driver sends the codes `apply_phase_table` computes for
    /// that pair. If the two disagreed, the model would move pixels the
    /// board does not — and leave alone the ones it does.
    #[test]
    fn the_movement_criterion_agrees_with_the_codes_the_driver_sends() {
        let Some(blob) = board_blob() else {
            eprintln!("skipped: the vendor waveform artefact is not present");
            return;
        };
        let parsed = WaveformBlob::parse(&blob).expect("the board's container parses");
        for mode in [3u8, 7, 12] {
            let Some(table) = parsed.phase_table(mode, 22) else {
                continue;
            };
            let phases = table.len() / 64;
            for grey in 0..16u8 {
                for lane in 0..16u8 {
                    // One pixel: its grey in the low nibble of the source
                    // word, the carried tone in the low nibble of the lane
                    // word — the positions `apply_phase_lut` reads.
                    let source = [grey as u16];
                    let lanes = [lane as u16];
                    let mut out = vec![0u8; phases];
                    assert!(
                        apply_phase_table(&source, &lanes, table, phases, &mut out),
                        "mode {mode}: the table does not apply"
                    );
                    let mut one = 0i32;
                    let mut two = 0i32;
                    for code in out.iter().map(|byte| byte & 3) {
                        match code {
                            1 => one += 1,
                            2 => two += 1,
                            _ => {}
                        }
                    }
                    assert_eq!(
                        one != two,
                        waveform_moves(mode, grey, lane),
                        "mode {mode} grey {grey} lane {lane}: {one} of one polarity against {two} of the other"
                    );
                }
            }
        }
    }

    /// The greys of the GC16 row collapse into eleven distinguishable states,
    /// and a pixel at its target is never moved (`E-282`).
    #[test]
    fn the_gc16_row_leaves_a_pixel_at_its_target_alone() {
        let (full, partial, fast) = compositor_still_pairs();
        for still in [full, partial] {
            for (grey, mask) in still.iter().enumerate() {
                assert_ne!(
                    mask & (1 << grey),
                    0,
                    "grey {grey}: the pixel at its target must stay"
                );
            }
        }
        // And the two-level row moves exactly two pairs: black from white and
        // white from black.
        assert_eq!(fast[0], 0x7FFF, "black is moved only from white");
        assert_eq!(fast[15], 0xFFFE, "white is moved only from black");
        for (grey, mask) in fast.iter().enumerate().take(15).skip(1) {
            assert_eq!(*mask, 0xFFFF, "grey {grey} is never moved");
        }
    }

    /// The compositor's full and partial refreshes read the **same**
    /// sixteen-level family; the fast monochrome pass reads the two-level
    /// one (`E-280`).
    #[test]
    fn the_compositor_modes_read_the_families_they_should() {
        let (full, partial, fast) = compositor_table_shapes();
        assert_eq!(
            full.levels_driven, 16,
            "the full refresh drives all sixteen levels"
        );
        assert_eq!(
            partial.levels_driven, 16,
            "the partial refresh drives all sixteen levels"
        );
        assert_eq!(
            fast.levels_driven, 2,
            "the fast monochrome pass is the two-level waveform"
        );
        assert_eq!(
            full.phases_at_22c, partial.phases_at_22c,
            "the full and the partial refresh read the same row"
        );
    }

    /// The rule this driver used — slot 1's, applied to every mode — would
    /// have staged **zeros** for this very record. The slot model is what
    /// stops that from happening again.
    #[test]
    fn the_old_rule_would_have_staged_zeros() {
        let tree = crate::lutcodec::build_tree(&BOARD_MODE2_WEIGHTS);
        let mut out = Vec::new();
        crate::lutcodec::decode(
            &BOARD_MODE2_STREAM,
            &tree,
            LutSlot::Slot1.decode_len(10),
            &mut out,
        )
        .expect("the record decodes with the recovered codec");
        assert_eq!(out.len(), 3);
        let table = expand_rst(&out, 10).expect("the RST expansion");
        assert_eq!(table.len(), 640);
        assert!(
            table.iter().all(|&b| b == 0),
            "the old rule staged an all-zero table"
        );
        assert_ne!(table.as_slice(), &BOARD_MODE2_TABLE[..]);
    }

    /// The **fingerprint** the board's console reports after staging the
    /// table must tell the factory's table from the zeros — otherwise the
    /// log cannot say whether the fix is on the board, and 640 zero bytes and
    /// 640 real bytes look the same from the outside.
    #[test]
    fn the_fingerprint_tells_the_real_table_from_the_zeros() {
        let real = fingerprint(&BOARD_MODE2_TABLE);
        assert_eq!(real.bytes, 640);
        assert_eq!(real.nonzero, 18, "the factory's table carries 18 codes");
        // The number the board's console prints — pinned, so the expected log
        // in `docs/flashing/RECOVERY-PLAN.md` is a number the code carries.
        assert_eq!(real.crc, 0x8a32_88db, "the vendor CRC-32 of the table");

        // the old rule's table, decoded the same way
        let tree = crate::lutcodec::build_tree(&BOARD_MODE2_WEIGHTS);
        let mut out = Vec::new();
        crate::lutcodec::decode(
            &BOARD_MODE2_STREAM,
            &tree,
            LutSlot::Slot1.decode_len(10),
            &mut out,
        )
        .expect("the record decodes with the recovered codec");
        let zeros = expand_rst(&out, 10).expect("the RST expansion");
        let old = fingerprint(&zeros);
        assert_eq!(old.bytes, 640, "the same length — that is the whole trap");
        assert_eq!(old.nonzero, 0, "the old rule staged zeros");
        // The vendor's CRC starts at zero and is not inverted, so a table of
        // zeros hashes to zero: `crc=0x00000000` in the log means "there was
        // no table there".
        assert_eq!(old.crc, 0);
        assert_ne!(old.crc, real.crc, "and the CRC tells them apart");
        assert_ne!(
            old, real,
            "the log must be able to tell the two tables apart"
        );
    }

    /// The gray-2 form (slot 4, mode 6) is a port of
    /// `gray2_data_change` @ `0xC05A0768`: two u32 words per phase in,
    /// sixteen u32 words out.
    #[test]
    fn the_gray2_expansion_follows_the_factory() {
        // one phase, two words: 0x0000_0003 and 0x0000_0000
        let intermediate = [3u8, 0, 0, 0, 0, 0, 0, 0];
        let table = expand_gray2(&intermediate, 1).expect("the expansion");
        assert_eq!(table.len(), 64);
        // lane 0 takes the low pair of the first word and the high pair of
        // the second; lane 1 takes the next pair of the first word
        assert_eq!(
            u32::from_le_bytes([table[0], table[1], table[2], table[3]]),
            3
        );
        assert_eq!(
            u32::from_le_bytes([table[4], table[5], table[6], table[7]]),
            0
        );
        // the second word's field lands in the top pair of lane 0
        let mut high = [0u8; 8];
        high[4] = 2;
        let table = expand_gray2(&high, 1).expect("the expansion");
        assert_eq!(
            u32::from_le_bytes([table[0], table[1], table[2], table[3]]),
            2 << 30
        );
        // a record that is too short is refused rather than read past
        assert!(expand_gray2(&[0u8; 4], 1).is_none());
    }

    /// Slot 5's second stage: the factory's merge (`0xC05A0CF8`–`0xC05A0D44`).
    ///
    /// The word's **bottom pair** (bits 0-1) and its **top pair** (bits 30-31)
    /// are replaced; bits 2-29 survive.
    #[test]
    fn the_merge_replaces_the_two_pairs_of_every_word() {
        // a table of 64 bytes whose words have both pairs set
        let mut table = vec![0xFFu8; 64];
        // one phase of the second record: w0 = 3 (pair 0), w1 = 2 (pair 0)
        let intermediate = [3u8, 0, 0, 0, 2, 0, 0, 0];
        assert!(merge_gray2(&mut table, &intermediate, 1));
        let word = |lane: usize| {
            u32::from_le_bytes([
                table[lane * 4],
                table[lane * 4 + 1],
                table[lane * 4 + 2],
                table[lane * 4 + 3],
            ])
        };
        // lane 0: bits 0-1 = 3, bits 30-31 = 2, bits 2-29 survive
        assert_eq!(word(0), 0xBFFF_FFFF);
        // lane 1: its pair comes from the shifted words — zero
        assert_eq!(word(1), 0x3FFF_FFFC);
        // a short intermediate or a short table is refused, not read past
        assert!(!merge_gray2(&mut table, &[0u8; 4], 1));
        assert!(!merge_gray2(&mut [0u8; 32], &intermediate, 1));
    }

    /// This board's **own** container, recovered from the device's NAND on
    /// 2026-11-09 (`E-209`).
    ///
    /// It is **not committed** — it is a vendor blob — so the test reads it
    /// from `research/eink/artifacts/waveform-tb176fl-board.rkf` (or the path
    /// in `TEXET_WAVEFORM_BLOB`) and skips when it is absent.
    fn board_blob() -> Option<Vec<u8>> {
        let path = std::env::var("TEXET_WAVEFORM_BLOB").unwrap_or_else(|_| {
            std::string::ToString::to_string(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../research/eink/artifacts/waveform-tb176fl-board.rkf"
            ))
        });
        std::fs::read(path).ok()
    }

    /// Rockchip's RK2906 **OEM packet** reference file — a *different* panel
    /// (`ED060XC5`, 1024×758; `E-204`), kept as the codec's second example.
    fn oem_blob() -> Option<Vec<u8>> {
        let path = std::env::var("TEXET_WAVEFORM_OEM_BLOB").unwrap_or_else(|_| {
            std::string::ToString::to_string(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../research/eink/artifacts/waveform-rk2906-oem.rkf"
            ))
        });
        std::fs::read(path).ok()
    }

    /// Whatever real container is at hand: this board's first, the OEM
    /// reference second.
    fn real_blob() -> Option<Vec<u8>> {
        board_blob().or_else(oem_blob)
    }

    #[test]
    fn the_real_blob_matches_the_recovered_layout() {
        let Some(blob) = real_blob() else {
            eprintln!("skipped: the vendor waveform artefact is not present");
            return;
        };
        assert_eq!(&blob[MAGIC_OFFSET..MAGIC_OFFSET + 5], b"rkf:v");
        assert_eq!(magic(&blob), Some(Magic::Einks));
        // the size field is the payload length; the CRC-32 follows the payload
        let size = u32::from_le_bytes([blob[0], blob[1], blob[2], blob[3]]) as usize;
        assert_eq!(blob.len(), size + 4);

        // every mode path carries the same 13 temperature boundaries
        let expected = [3u8, 6, 9, 12, 15, 18, 21, 24, 27, 30, 33, 38, 43];
        for id in [0u8, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12] {
            let view = ModeView::for_mode_id(&blob, id);
            assert_eq!(view.temp_bands(), Some(&expected[..]), "mode {id}");
        }

        // the weights de-obfuscate into sane frequencies
        let (weights, tag) = weights(&blob).unwrap();
        assert_eq!(tag, Magic::Einks);
        assert!(weights.iter().all(|&w| w < (1 << 20)));
        assert!(weights.iter().sum::<u32>() > 1000);
    }

    /// **This board's own** container: its identity, its size, and the one
    /// thing it says that no other artefact says — the panel code.
    #[test]
    fn the_board_container_names_this_boards_panel() {
        let Some(blob) = board_blob() else {
            eprintln!("skipped: this board's waveform artefact is not present");
            return;
        };
        assert_eq!(blob.len(), BOARD_CONTAINER_SIZE + 4);
        assert_eq!(
            u32::from_le_bytes([blob[0], blob[1], blob[2], blob[3]]) as usize,
            BOARD_CONTAINER_SIZE
        );
        // the panel code, ASCII at +0x2C, terminated by 0x1F
        let raw = &blob[0x2C..0x2C + PANEL_CODE.len()];
        assert_eq!(raw, PANEL_CODE.as_bytes());
        assert_eq!(blob[0x2C + PANEL_CODE.len()], 0x1F);
        // the version string at +0x0C
        let version = &blob[0x0C..0x0C + BOARD_CONTAINER_VERSION.len()];
        assert_eq!(version, BOARD_CONTAINER_VERSION.as_bytes());
        // the kernel's own validation accepts it
        assert!(WaveformBlob::parse(&blob).is_some());
    }

    /// The bytes at the **EBC window's** base *are* the container: the loader
    /// stages it there before it hands over to the kernel (`E-210`), so a
    /// kernel parses the waveform in place — no NAND reader, no FTL.
    #[test]
    fn the_window_bytes_are_the_container() {
        let Some(blob) = board_blob() else {
            eprintln!("skipped: this board's waveform artefact is not present");
            return;
        };
        let parsed = parse_window(&blob).expect("the window bytes parse as a container");
        // mode 5 at 20 °C: the board's own table — 157 phases
        assert_eq!(parsed.phase_table(5, 20).unwrap().len(), 157 * 64);
        // mode 10 reads the empty Mode3 path — there is no waveform there
        assert!(parsed.phase_table(10, 0).is_none());
        // a window that is not a container is refused
        assert!(parse_window(&[]).is_none());
        assert!(parse_window(b"not a container").is_none());
    }

    /// The board's container has **no** `Mode3` waveform: the path's records
    /// are a zeroed region, so the mode that reads it (`EPD_PART_GLD16`)
    /// would find no phases at all.
    #[test]
    fn the_board_container_has_no_mode3_waveform() {
        let Some(blob) = board_blob() else {
            eprintln!("skipped: this board's waveform artefact is not present");
            return;
        };
        for temp in 0..=49i32 {
            let view = ModeView::for_mode_id(&blob, 10);
            let rec = view
                .record_for_temp(temp)
                .expect("the record offset exists");
            assert_eq!(rec.size, 0, "mode 10 at {temp} °C must be empty");
            assert_eq!(vendor_phase_count(10, temp), Some(0));
        }
        // the other paths are populated
        let view = ModeView::for_mode_id(&blob, 5);
        assert!(view.record_for_temp(0).unwrap().size > 0);
    }

    /// The RK2906 OEM reference file — a *different* panel — still pins the
    /// layout the codec was written against.
    #[test]
    fn the_oem_reference_blob_matches_the_recovered_layout() {
        let Some(blob) = oem_blob() else {
            eprintln!("skipped: the RK2906 OEM reference artefact is not present");
            return;
        };
        assert_eq!(blob.len(), 0x11334);
        assert_eq!(
            u32::from_le_bytes([blob[0], blob[1], blob[2], blob[3]]),
            0x11330
        );
        // the first record of the Mode1 table sits at 0xAD0 and declares 101
        // phases; mode 5 is the one the driver sends there
        let view = ModeView::for_mode_id(&blob, 5);
        let rec = view.record_for_temp(0).unwrap();
        assert_eq!(rec.offset, 0xAD0);
        assert_eq!(rec.size, 101);
        assert_eq!(rec.decoded_len(LutSlot::Slot1), 26);
    }

    #[test]
    fn the_real_blob_decodes_with_the_vendor_codec() {
        let Some(blob) = board_blob() else {
            eprintln!("skipped: this board's waveform artefact is not present");
            return;
        };
        let (weights, _) = weights(&blob).unwrap();
        let tree = crate::lutcodec::build_tree(&weights);
        let view = ModeView::for_mode_id(&blob, 5);
        let rec = view.record_for_temp(0).unwrap();
        let mut out = Vec::new();
        crate::lutcodec::decode(
            rec.stream(&blob).unwrap(),
            &tree,
            rec.decoded_len(LutSlot::Slot1),
            &mut out,
        )
        .expect("the record decodes with the recovered codec");
        // mode 5 at 0 °C: 119 phases -> (119 + 3) / 4 = 30 decoded bytes
        assert_eq!(out.len(), 30);
    }

    /// The host-side pixel transformation, checked against a hand-computed
    /// case that follows the factory's instruction sequence
    /// (`full_win_mode_data_change` @`0xC05A1EA8`).
    ///
    /// The factory's arithmetic, read off the disassembly:
    ///
    /// * the **grey** picks the word — `ldr r7, [r5, r7, lsl #2]`;
    /// * the **lane** picks the 2-bit field — the shift is `2 × lane`, built
    ///   as `(word >> 7) & 0x1e` for A, `(word >> 3) & 0x1e` for B,
    ///   `(word >> 11) & 0x1e` for C and `word & 0xf` for D;
    /// * the four codes are packed **in the source's own pixel order** —
    ///   D, B, A, C from the low bits up:
    ///   `orr r6, r7, r2, lsl #6` (`0xC05A1FAC`).
    #[test]
    fn the_pixel_transformation_packs_four_drive_codes() {
        // level L -> a word whose lane j carries the code (L + j) & 3
        let mut table = [0u8; 64];
        for level in 0..16usize {
            let mut word = 0u32;
            for lane in 0..16usize {
                word |= (((level + lane) & 3) as u32) << (2 * lane);
            }
            table[level * 4..level * 4 + 4].copy_from_slice(&word.to_le_bytes());
        }
        // greys: A=0 (bits 8..11), B=1 (4..7), C=2 (12..15), D=3 (0..3)
        let source = [0x2013u16];
        // lanes at the *same* nibble positions: A=1 (8..11), B=2 (4..7),
        // C=3 (12..15), D=0 (0..3) -> 0x3120
        let lanes = [0x3120u16];
        let mut out = [0u8; 1];
        assert!(apply_phase_lut(&source, &lanes, &table, &mut out));
        // level words: 0 -> 0xE4E4E4E4, 1 -> 0x39393939, 2 -> 0x4E4E4E4E,
        // 3 -> 0x93939393. The codes come out
        //   D: 0x93939393 >> 0  & 3 = 3
        //   B: 0x39393939 >> 4  & 3 = 3
        //   A: 0xE4E4E4E4 >> 2  & 3 = 1
        //   C: 0x4E4E4E4E >> 6  & 3 = 1
        // packed D | B<<2 | A<<4 | C<<6:
        //   lsl r8, r8, #4          -> 1 << 4
        //   orr sl, r8, sl, lsl #2  -> | 3 << 2
        //   orr r7, sl, r7          -> | 3
        //   orr r6, r7, r2, lsl #6  -> | 1 << 6
        assert_eq!(out[0], 0x5F);
    }

    /// The two arrays of the transformation agree pixel for pixel: the
    /// factory reads the greys with `ubfx` at `0xC05A1F40`–`0xC05A1F4C` and
    /// the lane fields with the `and`/`asr` pairs at `0xC05A1F54`–
    /// `0xC05A1F8C`, and **both** address A at bits 8…11, B at 4…7,
    /// C at 12…15 and D at 0…3. There is no permutation between them — an
    /// earlier reading of this code claimed one, and it was wrong.
    #[test]
    fn the_two_arrays_agree_pixel_for_pixel() {
        // The same nibble positions in both arrays: greys A=0, B=1, C=4,
        // D=2 and lanes A=3, B=1, C=4, D=2.
        let source = [0x4012u16];
        let lanes = [0x4312u16];
        let mut table = [0u8; 64];
        for level in 0..16usize {
            let mut word = 0u32;
            for lane in 0..16usize {
                word |= (((level + lane) & 3) as u32) << (2 * lane);
            }
            table[level * 4..level * 4 + 4].copy_from_slice(&word.to_le_bytes());
        }
        let mut out = [0u8; 1];
        assert!(apply_phase_lut(&source, &lanes, &table, &mut out));
        // greys: A=0 (8..11), B=1 (4..7), C=4 (12..15), D=2 (0..3)
        // lanes: A=3 (8..11), B=1 (4..7), C=4 (12..15), D=2 (0..3)
        //   D: grey 2, lane 2 -> 0x4E4E4E4E >> 4  & 3 = 0
        //   B: grey 1, lane 1 -> 0x39393939 >> 2  & 3 = 2
        //   A: grey 0, lane 3 -> 0xE4E4E4E4 >> 6  & 3 = 3
        //   C: grey 4, lane 4 -> 0xE4E4E4E4 >> 8  & 3 = 0
        // packed D | B<<2 | A<<4 | C<<6 = 0 | 8 | 0x30 | 0 = 0x38
        assert_eq!(out[0], 0x38);
    }

    /// The mode → waveform-path mapping is a property of the *driver*, not of
    /// the blob, so it is pinned here against the values replayed under
    /// Unicorn from the two dispatch tables.
    #[test]
    fn the_mode_to_path_mapping_matches_the_driver() {
        let expected = [
            (0u8, ModePath::Mode2),  // EPD_AUTO
            (1, ModePath::Mode2),    // EPD_OVERLAY
            (2, ModePath::Default),  // EPD_FULL_GC16
            (3, ModePath::Mode2),    // EPD_FULL_GL16
            (4, ModePath::Mode2),    // EPD_FULL_GLR16
            (5, ModePath::Mode1),    // EPD_FULL_GLD16
            (6, ModePath::Mode4),    // EPD_FULL_GCC16
            (7, ModePath::Mode2),    // EPD_PART_GC16
            (8, ModePath::Mode2),    // EPD_PART_GL16
            (9, ModePath::Mode2),    // EPD_PART_GLR16
            (10, ModePath::Mode3),   // EPD_PART_GLD16
            (11, ModePath::Mode2),   // EPD_PART_GCC16
            (12, ModePath::Default), // EPD_A2
        ];
        for (mode, path) in expected {
            assert_eq!(ModePath::for_mode_id(mode), path, "mode {mode}");
        }
    }

    /// The container parser, checked against the real vendor blob.
    #[test]
    fn the_container_parses_into_phase_tables() {
        let Some(blob) = board_blob() else {
            eprintln!("skipped: this board's waveform artefact is not present");
            return;
        };
        // the CRC of this board's container, computed by the kernel's own rules
        assert_eq!(crc32_vendor(&blob[..BOARD_CONTAINER_SIZE]), 0x054A_B46B);

        let parsed = WaveformBlob::parse(&blob).expect("the blob passes the kernel's checks");
        // The mode → table mapping is the driver's: mode 1 reads the Mode2
        // table (119 phases at 0 °C), mode 2 reads the default table (10
        // phases at 43 °C) and mode 5 reads the Mode1 table (119 phases at
        // 0 °C).
        assert_eq!(parsed.phase_table(1, 0).unwrap().len(), 119 * 64);
        assert_eq!(parsed.phase_table(2, 43).unwrap().len(), 10 * 64);
        assert_eq!(parsed.phase_table(5, 0).unwrap().len(), 119 * 64);
        // mode 10 (EPD_PART_GLD16) reads the Mode3 table, which this board's
        // container leaves empty: there is no phase table at all.
        assert!(parsed.phase_table(10, 0).is_none());
        // a corrupted blob is refused
        let mut broken = blob.clone();
        broken[0x30] ^= 0xFF;
        assert!(WaveformBlob::parse(&broken).is_none());
    }

    #[test]
    fn the_vendor_phase_table_matches_the_real_blob() {
        let Some(blob) = board_blob() else {
            eprintln!("skipped: this board's waveform artefact is not present");
            return;
        };
        // Every mode id, every temperature: the hardcoded table must equal
        // the phase count the blob itself carries in its records.
        for mode_id in 0..=12u8 {
            for temp in 0..=49i32 {
                let view = ModeView::for_mode_id(&blob, mode_id);
                let rec = view.record_for_temp(temp).expect("a record for every band");
                let expected = vendor_phase_count(mode_id, temp).expect("a phase count");
                assert_eq!(
                    rec.size, expected,
                    "mode {mode_id} at {temp} °C: table says {expected}, blob says {}",
                    rec.size
                );
            }
        }
    }

    #[test]
    fn the_band_index_follows_the_driver() {
        // boundaries are 3 °C apart: 0..=2 → band 0, 3..=5 → band 1, …
        assert_eq!(band_index(-5), 0);
        assert_eq!(band_index(0), 0);
        assert_eq!(band_index(2), 0);
        assert_eq!(band_index(3), 1);
        assert_eq!(band_index(43), 13);
        assert_eq!(band_index(49), 13);
        // The counts are temperature-dependent, and different modes use
        // different waveform tables — so their phase budgets differ.
        //
        // Note what this does *not* say: which table is cheaper is a
        // property of the waveform *file*, not of the driver. The driver only
        // says which table a mode reads; what is in it is the OEM's choice.
        let cold = vendor_phase_count(5, 0).unwrap();
        let warm = vendor_phase_count(5, 45).unwrap();
        assert!(cold > warm, "cold {cold} vs warm {warm}");
        assert_ne!(
            vendor_phase_count(5, 20),
            vendor_phase_count(2, 20),
            "different waveform tables, different phase budgets"
        );
    }

    #[test]
    fn the_real_blob_expands_into_a_phase_table() {
        let Some(blob) = oem_blob() else {
            eprintln!("skipped: the RK2906 OEM reference artefact is not present");
            return;
        };
        let (weights, _) = weights(&blob).unwrap();
        let tree = crate::lutcodec::build_tree(&weights);
        // mode 5 at 20 °C falls into band 6 (boundaries 3,6,…,18) → 125 phases
        let view = ModeView::for_mode_id(&blob, 5);
        let rec = view.record_for_temp(20).unwrap();
        assert_eq!(rec.phase_count(), 125);
        let mut intermediate = Vec::new();
        crate::lutcodec::decode(
            rec.stream(&blob).unwrap(),
            &tree,
            rec.decoded_len(LutSlot::Slot1),
            &mut intermediate,
        )
        .expect("the record decodes");
        let table = expand_rst(&intermediate, rec.phase_count()).unwrap();
        assert_eq!(table.len(), 125 * 64);
        // The words the kernel's own `rst_format_change` produces, measured by
        // emulating it (tools/kernel-recover/verify_rst_emulation.py) — our
        // expansion must agree with the driver byte for byte.
        const KERNEL_GROUP0: [u32; 16] = [0x5555_5555; 16];
        const KERNEL_GROUP1: [u32; 16] = [
            0x5555_5555,
            0x5555_5555,
            0x5555_5555,
            0x5555_5555,
            0x5555_5555,
            0x0000_0000,
            0x0000_0000,
            0x0000_0000,
            0x0000_0000,
            0x5555_5555,
            0x5555_5555,
            0x5555_5555,
            0x5555_5555,
            0x5555_5555,
            0x5555_5555,
            0xAAAA_AAAA,
        ];
        let word_at = |group: usize, level: usize, phase: usize| -> u32 {
            let off = group * 1024 + level * 64 + phase * 4;
            u32::from_le_bytes([table[off], table[off + 1], table[off + 2], table[off + 3]])
        };
        for (group, expected) in [(0usize, &KERNEL_GROUP0), (1, &KERNEL_GROUP1)] {
            for (level, want) in expected.iter().enumerate() {
                assert_eq!(
                    word_at(group, level, 0),
                    *want,
                    "group {group} level {level}"
                );
            }
        }
        // every grey level's 16 phase-words in a group are identical, and the
        // word carries the same 2-bit value in all sixteen lanes
        for level in 0..16 {
            let first = word_at(0, level, 0);
            for phase in 0..16 {
                assert_eq!(
                    word_at(0, level, phase),
                    first,
                    "level {level} phase {phase}"
                );
            }
            let v = first & 3;
            assert_eq!(
                first,
                v.wrapping_mul(0x5555_5555),
                "level {level}: all sixteen lanes must carry the same 2-bit value"
            );
        }
    }

    /// **This board's** container expands into a phase table with the same
    /// shape as the reference file's — the codec is the codec, only the
    /// numbers are this panel's.
    #[test]
    fn the_board_container_expands_into_a_phase_table() {
        let Some(blob) = board_blob() else {
            eprintln!("skipped: this board's waveform artefact is not present");
            return;
        };
        let (weights, _) = weights(&blob).unwrap();
        let tree = crate::lutcodec::build_tree(&weights);
        // mode 5 at 20 °C falls into band 6 (boundaries 3,6,…,18) → 157 phases
        let view = ModeView::for_mode_id(&blob, 5);
        let rec = view.record_for_temp(20).unwrap();
        assert_eq!(rec.phase_count(), 157);
        let mut intermediate = Vec::new();
        crate::lutcodec::decode(
            rec.stream(&blob).unwrap(),
            &tree,
            rec.decoded_len(LutSlot::Slot1),
            &mut intermediate,
        )
        .expect("the record decodes");
        let table = expand_rst(&intermediate, rec.phase_count()).unwrap();
        assert_eq!(table.len(), 157 * 64);
        let word_at = |group: usize, level: usize, phase: usize| -> u32 {
            let off = group * 1024 + level * 64 + phase * 4;
            u32::from_le_bytes([table[off], table[off + 1], table[off + 2], table[off + 3]])
        };
        // every grey level's 16 phase-words in a group are identical, and the
        // word carries the same 2-bit value in all sixteen lanes
        for level in 0..16 {
            let first = word_at(0, level, 0);
            for phase in 0..16 {
                assert_eq!(
                    word_at(0, level, phase),
                    first,
                    "level {level} phase {phase}"
                );
            }
            let v = first & 3;
            assert_eq!(
                first,
                v.wrapping_mul(0x5555_5555),
                "level {level}: all sixteen lanes must carry the same 2-bit value"
            );
        }
    }
}
