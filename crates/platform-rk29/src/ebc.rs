//! Typed EBC registers and the driver core.
//!
//! Every encoding below mirrors a value the factory EBC driver writes; the
//! doc comments name the recovered function. Semantics beyond what the
//! binary shows are marked `INFERRED` and never widened.
//!
//! The driver core is exercised through the [`EbcHal`] seam so that the
//! register behaviour is testable on the host ([`crate::backend::
//! SimulatorBackend`]) and drivable on hardware ([`crate::backend::
//! MmioBackend`]) — the same seam pattern the compositor established one
//! layer up.

use crate::mode::ModeId;
use crate::regs;

/// Panel geometry as the factory kernel programs it.
///
/// The TB-176FL panel is **600×800** — portrait (`set_epd_info` constants
/// 0x320/0x258, in the order height/width;
/// `VERIFIED`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PanelGeometry {
    pub width: u16,
    pub height: u16,
}

impl PanelGeometry {
    /// The factory panel geometry: **600 wide, 800 tall**.
    ///
    /// The factory's `ebc_info` carries the pair `0x320` (800) and `0x258`
    /// (600) in the low and high halves of the window register
    /// (`ebc_info[0x94] | ebc_info[0x98] << 16`). The **low** half is the one
    /// the scan timing is derived from (`ebc_power_set`:
    /// `((ebc_info[0x94] + 3) >> 2) + ebc_info[0x9C] + 5`) — and the scan
    /// timing is a *per-line* quantity, so the low half is the number of
    /// lines: the height. The high half, 600, is the pixels per line: the
    /// width. The panel is portrait.
    ///
    /// This matches what the device shows (the owner's own observation).
    pub const TB176FL: PanelGeometry = PanelGeometry {
        width: 600,
        height: 800,
    };
}

/// Register `0x04` — scan/timing control.
///
/// `ebc_power_set` writes `((A + 3) >> 2) + (B + 5)` in the high half and
/// `0x6400 | 3` in the low half, where `A = ebc_info[0x94]` (the panel's
/// **height**, 800 — it is the number of scan lines the timing is derived
/// from) and `B = ebc_info[0x9C]` (a small timing field, 20 on this board —
/// `set_epd_info` constant). Evidence: factory disassembly, `VERIFIED` as an
/// encoding; the bit-field *meanings* are `INFERRED`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScanCtrl(u32);

impl ScanCtrl {
    /// The factory value of the `ebc_info` timing field consumed by the
    /// scan-control encoding (`set_epd_info` writes 0x14 there).
    pub const FACTORY_TIMING_B: u32 = 0x14;

    /// Encodes the value for a panel dimension and timing field, exactly as
    /// the factory driver does.
    ///
    /// The dimension is the panel's **height** — the number of scan lines.
    /// The factory takes it from `ebc_info[0x94]`, the low half of the window
    /// register, and the scan timing it produces is a per-line quantity.
    pub const fn encode(height: u32, timing_b: u32) -> Self {
        let high = ((height + 3) >> 2) + timing_b + 5;
        ScanCtrl((high << 16) | regs::SCAN_CTRL_FLAGS)
    }

    /// The scan control for the factory panel info
    /// (`height = 800`, `timing_b = 0x14`).
    pub const fn tb176fl() -> Self {
        Self::encode(800, Self::FACTORY_TIMING_B)
    }

    /// The raw register word.
    pub const fn bits(self) -> u32 {
        self.0
    }
}

/// Register `0x08` — DSP control.
///
/// `ebc_dsp_ctl_set` writes `0xC000_0000 | 0x3_0000 | r2 | r3`. Evidence:
/// factory disassembly, `VERIFIED` as an encoding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DspCtrl(u32);

impl DspCtrl {
    /// The fixed flag bits every observed write carries.
    pub const BASE_FLAGS: u32 = 0xC000_0000 | 0x3_0000;

    /// Encodes a DSP-control word from the two runtime fields.
    pub const fn new(field_a: u32, field_b: u32) -> Self {
        DspCtrl(Self::BASE_FLAGS | field_a | field_b)
    }

    /// The raw register word.
    pub const fn bits(self) -> u32 {
        self.0
    }
}

/// The framebuffer format the EBC consumes: **four 4-bit greys per 16-bit
/// word**.
///
/// `full_win_mode_data_change` (@`0xC05A1EA8`) reads one 16-bit source word
/// and splits it into four greys with `ubfx` at bits 0…3, 4…7, 8…11 and
/// 12…15 (`0xC05A1F40`–`0xC05A1F4C`), then looks each grey up in the
/// phase table. So the driver does **not** consume 8-bit greys — it consumes
/// 4-bit greys packed four to a word, in the order
/// `word & 0xF`, `(word >> 4) & 0xF`, `(word >> 8) & 0xF`,
/// `(word >> 12) & 0xF`.
///
/// The compositor's own frames are 4/8-bit greyscale; this is the packing
/// the panel side needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PixelWord(u16);

impl PixelWord {
    /// The number of pixels one word carries.
    pub const PIXELS: usize = 4;
    /// The bits one pixel occupies.
    pub const BITS_PER_PIXEL: u32 = 4;

