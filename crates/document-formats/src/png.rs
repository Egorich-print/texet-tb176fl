//! PNG decoder.
//!
//! The panel is **four bits of grey**, so a PNG is decoded straight into
//! that: two pixels per byte, low nibble first — the same packing the
//! compositor uses — so the result can go into a `DrawOp::Image` and onto
//! the screen without another pass.
//!
//! # What is supported
//!
//! Every colour type PNG defines, reduced to grey:
//!
//! | colour type | what it is |
//! |---|---|
//! | 0 | greyscale, 1, 2, 4 or 8 bits per sample |
//! | 2 | truecolour, 8 or 16 bits per sample |
//! | 3 | palette, 1, 2, 4 or 8 bits per index |
//! | 4 | greyscale with alpha |
//! | 6 | truecolour with alpha |
//!
//! Alpha is composited over **white**, because that is the paper the panel
//! is: a transparent pixel is the paper showing through, not black.
//!
//! # What is not supported
//!
//! **Interlaced** (Adam7) images are refused with a clear error rather
//! than decoded wrongly — a half-decoded image would look like a rendering
//! bug, and a rendering bug that reads as "the decoder is broken" is worse
//! than an honest refusal.
//!
//! Everything is bounded: the image's size, the number of pixels, the
//! size of each chunk and the size of the inflated data are all capped,
//! and the caps are checked *before* the memory is taken.

use alloc::format;
use alloc::vec;
use alloc::vec::Vec;

use crate::ParseError;
use crate::epub::inflate::{InflateError, inflate};

/// The PNG signature.
const SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

/// The widest image accepted, in pixels.
pub const MAX_WIDTH: u32 = 4096;
/// The tallest image accepted, in pixels.
pub const MAX_HEIGHT: u32 = 4096;
/// The most pixels an image may have.
pub const MAX_PIXELS: u64 = 4_194_304;
/// The largest a chunk's payload may be.
pub const MAX_CHUNK: usize = 16 * 1024 * 1024;

/// A decoded image, in the panel's own format.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PngImage {
    pub width: u32,
    pub height: u32,
    /// The pixels: two per byte, low nibble first — the same packing the
    /// compositor uses.
    pub pixels: Vec<u8>,
}

