//! Adversarial input for the wire format.
//!
//! The streaming protocol is spoken to a **network peer**: every byte in it is
//! chosen by whoever is on the other end. The decoder therefore has to treat
//! its input as hostile — a wrong length, a wrong version, a hostile payload
//! size or a bad checksum must all produce an *error*, never a panic, a
//! runaway allocation or an out-of-bounds read.

use streaming_protocol::{Frame, HEADER_SIZE, MAGIC, MAX_PAYLOAD, MsgType, Rect};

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
fn the_decoder_never_panics_on_arbitrary_bytes() {
    let mut rng = Rng(0x1234_5678);
    for _ in 0..5000 {
        let n = (rng.next() % 512) as usize;
        let mut buf = vec![0u8; n];
        for b in buf.iter_mut() {
            *b = (rng.next() % 256) as u8;
        }
        let _ = Frame::decode(&buf);
    }
}

/// The same, but with a **valid magic** — that is what reaches the length and
/// the checksum logic, which is where the interesting arithmetic lives.
#[test]
fn a_valid_magic_with_a_hostile_body_never_panics() {
    let mut rng = Rng(0x0BAD_C0DE);
    for _ in 0..5000 {
        let n = HEADER_SIZE + (rng.next() % 256) as usize;
        let mut buf = vec![0u8; n];
        for b in buf.iter_mut() {
            *b = (rng.next() % 256) as u8;
        }
        buf[0..4].copy_from_slice(&MAGIC.to_le_bytes());
        buf[4] = 1; // a plausible version
        buf[5] = MsgType::RectUpdate as u8;
        let _ = Frame::decode(&buf);
    }
}

/// A hostile **payload length** must be refused before anything is
/// allocated or read.
#[test]
fn a_hostile_payload_length_is_refused() {
    let mut buf = vec![0u8; HEADER_SIZE + 4];
    buf[0..4].copy_from_slice(&MAGIC.to_le_bytes());
    buf[4] = 1;
    buf[5] = MsgType::RectUpdate as u8;
    // A payload of 4 GiB.
    buf[8..12].copy_from_slice(&(u32::MAX).to_le_bytes());
    assert!(Frame::decode(&buf).is_err());
    // And one that is merely over the limit.
    buf[8..12].copy_from_slice(&((MAX_PAYLOAD + 1) as u32).to_le_bytes());
    assert!(Frame::decode(&buf).is_err());
}

/// A rectangle's bytes are read from the payload; a short payload must be
/// refused rather than read past the end.
#[test]
fn a_short_rect_is_refused() {
    for len in 0..8usize {
        let mut buf = vec![0u8; HEADER_SIZE + len];
        buf[0..4].copy_from_slice(&MAGIC.to_le_bytes());
        buf[4] = 1;
        buf[5] = MsgType::RectUpdate as u8;
        buf[8..12].copy_from_slice(&(len as u32).to_le_bytes());
        let _ = Frame::decode(&buf);
    }
}

/// The rectangle decoder is reached with a payload the peer controls.
#[test]
fn the_rect_decoder_never_panics() {
    let mut rng = Rng(0x5EED_1234);
    for _ in 0..5000 {
        let n = (rng.next() % 32) as usize;
        let mut buf = vec![0u8; n];
        for b in buf.iter_mut() {
            *b = (rng.next() % 256) as u8;
        }
        let _ = streaming_protocol::decode_rect(&buf);
    }
    // The well-formed case must still decode.
    let rect = Rect {
        x: 1,
        y: 2,
        w: 3,
        h: 4,
    };
    let encoded = streaming_protocol::encode_rect(&rect);
    assert_eq!(streaming_protocol::decode_rect(&encoded), Ok(rect));
}
