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

    /// A word from its raw form — the inverse of [`PixelWord::bits`].
    pub const fn from_bits(bits: u16) -> Self {
        PixelWord(bits)
    }
}

/// The number of **source words** a frame of this geometry occupies.
///
/// One word carries four pixels (`PixelWord::PIXELS`), so the EBC's source
/// window holds `width * height / 4` of them.
pub const fn source_words(width: u32, height: u32) -> u32 {
    width * height / PixelWord::PIXELS as u32
}

/// The size of the EBC's **drive-code buffer**: one byte of codes per source
/// word, **per phase**.
///
/// `VERIFIED` — this is the factory's own buffer shape (`E-142`). The
/// driver's own check refuses a buffer of any other length
/// (`firmware/drivers/src/lib.rs`, `transform`: `buffer.len() != words *
/// phases` → refuse), and the kernel allocates exactly `words * phases`
/// (`firmware/kernel/src/display.rs`).
pub const fn code_buffer_bytes(width: u32, height: u32, phases: u32) -> u32 {
    source_words(width, height) * phases
}

/// The size of the **source window**: one 16-bit word per source word.
pub const fn source_window_bytes(width: u32, height: u32) -> u32 {
    source_words(width, height) * 2
}

/// The size of the **lane array**: one 16-bit word per source word.
///
/// The lane array is the tone the driver carries for every pixel (`E-281`),
/// packed the same way as the frame itself.
pub const fn lane_array_bytes(width: u32, height: u32) -> u32 {
    source_words(width, height) * 2
}

/// The whole memory a refresh costs on the device.
///
/// These three buffers are what the kernel allocates **before** it drives
/// the panel, and it refuses the refresh when they do not fit: the
/// allocator is a bump allocator that never frees
/// (`firmware/kernel/src/heap.rs`), so a refresh that does not fit would
/// take the kernel down instead of the panel.
///
/// The size does **not** depend on the refreshed region: the driver always
/// stages the whole page and tells the controller which window to scan.
pub const fn refresh_footprint_bytes(width: u32, height: u32, phases: u32) -> u32 {
    code_buffer_bytes(width, height, phases)
        + source_window_bytes(width, height)
        + lane_array_bytes(width, height)
}

/// Packs a portrait page into the **mode-3 image payload**: one 4-bpp frame.
///
/// The geometry is the factory's, and the field order is the one its own
/// dispatcher uses: REG 0x30 is built as (ebc_info[0x94] & 0xFFFF) |
/// (ebc_info[0x98] << 16), where 0x94 is the panel's **800 scan lines** and
/// 0x98 its **600 pixels per line** (PanelScan; EBC-FACTORY-DRIVER.md A1-A11),
/// and PanelScan::scan_period reads that same 0x94 as a line count. So the
/// **low** half of a geometry word is lines and the high half is pixels.
///
/// REG 0x2C = 0x0258_0380 is therefore **896 lines of 600 pixels**, not 600
/// lines of 896: 896 x 300 B = 268 800 B, the pool slot exactly -- which is why
/// a transposed packing has the same size and no size check can catch it.
///
/// The payload is the page **straight**: payload row y holds page row y byte
/// for byte, and the 96 lines the window has beyond the 800-line page are the
/// tail, filled with pad (report section 16: pack the page into the first 800
/// rows and give the last 96 a defined value).
///
/// Returns false when the destination is not exactly scan_rows * width / 2.
pub fn pack_image_payload(
    src: &[u8],
    width: usize,
    height: usize,
    scan_rows: usize,
    pad: u8,
    dst: &mut [u8],
) -> bool {
    let row_bytes = width.div_ceil(2);
    if width == 0 || height == 0 || height > scan_rows {
        return false;
    }
    if dst.len() != scan_rows * row_bytes {
        return false;
    }
    if src.len() < row_bytes * height {
        return false;
    }
    dst.fill(pad);
    let used = row_bytes * height;
    dst[..used].copy_from_slice(&src[..used]);
    true
}