    /// Packs four greys (0…15) into one word, lowest nibble first.
    pub const fn pack(pixels: [u8; 4]) -> Self {
        PixelWord(
            (pixels[0] as u16 & 0xF)
                | ((pixels[1] as u16 & 0xF) << 4)
                | ((pixels[2] as u16 & 0xF) << 8)
                | ((pixels[3] as u16 & 0xF) << 12),
        )
    }

    /// The four greys of a word, in the driver's order.
    pub const fn unpack(self) -> [u8; 4] {
        [
            (self.0 & 0xF) as u8,
            ((self.0 >> 4) & 0xF) as u8,
            ((self.0 >> 8) & 0xF) as u8,
            ((self.0 >> 12) & 0xF) as u8,
        ]
    }

    /// The raw word.
    pub const fn bits(self) -> u16 {
        self.0
    }
}

/// Converts a 4 bpp greyscale frame into the EBC's word format.
///
/// **Source layout** — the compositor's `PixelFormat::Gray4`: two pixels per
/// byte, the **even** x in the **low** nibble. **Destination layout** — the
/// EBC's: four pixels per 16-bit word, the first pixel in the low nibble
/// (`full_win_mode_data_change` reads the word with `ubfx` at bits 0…3,
/// 4…7, 8…11, 12…15).
///
/// The destination length must be `width * height / 4` words.
pub fn pack_gray4_frame(src: &[u8], width: usize, height: usize, dst: &mut [u16]) -> bool {
    if !width.is_multiple_of(PixelWord::PIXELS) || height == 0 {
        return false;
    }
    let words_per_row = width / PixelWord::PIXELS;
    if dst.len() < words_per_row * height {
        return false;
    }
    let bytes_per_row = width.div_ceil(2);
    for y in 0..height {
        let row = y * bytes_per_row;
        for w in 0..words_per_row {
            let x = w * PixelWord::PIXELS;
            let mut quad = [0u8; 4];
            for (i, pixel) in quad.iter_mut().enumerate() {
                let px = x + i;
                let byte = src.get(row + px / 2).copied().unwrap_or(0);
                *pixel = if px.is_multiple_of(2) {
                    byte & 0x0F
                } else {
                    byte >> 4
                };
            }
            dst[y * words_per_row + w] = PixelWord::pack(quad).bits();
        }
    }
    true
}

/// The factory kernel's **virtual→physical** conversion.
///
/// `ebc_frame_start` (`0xC05A2820`) does `add r1, r1, #0xA000_0000` and writes
/// the result to `REG 0x24`. That addition is **not** a "frame-start flag" —
/// it is this kernel's address translation. The factory kernel maps RAM at
/// physical `0x6000_0000` under `PAGE_OFFSET 0xC000_0000`, so `VA = PA +
/// 0x6000_0000` and therefore
///
/// ```text
/// VA + 0xA000_0000 ≡ PA   (mod 2³²)
/// ```
///
/// — the word the EBC receives is the **physical** address of the image
/// buffer. The same addition is applied to the DSP buffer pool's base, and
/// that base is then handed to `remap_pfn_range` as a page frame number,
/// which only means anything if it is physical.
///
/// **This kernel has no virtual layer.** It is linked at the physical address
/// `0x60408000` (`firmware/kernel/linker/board.ld`), so the address it holds
/// *is* physical and the conversion must **not** be applied: adding
/// `0xA000_0000` to `0x60A0_0000` yields `0x00A0_0000`, which is not RAM on
/// this board.
///
/// Evidence: factory disassembly (`0x19A820`/`0x19A82C`), corroborated by the
/// independent route through the buffer pool's page frame number.
/// `research/eink/wave3/EBC-IMAGE-BUFFER.md` §0,
/// `research/eink/wave3/EBC-REGISTER-VALUES.md` §3.
pub const VA_TO_PHYSICAL_OFFSET: u32 = 0xA000_0000;

/// Whether an address can be handed to the EBC as a frame's image address.
///
/// The factory's word in `REG 0x24` is the **physical** address of a
/// kernel-heap buffer in System RAM — the EBC reads the frame from there by
/// DMA (`research/eink/wave3/EBC-IMAGE-BUFFER.md` §0). So the constraint is
/// the plain one: the address must lie in the board's System RAM,
/// `0x6000_0000..0x6BDFFFFF` (190 MiB, `E-181`/`E-182`).
///
/// **The earlier rule — "bits 29 and 31 must be clear" — was wrong.** It was
/// read off the `add #0xA0000000` as if it were a flag; it is the address
/// translation above. The rule rejected the factory's own values too (a
/// physical address around `0x60xx_xxxx` has bit 29 set), which is how the
/// board came to print `img=BAD` for a buffer that was perfectly usable.
pub const fn image_address_is_usable(address: u32) -> bool {
    let ram = crate::handover::SYSTEM_RAM;
    image_address_is_in_ram(address, ram.start as u32, ram.size as u32)
}

/// Whether an address lies inside a RAM window of `ram_size` bytes at
/// `ram_base`.
///
/// The board's window is its System RAM (`0x6000_0000` + 190 MiB, `E-182`);
/// a model of the board has its own window, and the caller knows which one it
/// is running in.
pub const fn image_address_is_in_ram(address: u32, ram_base: u32, ram_size: u32) -> bool {
    address >= ram_base && address < ram_base.wrapping_add(ram_size)
}

