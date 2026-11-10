//! The verified EBC register map.
//!
//! Every constant here was recovered from the factory kernel and is cited to
//! its evidence. The two evidence classes are:
//!
//! * **factory** — the teXet factory kernel's own board data / disassembled
//!   EBC driver (see `research/eink/EPD-ABI-AND-MODES.md`);
//! * **tree** — the public RK2918 Linux 3.0.8 tree, commit
//!   `39c3d4980d3a7451d5d7e0d7f64feb03f5516d72` (see
//!   `research/rk29-reference/RK2918-PERIPHERAL-MAP.md`).
//!
//! Offsets the factory driver never touches are deliberately absent: an
//! address that is not verified does not appear (ADR 0009).

/// EBC register block base — `"ebc reg"` platform resource in the factory
/// kernel's board data (start `0x10114000`, end `0x10117FFF`, single
/// occurrence in the image). Agrees with the tree's `RK29_EBC_PHYS`
/// (`arch/arm/mach-rk29/include/mach/rk29_iomap.h:60`). Evidence: factory +
/// tree.
pub const EBC_BASE: u32 = 0x1011_4000;

/// EBC register block size — `"ebc reg"` resource extent (16 KiB), same
/// sources as [`EBC_BASE`]. Evidence: factory + tree (`SZ_16K`).
pub const EBC_SIZE: u32 = 0x0000_4000;

/// EBC interrupt number — `"ebc irq"` platform resource (start = end = 47).
/// Agrees with the tree's `IRQ_EBC = RK29XX_IRQ(15)` = 47
/// (`arch/arm/mach-rk29/include/mach/irqs.h`). Evidence: factory + tree.
pub const EBC_IRQ: u16 = 47;

/// Waveform buffer window base — `"ebc buf"` platform resource
/// (`0x6BE00000..0x6BEFFFFF`, 1 MiB, IORESOURCE_MEM). This is the same
/// address the parameter block calls `WAV_ADDR`; the bootloader populates it
/// from NAND. Evidence: factory.
pub const WAVEFORM_WINDOW_BASE: u32 = 0x6BE0_0000;

/// Waveform buffer window size (1 MiB) — `"ebc buf"` resource extent.
/// Evidence: factory.
pub const WAVEFORM_WINDOW_SIZE: u32 = 0x0010_0000;

/// Panel framebuffer window base — the `win1 buf` platform resource in the
/// factory kernel's board data (`0x6BF00000`, 9 MiB). The EBC's image
/// address points here, and the `rk29-fb` driver refuses a frame that does
/// not fit in it ("win1 buf is not enough"). Evidence: factory (board data).
pub const FRAMEBUFFER_WINDOW_BASE: u32 = 0x6BF0_0000;

/// Panel framebuffer window size — the `win1 buf` resource extent (9 MiB).
/// Evidence: factory (board data).
pub const FRAMEBUFFER_WINDOW_SIZE: u32 = 0x0090_0000;

/// Register offset `0x00` — the controller's **top control register**.
///
/// The factory driver writes it twice per frame update with the value
/// `ebc_info[0xDC]` masked: bits 7:2 cleared and bit 0 set (`0x01`), then
/// either bits 7:2 set to one (`0xFD`) or a count field in bits 7:2
/// (`((count - 1) << 2) & 0xFF | 1`). This is the register that pulses the
/// controller's "go". The previous revision of this map had **no `0x00` at
/// all**, so a driver built on it could not start a frame the way the
/// factory does. Evidence: factory disassembly (`str r1, [r2]` @ file
/// `0x19AA2C`, `0x19AA64`, `0x19AB3C`, `0x19AC28`).
pub const TOP_CTRL: u16 = 0x00;

/// The `0x01` value the factory writes to [`TOP_CTRL`] when it clears bits
/// 7:2 and sets bit 0. Evidence: factory disassembly.
pub const TOP_CTRL_GO: u32 = 0x0000_0001;

/// The `0xFD` value the factory writes to [`TOP_CTRL`] when it sets bits
/// 7:2 to one. Evidence: factory disassembly.
pub const TOP_CTRL_GO_ALT: u32 = 0x0000_00FD;