/// Packs a portrait page into the **factory's own mode-1 image payload**.
///
/// This is a different tiling from [`pack_image_payload`], and the difference
/// is not cosmetic: it is the layout the vendor's own producer writes.
///
/// **The vendor's producer.** `/lib/hw/gralloc.rk29board.so` copies the posted
/// surface through the NEON kernel at file `0x1D30` (reached from `0x4DD4`),
/// advancing the destination row by `[ebc_info+0x14] / 2` = **448 B** at
/// `0x1EDC`, with `[ebc_info+0x10]` = **600 rows** and
/// `[ebc_info+0x0C]` = **800 source pixels per row**. It never transposes and
/// never rotates: destination row `v` is source row `v`, destination pixel
/// `u` is source pixel `u`, and the 96 px the 896-pixel row has beyond the
/// 800 are **not written at all** (`0x4A50` mallocs 268 800 B with no
/// `memset`; `0xFF` is only the dirty-rect painter at `0x3568`).
///
/// **What the source raster is.** The surface is the board's own
/// `/dev/graphics/fb0`: 800x600 RGBA8888, pitch 3200 B, measured off the live
/// board (`E-353`) -- and it carries the 600x800 portrait page **turned a
/// quarter** (turning it clockwise gives the readable page). So portrait
/// pixel `(x, y)` sits at surface `(u, v) = (y, width - 1 - x)`, and the
/// payload byte is
///
/// ```text
/// row    = width - 1 - x      // one row per page column
/// byte   = row * 448 + y / 2  // 800 px of content, 48 B of pad behind it
/// nibble = low when y is even // the first pixel of a source word is the low one
/// ```
///
/// Board79 wrote `row = x` -- the same row set, in the opposite order, which
/// mirrors the page; Board80 wrote 896 rows of 300 B, which shears it. This
/// function is neither.
///
/// Returns false when the destination is not exactly `width * row_bytes`, or
/// when the page cannot fit one payload row.
pub fn pack_mode1_payload(
    src: &[u8],
    width: usize,
    height: usize,
    row_bytes: usize,
    pad: u8,
    dst: &mut [u8],
) -> bool {
    let content = height.div_ceil(2);
    if width == 0 || height == 0 || content > row_bytes || row_bytes == 0 {
        return false;
    }
    // One payload row per page **column**: the window is 600 lines of 896 px.
    if dst.len() != width * row_bytes {
        return false;
    }
    let src_row = width.div_ceil(2);
    if src.len() < src_row * height {
        return false;
    }
    dst.fill(pad);
    for row in 0..width {
        let column = width - 1 - row;
        let dst_row = &mut dst[row * row_bytes..(row + 1) * row_bytes];
        for y in 0..height {
            let byte = src[y * src_row + column / 2];
            let grey = if column & 1 == 0 {
                byte & 0x0F
            } else {
                byte >> 4
            };
            let slot = &mut dst_row[y / 2];
            if y & 1 == 0 {
                *slot = (*slot & 0xF0) | grey;
            } else {
                *slot = (*slot & 0x0F) | (grey << 4);
            }
        }
    }
    true
}

/// Fills the payload with the **diagnostic pattern** the channel is measured by.
///
/// This is the same tiling as [`pack_mode1_payload`] -- one row per page
/// column, page row `y` at pixel `y` of that row, low nibble for an even `y` --
/// so a photograph of the glass measures the *channel* and not a second
/// unknown layout. The page it draws (600 x 800, greys 0..=15) is:
///
/// * four quadrants, one tone each: top-left 0, top-right 8, bottom-left 15,
///   bottom-right 3 -- a quadrant that lands in the wrong corner names the
///   orientation, one that is missing names the line the channel drops;
/// * a 100 x 100 white square at (40, 40) *inside* the black quadrant and a
///   100 x 100 black square at (460, 660) *inside* the dark grey one -- two
///   markers that cannot be confused under a mirror;
/// * seven 2-pixel rules at `y = 450, 500, ... 750` in the white quadrant and
///   a 4-pixel frame of grey 9 around the page, so a one-pixel nibble shift
///   shows as a dotted rule rather than a solid one.
///
/// Nothing here is a picture of the product: it is a measuring stick, and it
/// is only drawn when the build is asked for it.
pub fn pack_mode1_pattern(
    width: usize,
    height: usize,
    row_bytes: usize,
    pad: u8,
    dst: &mut [u8],
) -> bool {
    let content = height.div_ceil(2);
    if width == 0 || height == 0 || content > row_bytes || row_bytes == 0 {
        return false;
    }
    if dst.len() != width * row_bytes {
        return false;
    }
    dst.fill(pad);
    for row in 0..width {
        let x = width - 1 - row;
        let dst_row = &mut dst[row * row_bytes..(row + 1) * row_bytes];
        for y in 0..height {
            let grey = diagnostic_grey(x, y, width, height);
            let slot = &mut dst_row[y / 2];
            if y & 1 == 0 {
                *slot = (*slot & 0xF0) | grey;
            } else {
                *slot = (*slot & 0x0F) | (grey << 4);
            }
        }
    }
    true
}