/// The **scan parameters** the factory writes to `REG 0x0C`…`0x1C` before
/// the window block.
///
/// `ebc_panel_scan_set` (file `0x199C70`…`0x199D04`) computes five values
/// from the board's own `ebc_info` block and writes them in that order.
/// This board's `ebc_info` carries:
///
/// | field | value | meaning |
/// |---|---|---|
/// | `0x94` | `0x320` (800) | panel height, in lines |
/// | `0x98` | `0x258` (600) | panel width, in pixels |
/// | `0x9C` | `0x14` (20) | timing B |
/// | `0xA0` | `0x0F` (15) | timing C |
/// | `0xA4` | `0x04` | timing D |
/// | `0xA8` | `0x14` (20) | timing E |
///
/// and the *scan period* the driver derives from the height — `0x12C`
/// (300) for a height of 800, `0x190` (400) above `0x4B0` and `0x1F4`
/// (500) above `0x640` (file `0x19C1C30`–`0x19C1C44`).
///
/// The previous revision of this model wrote **none** of these five
/// registers: the map named the range and the driver never programmed it.
/// The encodings below are `VERIFIED` (factory disassembly); the *meanings*
/// of the fields stay `INFERRED`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PanelScan {
    /// The panel height in scan lines (`ebc_info[0x94]`).
    pub height: u32,
    /// The panel width in pixels (`ebc_info[0x98]`).
    pub width: u32,
    /// Timing field B (`ebc_info[0x9C]`).
    pub timing_b: u32,
    /// Timing field C (`ebc_info[0xA0]`).
    pub timing_c: u32,
    /// Timing field D (`ebc_info[0xA4]`).
    pub timing_d: u32,
    /// Timing field E (`ebc_info[0xA8]`).
    pub timing_e: u32,
}

impl PanelScan {
    /// The factory's scan period for a panel of this height.
    ///
    /// The dispatcher compares the height against `0x640` and `0x4B0` and
    /// picks one of three constants.
    pub const fn scan_period(height: u32) -> u32 {
        if height > 0x640 {
            0x1F4
        } else if height > 0x4B0 {
            0x190
        } else {
            0x12C
        }
    }

    /// Encodes the five scan parameters, in the factory's order.
    pub const fn registers(&self) -> [(u16, u32); 5] {
        let period = Self::scan_period(self.height);
        let p1 = self.timing_b | ((self.timing_b + self.timing_c + 2 + period) << 16);
        let p2 = (self.timing_c + self.timing_b) | ((period + self.timing_c + self.timing_b) << 16);
        let p3 = self.timing_d | ((self.timing_d + self.width + 5 + self.timing_e) << 16);
        let p4 = (self.timing_d + 4) | ((self.width + 1 + self.timing_d + 4) << 16);
        let p5 = self.height | (self.width << 16);
        [
            (regs::SCAN_PARAM_1, p1),
            (regs::SCAN_PARAM_2, p2),
            (regs::SCAN_PARAM_3, p3),
            (regs::SCAN_PARAM_4, p4),
            (regs::SCAN_PARAM_5, p5),
        ]
    }

    /// The scan parameters of this board.
    pub const fn tb176fl() -> Self {
        PanelScan {
            height: 800,
            width: 600,
            timing_b: 0x14,
            timing_c: 0x0F,
            timing_d: 0x04,
            timing_e: 0x14,
        }
    }
}

/// The window/DSP geometry the factory driver programs into the EBC.
///
/// `ebc_win_dsp_set` (@`0xC05A1D20`) writes five registers from the driver's
/// `ebc_info` block and one control word:
///
/// | register | value | source |
/// |---|---|---|
/// | `0x20` | `control \| 0x10400 \| 0x3C0` | the call's argument |
/// | `0x2C` | `f_b0 \| (f_b4 << 16)` | `ebc_info[0xB0]`, `[0xB4]` |
/// | `0x30` | `f_94 \| (f_98 << 16)` | `ebc_info[0x94]`, `[0x98]` |
/// | `0x34` | `f_94 \| (f_98 << 16)` | the same pair again |
/// | `0x38` | `(f_9C + f_A0 + 1) \| ((f_A4 + 4) << 16)` | `ebc_info[0x9C]`, `[0xA0]`, `[0xA4]` |
///
/// The *meanings* of the fields are `INFERRED` (the driver treats
/// `ebc_info[0x94]` as the panel width — it compares it against `0x640`
/// and `0x4B0` to pick a timing set — and `ebc_info[0x9C]` as a small
/// timing constant, `0x14` on this board). The encodings are `VERIFIED`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WinDsp {
    /// The control word the driver ORs the fixed flags into (`REG 0x20`).
    pub control: u32,
    /// The low half of the `0x2C` pair (`ebc_info[0xB0]`).
    pub win2_low: u32,
    /// The high half of the `0x2C` pair (`ebc_info[0xB4]`).
    pub win2_high: u32,
    /// The low half of the `0x30`/`0x34` pair (`ebc_info[0x94]`) — the
    /// panel's **height**, the number of scan lines.
    pub win3_height: u32,
    /// The high half of the `0x30`/`0x34` pair (`ebc_info[0x98]`) — the
    /// panel's **width**, the pixels per line.
    pub win3_width: u32,
    /// `ebc_info[0x9C]` — the timing constant (`0x14` on this board).
    pub win5_a: u32,
    /// `ebc_info[0xA0]`.
    pub win5_b: u32,
    /// `ebc_info[0xA4]`.
    pub win5_c: u32,
}