/// The DSP control word's **bit 27** (`0x0800_0000`).
///
/// The factory's whole-page path clears this bit in its shadow and sets it
/// again before writing `REG 0x08`; its tail path only clears it
/// (`research/unknown-aspects-wave2/EBC-DSP-0x1000.md` §4–§5). **What the bit
/// means is `UNKNOWN`** (§7) — but the factory's bytes are known, and the two
/// branches differ.
pub const DSP_CTRL_PAGE_BIT: u32 = 0x0800_0000;

/// Register offset `0x04` — scan/timing control. The factory driver
/// (`ebc_power_set`) writes `(((info[0x94] + 3) >> 2) + info[0x9C] + 5)
/// << 16 | 0x6400 | 3` — on this board the 800 panel dimension and a
/// `0x14` timing constant. Evidence: factory disassembly.
pub const SCAN_CTRL: u16 = 0x04;

/// Register offset `0x08` — DSP control. Written by `ebc_dsp_ctl_set` as
/// `0xC000_0000 | 0x3_0000 | r2 | r3`. Evidence: factory disassembly.
pub const DSP_CTRL: u16 = 0x08;

/// Register offset `0x0C` — the first of the **five** scan parameters
/// `ebc_panel_scan_set` writes before the window block.
///
/// The previous revision of this map only *named* the range `0x0C..=0x38`
/// and never encoded a single value; the factory writes five distinct
/// registers here, and this board's values are `0x01510014`, `0x014F0023`,
/// `0x02750004`, `0x02610008` and `0x02580320`. The per-field semantics are
/// `INFERRED`; the encodings are `VERIFIED` (factory disassembly, file
/// `0x199C70`…`0x199D04`).
pub const SCAN_PARAM_1: u16 = 0x0C;

/// Register offset `0x10` — the second scan parameter. Evidence: factory
/// disassembly (`str r1, [r2, #0x10]` @ file `0x199C94`).
pub const SCAN_PARAM_2: u16 = 0x10;

/// Register offset `0x14` — the third scan parameter. Evidence: factory
/// disassembly (`str r1, [r2, #0x14]` @ file `0x199CC0`).
pub const SCAN_PARAM_3: u16 = 0x14;

/// Register offset `0x18` — the fourth scan parameter. Evidence: factory
/// disassembly (`str r1, [r2, #0x18]` @ file `0x199CE8`).
pub const SCAN_PARAM_4: u16 = 0x18;

/// Register offset `0x1C` — the fifth scan parameter: the panel geometry
/// `height | width << 16` (`0x02580320` on this board). Evidence: factory
/// disassembly (`str r1, [r2, #0x1c]` @ file `0x199D04`).
pub const SCAN_PARAM_5: u16 = 0x1C;

/// The five scan parameters, in the order the factory writes them.
pub const SCAN_PARAMS: [u16; 5] = [
    SCAN_PARAM_1,
    SCAN_PARAM_2,
    SCAN_PARAM_3,
    SCAN_PARAM_4,
    SCAN_PARAM_5,
];

/// Register offset `0x20` — window/DSP control. `ebc_win_dsp_set` writes
/// `arg | 0x10400 | 0x3C0` here (`orr r1, r1, #0x10400` /
/// `orr r1, r1, #0x3c0` @`0xC05A1D24`/`0xC05A1D28`). Evidence: factory
/// disassembly.
pub const WIN_DSP: u16 = 0x20;

/// Register offset `0x2C` — window/DSP geometry, first of the four
/// packed field pairs `ebc_win_dsp_set` writes (`field | field << 16`).
/// Evidence: factory disassembly (`str r1, [r2, #0x2c]` @`0xC05A1D58`).
pub const WIN_DSP_2: u16 = 0x2C;

/// Register offset `0x30` — window/DSP geometry, second packed pair.
/// Evidence: factory disassembly (`str r1, [r2, #0x30]` @`0xC05A1D74`).
pub const WIN_DSP_3: u16 = 0x30;

