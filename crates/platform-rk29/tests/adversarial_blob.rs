//! Adversarial input for the vendor waveform container.
//!
//! The container is parsed from the device's own flash — a file the vendor
//! wrote, read through a NAND whose contents can be corrupted, and (on the
//! reference blob) downloaded from a third party. The parser must therefore
//! refuse anything it does not understand *and* must never panic, hang or
//! allocate without bound on a malformed blob.

use texet_platform_rk29::waveform::WaveformBlob;

/// A deterministic byte generator, so a failure is reproducible.
struct Rng(u32);

impl Rng {
    fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0
    }
}

#[test]
fn the_container_parser_never_panics_on_arbitrary_bytes() {
    let mut rng = Rng(0x1234_5678);
    for _ in 0..2000 {
        let n = (rng.next() % 4096) as usize;
        let mut buf = vec![0u8; n];
        for b in buf.iter_mut() {
            *b = (rng.next() % 256) as u8;
        }
        let _ = WaveformBlob::parse(&buf);
    }
}

/// The same, but with a **valid container magic** — that is what reaches the
/// length and CRC logic.
#[test]
fn a_valid_magic_with_a_hostile_body_never_panics() {
    let mut rng = Rng(0x0BAD_C0DE);
    for _ in 0..2000 {
        let n = 64 + (rng.next() % 4096) as usize;
        let mut buf = vec![0u8; n];
        for b in buf.iter_mut() {
            *b = (rng.next() % 256) as u8;
        }
        // "rkf:v" — the Rockchip container magic, five bytes at offset 8.
        buf[8..13].copy_from_slice(b"rkf:v");
        let _ = WaveformBlob::parse(&buf);
    }
}

/// A blob whose header claims a huge size must be refused without being
/// read past the end of the buffer.
#[test]
fn a_hostile_size_field_is_refused() {
    let mut buf = vec![0u8; 64];
    buf[8..13].copy_from_slice(b"rkf:v");
    // A claimed size of 4 GiB in a 64-byte buffer.
    buf[0..4].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(WaveformBlob::parse(&buf).is_none());
}