impl WinDsp {
    /// The window/DSP geometry of the **TB-176FL's** panel.
    ///
    /// These are the values the factory's own `ebc_info` carries on this
    /// board — the window register's low half is the number of scan lines
    /// (the height) and its high half the pixels per line (the width), the
    /// order the factory writes them in — and the timing constants `0x14`,
    /// `0x0F` and `0x04`.
    ///
    /// `win2_low`/`win2_high` are `ebc_info[0xB0]`/`ebc_info[0xB4]`
    /// (`0x380`/`0x258`), and `win5_a`/`win5_b`/`win5_c` are
    /// `ebc_info[0x9C]`/`[0xA0]`/`[0xA4]` — the three fields the factory
    /// adds together for the last window register. The previous revision of
    /// this model carried `0` for the last two, which made `REG 0x38`
    /// `0x00040015` instead of the factory's `0x00080024`.
    ///
    /// They live here rather than in the kernel because the *product* has to
    /// agree on them: the kernel programs the EBC with them, and the host
    /// benchmark measures the driver's work with them.
    pub const fn tb176fl() -> Self {
        WinDsp {
            control: 0,
            win2_low: 0x380,
            win2_high: 0x258,
            win3_height: PanelGeometry::TB176FL.height as u32,
            win3_width: PanelGeometry::TB176FL.width as u32,
            win5_a: 0x14,
            win5_b: 0x0F,
            win5_c: 0x04,
        }
    }

    /// The five register values, in the order the driver writes them.
    pub const fn registers(&self) -> [(u16, u32); 5] {
        [
            (regs::WIN_DSP, self.control | regs::WIN_DSP_FLAGS),
            (
                regs::WIN_DSP_2,
                (self.win2_low & 0xFFFF) | (self.win2_high << 16),
            ),
            (
                regs::WIN_DSP_3,
                (self.win3_height & 0xFFFF) | (self.win3_width << 16),
            ),
            (
                regs::WIN_DSP_4,
                (self.win3_height & 0xFFFF) | (self.win3_width << 16),
            ),
            (
                regs::WIN_DSP_5,
                (self.win5_a.wrapping_add(self.win5_b).wrapping_add(1))
                    | ((self.win5_c.wrapping_add(4)) << 16),
            ),
        ]
    }
}

/// The update window, in panel coordinates.
///
/// The submit ioctl carries x/y/w/h plus a **third-scale flag**: when set,
/// y and height arrive in thirds (the fast modes run on a third-height
/// buffer) and the driver multiplies them back by 3. Evidence: `VERIFIED`
/// code path; the x/y assignment is `INFERRED` from the register plumbing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Window {
    pub x: u16,
    pub y: u16,
    pub width: u16,
    pub height: u16,
    pub third_scale: bool,
}

impl Window {
    /// Expands third-scale coordinates back to panel coordinates, as the
    /// submit path does (multiply y and height by 3).
    pub const fn to_panel(self) -> Self {
        if self.third_scale {
            Window {
                x: self.x,
                y: self.y * 3,
                width: self.width,
                height: self.height * 3,
                third_scale: false,
            }
        } else {
            self
        }
    }
}

/// The dispatch plan the factory kernel's `ebc_register_update` produces for
/// a mode: which op paths run and with which argument words. Pure evidence
/// — see [`crate::mode`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DispatchPlan {
    /// The first `op[0x10]` call runs (modes 1, 5, 8, 10).
    pub op10_a: bool,
    /// The alternative `op[0x14]` call runs (modes 0, 9, 11, 12). The two
    /// op masks are disjoint: no mode runs both.
    pub op14: bool,
    /// The second `op[0x10]` flag word applies (modes 2, 3, 6, 7).
    pub op10_b: bool,
    /// The jump-table argument tuple for the final op call
    /// (`(r1, r2, r3)` with r3 = the mode id).
    pub args: (u32, u32, u32),
}

impl DispatchPlan {
    /// Derives the plan for a mode id, verbatim from the dispatcher.
    pub const fn for_mode(mode: ModeId) -> Self {
        DispatchPlan {
            op10_a: mode.in_mask_op10_a(),
            op14: mode.in_mask_op14(),
            op10_b: mode.in_mask_op10_b(),
            args: mode.jump_table_args(),
        }
    }
}