impl PngImage {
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

/// Decodes a PNG into four-bit grey pixels.
pub fn decode_png(input: &[u8]) -> Result<PngImage, ParseError> {
    if input.len() < 8 || input[..8] != SIGNATURE {
        return Err(ParseError::InvalidFormat("not a PNG".into()));
    }
    let mut offset = 8usize;

    // The header: width, height, bit depth, colour type, and the flags.
    let mut header: Option<Header> = None;
    let mut palette: Vec<[u8; 3]> = Vec::new();
    let mut transparency: Vec<u8> = Vec::new();
    let mut idat: Vec<u8> = Vec::new();

    while offset + 8 <= input.len() {
        let length = u32::from_be_bytes([
            input[offset],
            input[offset + 1],
            input[offset + 2],
            input[offset + 3],
        ]) as usize;
        let kind = &input[offset + 4..offset + 8];
        let start = offset + 8;
        let end = start
            .checked_add(length)
            .ok_or_else(|| ParseError::InvalidFormat("a chunk length overflows".into()))?;
        if end + 4 > input.len() {
            return Err(ParseError::UnexpectedEof);
        }
        if length > MAX_CHUNK {
            return Err(ParseError::LimitExceeded {
                what: "chunk length",
                limit: MAX_CHUNK as u64,
            });
        }
        let payload = &input[start..end];

        // The chunk's own checksum: the standard CRC-32 over its type and its
        // payload, stored in the four bytes right after the payload. PNG
        // requires the reader to check it — skipping those bytes is how a
        // truncated file passes for a complete one.
        let stored_crc =
            u32::from_be_bytes([input[end], input[end + 1], input[end + 2], input[end + 3]]);
        let mut crc_input = Vec::with_capacity(4 + payload.len());
        crc_input.extend_from_slice(kind);
        crc_input.extend_from_slice(payload);
        if crc32(&crc_input) != stored_crc {
            return Err(ParseError::InvalidFormat(
                "a chunk checksum does not match".into(),
            ));
        }

        match kind {
            b"IHDR" => {
                if header.is_some() || payload.len() < 13 {
                    return Err(ParseError::InvalidFormat("a bad header chunk".into()));
                }
                header = Some(Header {
                    width: u32::from_be_bytes([payload[0], payload[1], payload[2], payload[3]]),
                    height: u32::from_be_bytes([payload[4], payload[5], payload[6], payload[7]]),
                    depth: payload[8],
                    colour: payload[9],
                    interlace: payload[12],
                });
            }
            b"PLTE" => {
                if !payload.len().is_multiple_of(3) {
                    return Err(ParseError::InvalidFormat("a bad palette chunk".into()));
                }
                let (entries, _) = payload.as_chunks::<3>();
                palette = entries.iter().map(|c| [c[0], c[1], c[2]]).collect();
            }
            b"tRNS" => {
                transparency = payload.to_vec();
            }
            b"IDAT" => {
                if idat.len() + payload.len() > MAX_CHUNK {
                    return Err(ParseError::LimitExceeded {
                        what: "compressed data",
                        limit: MAX_CHUNK as u64,
                    });
                }
                idat.extend_from_slice(payload);
            }
            b"IEND" => break,
            _ => {}
        }
        offset = end + 4;
    }

    let header = header.ok_or_else(|| ParseError::InvalidFormat("no header chunk".into()))?;
    header.check()?;

    // The compressed data is a zlib stream: a two-byte header, the
    // deflate data, and an Adler-32.
    if idat.len() < 3 {
        return Err(ParseError::UnexpectedEof);
    }
    let cmf = idat[0];
    let flg = idat[1];
    if cmf & 0x0F != 8 || !((cmf as u16) << 8 | flg as u16).is_multiple_of(31) {
        return Err(ParseError::InvalidFormat("not a zlib stream".into()));
    }
    if flg & 0x20 != 0 {
        return Err(ParseError::Unsupported(
            "a zlib stream with a preset dictionary".into(),
        ));
    }

    let mut raw = Vec::new();
    inflate(&idat[2..], &mut raw, header.raw_size() as usize).map_err(|e: InflateError| {
        ParseError::InvalidFormat(format!("the image data is corrupt: {e}"))
    })?;

    let samples = header.unfilter(&raw)?;
    header.to_grey(&samples, &palette, &transparency)
}

/// The PNG header.
#[derive(Debug, Clone, Copy)]
struct Header {
    width: u32,
    height: u32,
    /// Bits per sample.
    depth: u8,
    /// The colour type.
    colour: u8,
    /// The interlace method.
    interlace: u8,
}

impl Header {
    /// Checks the header against what the format allows.
    fn check(&self) -> Result<(), ParseError> {
        if self.interlace != 0 {
            return Err(ParseError::Unsupported(
                "an interlaced PNG is not supported".into(),
            ));
        }
        if self.width == 0 || self.height == 0 {
            return Err(ParseError::InvalidFormat("an image with no pixels".into()));
        }
        if self.width > MAX_WIDTH || self.height > MAX_HEIGHT {
            return Err(ParseError::LimitExceeded {
                what: "image size",
                limit: MAX_WIDTH as u64,
            });
        }
        let pixels = u64::from(self.width) * u64::from(self.height);
        if pixels > MAX_PIXELS {
            return Err(ParseError::LimitExceeded {
                what: "image pixels",
                limit: MAX_PIXELS,
            });
        }
        let allowed: &[u8] = match self.colour {
            0 => &[1, 2, 4, 8],
            2 | 4 | 6 => &[8, 16],
            3 => &[1, 2, 4, 8],
            _ => return Err(ParseError::InvalidFormat("an unknown colour type".into())),
        };
        if !allowed.contains(&self.depth) {
            return Err(ParseError::InvalidFormat(
                "a bit depth this colour type does not allow".into(),
            ));
        }
        Ok(())
    }

