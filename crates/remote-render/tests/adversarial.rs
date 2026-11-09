//! Adversarial input for the remote-render receiver.
//!
//! The receiver reads bytes from a network peer and assembles them into a
//! frame. Everything it reads is chosen by whoever is on the other end: the
//! tile rectangle, the tile's pixels and the order the tiles arrive in. It
//! must report an error, never panic and never build a frame out of tiles
//! that do not cover it.

use streaming_protocol::{Frame as ProtocolFrame, MsgType, PROTOCOL_VERSION, Rect, encode_rect};
use texet_remote_render::TileReceiver;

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

/// Builds a rectangle update message with a hostile rectangle and payload.
fn rect_update(rect: Rect, rows: &[u8]) -> Vec<u8> {
    let mut payload = Vec::new();
    payload.extend_from_slice(&encode_rect(&rect));
    payload.extend_from_slice(rows);
    ProtocolFrame {
        version: PROTOCOL_VERSION,
        msg_type: MsgType::RectUpdate,
        seq: 0,
        payload,
    }
    .encode()
    .expect("a small frame encodes")
}

#[test]
fn the_receiver_never_panics_on_arbitrary_bytes() {
    let mut rng = Rng(0x1234_5678);
    for _ in 0..5000 {
        let n = (rng.next() % 512) as usize;
        let mut buf = vec![0u8; n];
        for b in buf.iter_mut() {
            *b = (rng.next() % 256) as u8;
        }
        let mut receiver = TileReceiver::new();
        receiver.feed(&buf);
        let _ = receiver.drain();
        let _ = receiver.assemble(
            texet_common::Dimensions::new(8, 8),
            texet_eink_core::PixelFormat::Gray4,
        );
    }
}

/// A tile that claims to lie outside the frame must be refused.
#[test]
fn a_tile_outside_the_frame_is_refused() {
    let bytes = rect_update(
        Rect {
            x: 100,
            y: 100,
            w: 4,
            h: 4,
        },
        &[0u8; 8],
    );
    let mut receiver = TileReceiver::new();
    receiver.feed(&bytes);
    receiver.drain().expect("the update parses");
    assert!(
        receiver
            .assemble(
                texet_common::Dimensions::new(8, 8),
                texet_eink_core::PixelFormat::Gray4
            )
            .is_err()
    );
}

/// A tile whose pixel count does not match its rectangle must be refused.
#[test]
fn a_tile_with_the_wrong_number_of_bytes_is_refused() {
    let bytes = rect_update(
        Rect {
            x: 0,
            y: 0,
            w: 4,
            h: 4,
        },
        &[0u8; 3],
    );
    let mut receiver = TileReceiver::new();
    receiver.feed(&bytes);
    receiver.drain().expect("the update parses");
    assert!(
        receiver
            .assemble(
                texet_common::Dimensions::new(8, 8),
                texet_eink_core::PixelFormat::Gray4
            )
            .is_err()
    );
}

/// A frame with a hole in it is not a frame.
#[test]
fn a_frame_with_a_hole_is_refused() {
    let mut receiver = TileReceiver::new();
    receiver.feed(&rect_update(
        Rect {
            x: 0,
            y: 0,
            w: 4,
            h: 4,
        },
        &[0u8; 8],
    ));
    receiver.drain().expect("the update parses");
    assert!(
        receiver
            .assemble(
                texet_common::Dimensions::new(8, 8),
                texet_eink_core::PixelFormat::Gray4
            )
            .is_err()
    );
}