/// How the frame path ends: the two control words the factory writes after
/// it has started the address.
///
/// The factory has **two** endings, and which one it takes depends on the
/// **runtime count** — the number of 64-byte chunks it put into the EBC's
/// own memory (file `0x19AAF4`…`0x19AC60`,
/// `research/unknown-aspects-wave2/EBC-DSP-0x1000.md` §4–§5):
///
/// * the **whole-page** path (`count > 64`) — `REG 0x3C` gets `0x8028` and the
///   top control register `REG 0x00` gets `0xFD`;
/// * the **count** path (`count <= 64`) — `REG 0x3C` gets `(count << 9) |
///   0x28` and `REG 0x00` gets `((count - 1) << 2) & 0xFF | 1`, where the
///   count is a **runtime** value the factory reads from its own structure
///   (`ebc_info[4]`) — its meaning is not settled statically, so the caller
///   supplies it.
///
/// ⚠ The two are **not** interchangeable, and the split is **not** by mode id:
/// an earlier revision of this doc said the mode-group path belonged to
/// "modes 0, 9, 11, 12", which the disassembly does not support. The count
/// is what decides. Note that `count = 64` gives `(64 << 9) | 0x28 ==
/// 0x8028` and `((64 - 1) << 2) | 1 == 0xFD` — the whole-page words — so
/// **one** expression covers both endings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameTail {
    /// The whole-page ending: a full 4 KiB page of phase blocks was staged.
    ModeGroup,
    /// The count ending, with the count the caller knows.
    Count(u32),
}

impl FrameTail {
    /// The value the factory writes to `REG 0x3C`.
    pub const fn irq_control(self) -> u32 {
        match self {
            FrameTail::ModeGroup => regs::IRQ_CTRL_GROUP,
            FrameTail::Count(count) => (count << 9) | regs::IRQ_CTRL_BASE,
        }
    }

    /// The value the factory writes to the top control register `REG 0x00`.
    pub const fn top_control(self) -> u32 {
        match self {
            FrameTail::ModeGroup => regs::TOP_CTRL_GO_ALT,
            FrameTail::Count(count) => (((count.wrapping_sub(1)) << 2) & 0xFF) | 1,
        }
    }

    /// The DSP control word (`REG 0x08`) as this branch leaves it.
    ///
    /// The factory's **whole-page** path clears the shadow's bit 27 and sets
    /// it again, so the register carries it **set**; the **tail** path only
    /// clears it, so the register carries it **clear**
    /// (`research/unknown-aspects-wave2/EBC-DSP-0x1000.md` §4–§5). What the
    /// bit *means* is still `UNKNOWN` (§7), but the factory's bytes are
    /// known — and the two branches differ.
    pub const fn dsp_ctrl_word(self, word: u32) -> u32 {
        let word = word | ModeId::OP10_ARG3;
        match self {
            FrameTail::ModeGroup => word | regs::DSP_CTRL_PAGE_BIT,
            FrameTail::Count(_) => word & !regs::DSP_CTRL_PAGE_BIT,
        }
    }
}

/// The hardware seam. Implementations are [`crate::backend::SimulatorBackend`]
/// (host) and [`crate::backend::MmioBackend`] (device).
pub trait EbcHal {
    type Error;

    /// Writes the 32-bit register at `offset` (from [`crate::regs`]).
    fn write_reg(&mut self, offset: u16, value: u32) -> Result<(), Self::Error>;

    /// Reads the 32-bit register at `offset`.
    fn read_reg(&mut self, offset: u16) -> Result<u32, Self::Error>;

    /// Blocks until the EBC raises its interrupt ([`regs::EBC_IRQ`]) and
    /// returns the raw status the IRQ handler would observe in
    /// [`regs::IRQ_STATUS`]. The driver acks through [`Self::write_reg`].
    ///
    /// **The real backend does not wait forever.** [`crate::backend::
    /// MmioBackend`] polls the status register at most
    /// [`crate::backend::FRAME_DONE_POLL_LIMIT`] times and then reports a
    /// **timeout** ([`crate::backend::MmioError::FrameTimeout`]) instead of
    /// hanging the kernel on a frame that never completes. The host
    /// simulator never waits at all: it reports
    /// [`crate::backend::SimError::NoInterrupt`] when nothing is pending.
    fn wait_irq(&mut self) -> Result<u32, Self::Error>;
}

/// The driver core: programs the EBC exactly as the recovered factory
/// sequence does, through [`EbcHal`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EbcDriver {
    panel: PanelGeometry,
}

impl EbcDriver {
    /// Creates a driver for the given panel geometry.
    pub const fn new(panel: PanelGeometry) -> Self {
        EbcDriver { panel }
    }

    /// The factory panel geometry driver.
    pub const fn tb176fl() -> Self {
        EbcDriver::new(PanelGeometry::TB176FL)
    }

    /// The panel geometry in use.
    pub const fn panel(&self) -> PanelGeometry {
        self.panel
    }

    /// The scan/timing control word for the panel (`REG 0x04`).
    pub fn scan_ctrl(&self) -> ScanCtrl {
        ScanCtrl::tb176fl()
    }

    /// Programs `REG 0x04` (scan control).
    pub fn program_scan_ctrl<H: EbcHal>(&self, hal: &mut H) -> Result<(), H::Error> {
        let value = self.scan_ctrl().bits();
        hal.write_reg(regs::SCAN_CTRL, value)
    }

    /// Programs `REG 0x08` (DSP control) with the two runtime fields, as
    /// `ebc_dsp_ctl_set` does.
    pub fn program_dsp_ctrl<H: EbcHal>(
        &self,
        hal: &mut H,
        field_a: u32,
        field_b: u32,
    ) -> Result<(), H::Error> {
        hal.write_reg(regs::DSP_CTRL, DspCtrl::new(field_a, field_b).bits())
    }