    /// How many channels a pixel has.
    fn channels(&self) -> usize {
        match self.colour {
            0 => 1,
            2 => 3,
            3 => 1,
            4 => 2,
            6 => 4,
            _ => 1,
        }
    }

    /// The size of the *unfiltered* data: every scanline is prefixed with
    /// its filter byte.
    fn raw_size(&self) -> u64 {
        let bits_per_pixel = u64::from(self.depth) * self.channels() as u64;
        let row = (u64::from(self.width) * bits_per_pixel).div_ceil(8);
        row * u64::from(self.height) + u64::from(self.height)
    }

    /// Undoes the per-scanline filters.
    fn unfilter(&self, raw: &[u8]) -> Result<Vec<u8>, ParseError> {
        let bits_per_pixel = u64::from(self.depth) * self.channels() as u64;
        let row_bytes = (u64::from(self.width) * bits_per_pixel).div_ceil(8) as usize;
        let bpp = bits_per_pixel.div_ceil(8) as usize; // the filter's byte offset
        let height = self.height as usize;
        let expected = (row_bytes + 1) * height;
        if raw.len() < expected {
            return Err(ParseError::UnexpectedEof);
        }
        let mut out = vec![0u8; row_bytes * height];
        for y in 0..height {
            let filter = raw[y * (row_bytes + 1)];
            let source = &raw[y * (row_bytes + 1) + 1..y * (row_bytes + 1) + 1 + row_bytes];
            let (previous, current) = out.split_at_mut(y * row_bytes);
            let current = &mut current[..row_bytes];
            let previous: &[u8] = if y == 0 {
                &[]
            } else {
                &previous[(y - 1) * row_bytes..y * row_bytes]
            };
            for x in 0..row_bytes {
                let a = if x >= bpp { current[x - bpp] } else { 0 };
                let b = if y > 0 { previous[x] } else { 0 };
                let c = if x >= bpp && y > 0 {
                    previous[x - bpp]
                } else {
                    0
                };
                let value = source[x];
                current[x] = match filter {
                    0 => value,
                    1 => value.wrapping_add(a),
                    2 => value.wrapping_add(b),
                    3 => value.wrapping_add(((u16::from(a) + u16::from(b)) / 2) as u8),
                    4 => value.wrapping_add(paeth(a, b, c)),
                    _ => {
                        return Err(ParseError::InvalidFormat(
                            "an unknown scanline filter".into(),
                        ));
                    }
                };
            }
        }
        Ok(out)
    }

    /// Reduces the samples to four-bit grey.
    fn to_grey(
        self,
        samples: &[u8],
        palette: &[[u8; 3]],
        transparency: &[u8],
    ) -> Result<PngImage, ParseError> {
        let width = self.width as usize;
        let height = self.height as usize;
        let mut pixels = vec![0u8; (width * height).div_ceil(2)];
        let bits_per_pixel = u64::from(self.depth) * self.channels() as u64;
        let row_bytes = (u64::from(self.width) * bits_per_pixel).div_ceil(8) as usize;
        if samples.len() < row_bytes * height {
            return Err(ParseError::UnexpectedEof);
        }

        for y in 0..height {
            let row = &samples[y * row_bytes..(y + 1) * row_bytes];
            for x in 0..width {
                let tone = to_four_bits(self.sample(row, x, palette, transparency)?);
                let index = y * width + x;
                if index.is_multiple_of(2) {
                    pixels[index / 2] = (pixels[index / 2] & 0xF0) | (tone & 0x0F);
                } else {
                    pixels[index / 2] = (pixels[index / 2] & 0x0F) | ((tone & 0x0F) << 4);
                }
            }
        }
        Ok(PngImage {
            width: self.width,
            height: self.height,
            pixels,
        })
    }