/// Register offset `0x34` — window/DSP geometry, third packed pair; the
/// driver fills it from the *same* field pair as `0x30`.
/// Evidence: factory disassembly (`str r1, [r2, #0x34]` @`0xC05A1D90`).
pub const WIN_DSP_4: u16 = 0x34;

/// Register offset `0x38` — the last register of the scan/window block:
/// `(f9C + fA0 + 1) | ((fA4 + 4) << 16)`. Evidence: factory disassembly
/// (`str r1, [r2, #0x38]` @`0xC05A1DB8`).
pub const WIN_DSP_5: u16 = 0x38;

/// The fixed flags `ebc_win_dsp_set` ORs into [`WIN_DSP`].
pub const WIN_DSP_FLAGS: u32 = 0x1_0400 | 0x03C0;

/// Register offset `0x24` — image source address, first word of the pair
/// written by `ebc_image_addr_set`. Evidence: factory disassembly.
pub const IMAGE_ADDR: u16 = 0x24;

/// Register offset `0x28` — image source address, second word of the pair.
/// Evidence: factory disassembly.
pub const IMAGE_ADDR_2: u16 = 0x28;

/// Register offset `0x3C` — interrupt status / acknowledge, and — on the
/// frame path — the register the factory writes **whole words** into:
/// `0x28`, `0x8028` or `(count << 9) | 0x28`. The previous revision of this
/// map modelled the register only as a bit-ack register, which cannot
/// produce those values. Evidence: factory disassembly (file `0x19A8C0`,
/// `0x19AAF4`, `0x19ABD4`).
///
/// The interrupt status / acknowledge. `rk29_ebc_irq`
/// reads it, then clears individual bits by writing them back:
/// `0x40`, `0x80`, `0x100`, `0x10`. Evidence: factory disassembly. The
/// bit names below are `INFERRED`.
///
/// **Bit 1 (`0x02`) is the frame-done flag** — see [`IRQ_FRAME_DONE`].
pub const IRQ_STATUS: u16 = 0x3C;

/// IRQ-status bit `0x02` — **the frame is done**.
///
/// The factory's IRQ handler `rk29_ebc_irq` (kernel file `0x19B918`) reads
/// `REG 0x3C` into `r1` (`ldr r1, [r3, #0x3c]`, file `0x19B92C`) and tests
/// **bit 1**: `tst r1, #2` (file `0x19B934`). A clear bit 1 skips the
/// completion path (`beq` at file `0x19B9C0`); a set bit 1 runs it
/// (`rk29_ebc_irq_function`, file `0x19B7EC`), which sets the driver's
/// completion flag and wakes the waiting thread. `VERIFIED`.
///
/// ⚠ **The previous revision of this map named `0x10` the frame-done bit —
/// that was wrong.** `0x10` is one of the **acknowledged** bits: the same
/// handler acks `0x40`, `0x80`, `0x100` and `0x10` out of its software
/// shadow (`drvdata + 0x118`) and writes that shadow back into `REG 0x3C`
/// (files `0x19B938`…`0x19B9BC`). A waiter that polls for `0x10` would
/// therefore never see a frame finish. Evidence:
/// `research/eink/wave3/EBC-IRQ.md` §2 and §4.
pub const IRQ_FRAME_DONE: u32 = 0x002;

/// IRQ-status bit `0x10` — acked by `rk29_ebc_irq`.
///
/// The handler clears it in its shadow and writes the shadow back to
/// `REG 0x3C` (file `0x19B9A4`…`0x19B9BC`). It is **not** the frame-done
/// flag — that is bit 1 ([`IRQ_FRAME_DONE`]). `INFERRED` name, `VERIFIED`
/// bit.
pub const IRQ_BIT_10: u32 = 0x010;

/// IRQ-status bit `0x40` — acked by `rk29_ebc_irq`. `INFERRED` name,
/// `VERIFIED` bit.
pub const IRQ_BIT_40: u32 = 0x040;

/// IRQ-status bit `0x80` — acked by `rk29_ebc_irq`. `INFERRED` name,
/// `VERIFIED` bit.
pub const IRQ_BIT_80: u32 = 0x080;