    /// **Starts a frame**: points the EBC at the frame's physical address and
    /// zeroes the second address word.
    ///
    /// `ebc_frame_start` (`0xC05A2820`) loads the image buffer's **kernel
    /// virtual** address, adds `0xA000_0000` — this kernel's virtual→physical
    /// conversion, see [`VA_TO_PHYSICAL_OFFSET`] — and writes the result to
    /// `REG 0x24`, then writes `0` to `REG 0x28`.
    ///
    /// This kernel is linked at a **physical** address, so the address it
    /// holds is already physical: the conversion must not be applied again.
    /// The word written here is the address the EBC's DSP reads the drive
    /// codes from.
    pub fn program_frame_start<H: EbcHal>(
        &self,
        hal: &mut H,
        address: u32,
    ) -> Result<(), H::Error> {
        hal.write_reg(regs::IMAGE_ADDR, address)?;
        hal.write_reg(regs::IMAGE_ADDR_2, 0)
    }

    /// Programs the image source address pair (`REG 0x24`/`0x28`), as
    /// `ebc_image_addr_set` does.
    pub fn program_image_addr<H: EbcHal>(
        &self,
        hal: &mut H,
        addr_a: u32,
        addr_b: u32,
    ) -> Result<(), H::Error> {
        hal.write_reg(regs::IMAGE_ADDR, addr_a)?;
        hal.write_reg(regs::IMAGE_ADDR_2, addr_b)
    }

    /// Programs the window/DSP geometry (`REG 0x20`, `0x2C`, `0x30`, `0x34`,
    /// `0x38`), in the order `ebc_win_dsp_set` writes them.
    pub fn program_win_dsp<H: EbcHal>(&self, hal: &mut H, win: WinDsp) -> Result<(), H::Error> {
        for (offset, value) in win.registers() {
            hal.write_reg(offset, value)?;
        }
        Ok(())
    }

    /// Programs the five scan parameters (`REG 0x0C`…`0x1C`), in the
    /// order `ebc_panel_scan_set` writes them.
    ///
    /// The previous revision of this driver never wrote these registers at
    /// all — the map named the range and nothing programmed it.
    pub fn program_panel_scan<H: EbcHal>(
        &self,
        hal: &mut H,
        scan: PanelScan,
    ) -> Result<(), H::Error> {
        for (offset, value) in scan.registers() {
            hal.write_reg(offset, value)?;
        }
        Ok(())
    }

    /// Writes the line-count register (`REG 0x50`).
    ///
    /// The factory writes it between the scan block and the window block,
    /// after the window block, and three more times on the frame path — it
    /// is the "all lines" value `0xFFFF`.
    pub fn program_line_count<H: EbcHal>(&self, hal: &mut H) -> Result<(), H::Error> {
        hal.write_reg(regs::LINE_COUNT, regs::LINE_COUNT_ALL)
    }

    /// Writes the DSP control word (`REG 0x08`) as the factory computes it.
    ///
    /// The factory's `ebc_dsp_ctl_set` builds the word from three runtime
    /// fields; the mode model now produces the whole word directly (see
    /// [`crate::mode::ModeId::dsp_ctrl_word`]), which is what the factory
    /// writes on this board.
    pub fn program_dsp_word<H: EbcHal>(&self, hal: &mut H, word: u32) -> Result<(), H::Error> {
        hal.write_reg(regs::DSP_CTRL, word)
    }

    /// Runs the frame path's closing control writes.
    ///
    /// In the factory's order: `REG 0x3C` gets the control word, `REG 0x08`
    /// is rewritten with the shadow value, the top control register `REG
    /// 0x00` gets the "go" word, the line count is written, and the tail
    /// (`REG 0x3C` and `REG 0x00` again) closes it.
    ///
    /// **The values are the factory's, on this board** (`E-239`):
    ///
    /// * `REG 0x3C` — the factory writes `0x8028` on the full-page branch
    ///   (`0x19AAF4`), which is the branch a full-frame refresh takes; the
    ///   `0x28` form is the *tail* branch's `(count << 9) | 0x28`.
    /// * `REG 0x00` — the factory's "go" word is its shadow `| 0xFC | 1`
    ///   (`0x19AB3C`/`0x19AB74`), i.e. `0xFD` when the shadow's other bits
    ///   are zero. The `0x01` this driver used is the *convergence* path's
    ///   word, the form of the modes 0/9/11/12 — not this mode's.
    /// * `REG 0x08` — the DSP control word's **bit 27** follows the same
    ///   branch: the whole-page path clears it and sets it again, so the
    ///   register carries it **set** (`0x19AAE4`…`0x19AB18`); the tail path
    ///   only clears it, so the register carries it **clear**
    ///   (`0x19ABD8`…`0x19ABF4`). What the bit *means* is still `UNKNOWN`
    ///   (`research/unknown-aspects-wave2/EBC-DSP-0x1000.md` §7), but the
    ///   factory's bytes are known — and they differ.
    pub fn program_frame_go<H: EbcHal>(
        &self,
        hal: &mut H,
        dsp_shadow: u32,
        tail: FrameTail,
    ) -> Result<(), H::Error> {
        hal.write_reg(regs::IRQ_STATUS, regs::IRQ_CTRL_GROUP)?;
        hal.write_reg(regs::DSP_CTRL, tail.dsp_ctrl_word(dsp_shadow))?;
        hal.write_reg(regs::TOP_CTRL, regs::TOP_CTRL_GO_ALT)?;
        self.program_line_count(hal)?;
        hal.write_reg(regs::TOP_CTRL, regs::TOP_CTRL_GO_ALT)?;
        hal.write_reg(regs::IRQ_STATUS, tail.irq_control())?;
        hal.write_reg(regs::TOP_CTRL, tail.top_control())
    }