    /// The grey tone of one pixel.
    fn sample(
        self,
        row: &[u8],
        x: usize,
        palette: &[[u8; 3]],
        transparency: &[u8],
    ) -> Result<u8, ParseError> {
        match self.colour {
            0 => {
                let value = self.raw_sample(row, x, 0)?;
                Ok(scale_to_grey(value, self.depth))
            }
            2 => {
                let r = self.raw_sample(row, x, 0)?;
                let g = self.raw_sample(row, x, 1)?;
                let b = self.raw_sample(row, x, 2)?;
                Ok(grey_of(r, g, b))
            }
            3 => {
                let index = self.raw_sample(row, x, 0)? as usize;
                let entry = palette.get(index).ok_or_else(|| {
                    ParseError::InvalidFormat("a palette index with no palette entry".into())
                })?;
                let mut grey = grey_of(entry[0], entry[1], entry[2]);
                if let Some(alpha) = transparency.get(index) {
                    grey = composite(grey, *alpha);
                }
                Ok(grey)
            }
            4 => {
                let value = self.raw_sample(row, x, 0)?;
                let alpha = self.raw_sample(row, x, 1)?;
                Ok(composite(scale_to_grey(value, self.depth), alpha))
            }
            6 => {
                let r = self.raw_sample(row, x, 0)?;
                let g = self.raw_sample(row, x, 1)?;
                let b = self.raw_sample(row, x, 2)?;
                let alpha = self.raw_sample(row, x, 3)?;
                Ok(composite(grey_of(r, g, b), alpha))
            }
            _ => Err(ParseError::InvalidFormat("an unknown colour type".into())),
        }
    }

    /// One raw sample, widened to eight bits.
    fn raw_sample(&self, row: &[u8], x: usize, channel: usize) -> Result<u8, ParseError> {
        let channels = self.channels();
        match self.depth {
            16 => {
                // A sixteen-bit sample is read from its high byte.
                let bit = (x * channels + channel) * 16;
                let byte = bit / 8;
                row.get(byte).copied().ok_or(ParseError::UnexpectedEof)
            }
            8 => {
                let index = x * channels + channel;
                row.get(index).copied().ok_or(ParseError::UnexpectedEof)
            }
            4 => {
                // Four-bit samples: two to a byte, the high nibble first.
                let index = x * channels + channel;
                let byte = row
                    .get(index / 2)
                    .copied()
                    .ok_or(ParseError::UnexpectedEof)?;
                Ok(if index.is_multiple_of(2) {
                    byte >> 4
                } else {
                    byte & 0x0F
                })
            }
            2 => {
                let bit = (x * channels + channel) * 2;
                let byte = row.get(bit / 8).copied().ok_or(ParseError::UnexpectedEof)?;
                Ok((byte >> (6 - bit % 8)) & 0x03)
            }
            1 => {
                let bit = x * channels + channel;
                let byte = row.get(bit / 8).copied().ok_or(ParseError::UnexpectedEof)?;
                Ok((byte >> (7 - bit % 8)) & 0x01)
            }
            _ => Err(ParseError::InvalidFormat("an unknown bit depth".into())),
        }
    }
}

/// The PNG's Paeth predictor.
fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let p = i16::from(a) + i16::from(b) - i16::from(c);
    let pa = (p - i16::from(a)).abs();
    let pb = (p - i16::from(b)).abs();
    let pc = (p - i16::from(c)).abs();
    if pa <= pb && pa <= pc {
        a
    } else if pb <= pc {
        b
    } else {
        c
    }
}

/// Scales a sample of the given depth to eight bits.
fn scale_to_grey(value: u8, depth: u8) -> u8 {
    match depth {
        1 => {
            if value != 0 {
                0xFF
            } else {
                0
            }
        }
        2 => (value as u16 * 255 / 3) as u8,
        4 => (value as u16 * 255 / 15) as u8,
        _ => value,
    }
}

/// The grey of a colour, by its luma.
fn grey_of(r: u8, g: u8, b: u8) -> u8 {
    // The usual luma weights, in integer arithmetic.
    ((u32::from(r) * 77 + u32::from(g) * 150 + u32::from(b) * 29) >> 8) as u8
}

/// Composites a colour over the white paper.
fn composite(grey: u8, alpha: u8) -> u8 {
    let alpha = u32::from(alpha);
    ((u32::from(grey) * alpha + 255 * (255 - alpha)) / 255) as u8
}

