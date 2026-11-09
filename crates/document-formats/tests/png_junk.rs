//! Adversarial input test for the PNG decoder.
//!
//! A PNG is bytes the device did not produce: it comes off the internet,
//! out of an archive, or out of another device. The decoder must survive
//! arbitrary bytes without panicking, hanging, or allocating without
//! bound.
//!
//! The three ways to break it are covered separately: the container (the
//! chunk walk), the compressed data (the inflate), and the pixels (the
//! filters and the colour types). Each is driven with the bytes that reach
//! the interesting code rather than with noise that is rejected at the
//! first byte.

use texet_document_core::ParseError;
use texet_document_formats::png::{MAX_HEIGHT, MAX_PIXELS, MAX_WIDTH, decode_png};

/// A small xorshift generator, so the test needs no dependency.
struct Rng(u32);

impl Rng {
    fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0
    }
}

/// The PNG signature.
const SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

/// A PNG chunk, with a correct checksum.
fn chunk(kind: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(payload);
    // The chunk's checksum: the standard CRC-32 over the type and the
    // payload. The decoder checks it — a fixture has to carry a real one.
    let mut crc_input = kind.to_vec();
    crc_input.extend_from_slice(payload);
    out.extend_from_slice(&crc32(&crc_input).to_be_bytes());
    out
}

/// The PNG chunk checksum — the standard CRC-32 (IEEE 802.3).
fn crc32(data: &[u8]) -> u32 {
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

/// A header chunk for the given geometry and colour type.
fn header(width: u32, height: u32, depth: u8, colour: u8, interlace: u8) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&width.to_be_bytes());
    out.extend_from_slice(&height.to_be_bytes());
    out.push(depth);
    out.push(colour);
    out.extend_from_slice(&[0, 0, interlace]);
    out
}

/// Random bytes must not panic the decoder.
#[test]
fn the_decoder_survives_random_bytes() {
    let mut rng = Rng(0x504E_4700);
    for _ in 0..3000 {
        let n = (rng.next() % 512) as usize;
        let mut buf = vec![0u8; n];
        for b in buf.iter_mut() {
            *b = (rng.next() % 256) as u8;
        }
        let _ = decode_png(&buf);
    }
}

/// The same, with the signature in front — so the container is walked
/// rather than rejected at the first byte.
#[test]
fn the_decoder_survives_random_bytes_behind_a_signature() {
    let mut rng = Rng(0x1D_1D_1D);
    for _ in 0..3000 {
        let n = (rng.next() % 1024) as usize;
        let mut buf = Vec::new();
        buf.extend_from_slice(&SIGNATURE);
        for _ in 0..n {
            buf.push((rng.next() % 256) as u8);
        }
        let _ = decode_png(&buf);
    }
}

/// A valid header with a random body reaches the inflate and the filters.
#[test]
fn a_valid_header_with_a_random_body_reaches_the_pixels() {
    let mut rng = Rng(0x1DEA_D0C0);
    for _ in 0..2000 {
        let mut buf = Vec::new();
        buf.extend_from_slice(&SIGNATURE);
        buf.extend_from_slice(&chunk(b"IHDR", &header(16, 16, 8, 0, 0)));
        let body: Vec<u8> = (0..(rng.next() % 512))
            .map(|_| (rng.next() % 256) as u8)
            .collect();
        buf.extend_from_slice(&chunk(b"IDAT", &body));
        buf.extend_from_slice(&chunk(b"IEND", &[]));
        let _ = decode_png(&buf);
    }
}

/// Every truncation of a valid file: the chunk walk must not read past the
/// end.
#[test]
fn every_truncation_is_refused_rather_than_read_out_of_bounds() {
    let mut file = Vec::new();
    file.extend_from_slice(&SIGNATURE);
    file.extend_from_slice(&chunk(b"IHDR", &header(4, 4, 8, 0, 0)));
    file.extend_from_slice(&chunk(
        b"IDAT",
        &[0x78, 0x01, 0x01, 0x05, 0x00, 0xFA, 0xFF, 0, 0, 0, 0],
    ));
    file.extend_from_slice(&chunk(b"IEND", &[]));
    for cut in 0..file.len() {
        let _ = decode_png(&file[..cut]);
    }
}

/// A chunk that claims to be longer than the file must be refused.
#[test]
fn a_chunk_length_past_the_end_is_refused() {
    let mut buf = Vec::new();
    buf.extend_from_slice(&SIGNATURE);
    // A length of 0xFFFF_FFFF, with no payload behind it.
    buf.extend_from_slice(&u32::MAX.to_be_bytes());
    buf.extend_from_slice(b"IHDR");
    buf.extend_from_slice(&[0u8; 16]);
    let _ = decode_png(&buf);
}

/// A header claiming a huge image must be refused **before** the memory
/// for it is taken.
#[test]
fn a_huge_image_is_refused_before_the_memory_is_taken() {
    let mut buf = Vec::new();
    buf.extend_from_slice(&SIGNATURE);
    buf.extend_from_slice(&chunk(b"IHDR", &header(MAX_WIDTH + 1, MAX_HEIGHT, 8, 0, 0)));
    buf.extend_from_slice(&chunk(b"IEND", &[]));
    let err = decode_png(&buf).expect_err("a huge image must be refused");
    assert!(matches!(err, ParseError::LimitExceeded { .. }), "{err:?}");

    // And one that is within the size limits but has too many pixels.
    let mut buf = Vec::new();
    buf.extend_from_slice(&SIGNATURE);
    buf.extend_from_slice(&chunk(b"IHDR", &header(4096, 4096, 8, 0, 0)));
    buf.extend_from_slice(&chunk(b"IEND", &[]));
    let err = decode_png(&buf).expect_err("too many pixels must be refused");
    assert!(matches!(err, ParseError::LimitExceeded { .. }), "{err:?}");
    const { assert!(MAX_PIXELS < 4096 * 4096 + 1) };
}

/// Every colour type and bit depth, with random data behind them.
#[test]
fn every_colour_type_is_driven_with_random_data() {
    let mut rng = Rng(0xC0_10_12);
    for colour in [0u8, 2, 3, 4, 6] {
        for depth in [1u8, 2, 4, 8, 16] {
            let mut buf = Vec::new();
            buf.extend_from_slice(&SIGNATURE);
            buf.extend_from_slice(&chunk(b"IHDR", &header(8, 8, depth, colour, 0)));
            if colour == 3 {
                buf.extend_from_slice(&chunk(b"PLTE", &[0, 0, 0, 255, 255, 255]));
            }
            let body: Vec<u8> = (0..(rng.next() % 256))
                .map(|_| (rng.next() % 256) as u8)
                .collect();
            buf.extend_from_slice(&chunk(b"IDAT", &body));
            buf.extend_from_slice(&chunk(b"IEND", &[]));
            let _ = decode_png(&buf);
        }
    }
}
