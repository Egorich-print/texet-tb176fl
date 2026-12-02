//! Covers: a book's own picture, scaled to what a library row can hold.
//!
//! The parsers carry a cover as **bytes** (`DocumentModel::cover`), not as
//! pixels: a library decides how big a cover is drawn, and an application that
//! never draws one should not pay for a decoder. This module is the library's
//! decision — one row's height, 4:3 portrait, four bits per pixel, packed
//! exactly the way the panel packs its own pixels.

use alloc::vec::Vec;

use texet_common::Dimensions;
use texet_document_core::{DocumentModel, FixedContent};
use texet_document_formats::{Format, parse_model};

/// The width a cover is scaled to.
pub const COVER_WIDTH: u32 = 45;
/// The height a cover is scaled to: one library row's content, which is the
/// row height less its gap (64 - 2 = 62).
pub const COVER_HEIGHT: u32 = 60;

/// A cover, four bits per pixel, two pixels to a byte, low nibble first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cover {
    /// The cover's width in pixels.
    pub width: u32,
    /// The cover's height in pixels.
    pub height: u32,
    /// The tones, packed as the panel packs them.
    pub pixels: Vec<u8>,
}

impl Cover {
    /// The tone at a pixel, 0 to 15.
    pub fn tone(&self, x: u32, y: u32) -> u8 {
        if x >= self.width || y >= self.height {
            return 0;
        }
        let index = (y * self.width + x) as usize;
        let byte = self.pixels.get(index / 2).copied().unwrap_or(0);
        if index.is_multiple_of(2) {
            byte & 0x0F
        } else {
            byte >> 4
        }
    }
}

/// Decodes a cover image and scales it to one library row.
///
/// `None` means the bytes are not an image this reader decodes, or the image
/// is too large for the parser's bounds — a book with no usable cover, which
/// the library draws as a plain row.
pub fn thumbnail(bytes: &[u8]) -> Option<Cover> {
    let format = image_format(bytes)?;
    let model = parse_model(bytes, format).ok()?;
    let DocumentModel::Fixed(document) = &model else {
        return None;
    };
    let page = document.pages.first()?;
    let FixedContent::Image(pixels) = &page.content else {
        return None;
    };
    scale(page.dims, pixels)
}

/// The format an image's own first bytes name.
fn image_format(bytes: &[u8]) -> Option<Format> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        Some(Format::Png)
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some(Format::Jpeg)
    } else {
        None
    }
}

/// Box-scales a four-bit image to the cover's size.
///
/// Each destination pixel is the average of the source pixels it covers; a
/// destination pixel that covers none takes the nearest source pixel, so a
/// cover smaller than the row is enlarged rather than left blank.
fn scale(source: Dimensions, pixels: &[u8]) -> Option<Cover> {
    if source.width == 0 || source.height == 0 {
        return None;
    }
    let mut out = Vec::with_capacity((COVER_WIDTH * COVER_HEIGHT) as usize / 2 + 1);
    let mut pending: Option<u8> = None;
    for y in 0..COVER_HEIGHT {
        for x in 0..COVER_WIDTH {
            let x0 = (x * source.width / COVER_WIDTH).min(source.width - 1);
            let x1 = (((x + 1) * source.width) / COVER_WIDTH).max(x0 + 1);
            let y0 = (y * source.height / COVER_HEIGHT).min(source.height - 1);
            let y1 = (((y + 1) * source.height) / COVER_HEIGHT).max(y0 + 1);
            let mut sum = 0u32;
            let mut count = 0u32;
            for sy in y0..y1.min(source.height) {
                for sx in x0..x1.min(source.width) {
                    sum += u32::from(tone_at(source.width, pixels, sx, sy));
                    count += 1;
                }
            }
            // The box always holds at least one source pixel (the ranges are
            // clamped to a non-empty span), so the division is safe; the max
            // is what says so without a branch.
            let count = count.max(1);
            let value = ((sum + count / 2) / count) as u8;
            match pending {
                None => pending = Some(value),
                Some(low) => {
                    out.push(low | (value << 4));
                    pending = None;
                }
            }
        }
    }
    if let Some(low) = pending {
        out.push(low);
    }
    Some(Cover {
        width: COVER_WIDTH,
        height: COVER_HEIGHT,
        pixels: out,
    })
}

fn tone_at(width: u32, pixels: &[u8], x: u32, y: u32) -> u8 {
    let index = (y * width + x) as usize;
    let byte = pixels.get(index / 2).copied().unwrap_or(0);
    if index.is_multiple_of(2) {
        byte & 0x0F
    } else {
        byte >> 4
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    /// A photograph the repository already carries as a fixture.
    const PHOTO: &[u8] = include_bytes!("../../../tests/fixtures/photo.jpg");

    #[test]
    fn a_photograph_becomes_a_cover_of_the_rows_size() {
        let cover = thumbnail(PHOTO).expect("the fixture decodes");
        assert_eq!(cover.width, COVER_WIDTH);
        assert_eq!(cover.height, COVER_HEIGHT);
        assert_eq!(
            cover.pixels.len(),
            (COVER_WIDTH * COVER_HEIGHT / 2) as usize
        );
        // A photograph is not one flat tone: the cover must carry contrast.
        let first = cover.tone(0, 0);
        let varied = (0..cover.width)
            .flat_map(|x| (0..cover.height).map(move |y| (x, y)))
            .any(|(x, y)| cover.tone(x, y) != first);
        assert!(varied, "the scaled cover is a single tone");
    }

    #[test]
    fn bytes_that_are_not_an_image_have_no_cover() {
        assert!(thumbnail(b"not an image at all").is_none());
        // A text file that begins with something image-like but is not.
        assert!(thumbnail(b"\x89PNG\r\n\x1a\nnot really").is_none());
    }

    #[test]
    fn a_source_smaller_than_the_row_is_enlarged_not_left_blank() {
        // A 2x2 image: black, white, white, black, packed low nibble first.
        let pixels = vec![0xF0, 0x0F];
        let cover = scale(Dimensions::new(2, 2), &pixels).expect("scales");
        let corner = cover.tone(0, 0);
        let other = cover.tone(COVER_WIDTH - 1, 0);
        assert_ne!(corner, other, "the two columns of the source are kept");
        assert!(cover.pixels.iter().any(|byte| *byte != 0));
    }
}