/// The grey of an eight-bit sample, scaled down to the panel's four bits.
///
/// **Rounded**, not truncated: a mid grey must land on the nearer of the
/// sixteen levels, or the whole picture comes out a little too dark.
fn to_four_bits(grey: u8) -> u8 {
    ((u32::from(grey) * 15 + 127) / 255) as u8
}

/// The standard CRC-32 (IEEE 802.3) — the PNG chunk checksum, over the
/// chunk's type and its payload.
///
/// PNG stores it after every chunk's payload, and the specification requires
/// the reader to check it: a decoder that skips those four bytes cannot tell
/// a truncated file from a complete one. The ZIP container verifies its
/// entries with the same checksum.
pub(crate) fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for byte in data {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    /// A zlib stream of one stored (uncompressed) DEFLATE block.
    ///
    /// The decoder does not care whether the data was compressed — it is
    /// the same inflate either way — and a stored block means the test
    /// needs no compressor and no binary fixture.
    fn zlib_stored(data: &[u8]) -> Vec<u8> {
        let mut out = vec![0x78u8, 0x01];
        out.push(0x01); // the final block, stored
        out.extend_from_slice(&(data.len() as u16).to_le_bytes());
        out.extend_from_slice(&(!(data.len() as u16)).to_le_bytes());
        out.extend_from_slice(data);
        out.extend_from_slice(&adler32(data).to_be_bytes());
        out
    }

    /// The zlib checksum.
    fn adler32(data: &[u8]) -> u32 {
        let mut a = 1u32;
        let mut b = 0u32;
        for byte in data {
            a = (a + u32::from(*byte)) % 65521;
            b = (b + a) % 65521;
        }
        (b << 16) | a
    }

    /// A PNG chunk.
    fn chunk(kind: &[u8; 4], payload: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
        out.extend_from_slice(kind);
        out.extend_from_slice(payload);
        let mut crc_input = kind.to_vec();
        crc_input.extend_from_slice(payload);
        out.extend_from_slice(&crc32(&crc_input).to_be_bytes());
        out
    }

    /// A greyscale PNG of the given samples, one byte per pixel, with the
    /// given filter on every scanline.
    fn png(
        width: u32,
        height: u32,
        depth: u8,
        colour: u8,
        rows: &[Vec<u8>],
        filter: u8,
    ) -> Vec<u8> {
        let mut header = Vec::new();
        header.extend_from_slice(&width.to_be_bytes());
        header.extend_from_slice(&height.to_be_bytes());
        header.push(depth);
        header.push(colour);
        header.extend_from_slice(&[0, 0, 0]); // compression, filter, interlace
        let mut raw = Vec::new();
        for row in rows {
            raw.push(filter);
            raw.extend_from_slice(row);
        }
        let mut out = Vec::new();
        out.extend_from_slice(&SIGNATURE);
        out.extend_from_slice(&chunk(b"IHDR", &header));
        out.extend_from_slice(&chunk(b"IDAT", &zlib_stored(&raw)));
        out.extend_from_slice(&chunk(b"IEND", &[]));
        out
    }

    #[test]
    fn an_eight_bit_greyscale_image_is_decoded() {
        let rows = vec![vec![0u8, 128, 255, 64], vec![255, 0, 255, 0]];
        let bytes = png(4, 2, 8, 0, &rows, 0);
        let image = decode_png(&bytes).unwrap();
        assert_eq!(image.width, 4);
        assert_eq!(image.height, 2);
        // The tones are the panel's four-bit greys: 0, 8, 15, 4.
        assert_eq!(image.tone(0, 0), Some(0));
        assert_eq!(image.tone(1, 0), Some(8));
        assert_eq!(image.tone(2, 0), Some(15));
        assert_eq!(image.tone(3, 0), Some(4));
        assert_eq!(image.tone(0, 1), Some(15));
    }

    /// Applies a PNG filter to a row — the inverse of what the decoder
    /// undoes, so the test can build a properly filtered picture.
    fn apply_filter(filter: u8, row: &[u8], previous: &[u8]) -> Vec<u8> {
        let mut out = vec![0u8; row.len()];
        for x in 0..row.len() {
            let a = if x >= 1 { row[x - 1] } else { 0 };
            let b = if previous.is_empty() { 0 } else { previous[x] };
            let c = if x >= 1 && !previous.is_empty() {
                previous[x - 1]
            } else {
                0
            };
            out[x] = match filter {
                0 => row[x],
                1 => row[x].wrapping_sub(a),
                2 => row[x].wrapping_sub(b),
                3 => row[x].wrapping_sub(((u16::from(a) + u16::from(b)) / 2) as u8),
                4 => row[x].wrapping_sub(paeth(a, b, c)),
                _ => row[x],
            };
        }
        out
    }

    #[test]
    fn every_filter_gives_the_same_picture() {
        // The same picture, encoded with each of the five filters. The
        // decoder must undo all of them to the same picture.
        let picture: Vec<Vec<u8>> = vec![vec![10, 200, 30, 250], vec![240, 20, 90, 0]];
        let mut expected = None;
        for filter in 0..5u8 {
            let mut rows = Vec::new();
            let mut previous: Vec<u8> = Vec::new();
            for row in &picture {
                rows.push(apply_filter(filter, row, &previous));
                previous = row.clone();
            }
            let bytes = png(4, 2, 8, 0, &rows, filter);
            let image = decode_png(&bytes).unwrap();
            let tones: Vec<Option<u8>> = (0..2)
                .flat_map(|y| (0..4).map(move |x| (x, y)))
                .map(|(x, y)| image.tone(x, y))
                .collect();
            match &expected {
                None => expected = Some(tones),
                Some(want) => assert_eq!(&tones, want, "filter {filter} differs"),
            }
        }
    }

    #[test]
    fn a_one_bit_greyscale_image_is_decoded() {
        // Two pixels to a byte: the high bit is the first pixel.
        let rows = vec![vec![0b1000_0000u8]];
        let bytes = png(2, 1, 1, 0, &rows, 0);
        let image = decode_png(&bytes).unwrap();
        assert_eq!(image.tone(0, 0), Some(15), "a set bit is white");
        assert_eq!(image.tone(1, 0), Some(0), "a clear bit is black");
    }

    #[test]
    fn a_four_bit_greyscale_image_is_decoded() {
        // Two samples to a byte, the high nibble first.
        let rows = vec![vec![0xF0u8]];
        let bytes = png(2, 1, 4, 0, &rows, 0);
        let image = decode_png(&bytes).unwrap();
        assert_eq!(image.tone(0, 0), Some(15));
        assert_eq!(image.tone(1, 0), Some(0));
    }

    #[test]
    fn a_truecolour_image_becomes_grey() {
        let rows = vec![vec![255u8, 0, 0, 0, 255, 0]];
        let bytes = png(2, 1, 8, 2, &rows, 0);
        let image = decode_png(&bytes).unwrap();
        // Red is dark, green is light.
        assert_eq!(image.tone(0, 0), Some(4));
        assert_eq!(image.tone(1, 0), Some(9));
    }

    #[test]
    fn a_palette_image_becomes_grey() {
        let mut out = Vec::new();
        out.extend_from_slice(&SIGNATURE);
        let mut header = Vec::new();
        header.extend_from_slice(&2u32.to_be_bytes());
        header.extend_from_slice(&1u32.to_be_bytes());
        header.extend_from_slice(&[8, 3, 0, 0, 0]);
        out.extend_from_slice(&chunk(b"IHDR", &header));
        out.extend_from_slice(&chunk(b"PLTE", &[0, 0, 0, 255, 255, 255]));
        out.extend_from_slice(&chunk(b"IDAT", &zlib_stored(&[0, 0, 1])));
        out.extend_from_slice(&chunk(b"IEND", &[]));
        let image = decode_png(&out).unwrap();
        assert_eq!(image.tone(0, 0), Some(0), "black");
        assert_eq!(image.tone(1, 0), Some(15), "white");
    }

    #[test]
    fn an_alpha_channel_is_composited_over_the_white_paper() {
        // A transparent pixel is the paper showing through, not black.
        let rows = vec![vec![0u8, 0, 0, 0, 0, 0, 0, 255]];
        let bytes = png(2, 1, 8, 6, &rows, 0);
        let image = decode_png(&bytes).unwrap();
        assert_eq!(
            image.tone(0, 0),
            Some(15),
            "a transparent pixel is the paper"
        );
        assert_eq!(image.tone(1, 0), Some(0), "an opaque black pixel is black");
    }

    #[test]
    fn a_greyscale_alpha_image_is_composited_too() {
        let rows = vec![vec![0u8, 0, 0, 255]];
        let bytes = png(2, 1, 8, 4, &rows, 0);
        let image = decode_png(&bytes).unwrap();
        assert_eq!(image.tone(0, 0), Some(15));
        assert_eq!(image.tone(1, 0), Some(0));
    }

    #[test]
    fn an_interlaced_image_is_refused_rather_than_decoded_wrongly() {
        let rows = vec![vec![0u8, 0, 0, 0]];
        let mut bytes = png(2, 1, 8, 0, &rows, 0);
        // Set the interlace method in the header.
        // The chunk's type field is followed by its payload, and the
        // interlace method is the payload's last byte.
        let payload = bytes
            .windows(4)
            .position(|w| w == b"IHDR")
            .expect("the header chunk")
            + 4;
        bytes[payload + 12] = 1;
        // The chunk's checksum covers its type and its payload, so it has to
        // be recomputed after the change. Without that the decoder — rightly —
        // refuses the file as corrupt before it ever reaches the interlace
        // flag, and the test would prove something else entirely.
        let crc = crc32(&bytes[payload - 4..payload + 13]);
        bytes[payload + 13..payload + 17].copy_from_slice(&crc.to_be_bytes());
        let err = decode_png(&bytes).unwrap_err();
        assert!(matches!(err, ParseError::Unsupported(_)), "{err:?}");
    }

    #[test]
    fn a_file_that_is_not_a_png_is_refused() {
        assert!(matches!(
            decode_png(b"not a png at all"),
            Err(ParseError::InvalidFormat(_))
        ));
    }

    #[test]
    fn a_truncated_file_is_refused_rather_than_read_out_of_bounds() {
        let rows = vec![vec![0u8, 0, 0, 0]];
        let bytes = png(2, 1, 8, 0, &rows, 0);
        for cut in 1..bytes.len() {
            let _ = decode_png(&bytes[..cut]);
        }
    }

    #[test]
    fn an_image_with_no_pixels_is_refused() {
        let rows = vec![vec![]];
        let bytes = png(0, 0, 8, 0, &rows, 0);
        assert!(matches!(
            decode_png(&bytes),
            Err(ParseError::InvalidFormat(_))
        ));
    }

    #[test]
    fn an_image_that_is_too_large_is_refused_before_the_memory_is_taken() {
        let mut header = Vec::new();
        header.extend_from_slice(&(MAX_WIDTH + 1).to_be_bytes());
        header.extend_from_slice(&10u32.to_be_bytes());
        header.extend_from_slice(&[8, 0, 0, 0, 0]);
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&SIGNATURE);
        bytes.extend_from_slice(&chunk(b"IHDR", &header));
        bytes.extend_from_slice(&chunk(b"IEND", &[]));
        let err = decode_png(&bytes).unwrap_err();
        assert!(matches!(err, ParseError::LimitExceeded { .. }), "{err:?}");
    }

    #[test]
    fn an_unknown_colour_type_is_refused() {
        let rows = vec![vec![0u8]];
        let bytes = png(1, 1, 8, 9, &rows, 0);
        assert!(matches!(
            decode_png(&bytes),
            Err(ParseError::InvalidFormat(_))
        ));
    }

    #[test]
    fn a_bit_depth_the_colour_type_does_not_allow_is_refused() {
        let rows = vec![vec![0u8]];
        let bytes = png(1, 1, 4, 2, &rows, 0);
        assert!(matches!(
            decode_png(&bytes),
            Err(ParseError::InvalidFormat(_))
        ));
    }
}