/// IRQ-status bit `0x100` — acked by `rk29_ebc_irq`. `INFERRED` name,
/// `VERIFIED` bit.
pub const IRQ_BIT_100: u32 = 0x100;

/// Register offset `0x40` — border control, first of the four registers
/// `0x40/0x44/0x48/0x4C` that `ebc_border_set` clears to 0. Evidence:
/// factory disassembly.
///
/// **The factory never executes that function on this board**: its
/// operation-table slot (`+0x08`) is never called — there is no
/// `ldr pc, [rX, #8]` anywhere in the EBC driver. A driver that writes
/// these four registers writes registers the real driver leaves at their
/// power-on value, so the project's own refresh sequence does **not** clear
/// them. Evidence: factory disassembly (file `0x199DEC`…`0x199E1C`).
pub const BORDER: u16 = 0x40;

/// The `0x28` whole-word value the factory writes to [`IRQ_STATUS`] at the
/// start of the frame path. Evidence: factory disassembly (file `0x19A8C0`).
pub const IRQ_CTRL_BASE: u32 = 0x0000_0028;

/// The `0x8028` whole-word value the factory writes to [`IRQ_STATUS`] on the
/// **whole-page** ending. It is also the word a **count of 64** gives
/// (`(64 << 9) | 0x28`), so one expression covers both factory endings —
/// the split is by the runtime chunk count, **not** by mode id (an earlier
/// revision of this map attributed it to "modes 0, 9, 11, 12", which the
/// disassembly does not support). Evidence: factory disassembly (file
/// `0x19AAF4`).
pub const IRQ_CTRL_GROUP: u32 = 0x0000_8028;

/// Register offset `0x50` — window line count. The driver writes `0xFFFF`
/// ("all lines") *between* the scan block and the window block, after the
/// window block, and three more times on the frame path. Evidence: factory
/// disassembly.
pub const LINE_COUNT: u16 = 0x50;

/// The `0xFFFF` value the driver writes to [`LINE_COUNT`].
pub const LINE_COUNT_ALL: u32 = 0xFFFF;

/// Fixed flag word of [`SCAN_CTRL`] (bits `0x6400 | 3`), as written by
/// `ebc_power_set`. Evidence: factory disassembly.
pub const SCAN_CTRL_FLAGS: u32 = 0x6403;

/// Register block `base + 0x1000 .. base + 0x2000` (4 KiB) — the
/// **DSP RAM aperture**: the waveform / command data is copied here by the
/// factory driver (`ebc_frame_start`, file offsets `0x19AAD4` and
/// `0x19ABAC`). Naming only — no MMIO write is performed against it yet
/// (ADR 0009).
///
/// Evidence: `research/eink/EBC-FACTORY-DRIVER.md` (rows `C-3` and the
/// per-frame table), `research/EVIDENCE-INDEX.md` (`E-174`).
pub const REG_EBC_DSP_RAM_BASE: u32 = EBC_BASE + 0x1000;

/// The size of the DSP RAM aperture — 4 KiB (`base + 0x1000 … base + 0x2000`).
///
/// The phase table the EBC scans out of it is copied there in 4 KiB pages
/// (the factory's `ebc_frame_start`, file `0x19AAD4` and `0x19ABAC`), so the
/// aperture's size **is** the page size. Evidence:
/// `crates/platform-rk29/src/dspram.rs`, `research/eink/EBC-FACTORY-DRIVER.md`
/// §3.
pub const REG_EBC_DSP_RAM_SIZE: u32 = 0x1000;

// --- The map, as data --------------------------------------------------------