/// One pixel of the diagnostic page, in page coordinates (`x` across, `y` down).
///
/// Public because the row-by-row layout needs the same page drawn into a
/// frame before it is packed: one pattern, two layouts, so a photograph can
/// say which layout the glass is showing.
pub fn diagnostic_grey(x: usize, y: usize, width: usize, height: usize) -> u8 {
    let half_w = width / 2;
    let half_h = height / 2;
    // The frame, four pixels wide, grey 9 -- the page's own edge.
    if x < 4 || y < 4 || x + 4 >= width || y + 4 >= height {
        return 9;
    }
    // The two squares, each inside a different quadrant.
    if (40..140).contains(&x) && (40..140).contains(&y) {
        return 15;
    }
    if (460..560).contains(&x) && (660..760).contains(&y) {
        return 0;
    }
    // The rules: two pixels tall, every 50 rows in the white quadrant.
    if x < half_w && y >= half_h && (450..=750).contains(&y) && (y - 450) % 50 < 2 {
        return 6;
    }
    match (x < half_w, y < half_h) {
        (true, true) => 0,
        (false, true) => 8,
        (true, false) => 15,
        (false, false) => 3,
    }
}

/// One pixel of the column-gradient stick: the tone depends only on `x`, so a
/// column skip or a shift reads as a break in the gradient and its boundaries
/// are read straight off the photograph (no shape to interpret).
pub fn colgrad_grey(x: usize, _y: usize, _width: usize, _height: usize) -> u8 {
    ((x >> 2) & 0xF) as u8
}

/// Packs the column-gradient stick with the same column-major tiling as
/// [`pack_mode1_pattern`], so the stride is measured on the same layout the
/// product page uses.
pub fn pack_colgrad_pattern(
    width: usize,
    height: usize,
    row_bytes: usize,
    pad: u8,
    dst: &mut [u8],
) -> bool {
    let content = height.div_ceil(2);
    if width == 0 || height == 0 || content > row_bytes || row_bytes == 0 {
        return false;
    }
    if dst.len() != width * row_bytes {
        return false;
    }
    dst.fill(pad);
    for row in 0..width {
        let x = width - 1 - row;
        let dst_row = &mut dst[row * row_bytes..(row + 1) * row_bytes];
        for y in 0..height {
            let grey = colgrad_grey(x, y, width, height);
            let slot = &mut dst_row[y / 2];
            if y & 1 == 0 {
                *slot = (*slot & 0xF0) | grey;
            } else {
                *slot = (*slot & 0x0F) | (grey << 4);
            }
        }
    }
    true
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

/// Packs a frame's **lane** array — one 16-bit word per source word, one
/// nibble per pixel, in the same order the source window uses.
///
/// The lane is the tone the driver carries for a pixel, and the board's own
/// tables are indexed by (target grey, carried tone) — `E-281`. `lane_of`
/// maps a pixel's grey to the lane it is carried in.
///
/// The destination length must be `width * height / 4` words.
pub fn pack_gray4_lanes(
    src: &[u8],
    width: usize,
    height: usize,
    lane_of: impl Fn(u8) -> u8,
    dst: &mut [u16],
) -> bool {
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
                let grey = if px.is_multiple_of(2) {
                    byte & 0x0F
                } else {
                    byte >> 4
                };
                *pixel = lane_of(grey);
            }
            dst[y * words_per_row + w] = PixelWord::pack(quad).bits();
        }
    }
    true
}