    /// Clears the border registers (`REG 0x40..0x4C`), as
    /// `ebc_border_set` does.
    ///
    /// **The factory does not do this.** Its `ebc_border_set` exists but its
    /// operation-table slot is never called, so the real driver leaves these
    /// four registers at their power-on value. The method stays here as the
    /// record of what the function *would* write; the refresh sequence does
    /// not call it.
    pub fn clear_border<H: EbcHal>(&self, hal: &mut H) -> Result<(), H::Error> {
        for off in [0x40u16, 0x44, 0x48, 0x4C] {
            hal.write_reg(off, 0)?;
        }
        Ok(())
    }

    /// The IRQ acknowledge for one status bit, matching the factory
    /// handler's single-register-write pattern: the kernel keeps the
    /// IRQ-enable shadow in `ebc_info` and issues **one** write of the
    /// updated shadow to `REG 0x3C` per acked bit. This models the shadow
    /// locally (read the register as the shadow source, toggle the bit,
    /// single write).
    pub fn ack_bit<H: EbcHal>(&self, hal: &mut H, bit: u32) -> Result<(), H::Error> {
        let shadow = hal.read_reg(regs::IRQ_STATUS)?;
        hal.write_reg(regs::IRQ_STATUS, (shadow & !bit) | bit)
    }

    /// The completion write the driver issues after an update finishes:
    /// `REG 0x50 = 0xFFFF` ("all lines").
    pub fn write_completion<H: EbcHal>(&self, hal: &mut H) -> Result<(), H::Error> {
        hal.write_reg(regs::LINE_COUNT, regs::LINE_COUNT_ALL)
    }