/// When the **factory** driver writes a register.
///
/// The factory's EBC driver has six operations
/// (`research/eink/EBC-REFRESH-SEQUENCE.md` §1), and each of them writes a
/// different group of registers — and each runs at a different moment:
///
/// | operation | registers | when |
/// |---|---|---|
/// | `ebc_panel_scan_set` | `0x0C`…`0x1C` | bring-up (`rk29_ebc_probe`) |
/// | `ebc_win_dsp_set` | `0x20`, `0x2C`…`0x38` | bring-up |
/// | `ebc_power_set` | `0x04` | **power-on**, before the panel's rail comes up |
/// | `ebc_dsp_ctl_set` | `0x08`, `0x50` | per frame |
/// | `ebc_image_addr_set` | `0x24`, `0x28`, `0x50` | per frame |
/// | `ebc_border_set` | `0x40`…`0x4C` | **never** — its slot is never called |
///
/// The frame path adds the two words the ending writes (`0x3C`, `0x00`) and
/// the DSP RAM copy. Evidence: `research/eink/EBC-FACTORY-DRIVER.md` §3 and
/// `research/eink/wave3/EBC-BRINGUP.md`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FactoryRole {
    /// `rk29_ebc_probe` → `ebc_panel_scan_set` → `ebc_win_dsp_set(dev, 0)`
    /// (factory files `0x19C06C` → `0x19C080`).
    BringUp,
    /// `ebc_power_set(dev, 1)` — the power-on path (factory file `0x19D240`).
    PowerUp,
    /// While the frame is updated.
    Frame,
    /// At bring-up **and** per frame — the line count is the last store of
    /// every "set" function and of the interrupt handler.
    BringUpAndFrame,
    /// The factory's function exists, but its operation-table slot is never
    /// called: there is no `ldr pc, [rX, #8]` anywhere in the EBC driver.
    NeverCalled,
}

impl FactoryRole {
    /// The role in words — what the console shows.
    pub const fn label(self) -> &'static str {
        match self {
            FactoryRole::BringUp => "bring-up",
            FactoryRole::PowerUp => "power-up",
            FactoryRole::Frame => "per frame",
            FactoryRole::BringUpAndFrame => "bring-up + per frame",
            FactoryRole::NeverCalled => "never — the function exists, but is never called",
        }
    }
}

/// How well a row's claim is known.
///
/// The mission's labels. A register's **offset and the factory's bytes** are
/// `VERIFIED` wherever they are read off the factory's own instructions; the
/// *meaning of the fields* is `INFERRED` until the controller's own
/// documentation says otherwise.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Confidence {
    /// The offset, the value and the moment are read off the factory's own
    /// instructions.
    Verified,
    /// The offset and the bytes are verified, but what the fields *mean* is
    /// inferred.
    Inferred,
    /// Not known.
    Unknown,
}

impl Confidence {
    /// The label — what the console shows.
    pub const fn label(self) -> &'static str {
        match self {
            Confidence::Verified => "VERIFIED",
            Confidence::Inferred => "INFERRED",
            Confidence::Unknown => "UNKNOWN",
        }
    }
}

/// One register of the EBC block.
#[derive(Debug, Clone, Copy)]
pub struct RegisterInfo {
    /// The register's name in this project.
    pub name: &'static str,
    /// The offset inside the block — **the constant itself**, so the address
    /// the console shows can never drift from the map.
    pub offset: u16,
    /// What the register is, in one line.
    pub what: &'static str,
    /// How well this row's claim is known.
    pub confidence: Confidence,
    /// When the **factory** driver writes it.
    pub factory: FactoryRole,
    /// Where the claim comes from.
    pub source: &'static str,
}

impl RegisterInfo {
    /// The register's absolute address inside the EBC block.
    pub const fn address(self) -> u32 {
        EBC_BASE + self.offset as u32
    }
}

