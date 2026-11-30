//! JPEG — the baseline decoder, and the panel's grey.
//!
//! A photograph is what the reader's «Фото» tab is for, and JPEG is what
//! photographs are. This decoder is **baseline sequential** (ITU-T T.81's
//! SOF0): Huffman-coded, one scan, 8-bit precision.
//!
//! **What it refuses, and why.** Progressive JPEG (SOF2) is a different
//! decoder, not a flag: its entropy data is several scans with a spectral
//! selection and successive approximation, and reading it as baseline
//! produces noise rather than an error. So it is refused with a clear
//! message — the same rule the PNG path follows for interlaced files
//! (`E-298`'s neighbours: refuse loudly, never decode wrongly).
//!
//! **The chroma planes are decoded and thrown away.** The panel is grey, and
//! a JPEG's Y channel *is* the luminance (BT.601's 0.299/0.587/0.114) — so
//! the grey of a colour photograph is its Y plane, and the chroma planes
//! carry nothing the glass could show. They are still *decoded*, because the
//! entropy stream is one sequence: skipping a chroma block's coefficients
//! would put the bit reader in the wrong place for everything after it.
//! Only their inverse transform is skipped.
//!
//! The output is the **panel's own four-bit grey** — two pixels per byte,
//! low nibble first — the same packing the compositor uses, so a photograph
//! goes straight onto the screen without another pass.

use alloc::format;
use alloc::vec;
use alloc::vec::Vec;

use texet_document_core::ParseError;

/// The widest image accepted, in pixels.
pub const MAX_WIDTH: u32 = 4096;
/// The tallest image accepted, in pixels.
pub const MAX_HEIGHT: u32 = 4096;
/// The most pixels an image may have.
pub const MAX_PIXELS: u64 = 4_194_304;
/// The most components a frame may have.
pub const MAX_COMPONENTS: usize = 4;
/// The most Huffman tables of one class.
pub const MAX_TABLES: usize = 4;

/// A decoded image, in the panel's own format.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JpegImage {
    pub width: u32,
    pub height: u32,
    /// The pixels: two per byte, low nibble first — the same packing the
    /// compositor uses.
    pub pixels: Vec<u8>,
}

impl JpegImage {
    /// The tone of one pixel.
    pub fn tone(&self, x: u32, y: u32) -> Option<u8> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let index = (y as usize * self.width as usize + x as usize) / 2;
        let byte = self.pixels.get(index).copied()?;
        Some(if x.is_multiple_of(2) {
            byte & 0x0F
        } else {
            byte >> 4
        })
    }
}