    /// The full dispatch plan for a refresh mode.
    pub fn dispatch(&self, mode: ModeId) -> DispatchPlan {
        DispatchPlan::for_mode(mode)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_scan_parameters_are_the_factory_values() {
        // The five registers `ebc_panel_scan_set` writes on this board,
        // as the factory's own disassembly computes them (file
        // 0x199C70..0x199D04).
        assert_eq!(
            PanelScan::tb176fl().registers(),
            [
                (regs::SCAN_PARAM_1, 0x0151_0014),
                (regs::SCAN_PARAM_2, 0x014F_0023),
                (regs::SCAN_PARAM_3, 0x0275_0004),
                (regs::SCAN_PARAM_4, 0x0261_0008),
                (regs::SCAN_PARAM_5, 0x0258_0320),
            ]
        );
    }

    #[test]
    fn the_window_block_is_the_factory_values() {
        // ebc_win_dsp_set on this board (file 0x199D3C..0x199DB8).
        let regs_out = WinDsp::tb176fl().registers();
        assert!(regs_out.contains(&(regs::WIN_DSP, 0x0001_07C0)));
        assert!(regs_out.contains(&(regs::WIN_DSP_2, 0x0258_0380)));
        assert!(regs_out.contains(&(regs::WIN_DSP_3, 0x0258_0320)));
        assert!(regs_out.contains(&(regs::WIN_DSP_4, 0x0258_0320)));
        assert!(regs_out.contains(&(regs::WIN_DSP_5, 0x0008_0024)));
    }

    #[test]
    fn the_frame_tail_carries_the_factory_control_words() {
        assert_eq!(FrameTail::ModeGroup.irq_control(), 0x0000_8028);
        assert_eq!(FrameTail::ModeGroup.top_control(), 0x0000_00FD);
        assert_eq!(FrameTail::Count(1).irq_control(), 0x0000_0228);
        assert_eq!(FrameTail::Count(1).top_control(), 0x0000_0001);
        assert_eq!(FrameTail::Count(64).irq_control(), 0x0000_8028);
        assert_eq!(FrameTail::Count(64).top_control(), 0x0000_00FD);
    }

    #[test]
    fn the_dsp_words_bit_27_follows_the_branch() {
        // The whole-page path clears the shadow's bit 27 and sets it again,
        // so the register carries it **set**; the tail path only clears it.
        let word = 0xC003_0000;
        assert_eq!(
            FrameTail::ModeGroup.dsp_ctrl_word(word) & regs::DSP_CTRL_PAGE_BIT,
            regs::DSP_CTRL_PAGE_BIT
        );
        assert_eq!(
            FrameTail::Count(10).dsp_ctrl_word(word) & regs::DSP_CTRL_PAGE_BIT,
            0
        );
        // Everything else in the word is the factory's: the tail path only
        // clears bit 27, so the rest — the `OP10_ARG3` flag included — is the
        // shadow unchanged. The expected side is masked too, or it would
        // still carry bit 27 the tail branch just dropped.
        assert_eq!(
            FrameTail::Count(10).dsp_ctrl_word(word) & !regs::DSP_CTRL_PAGE_BIT,
            (word | ModeId::OP10_ARG3) & !regs::DSP_CTRL_PAGE_BIT
        );
    }

    #[test]
    fn scan_ctrl_matches_the_factory_formula() {
        // ((800 + 3) >> 2 + 0x14 + 5) << 16 | 0x6403 — the ebc_power_set
        // encoding with the set_epd_info constants.
        let ctrl = ScanCtrl::tb176fl();
        assert_eq!(ctrl.bits(), (225u32 << 16) | 0x6403);
        assert_eq!(ctrl.bits(), 14_771_203);
    }

    #[test]
    fn dsp_ctrl_carries_the_fixed_flags() {
        let ctrl = DspCtrl::new(0x1234, 0x5678);
        assert_eq!(ctrl.bits(), 0xC000_0000 | 0x3_0000 | 0x1234 | 0x5678);
    }

    #[test]
    fn third_scale_multiplies_y_and_height_by_three() {
        let win = Window {
            x: 10,
            y: 5,
            width: 40,
            height: 60,
            third_scale: true,
        };
        let panel = win.to_panel();
        assert_eq!(
            (panel.x, panel.y, panel.width, panel.height),
            (10, 15, 40, 180)
        );
        let plain = Window {
            x: 10,
            y: 5,
            width: 40,
            height: 60,
            third_scale: false,
        };
        assert_eq!(plain.to_panel(), plain);
    }

    #[test]
    fn a_gray4_frame_packs_into_ebc_words() {
        // 4 pixels wide, 2 rows; the compositor packs two pixels per byte,
        // even x in the low nibble
        let src = [0x10u8, 0x32, 0x54, 0x76];
        let mut dst = [0u16; 2];
        assert!(pack_gray4_frame(&src, 4, 2, &mut dst));
        // row 0: pixels 0,1 from byte 0 (0x10 → 0, 1), pixels 2,3 from
        // byte 1 (0x32 → 2, 3)
        assert_eq!(dst[0], 0x3210);
        // row 1: bytes 2 and 3 (0x54 → 4, 5; 0x76 → 6, 7)
        assert_eq!(dst[1], 0x7654);
        for word in dst {
            let grey = PixelWord::pack([
                word as u8 & 0xF,
                (word >> 4) as u8 & 0xF,
                (word >> 8) as u8 & 0xF,
                (word >> 12) as u8 & 0xF,
            ]);
            assert_eq!(grey.bits(), word);
        }
    }

    #[test]
    fn the_pixel_word_packs_four_greys() {
        let word = PixelWord::pack([0, 1, 2, 15]);
        assert_eq!(word.bits(), 0xF210);
        assert_eq!(word.unpack(), [0, 1, 2, 15]);
        // the driver's extraction order: bits 0..3, 4..7, 8..11, 12..15
        assert_eq!(word.bits() & 0xF, 0);
        assert_eq!((word.bits() >> 4) & 0xF, 1);
        assert_eq!((word.bits() >> 8) & 0xF, 2);
        assert_eq!((word.bits() >> 12) & 0xF, 15);
    }

    #[test]
    fn win_dsp_registers_match_the_factory_encoding() {
        let win = WinDsp {
            control: 0x0000_1234,
            win2_low: 0xBEEF,
            win2_high: 0x1234,
            win3_height: 0x0320, // ebc_info[0x94] — 800 scan lines
            win3_width: 0x0258,  // ebc_info[0x98] — 600 pixels per line
            win5_a: 0x0014,      // ebc_info[0x9C] — the timing constant
            win5_b: 0x0100,
            win5_c: 0x0020,
        };
        let r = win.registers();
        assert_eq!(r[0], (regs::WIN_DSP, 0x0000_1234 | regs::WIN_DSP_FLAGS));
        assert_eq!(r[1], (regs::WIN_DSP_2, 0x1234_BEEF));
        assert_eq!(r[2], (regs::WIN_DSP_3, 0x0258_0320));
        // 0x34 is filled from the same field pair as 0x30
        assert_eq!(r[3], (regs::WIN_DSP_4, 0x0258_0320));
        assert_eq!(
            r[4],
            (
                regs::WIN_DSP_5,
                (0x0014 + 0x0100 + 1) | ((0x0020 + 4) << 16)
            )
        );
    }

    #[test]
    fn dispatch_plans_follow_the_mode_masks() {
        let m1 = DispatchPlan::for_mode(ModeId::new(1).unwrap());
        assert!(m1.op10_a && !m1.op14 && !m1.op10_b);
        let m8 = DispatchPlan::for_mode(ModeId::new(8).unwrap());
        assert!(m8.op10_a && !m8.op14 && !m8.op10_b);
        let m0 = DispatchPlan::for_mode(ModeId::new(0).unwrap());
        assert!(!m0.op10_a && m0.op14 && !m0.op10_b);
        let m2 = DispatchPlan::for_mode(ModeId::new(2).unwrap());
        assert!(!m2.op10_a && !m2.op14 && m2.op10_b);
        let m11 = DispatchPlan::for_mode(ModeId::new(11).unwrap());
        assert!(!m11.op10_a && m11.op14 && !m11.op10_b);
        let m4 = DispatchPlan::for_mode(ModeId::new(4).unwrap());
        assert!(!m4.op10_a && !m4.op14 && !m4.op10_b);
        assert_eq!(m0.args, (5, 0, 0));
    }
}