/// The lane the driver carries for one pixel of a lane array.
///
/// The inverse of [`pack_gray4_lanes`]: pixel `index` lives in word
/// `index / 4`, nibble `index % 4` — the same place the source window keeps
/// that pixel's grey, which is what makes the two agree about which pixel is
/// which.
pub fn lane_for_pixel(lanes: &[u16], index: usize) -> Option<u8> {
    let word = lanes.get(index / PixelWord::PIXELS)?;
    let shift = 4 * (index % PixelWord::PIXELS);
    Some(((word >> shift) & 0xF) as u8)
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
            win2_low: 0x320,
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

/// How the frame path ends: the factory's **two** endings, and the words
/// each of them writes.
///
/// The factory ends a frame in one of two ways, and **each** of them is
/// **five** writes in the same order (`E-269`,
/// `research/eink/EBC-FRAME-ENDING.md` — the factory kernel's own bytes,
/// disassembled):
///
/// * the **whole-page** ending (factory file `0x19AAE4`…`0x19AB74`) —
///   `REG 0x3C = 0x8028`, `REG 0x08 = shadow | bit 27`,
///   `REG 0x00 = 0xFC`, `REG 0x50 = 0xFFFF`, `REG 0x00 = 0xFD`;
/// * the **count** ending (factory file `0x19ABB4`…`0x19AC64`) —
///   `REG 0x3C = (count << 9) | 0x28`, `REG 0x08 = shadow & !bit 27`,
///   `REG 0x00 = ((count - 1) << 2) & 0xFF`, `REG 0x50 = 0xFFFF`,
///   `REG 0x00 = ((count - 1) << 2) & 0xFF | 1`.
///
/// The factory writes the `REG 0x00` word **twice** — the first time with
/// bit 0 **clear**, the second with bit 0 **set** — and that is the only
/// difference between the two words of that register.
///
/// **The two endings are one formula.** `count = 64` gives
/// `(64 << 9) | 0x28 == 0x8028` and `((64 - 1) << 2) & 0xFF == 0xFC`, so
/// the whole-page words **are** the count words for a count of 64.
///
/// The factory's own branch (file `0x19AAB0`: `cmp r2, #0x40` / `bls`)
/// sends a **remaining** chunk count of 64 or less to the count ending and
/// a larger one to the whole-page ending — whose copy loop takes 64 chunks
/// at a time and then subtracts 64 from the count (file `0x19AB80`). The
/// count is a **runtime** value the factory reads from its own structure
/// (`ebc_info[4]`) — what it counts is not settled statically, so the caller
/// supplies it.
///
/// ⚠ The split is **not** by mode id: an earlier revision of this doc said
/// the mode-group path belonged to "modes 0, 9, 11, 12", which the
/// disassembly does not support. The count is what decides.
///
/// What bit 27 of `REG 0x08` and bit 0 of `REG 0x00` *mean* is still
/// `UNKNOWN`; only the bytes are known.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameTail {
    /// The whole-page ending: a full 4 KiB page of phase blocks was staged.
    ModeGroup,
    /// The count ending, with the count the caller knows.
    Count(u32),
}

impl FrameTail {
    /// The value the factory writes to `REG 0x3C`.
    ///
    /// `0x8028` on the whole-page ending (factory file `0x19AAF4`) and
    /// `(count << 9) | 0x28` on the count ending (file `0x19ABD4`).
    pub const fn irq_control(self) -> u32 {
        match self {
            FrameTail::ModeGroup => regs::IRQ_CTRL_GROUP,
            FrameTail::Count(count) => (count << 9) | regs::IRQ_CTRL_BASE,
        }
    }

    /// The value the factory writes to the top control register `REG 0x00`.
    ///
    /// The factory writes this word **twice**: once with bit 0 **clear**
    /// (file `0x19AB3C` / `0x19AC28`) and once with bit 0 **set** (file
    /// `0x19AB74` / `0x19AC60`). This method returns the **second** — the
    /// one with bit 0 set. The first is `self.top_control() & !1`.
    pub const fn top_control(self) -> u32 {
        match self {
            FrameTail::ModeGroup => regs::TOP_CTRL_GO_ALT,
            FrameTail::Count(count) => (((count.wrapping_sub(1)) << 2) & 0xFF) | 1,
        }
    }

    /// The DSP control word (`REG 0x08`) as this branch leaves it.
    ///
    /// The factory's **whole-page** path clears the shadow's bit 27 and sets
    /// it again, so the register carries it **set** (file `0x19AB00`…
    /// `0x19AB18`); the **count** path only clears it, so the register
    /// carries it **clear** (file `0x19ABE0`…`0x19ABF4`). What the bit
    /// *means* is still `UNKNOWN`, but the factory's bytes are known — and
    /// the two branches differ.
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

    /// Optional passive observer, before staging or after verified ACK.
    fn page_checkpoint(&mut self, _page: usize, _after: bool) {}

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