/// The EBC register map, as data.
///
/// Every register this project knows, in offset order. The **offset** of each
/// row is the constant itself (`TOP_CTRL`, `SCAN_CTRL`, …), so the address
/// cannot drift away from the map — the console shows the address this table
/// computes, not a second list of addresses.
///
/// Offsets the factory driver never touches are deliberately absent (ADR
/// 0009) — with **one** exception that is named and marked rather than
/// hidden: the border registers exist in the factory's own code, but the
/// operation that clears them is never called, and a map that hid them would
/// hide that difference too.
///
/// Evidence per row: `research/eink/EBC-FACTORY-DRIVER.md` §3 (the factory's
/// own writes, with their file offsets), `research/eink/EBC-REFRESH-SEQUENCE.md`
/// §3 (what each operation writes) and `research/eink/wave3/EBC-BRINGUP.md`
/// (when each operation runs).
pub const REGISTERS: &[RegisterInfo] = &[
    RegisterInfo {
        name: "TOP_CTRL",
        offset: TOP_CTRL,
        what: "the controller's top control word — the \"go\" pulse a frame ends \
               with (bit 0 set; the factory writes it once with bit 0 clear \
               first, then again with it set)",
        confidence: Confidence::Inferred,
        factory: FactoryRole::Frame,
        source: "factory @0x19AA2C…0x19AC60 (E-269)",
    },
    RegisterInfo {
        name: "SCAN_CTRL",
        offset: SCAN_CTRL,
        what: "the scan/timing control: the panel height in the high half, the \
               fixed flags 0x6400 | 3 in the low half",
        confidence: Confidence::Verified,
        factory: FactoryRole::PowerUp,
        source: "factory @0x19D240 (`ebc_power_set`)",
    },
    RegisterInfo {
        name: "DSP_CTRL",
        offset: DSP_CTRL,
        what: "the DSP control word — one of three values per mode group; bit 27 \
               is set on the whole-page ending and cleared on the count ending",
        confidence: Confidence::Verified,
        factory: FactoryRole::Frame,
        source: "factory @0x199E24, @0x19A194…0x19A19C",
    },
    RegisterInfo {
        name: "SCAN_PARAM_1",
        offset: SCAN_PARAM_1,
        what: "scan parameter 1 of 5 — packed timing fields",
        confidence: Confidence::Inferred,
        factory: FactoryRole::BringUp,
        source: "factory @0x199C70",
    },
    RegisterInfo {
        name: "SCAN_PARAM_2",
        offset: SCAN_PARAM_2,
        what: "scan parameter 2 of 5 — packed timing fields",
        confidence: Confidence::Inferred,
        factory: FactoryRole::BringUp,
        source: "factory @0x199C94",
    },
    RegisterInfo {
        name: "SCAN_PARAM_3",
        offset: SCAN_PARAM_3,
        what: "scan parameter 3 of 5 — packed timing fields",
        confidence: Confidence::Inferred,
        factory: FactoryRole::BringUp,
        source: "factory @0x199CC0",
    },
    RegisterInfo {
        name: "SCAN_PARAM_4",
        offset: SCAN_PARAM_4,
        what: "scan parameter 4 of 5 — packed timing fields",
        confidence: Confidence::Inferred,
        factory: FactoryRole::BringUp,
        source: "factory @0x199CE8",
    },
    RegisterInfo {
        name: "SCAN_PARAM_5",
        offset: SCAN_PARAM_5,
        what: "scan parameter 5 of 5 — the panel geometry, width | height << 16",
        confidence: Confidence::Verified,
        factory: FactoryRole::BringUp,
        source: "factory @0x199D04",
    },
    RegisterInfo {
        name: "WIN_DSP",
        offset: WIN_DSP,
        what: "the window/DSP control word — the driver's value OR the fixed \
               flags 0x10400 | 0x3C0",
        confidence: Confidence::Inferred,
        factory: FactoryRole::BringUp,
        source: "factory @0x199D3C",
    },
    RegisterInfo {
        name: "IMAGE_ADDR",
        offset: IMAGE_ADDR,
        what: "the address the EBC's DSP reads the drive codes from — the first \
               of the two address words",
        confidence: Confidence::Verified,
        factory: FactoryRole::Frame,
        source: "factory @0x19AE4C (E-239)",
    },
    RegisterInfo {
        name: "IMAGE_ADDR_2",
        offset: IMAGE_ADDR_2,
        what: "the second address word — the factory writes zero into it",
        confidence: Confidence::Verified,
        factory: FactoryRole::Frame,
        source: "factory @0x19AE4C",
    },
    RegisterInfo {
        name: "WIN_DSP_2",
        offset: WIN_DSP_2,
        what: "window/DSP geometry, first packed pair — the scan lines and the \
               pixels per line",
        confidence: Confidence::Inferred,
        factory: FactoryRole::BringUp,
        source: "factory @0x199D58",
    },
    RegisterInfo {
        name: "WIN_DSP_3",
        offset: WIN_DSP_3,
        what: "window/DSP geometry, second packed pair — the panel geometry again",
        confidence: Confidence::Inferred,
        factory: FactoryRole::BringUp,
        source: "factory @0x199D74",
    },
    RegisterInfo {
        name: "WIN_DSP_4",
        offset: WIN_DSP_4,
        what: "window/DSP geometry, third packed pair — the factory fills it from \
               the same pair as 0x30",
        confidence: Confidence::Inferred,
        factory: FactoryRole::BringUp,
        source: "factory @0x199D90",
    },
    RegisterInfo {
        name: "WIN_DSP_5",
        offset: WIN_DSP_5,
        what: "window/DSP geometry, last word — the timing pair",
        confidence: Confidence::Inferred,
        factory: FactoryRole::BringUp,
        source: "factory @0x199DB8",
    },
    RegisterInfo {
        name: "IRQ_STATUS",
        offset: IRQ_STATUS,
        what: "the interrupt status and acknowledge — and, on the frame path, a \
               register the factory writes whole words into (0x28, 0x8028 or \
               (count << 9) | 0x28). Bit 1 is the frame-done flag",
        confidence: Confidence::Verified,
        factory: FactoryRole::Frame,
        source: "factory @0x19A8C0, @0x19AAF4, @0x19ABD4; handler @0x19B918 (E-270)",
    },
    RegisterInfo {
        name: "BORDER",
        offset: BORDER,
        what: "the border control, first of four registers (0x40…0x4C) that the \
               factory's `ebc_border_set` clears — and never calls",
        confidence: Confidence::Verified,
        factory: FactoryRole::NeverCalled,
        source: "factory @0x199DEC…0x199E1C; never called",
    },
    RegisterInfo {
        name: "LINE_COUNT",
        offset: LINE_COUNT,
        what: "the window line count — 0xFFFF means \"all lines\"",
        confidence: Confidence::Verified,
        factory: FactoryRole::BringUpAndFrame,
        source: "factory @0x199D18, @0x199DCC, and the IRQ handler",
    },
];