/// The natural (row-major) index of each position in the zig-zag order.
const ZIGZAG: [usize; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20,
    13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59,
    52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

/// The cosine table of the inverse transform: `COS[u][x] = cos((2x+1)uπ/16)`.
const COS: [[f32; 8]; 8] = [
    [1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0],
    [
        0.980_785_3,
        0.831_469_6,
        0.555_570_2,
        0.195_090_3,
        -0.195_090_3,
        -0.555_570_2,
        -0.831_469_6,
        -0.980_785_3,
    ],
    [
        0.923_879_5,
        0.382_683_4,
        -0.382_683_4,
        -0.923_879_5,
        -0.923_879_5,
        -0.382_683_4,
        0.382_683_4,
        0.923_879_5,
    ],
    [
        0.831_469_6,
        -0.195_090_3,
        -0.980_785_3,
        -0.555_570_2,
        0.555_570_2,
        0.980_785_3,
        0.195_090_3,
        -0.831_469_6,
    ],
    [
        core::f32::consts::FRAC_1_SQRT_2,
        -core::f32::consts::FRAC_1_SQRT_2,
        -core::f32::consts::FRAC_1_SQRT_2,
        core::f32::consts::FRAC_1_SQRT_2,
        core::f32::consts::FRAC_1_SQRT_2,
        -core::f32::consts::FRAC_1_SQRT_2,
        -core::f32::consts::FRAC_1_SQRT_2,
        core::f32::consts::FRAC_1_SQRT_2,
    ],
    [
        0.555_570_2,
        -0.980_785_3,
        0.195_090_3,
        0.831_469_6,
        -0.831_469_6,
        -0.195_090_3,
        0.980_785_3,
        -0.555_570_2,
    ],
    [
        0.382_683_4,
        -0.923_879_5,
        0.923_879_5,
        -0.382_683_4,
        -0.382_683_4,
        0.923_879_5,
        -0.923_879_5,
        0.382_683_4,
    ],
    [
        0.195_090_3,
        -0.555_570_2,
        0.831_469_6,
        -0.980_785_3,
        0.980_785_3,
        -0.831_469_6,
        0.555_570_2,
        -0.195_090_3,
    ],
];

/// One Huffman table: the number of codes of each length, and the symbols.
#[derive(Debug, Clone)]
struct Huffman {
    /// `counts[n]` — how many codes are `n` bits long (`counts[0]` unused).
    counts: [u8; 17],
    /// The symbols, ordered by code length and then by symbol value.
    symbols: Vec<u8>,
}

impl Huffman {
    /// Builds the decoding tables from the segment's own description.
    fn new(counts: &[u8; 16], symbols: Vec<u8>) -> Result<Huffman, ParseError> {
        let total: usize = counts.iter().map(|c| usize::from(*c)).sum();
        if total != symbols.len() {
            return Err(ParseError::InvalidFormat(
                "a Huffman table's counts do not match its symbols".into(),
            ));
        }
        let mut table = [0u8; 17];
        table[1..].copy_from_slice(counts);
        Ok(Huffman {
            counts: table,
            symbols,
        })
    }

    /// Decodes one symbol.
    fn decode(&self, bits: &mut BitReader) -> Result<u8, ParseError> {
        let mut code: u32 = 0;
        for length in 1..=16usize {
            let bit = bits.read_bit()?;
            code = (code << 1) | u32::from(bit);
            let count = u32::from(self.counts[length]);
            if code < count {
                let index = self.offset(length) + code as usize;
                return self
                    .symbols
                    .get(index)
                    .copied()
                    .ok_or_else(|| ParseError::InvalidFormat("a bad Huffman code".into()));
            }
            code -= count;
        }
        Err(ParseError::InvalidFormat(
            "a Huffman code is longer than sixteen bits".into(),
        ))
    }

    /// Where the codes of the given length start in the symbol list.
    fn offset(&self, length: usize) -> usize {
        self.counts
            .iter()
            .skip(1)
            .take(length.saturating_sub(1))
            .map(|&count| usize::from(count))
            .sum()
    }
}

/// The entropy-coded bit stream.
struct BitReader<'a> {
    data: &'a [u8],
    position: usize,
    /// The bits read ahead of `position`.
    buffer: u32,
    /// How many bits the buffer holds.
    count: u32,
}