    /// Runs the frame path's closing control writes — **the factory's
    /// ending**, byte for byte.
    ///
    /// The factory ends a frame with **five** writes, and both of its
    /// endings use the **same five**, in this order (`E-269`,
    /// `research/eink/EBC-FRAME-ENDING.md`):
    ///
    /// 1. `REG 0x3C` — the control word: `0x8028` on the whole-page ending
    ///    (factory file `0x19AAF4`), `(count << 9) | 0x28` on the count
    ///    ending (file `0x19ABD4`);
    /// 2. `REG 0x08` — the DSP control word: the shadow with bit 27 **set**
    ///    on the whole-page ending (the factory clears it and sets it again,
    ///    file `0x19AB00`…`0x19AB18`) and **clear** on the count ending (it
    ///    only clears it, file `0x19ABE0`…`0x19ABF4`);
    /// 3. `REG 0x00` — the top control word, **bit 0 clear**
    ///    (`0xFC` / `0x24`);
    /// 4. `REG 0x50` — the line count, `0xFFFF` ("all lines");
    /// 5. `REG 0x00` — the top control word again, **bit 0 set**
    ///    (`0xFD` / `0x25`).
    ///
    /// The factory writes the `REG 0x00` word **twice** — the first time
    /// with bit 0 clear, the second with bit 0 set (files `0x19AB3C` /
    /// `0x19AB74` and `0x19AC28` / `0x19AC60`). The previous revision of
    /// this driver wrote the whole-page words **unconditionally**, and then
    /// the tail's words on top of them: the controller was armed with a
    /// chunk count of 63 and got **two** "go" pulses before the real
    /// ending arrived (`E-269`).
    ///
    /// What bit 27 of `REG 0x08` and bit 0 of `REG 0x00` *mean* is still
    /// `UNKNOWN`; only the bytes are known.
    pub fn program_frame_go<H: EbcHal>(
        &self,
        hal: &mut H,
        dsp_shadow: u32,
        tail: FrameTail,
    ) -> Result<(), H::Error> {
        hal.write_reg(regs::IRQ_STATUS, tail.irq_control())?;
        hal.write_reg(regs::DSP_CTRL, tail.dsp_ctrl_word(dsp_shadow))?;
        hal.write_reg(regs::TOP_CTRL, tail.top_control() & !1)?;
        self.program_line_count(hal)?;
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

    /// The IRQ acknowledge for **one** status bit, as the factory's handler
    /// makes it.
    ///
    /// The factory keeps the interrupt shadow in **its own** structure
    /// (`drvdata + 0x118`) and writes *that* — never the register's own
    /// value. The register is read only to test the frame-done bit
    /// (`ldr r1, [r3, #0x3c]` @ file `0x19B92C`, `tst r1, #2` @ `0x19B934`).
    /// The caller supplies that shadow: it is the word the frame's ending
    /// wrote to `REG 0x3C`.
    ///
    /// The factory's step for one bit is: clear the bit in the shadow, set
    /// it again, and write the accumulated shadow to `REG 0x3C` — so the
    /// bit ends up **set** in the word that reaches the register
    /// (`bic`/`orr`/`str` @ file `0x19B938`…`0x19B950` and its three
    /// siblings). `VERIFIED`; what the bit *means* is `UNKNOWN`.
    pub fn ack_bit<H: EbcHal>(&self, hal: &mut H, shadow: u32, bit: u32) -> Result<(), H::Error> {
        hal.write_reg(regs::IRQ_STATUS, shadow | bit)
    }

    /// The factory's **acknowledge**: the five writes its interrupt handler
    /// makes to `REG 0x3C`, in its order.
    ///
    /// `rk29_ebc_irq` (file `0x19B918`…`0x19B9FC`):
    ///
    /// 1. reads `REG 0x3C` and tests **bit 1** — the frame-done flag;
    /// 2. for each of the bits `0x40`, `0x80`, `0x100`, `0x10` **in that
    ///    order**: clears the bit in the shadow, sets it again, and writes
    ///    the accumulated shadow to `REG 0x3C` — **four** writes;
    /// 3. calls the completion routine (file `0x19B7EC`) when the
    ///    frame-done bit was set;
    /// 4. clears `0x10` in the shadow and writes it **once more** — the
    ///    **fifth** write;
    /// 5. writes `REG 0x50 = 0xFFFF`.
    ///
    /// The shadow is the word the frame's ending wrote to `REG 0x3C`, so
    /// the five words follow from it. For the count ending with a count of
    /// 10 (`0x1428`) they are `0x1468`, `0x14E8`, `0x15E8`, `0x15F8`,
    /// `0x15E8`; for the whole-page ending (`0x8028`) they are `0x8068`,
    /// `0x80E8`, `0x81E8`, `0x81F8`, `0x81E8` — the shadow carries **no
    /// bit 8**, so ORing `0x100` into it gives `0x81E8`. `VERIFIED`.
    pub fn acknowledge_frame<H: EbcHal>(&self, hal: &mut H, shadow: u32) -> Result<(), H::Error> {
        let mut shadow = shadow;
        for bit in [
            regs::IRQ_BIT_40,
            regs::IRQ_BIT_80,
            regs::IRQ_BIT_100,
            regs::IRQ_BIT_10,
        ] {
            self.ack_bit(hal, shadow, bit)?;
            shadow |= bit;
        }
        // the fifth write: bit 0x10 is cleared again
        hal.write_reg(regs::IRQ_STATUS, shadow & !regs::IRQ_BIT_10)
    }

    /// The completion write the driver issues after an update finishes:
    /// `REG 0x50 = 0xFFFF` ("all lines").
    ///
    /// The factory writes it as the **last** store of its interrupt handler
    /// (file `0x19B9FC`), after the five acknowledge writes.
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
    use std::vec;
    use std::vec::Vec;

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
        assert!(regs_out.contains(&(regs::WIN_DSP_2, 0x0258_0320)));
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

    /// The **ending** the driver writes is the factory's — write for write,
    /// for **both** of the factory's two endings.
    ///
    /// The factory's whole-page ending (file `0x19AAE4`…`0x19AB74`) and its
    /// count ending (file `0x19ABB4`…`0x19AC64`) are five writes each, in
    /// the same order; the `REG 0x00` word appears **twice** in both — the
    /// first with bit 0 clear, the second with bit 0 set. See
    /// `research/eink/EBC-FRAME-ENDING.md`.
    #[test]
    fn the_frame_ending_is_the_factorys_five_writes() {
        // The DSP word this board's mode produces; bit 27 is set in it, and
        // the count ending clears it while the whole-page ending keeps it.
        let shadow = 0xF803_0000u32;

        let mut hal = crate::backend::SimulatorBackend::new();
        EbcDriver::tb176fl()
            .program_frame_go(&mut hal, shadow, FrameTail::ModeGroup)
            .expect("the whole-page ending writes");
        let writes: Vec<(u16, u32)> = hal.writes().map(|w| (w.offset, w.value)).collect();
        assert_eq!(
            writes,
            vec![
                (regs::IRQ_STATUS, 0x0000_8028),
                (regs::DSP_CTRL, 0xF803_0000),
                (regs::TOP_CTRL, 0x0000_00FC),
                (regs::LINE_COUNT, 0x0000_FFFF),
                (regs::TOP_CTRL, 0x0000_00FD),
            ],
            "the whole-page ending is the factory's, write for write"
        );

        let mut hal = crate::backend::SimulatorBackend::new();
        EbcDriver::tb176fl()
            .program_frame_go(&mut hal, shadow, FrameTail::Count(10))
            .expect("the count ending writes");
        let writes: Vec<(u16, u32)> = hal.writes().map(|w| (w.offset, w.value)).collect();
        assert_eq!(
            writes,
            vec![
                (regs::IRQ_STATUS, 0x0000_1428),
                (regs::DSP_CTRL, 0xF003_0000),
                (regs::TOP_CTRL, 0x0000_0024),
                (regs::LINE_COUNT, 0x0000_FFFF),
                (regs::TOP_CTRL, 0x0000_0025),
            ],
            "the count ending is the factory's, write for write"
        );
    }

    /// The factory's **acknowledge** is five writes to `REG 0x3C`, and the
    /// shadow it writes is the word the frame's ending wrote there.
    ///
    /// `rk29_ebc_irq` (file `0x19B918`…`0x19B9FC`) ORs the bits `0x40`,
    /// `0x80`, `0x100` and `0x10` into the driver's own shadow in that
    /// order, writing the accumulated shadow each time, and then clears
    /// `0x10` and writes once more. See `research/eink/wave3/EBC-IRQ.md`
    /// and `E-270`.
    #[test]
    fn the_acknowledge_is_the_factorys_five_writes() {
        // The count ending's control word (count = 10) and the whole-page
        // ending's — the shadow the acknowledge writes.
        for (shadow, expected) in [
            (
                FrameTail::Count(10).irq_control(),
                vec![
                    0x0000_1468,
                    0x0000_14E8,
                    0x0000_15E8,
                    0x0000_15F8,
                    0x0000_15E8,
                ],
            ),
            (
                FrameTail::ModeGroup.irq_control(),
                vec![
                    0x0000_8068,
                    0x0000_80E8,
                    0x0000_81E8,
                    0x0000_81F8,
                    0x0000_81E8,
                ],
            ),
        ] {
            let mut hal = crate::backend::SimulatorBackend::new();
            EbcDriver::tb176fl()
                .acknowledge_frame(&mut hal, shadow)
                .expect("the acknowledge writes");
            let writes: Vec<(u16, u32)> = hal.writes().map(|w| (w.offset, w.value)).collect();
            let expected: Vec<(u16, u32)> = expected
                .into_iter()
                .map(|value| (regs::IRQ_STATUS, value))
                .collect();
            assert_eq!(
                writes, expected,
                "the acknowledge is the factory's five writes, for the shadow {shadow:#010x}"
            );
        }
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

    /// The measuring stick: same tiling, four known quadrants, two markers.
    #[test]
    fn the_diagnostic_pattern_keeps_the_tiling_and_the_known_corners() {
        const WIDTH: usize = 600;
        const HEIGHT: usize = 800;
        const ROW_BYTES: usize = 448;
        let mut payload = vec![0x00u8; WIDTH * ROW_BYTES];
        assert!(super::pack_mode1_pattern(
            WIDTH,
            HEIGHT,
            ROW_BYTES,
            0xFF,
            &mut payload
        ));
        // Row v is page column 599 - v, so row 0 is the page's right edge.
        // Its first four rows are the frame, grey 9, and page row 0 is the
        // low nibble -- so the frame is what a one-pixel nibble shift would
        // turn into a dotted line.
        assert_eq!(payload[0] & 0x0F, 9);
        // Row 99 is page column 500 -- clear of the frame: top-right is 8.
        assert_eq!(payload[99 * ROW_BYTES + 50] & 0x0F, 8);
        // Row 589 is page column 10: top-left is 0.
        assert_eq!(payload[589 * ROW_BYTES + 50] & 0x0F, 0);
        // The edge rows are the frame from end to end, grey 9.
        let last = (WIDTH - 1) * ROW_BYTES;
        assert_eq!(payload[last] & 0x0F, 9);
        assert_eq!(payload[last + 200] >> 4, 9);
        // The white marker sits at page (40, 40): column 40 -> row 559.
        let marker = (WIDTH - 1 - 40) * ROW_BYTES;
        assert_eq!(payload[marker + 20] & 0x0F, 15);
        // The black marker at page (460, 660): column 460 -> row 139, row 660.
        let black = (WIDTH - 1 - 460) * ROW_BYTES;
        assert_eq!(payload[black + 330] >> 4, 0);
        // The per-row pad stays the caller's.
        assert!(payload[400..ROW_BYTES].iter().all(|byte| *byte == 0xFF));
        // And the page is not uniform: every tone of the four is present.
        let mut seen = [false; 16];
        for byte in payload.iter() {
            seen[(byte & 0x0F) as usize] = true;
            seen[(byte >> 4) as usize] = true;
        }
        for tone in [0usize, 3, 6, 8, 9, 15] {
            assert!(seen[tone], "tone {tone} is missing from the pattern");
        }
    }

    /// The factory's own mode-1 tiling, byte for byte.
    ///
    /// The producer (`gralloc.rk29board.so`, `0x4DD4` -> `0x1D30`, stride at
    /// `0x1EDC`) writes the posted 800x600 surface straight in: 600 rows of
    /// 448 B, the page's column `x` at row `599 - x`, portrait row `y` at
    /// pixel `y` of that row, low nibble for an even `y`, and 48 B of pad the
    /// vendor never writes. Board79's map is the same rows in the other order.
    #[test]
    fn the_mode_one_payload_is_the_factories_own_tiling() {
        const WIDTH: usize = 600;
        const HEIGHT: usize = 800;
        const ROW_BYTES: usize = 448;
        const SRC_ROW: usize = WIDTH / 2;
        let grey = |x: usize, y: usize| ((x + 3 * y) & 0x0F) as u8;
        let mut page = vec![0u8; SRC_ROW * HEIGHT];
        for y in 0..HEIGHT {
            for x in 0..WIDTH {
                let byte = &mut page[y * SRC_ROW + x / 2];
                if x & 1 == 0 {
                    *byte = (*byte & 0xF0) | grey(x, y);
                } else {
                    *byte = (*byte & 0x0F) | (grey(x, y) << 4);
                }
            }
        }
        let mut payload = vec![0x00u8; WIDTH * ROW_BYTES];
        assert!(super::pack_mode1_payload(
            &page,
            WIDTH,
            HEIGHT,
            ROW_BYTES,
            0xFF,
            &mut payload
        ));
        assert_eq!(payload.len(), 268_800);

        // Row 0 is the page's **last** column, not its first.
        assert_eq!(payload[0] & 0x0F, grey(WIDTH - 1, 0));
        assert_eq!(payload[0] >> 4, grey(WIDTH - 1, 1));
        // The last content byte of that row carries page rows 798 and 799.
        assert_eq!(payload[399] & 0x0F, grey(WIDTH - 1, 798));
        assert_eq!(payload[399] >> 4, grey(WIDTH - 1, 799));
        // The 48 B behind it are the vendor's unwritten pad; ours is white.
        assert!(payload[400..ROW_BYTES].iter().all(|byte| *byte == 0xFF));
        // The last row is the page's first column.
        let last = (WIDTH - 1) * ROW_BYTES;
        assert_eq!(payload[last] & 0x0F, grey(0, 0));
        assert_eq!(payload[last] >> 4, grey(0, 1));

        // Board79's order would put the page's first column in row 0, which is
        // a different byte -- so flipping the order back fails here.
        assert_ne!(grey(0, 0), grey(WIDTH - 1, 0));
        assert_ne!(payload[0] & 0x0F, grey(0, 0));

        // A destination of the wrong size, and a page too tall for one row.
        assert!(!super::pack_mode1_payload(
            &page,
            WIDTH,
            HEIGHT,
            ROW_BYTES,
            0xFF,
            &mut payload[1..]
        ));
        let mut short = payload.clone();
        assert!(!super::pack_mode1_payload(
            &page, WIDTH, 900, ROW_BYTES, 0xFF, &mut short
        ));
    }

    /// The payload is the page **straight**, and the window's extra lines are the
    /// tail -- not a transpose and not a per-row pad.
    #[test]
    fn the_image_payload_is_the_page_straight_with_trailing_scan_lines() {
        const WIDTH: usize = 600;
        const HEIGHT: usize = 800;
        const SCAN_ROWS: usize = 896;
        const ROW_BYTES: usize = WIDTH / 2;
        let mut page = vec![0u8; ROW_BYTES * HEIGHT];
        for byte in page[42 * ROW_BYTES..43 * ROW_BYTES].iter_mut() {
            *byte = 0x99;
        }
        let mut payload = vec![0x00u8; ROW_BYTES * SCAN_ROWS];
        assert!(super::pack_image_payload(
            &page,
            WIDTH,
            HEIGHT,
            SCAN_ROWS,
            0xFF,
            &mut payload
        ));
        assert_eq!(payload.len(), 268_800);
        assert!(
            payload[42 * ROW_BYTES..43 * ROW_BYTES]
                .iter()
                .all(|byte| *byte == 0x99)
        );
        assert!(payload[0..ROW_BYTES].iter().all(|byte| *byte == 0x00));
        assert!(
            payload[ROW_BYTES * HEIGHT..]
                .iter()
                .all(|byte| *byte == 0xFF)
        );
        let mut short = vec![0u8; 10];
        assert!(!super::pack_image_payload(
            &page, WIDTH, HEIGHT, SCAN_ROWS, 0xFF, &mut short
        ));
        assert!(!super::pack_image_payload(
            &page,
            WIDTH,
            HEIGHT,
            HEIGHT - 1,
            0xFF,
            &mut payload
        ));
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

    /// **What a refresh costs in memory** — the numbers the kernel's refusal
    /// is built on, pinned here so the simulator, the CLI and the companion
    /// cannot quote a cost the device does not have.
    ///
    /// The formula is the factory's own buffer shape (`E-142`): one byte of
    /// drive codes per source word, per phase; plus the 16-bit source window
    /// and the 16-bit lane array, one word each per source word.
    #[test]
    fn a_refresh_costs_the_boards_own_buffers() {
        let (w, h) = (
            u32::from(PanelGeometry::TB176FL.width),
            u32::from(PanelGeometry::TB176FL.height),
        );
        assert_eq!((w, h), (600, 800));

        // One word carries four pixels.
        assert_eq!(source_words(w, h), 120_000);

        // The GC16 waveform's 54 phases at 22 °C (`E-280`).
        let codes = code_buffer_bytes(w, h, 54);
        assert_eq!(codes, 6_480_000);
        // One byte per source word, per phase — the shape the driver
        // refuses to work with otherwise.
        assert_eq!(codes, source_words(w, h) * 54);

        // The window and the lane array: one 16-bit word per source word.
        assert_eq!(source_window_bytes(w, h), 240_000);
        assert_eq!(lane_array_bytes(w, h), 240_000);

        // All of it — and it does not shrink for a smaller region: the
        // driver always stages the whole page.
        assert_eq!(
            refresh_footprint_bytes(w, h, 54),
            6_960_000,
            "a GC16 refresh stages the whole panel's codes plus its window and lanes"
        );

        // The fast monochrome pass runs ten phases, so it costs a tenth of
        // the codes (`E-282`).
        assert_eq!(code_buffer_bytes(w, h, 10), 1_200_000);
    }
}