/// The EBC block and the windows around it.
#[derive(Debug, Clone, Copy)]
pub struct EbcBlock {
    /// The register block's base address.
    pub base: u32,
    /// Its size.
    pub size: u32,
    /// The interrupt the controller raises.
    pub irq: u16,
    /// The DSP RAM aperture — the waveform and command data are copied here.
    pub dsp_ram_base: u32,
    /// Its size.
    pub dsp_ram_size: u32,
    /// The window the loader fills with the waveform container.
    pub waveform_window_base: u32,
    /// Its size.
    pub waveform_window_size: u32,
    /// The window the EBC reads the frame from.
    pub framebuffer_window_base: u32,
    /// Its size.
    pub framebuffer_window_size: u32,
}

/// The EBC block, as the console shows it.
pub const BLOCK: EbcBlock = EbcBlock {
    base: EBC_BASE,
    size: EBC_SIZE,
    irq: EBC_IRQ,
    dsp_ram_base: REG_EBC_DSP_RAM_BASE,
    dsp_ram_size: REG_EBC_DSP_RAM_SIZE,
    waveform_window_base: WAVEFORM_WINDOW_BASE,
    waveform_window_size: WAVEFORM_WINDOW_SIZE,
    framebuffer_window_base: FRAMEBUFFER_WINDOW_BASE,
    framebuffer_window_size: FRAMEBUFFER_WINDOW_SIZE,
};

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec;
    use std::vec::Vec;

    #[test]
    fn the_scan_parameters_are_the_five_the_factory_writes() {
        // The factory writes five registers before the window block, not
        // one unnamed range.
        assert_eq!(SCAN_PARAMS, [0x0C, 0x10, 0x14, 0x18, 0x1C]);
        // The top control register exists — the previous map had no 0x00.
        assert_eq!(TOP_CTRL, 0x00);
    }

    #[test]
    fn constants_match_the_recovered_map() {
        assert_eq!(EBC_BASE, 0x1011_4000);
        assert_eq!(EBC_SIZE, 0x4000);
        assert_eq!(EBC_IRQ, 47);
        assert_eq!(WAVEFORM_WINDOW_BASE, 0x6BE0_0000);
        assert_eq!(WAVEFORM_WINDOW_SIZE, 0x10_0000);
        assert_eq!(SCAN_CTRL_FLAGS, 0x6403);
    }

    #[test]
    fn the_frame_done_bit_is_bit_one_and_not_the_acked_bit_ten() {
        // `rk29_ebc_irq` (file 0x19B934) tests `tst r1, #2` on REG 0x3C.
        assert_eq!(IRQ_FRAME_DONE, 0x002);
        // 0x10 is one of the acked bits (files 0x19B938..0x19B9BC).
        assert_eq!(IRQ_BIT_10, 0x010);
        assert_ne!(IRQ_FRAME_DONE, IRQ_BIT_10);
        // The five bits the handler knows: the frame-done flag and the four
        // it acknowledges.
        assert_eq!(
            IRQ_FRAME_DONE | IRQ_BIT_10 | IRQ_BIT_40 | IRQ_BIT_80 | IRQ_BIT_100,
            0x1D2
        );
    }

    #[test]
    fn the_map_names_every_register_once_and_in_order() {
        // No offset twice: a second row for the same register would mean two
        // claims about one address.
        let mut seen: Vec<u16> = REGISTERS.iter().map(|r| r.offset).collect();
        let count = seen.len();
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen.len(), count, "the map names an offset twice");

        // And the rows are in offset order, so the console's table reads the
        // way the block does.
        let offsets: Vec<u16> = REGISTERS.iter().map(|r| r.offset).collect();
        let mut sorted = offsets.clone();
        sorted.sort_unstable();
        assert_eq!(offsets, sorted, "the map is not in offset order");

        // Every offset is inside the block the board data names.
        for row in REGISTERS {
            assert!(
                (row.offset as u32) < BLOCK.size,
                "{} is outside the block",
                row.name
            );
        }
    }

    #[test]
    fn the_address_is_the_block_base_plus_the_offset() {
        // The address the console shows is computed from the map's own
        // constants — it cannot be a second list that drifts.
        for row in REGISTERS {
            assert_eq!(row.address(), EBC_BASE + row.offset as u32);
        }
        assert_eq!(BLOCK.base, EBC_BASE);
        assert_eq!(BLOCK.dsp_ram_base, EBC_BASE + 0x1000);
    }

    #[test]
    fn the_border_is_the_only_register_the_factory_never_writes() {
        // The factory's `ebc_border_set` exists, but its operation-table slot
        // is never called (research/eink/EBC-FACTORY-DRIVER.md §4.2, C-8).
        // The map says so rather than hiding the register.
        let never: Vec<&str> = REGISTERS
            .iter()
            .filter(|r| r.factory == FactoryRole::NeverCalled)
            .map(|r| r.name)
            .collect();
        assert_eq!(never, vec!["BORDER"]);
        assert_eq!(
            REGISTERS
                .iter()
                .find(|r| r.name == "BORDER")
                .unwrap()
                .offset,
            BORDER
        );
    }

    #[test]
    fn the_map_covers_every_offset_the_driver_uses() {
        // The driver writes these offsets; the map must name every one of
        // them. (The reverse — a map row the driver never writes — is
        // checked in `firmware/drivers`, where the driver itself runs.)
        for offset in [
            TOP_CTRL,
            SCAN_CTRL,
            DSP_CTRL,
            SCAN_PARAM_1,
            SCAN_PARAM_2,
            SCAN_PARAM_3,
            SCAN_PARAM_4,
            SCAN_PARAM_5,
            WIN_DSP,
            WIN_DSP_2,
            WIN_DSP_3,
            WIN_DSP_4,
            WIN_DSP_5,
            IMAGE_ADDR,
            IMAGE_ADDR_2,
            IRQ_STATUS,
            LINE_COUNT,
        ] {
            assert!(
                REGISTERS.iter().any(|r| r.offset == offset),
                "the map does not name 0x{offset:02X}"
            );
        }
    }
}