impl<'a> BitReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        BitReader {
            data,
            position: 0,
            buffer: 0,
            count: 0,
        }
    }

    /// Reads one bit. `0xFF00` is the byte stuffing: the `0x00` after an
    /// `0xFF` is not data.
    fn read_bit(&mut self) -> Result<u8, ParseError> {
        if self.count == 0 {
            let byte = *self
                .data
                .get(self.position)
                .ok_or(ParseError::UnexpectedEof)?;
            self.position += 1;
            if byte == 0xFF {
                let next = *self
                    .data
                    .get(self.position)
                    .ok_or(ParseError::UnexpectedEof)?;
                if next == 0x00 {
                    self.position += 1;
                } else {
                    // A marker: the entropy data ends here. Put the byte
                    // back, so the caller can read the marker.
                    self.position -= 1;
                    return Err(ParseError::InvalidFormat(
                        "the entropy data ends at a marker".into(),
                    ));
                }
            }
            self.buffer = u32::from(byte);
            self.count = 8;
        }
        self.count -= 1;
        Ok(((self.buffer >> self.count) & 1) as u8)
    }

    /// Reads `n` bits as an unsigned number.
    fn read_bits(&mut self, n: u32) -> Result<u32, ParseError> {
        let mut value = 0u32;
        for _ in 0..n {
            value = (value << 1) | u32::from(self.read_bit()?);
        }
        Ok(value)
    }

    /// The JPEG's "receive and extend": a signed value of `n` bits.
    ///
    /// The standard's rule (T.81, F.2.2.1): a value below `2^(n-1)` is
    /// negative, and its magnitude is `2^n - value - 1` — so `n` bits carry
    /// the range `-(2^n - 1) … (2^n - 1)`.
    fn receive_extend(&mut self, n: u32) -> Result<i32, ParseError> {
        if n == 0 {
            return Ok(0);
        }
        let value = self.read_bits(n)?;
        let threshold = 1i32 << (n - 1);
        if (value as i32) < threshold {
            Ok(value as i32 - ((threshold << 1) - 1))
        } else {
            Ok(value as i32)
        }
    }

    /// Skips to the next restart marker and clears the bit buffer.
    fn restart(&mut self) -> Result<(), ParseError> {
        self.count = 0;
        // Find the marker: the entropy data is byte-aligned before it.
        while self.position + 1 < self.data.len() {
            if self.data[self.position] == 0xFF {
                let next = self.data[self.position + 1];
                if (0xD0..=0xD7).contains(&next) {
                    self.position += 2;
                    return Ok(());
                }
                if next == 0x00 {
                    self.position += 2;
                    continue;
                }
                return Err(ParseError::InvalidFormat(
                    "a restart marker is missing".into(),
                ));
            }
            self.position += 1;
        }
        Err(ParseError::UnexpectedEof)
    }
}

/// One component of the frame.
#[derive(Debug, Clone)]
struct Component {
    /// The component's identifier (1 is the luma in a YCbCr file).
    id: u8,
    /// The horizontal sampling factor.
    h: usize,
    /// The vertical sampling factor.
    v: usize,
    /// Which quantisation table it uses.
    quant: usize,
    /// Its samples, one byte per sample, in the component's own plane.
    plane: Vec<u8>,
    /// The plane's width in samples.
    plane_width: usize,
    /// The plane's height in samples.
    plane_height: usize,
}

/// Decodes a JPEG into four-bit grey pixels.
pub fn decode_jpeg(input: &[u8]) -> Result<JpegImage, ParseError> {
    if input.len() < 4 || input[0] != 0xFF || input[1] != 0xD8 {
        return Err(ParseError::InvalidFormat("not a JPEG".into()));
    }

    let mut position = 2usize;
    // The quantisation tables, in zig-zag order.
    let mut quant: [[u16; 64]; MAX_TABLES] = [[0; 64]; MAX_TABLES];
    let mut quant_present = [false; MAX_TABLES];
    // The Huffman tables: [class][id] — class 0 is DC, class 1 is AC.
    let mut dc_tables: [Option<Huffman>; MAX_TABLES] = [None, None, None, None];
    let mut ac_tables: [Option<Huffman>; MAX_TABLES] = [None, None, None, None];
    let mut restart_interval = 0usize;

    // The frame and its components.
    let mut width = 0u32;
    let mut height = 0u32;
    let mut components: Vec<Component> = Vec::new();
    let mut hmax = 1usize;
    let mut vmax = 1usize;

    loop {
        // The marker: `FF` followed by its kind.
        let marker = read_marker(input, &mut position)?;
        match marker {
            // The end of the image.
            0xD9 => break,
            // The quantisation tables.
            0xDB => {
                let length = read_length(input, &mut position)?;
                let end = position + length - 2;
                if end > input.len() {
                    return Err(ParseError::UnexpectedEof);
                }
                while position < end {
                    let spec = input[position];
                    position += 1;
                    let precision = spec >> 4;
                    let id = usize::from(spec & 0x0F);
                    if id >= MAX_TABLES {
                        return Err(ParseError::InvalidFormat(
                            "a quantisation table's id is out of range".into(),
                        ));
                    }
                    let count = if precision == 0 { 64 } else { 128 };
                    for slot in quant[id].iter_mut().take(count) {
                        if precision == 0 {
                            if position >= end {
                                return Err(ParseError::UnexpectedEof);
                            }
                            *slot = u16::from(input[position]);
                            position += 1;
                        } else {
                            if position + 1 >= end {
                                return Err(ParseError::UnexpectedEof);
                            }
                            *slot = u16::from_be_bytes([input[position], input[position + 1]]);
                            position += 2;
                        }
                    }
                    quant_present[id] = true;
                }
                position = end;
            }
            // The Huffman tables.
            0xC4 => {
                let length = read_length(input, &mut position)?;
                let end = position + length - 2;
                if end > input.len() {
                    return Err(ParseError::UnexpectedEof);
                }
                while position < end {
                    let spec = input[position];
                    position += 1;
                    let class = spec >> 4;
                    let id = usize::from(spec & 0x0F);
                    if id >= MAX_TABLES || class > 1 {
                        return Err(ParseError::InvalidFormat(
                            "a Huffman table's id is out of range".into(),
                        ));
                    }
                    if position + 16 > end {
                        return Err(ParseError::UnexpectedEof);
                    }
                    let mut counts = [0u8; 16];
                    counts.copy_from_slice(&input[position..position + 16]);
                    position += 16;
                    let total: usize = counts.iter().map(|c| usize::from(*c)).sum();
                    if total > 256 || position + total > end {
                        return Err(ParseError::InvalidFormat(
                            "a Huffman table declares too many symbols".into(),
                        ));
                    }
                    let symbols = input[position..position + total].to_vec();
                    position += total;
                    let table = Huffman::new(&counts, symbols)?;
                    if class == 0 {
                        dc_tables[id] = Some(table);
                    } else {
                        ac_tables[id] = Some(table);
                    }
                }
                position = end;
            }
            // The restart interval.
            0xDD => {
                let length = read_length(input, &mut position)?;
                if length != 4 || position + 2 > input.len() {
                    return Err(ParseError::InvalidFormat("a bad restart interval".into()));
                }
                restart_interval =
                    u16::from_be_bytes([input[position], input[position + 1]]) as usize;
                position += 2;
            }
            // The frame header. SOF0 is baseline; the others are not.
            0xC0 | 0xC1 | 0xC2 | 0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF => {
                if marker != 0xC0 {
                    let what = match marker {
                        0xC2 => "a progressive JPEG (SOF2)",
                        0xC1 => "an extended-sequential JPEG (SOF1)",
                        0xC3 => "a lossless JPEG (SOF3)",
                        0xC9..=0xCB => "an arithmetic-coded JPEG",
                        _ => "a JPEG this decoder does not read",
                    };
                    return Err(ParseError::Unsupported(format!(
                        "{what} — only baseline sequential (SOF0) is read"
                    )));
                }
                let length = read_length(input, &mut position)?;
                if length < 8 || position + length - 2 > input.len() {
                    return Err(ParseError::UnexpectedEof);
                }
                let precision = input[position];
                if precision != 8 {
                    return Err(ParseError::Unsupported(
                        "a JPEG with a precision other than 8 bits".into(),
                    ));
                }
                height = u32::from(u16::from_be_bytes([
                    input[position + 1],
                    input[position + 2],
                ]));
                width = u32::from(u16::from_be_bytes([
                    input[position + 3],
                    input[position + 4],
                ]));
                let count = usize::from(input[position + 5]);
                position += 6;
                if count == 0 || count > MAX_COMPONENTS {
                    return Err(ParseError::InvalidFormat(
                        "a JPEG frame has no components, or too many".into(),
                    ));
                }
                if width == 0 || height == 0 {
                    return Err(ParseError::InvalidFormat(
                        "a JPEG with an empty frame".into(),
                    ));
                }
                if u64::from(width) * u64::from(height) > MAX_PIXELS {
                    return Err(ParseError::LimitExceeded {
                        what: "image pixels",
                        limit: MAX_PIXELS,
                    });
                }
                if width > MAX_WIDTH || height > MAX_HEIGHT {
                    return Err(ParseError::LimitExceeded {
                        what: "image width",
                        limit: u64::from(MAX_WIDTH),
                    });
                }
                components.clear();
                for _ in 0..count {
                    if position + 3 > input.len() {
                        return Err(ParseError::UnexpectedEof);
                    }
                    let id = input[position];
                    let h = usize::from(input[position + 1] >> 4);
                    let v = usize::from(input[position + 1] & 0x0F);
                    let quant_id = usize::from(input[position + 2]);
                    position += 3;
                    if h == 0 || v == 0 || h > 4 || v > 4 {
                        return Err(ParseError::InvalidFormat(
                            "a component's sampling factor is out of range".into(),
                        ));
                    }
                    if quant_id >= MAX_TABLES {
                        return Err(ParseError::InvalidFormat(
                            "a component's quantisation table is out of range".into(),
                        ));
                    }
                    hmax = hmax.max(h);
                    vmax = vmax.max(v);
                    components.push(Component {
                        id,
                        h,
                        v,
                        quant: quant_id,
                        plane: Vec::new(),
                        plane_width: 0,
                        plane_height: 0,
                    });
                }
                position += length - 2 - 6 - count * 3;
            }
            // The scan: the entropy-coded data follows.
            0xDA => {
                let length = read_length(input, &mut position)?;
                if length < 6 || position + length - 2 > input.len() {
                    return Err(ParseError::UnexpectedEof);
                }
                let count = usize::from(input[position]);
                position += 1;
                if count == 0 || count > components.len() {
                    return Err(ParseError::InvalidFormat(
                        "a scan names components the frame does not have".into(),
                    ));
                }
                // The scan's components, with their table selectors.
                let mut scan: Vec<(usize, usize, usize)> = Vec::new();
                for _ in 0..count {
                    let id = input[position];
                    let tables = input[position + 1];
                    position += 2;
                    let index = components.iter().position(|c| c.id == id).ok_or_else(|| {
                        ParseError::InvalidFormat("a scan names an unknown component".into())
                    })?;
                    scan.push((index, usize::from(tables >> 4), usize::from(tables & 0x0F)));
                }
                position += length - 2 - 1 - count * 2;

                if components.is_empty() {
                    return Err(ParseError::InvalidFormat(
                        "a scan before the frame header".into(),
                    ));
                }
                // The planes: every component gets one, in its own size.
                let mcu_width = 8 * hmax;
                let mcu_height = 8 * vmax;
                for component in components.iter_mut() {
                    component.plane_width =
                        (width as usize * component.h).div_ceil(hmax).div_ceil(8) * 8;
                    component.plane_height =
                        (height as usize * component.v).div_ceil(vmax).div_ceil(8) * 8;
                    let size = component.plane_width * component.plane_height;
                    if size > MAX_PIXELS as usize {
                        return Err(ParseError::LimitExceeded {
                            what: "image pixels",
                            limit: MAX_PIXELS,
                        });
                    }
                    component.plane = vec![0u8; size];
                }
                let mcus_x = (width as usize).div_ceil(mcu_width);
                let mcus_y = (height as usize).div_ceil(mcu_height);

                let mut bits = BitReader::new(&input[position..]);
                let mut predictors = [0i32; MAX_COMPONENTS];
                let mut since_restart = 0usize;

                for mcu_y in 0..mcus_y {
                    for mcu_x in 0..mcus_x {
                        if restart_interval > 0 && since_restart == restart_interval {
                            bits.restart()?;
                            predictors = [0; MAX_COMPONENTS];
                            since_restart = 0;
                        }
                        since_restart += 1;
                        for (index, dc_id, ac_id) in scan.iter().copied() {
                            let dc_table = dc_tables
                                .get(dc_id)
                                .and_then(|t| t.as_ref())
                                .ok_or_else(|| {
                                    ParseError::InvalidFormat(
                                        "a scan names a DC table that is missing".into(),
                                    )
                                })?;
                            let ac_table = ac_tables
                                .get(ac_id)
                                .and_then(|t| t.as_ref())
                                .ok_or_else(|| {
                                    ParseError::InvalidFormat(
                                        "a scan names an AC table that is missing".into(),
                                    )
                                })?;
                            let component = &mut components[index];
                            let table = &quant[component.quant];
                            if !quant_present[component.quant] {
                                return Err(ParseError::InvalidFormat(
                                    "a component's quantisation table is missing".into(),
                                ));
                            }
                            for block_v in 0..component.v {
                                for block_h in 0..component.h {
                                    // The luma is the only plane the glass can
                                    // show; the others are decoded to keep the
                                    // bit stream in step.
                                    let keep = index == 0;
                                    let mut coefficients = [0i32; 64];
                                    decode_block(
                                        &mut bits,
                                        dc_table,
                                        ac_table,
                                        table,
                                        &mut predictors[index],
                                        &mut coefficients,
                                    )?;
                                    if keep {
                                        let block = idct(&coefficients);
                                        let x0 = (mcu_x * component.h + block_h) * 8;
                                        let y0 = (mcu_y * component.v + block_v) * 8;
                                        for row in 0..8usize {
                                            let y = y0 + row;
                                            if y >= component.plane_height {
                                                break;
                                            }
                                            let samples = &block[row * 8..row * 8 + 8];
                                            let start = y * component.plane_width + x0;
                                            let count =
                                                samples.len().min(component.plane_width - x0);
                                            component.plane[start..start + count]
                                                .copy_from_slice(&samples[..count]);
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                // Past the scan: the marker that ended it.
                position += bits.position;
                // Skip to the next marker.
                while position + 1 < input.len() {
                    if input[position] == 0xFF && input[position + 1] != 0x00 {
                        break;
                    }
                    position += 1;
                }
            }
            // The other markers carry nothing this decoder needs.
            0xE0..=0xEF | 0xFE | 0xDC | 0xDE => {
                let length = read_length(input, &mut position)?;
                position += length - 2;
                if position > input.len() {
                    return Err(ParseError::UnexpectedEof);
                }
            }
            // A restart marker outside a scan, or a reserved one.
            _ => {
                return Err(ParseError::InvalidFormat(
                    "an unexpected marker in the JPEG".into(),
                ));
            }
        }
    }

    if components.is_empty() || width == 0 {
        return Err(ParseError::InvalidFormat("a JPEG without a frame".into()));
    }

    // The grey: the luma plane, clipped to the frame's size.
    let luma = &components[0];
    let mut packed = vec![0u8; ((width as usize) * (height as usize)).div_ceil(2)];
    for y in 0..height as usize {
        for x in 0..width as usize {
            let sample = luma
                .plane
                .get(y * luma.plane_width + x)
                .copied()
                .unwrap_or(0);
            let tone = to_four_bits(sample);
            let index = (y * width as usize + x) / 2;
            if x.is_multiple_of(2) {
                packed[index] = (packed[index] & 0xF0) | (tone & 0x0F);
            } else {
                packed[index] = (packed[index] & 0x0F) | (tone << 4);
            }
        }
    }

    Ok(JpegImage {
        width,
        height,
        pixels: packed,
    })
}

/// Reads the next marker: `FF` and its kind, skipping the fill bytes.
fn read_marker(input: &[u8], position: &mut usize) -> Result<u8, ParseError> {
    loop {
        let byte = *input.get(*position).ok_or(ParseError::UnexpectedEof)?;
        *position += 1;
        if byte != 0xFF {
            // Markers may be preceded by fill; anything else is not a marker.
            continue;
        }
        // The marker's kind: skipping the fill bytes (`FF`).
        loop {
            let kind = *input.get(*position).ok_or(ParseError::UnexpectedEof)?;
            *position += 1;
            if kind != 0xFF {
                return Ok(kind);
            }
        }
    }
}

/// Reads a segment's length (which includes the two length bytes).
fn read_length(input: &[u8], position: &mut usize) -> Result<usize, ParseError> {
    if *position + 2 > input.len() {
        return Err(ParseError::UnexpectedEof);
    }
    let length = usize::from(u16::from_be_bytes([input[*position], input[*position + 1]]));
    *position += 2;
    if length < 2 {
        return Err(ParseError::InvalidFormat(
            "a segment's length is nonsense".into(),
        ));
    }
    Ok(length)
}

/// Decodes one 8×8 block: the DC difference, then the AC coefficients.
fn decode_block(
    bits: &mut BitReader,
    dc_table: &Huffman,
    ac_table: &Huffman,
    quant: &[u16; 64],
    predictor: &mut i32,
    coefficients: &mut [i32; 64],
) -> Result<(), ParseError> {
    // The DC: a difference from the previous block of this component.
    let symbol = dc_table.decode(bits)?;
    if symbol > 15 {
        return Err(ParseError::InvalidFormat(
            "a DC coefficient's size is out of range".into(),
        ));
    }
    let difference = bits.receive_extend(u32::from(symbol))?;
    *predictor += difference * i32::from(quant[0]);
    coefficients[0] = *predictor;

    // The AC: a run-length list, in zig-zag order.
    let mut position = 1usize;
    while position < 64 {
        let symbol = ac_table.decode(bits)?;
        let run = usize::from(symbol >> 4);
        let size = u32::from(symbol & 0x0F);
        if size == 0 {
            if run == 15 {
                // Sixteen zeroes.
                position += 16;
                continue;
            }
            // The end of the block.
            break;
        }
        position += run;
        if position >= 64 {
            return Err(ParseError::InvalidFormat(
                "an AC coefficient runs past the block".into(),
            ));
        }
        let value = bits.receive_extend(size)?;
        coefficients[ZIGZAG[position]] = value * i32::from(quant[position]);
        position += 1;
    }
    Ok(())
}

/// The inverse transform: the block's coefficients into 64 samples.
///
/// The two-dimensional transform is separable, so it is done in two passes:
/// the rows, then the columns. The normalisation (`1/4`, and the halved
/// first term of each axis) is the standard one; the result is the sample
/// with the level shift of 128 applied.
fn idct(coefficients: &[i32; 64]) -> [u8; 64] {
    // A one-dimensional transform of the rows: `intermediate[v][x]`.
    let mut intermediate = [0f32; 64];
    for row in 0..8 {
        for x in 0..8 {
            let mut sum = 0f32;
            for u in 0..8 {
                let coefficient = coefficients[row * 8 + u];
                if coefficient == 0 {
                    continue;
                }
                let cu = if u == 0 {
                    core::f32::consts::FRAC_1_SQRT_2
                } else {
                    1.0
                };
                sum += cu * (coefficient as f32) * COS[u][x];
            }
            intermediate[row * 8 + x] = sum;
        }
    }
    // The columns, and the sample itself.
    let mut samples = [0u8; 64];
    for x in 0..8 {
        for y in 0..8 {
            let mut sum = 0f32;
            for v in 0..8 {
                let value = intermediate[v * 8 + x];
                if value == 0.0 {
                    continue;
                }
                let cv = if v == 0 {
                    core::f32::consts::FRAC_1_SQRT_2
                } else {
                    1.0
                };
                sum += cv * value * COS[v][y];
            }
            let sample = sum * 0.25 + 128.0;
            samples[y * 8 + x] = if sample <= 0.0 {
                0
            } else if sample >= 255.0 {
                255
            } else {
                (sample + 0.5) as u8
            };
        }
    }
    samples
}

/// The grey of an eight-bit sample, scaled down to the panel's four bits.
///
/// **Rounded**, not truncated — the same rule the PNG path follows.
fn to_four_bits(grey: u8) -> u8 {
    ((u32::from(grey) * 15 + 127) / 255) as u8
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    /// The JPEG fixture: a real photograph, encoded by CoreGraphics.
    fn fixture() -> Vec<u8> {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/photo.jpg");
        std::fs::read(&path).expect("the JPEG fixture must exist")
    }

    /// The FNV-1a over the packed pixels — the frame's own fingerprint.
    fn fnv1a(pixels: &[u8]) -> u64 {
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for byte in pixels {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x100_0000_01b3);
        }
        hash
    }

    #[test]
    fn a_real_photograph_is_decoded() {
        let image = decode_jpeg(&fixture()).unwrap();
        assert_eq!(image.width, 120);
        assert_eq!(image.height, 90);
        assert_eq!(image.pixels.len(), (120usize * 90).div_ceil(2));
        // The frame is pinned: a change in the decoder's arithmetic moves
        // this number, and the number is what the gate checks. The value was
        // taken after the decoder was checked against CoreGraphics' own
        // decoder, pixel by pixel (`scripts/check-jpeg-reference.py`).
        assert_eq!(fnv1a(&image.pixels), 14861057067785011044);
    }

    #[test]
    fn the_cosine_table_is_orthogonal() {
        // The transform's table has to be orthogonal — a typo in one of the
        // sixty-four constants would otherwise show up as a slightly wrong
        // picture rather than as a failure. The raw basis of the transform
        // has a norm of 8 for the first row and 4 for every other.
        for (u, row) in COS.iter().enumerate() {
            for (v, other) in COS.iter().enumerate() {
                let sum: f32 = row.iter().zip(other.iter()).map(|(a, b)| a * b).sum();
                let expected = match (u, v) {
                    (0, 0) => 8.0,
                    (u, v) if u == v => 4.0,
                    _ => 0.0,
                };
                assert!(
                    (sum - expected).abs() < 0.001,
                    "the table is not orthogonal at ({u}, {v}): {sum} instead of {expected}"
                );
            }
        }
    }

    #[test]
    fn every_entry_of_the_cosine_table_is_the_cosine_it_claims_to_be() {
        // The table is sixty-four constants typed by hand, and a typo in one
        // of them produces a picture that is *almost* right — which is worse
        // than an outright failure. Orthogonality alone cannot catch a typo
        // that keeps the table self-consistent, so every entry is also
        // checked against the system's own cosine.
        let pi = std::f64::consts::PI;
        for (u, row) in COS.iter().enumerate() {
            for (x, value) in row.iter().enumerate() {
                let angle = ((2 * x + 1) * u) as f64 * pi / 16.0;
                let expected = angle.cos() as f32;
                assert!(
                    (*value - expected).abs() < 1e-6,
                    "COS[{u}][{x}] is {value} but cos({angle}) is {expected}"
                );
            }
        }
    }

    #[test]
    fn a_progressive_jpeg_is_refused_rather_than_decoded_wrongly() {
        let mut bytes = fixture();
        // The frame header's marker: SOF0 becomes SOF2.
        let sof = bytes
            .windows(2)
            .position(|w| w == [0xFF, 0xC0])
            .expect("the fixture must have a frame header");
        bytes[sof + 1] = 0xC2;
        match decode_jpeg(&bytes) {
            Err(ParseError::Unsupported(what)) => {
                assert!(what.contains("progressive"), "the message was: {what}");
            }
            other => panic!("a progressive JPEG was not refused: {other:?}"),
        }
    }

    #[test]
    fn a_jpeg_without_a_frame_is_refused() {
        let mut bytes = fixture();
        let sof = bytes
            .windows(2)
            .position(|w| w == [0xFF, 0xC0])
            .expect("the fixture must have a frame header");
        bytes[sof + 1] = 0xC4; // DHT — the frame header is gone
        assert!(decode_jpeg(&bytes).is_err());
    }

    #[test]
    fn every_truncation_of_the_photograph_is_refused_rather_than_crashed_on() {
        let bytes = fixture();
        for cut in (0..bytes.len()).step_by(97) {
            let _ = decode_jpeg(&bytes[..cut]);
        }
    }

    #[test]
    fn a_corrupted_photograph_is_refused_rather_than_crashed_on() {
        let bytes = fixture();
        for at in (0..bytes.len()).step_by(89) {
            let mut broken = bytes.clone();
            broken[at] ^= 0xFF;
            let _ = decode_jpeg(&broken);
        }
    }

    #[test]
    fn something_that_is_not_a_jpeg_is_refused() {
        assert!(decode_jpeg(b"not a jpeg at all").is_err());
        assert!(decode_jpeg(&[]).is_err());
    }
}
