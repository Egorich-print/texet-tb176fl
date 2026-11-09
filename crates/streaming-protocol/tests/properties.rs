//! Property tests for the streaming protocol.
//!
//! The protocol is spoken to a **network peer**: every byte in it is chosen
//! by whoever is on the other end. A decoder that trusts its input is a
//! reader that dies on the air — with `panic = "abort"` in the release
//! profile an index-out-of-bounds is not a catchable error but a dead
//! device.
//!
//! These are *properties*, not examples. Each test states an invariant that
//! must hold for a whole class of inputs, and each one runs over a fixed set
//! of seeds so that a failure is reproducible:
//!
//! 1. **No panic** — no byte sequence can make the decoder panic, slice out
//!    of bounds, or allocate without a bound.
//! 2. **Round trip** — what the encoder writes, the decoder reads back, for
//!    every message type the protocol defines.
//! 3. **Budget** — a stream built under a byte budget stays inside it, both
//!    in the number of tiles and in the number of bytes on the wire.
//! 4. **Determinism and bounds** — the same seed gives the same bytes, the
//!    decoder is a pure function of its input, and an input of a given size
//!    is decoded in bounded time.
//!
//! ## Reproducing a failure
//!
//! Every assertion prints the seed and the case it failed on. To replay a
//! single seed on its own:
//!
//! ```text
//! STREAMING_PROPERTIES_SEED=0xDEADBEEFCAFEF00D cargo test -p streaming-protocol
//! ```
//!
//! ## What is *not* covered here
//!
//! The tile *count* budget is decided by `texet-network-core`
//! (`DisplayCapabilities::tile_rect`) and enforced by `texet-remote-render`
//! (`TileSender::send_frame`). Neither crate is reachable from this test
//! target without adding a dependency the crate does not have, so what is
//! pinned here is the protocol side of that budget — the framing arithmetic
//! and the payload cap. See `research/quality/STREAMING-PROPERTIES.md`.

use streaming_protocol::{
    Frame, HEADER_SIZE, MAGIC, MAX_PAYLOAD, MsgType, PROTOCOL_VERSION, ProtocolError, Rect,
    decode_rect, encode_rect, validate_rect,
};

/// How many cases each property runs per seed. The numbers are small on
/// purpose: the tests must stay fast enough to run on every commit, and a
/// property test that takes a minute is a property test nobody runs.
const CASES: usize = 200;

/// The fixed seeds every property runs over.
///
/// They are constants on purpose: a failure must be reproducible without
/// anybody having to remember a number. The seed is printed in the message
/// of every assertion, so a failing case can be replayed by hand.
const SEEDS: [u64; 4] = [
    0x0123_4567_89AB_CDEF,
    0xDEAD_BEEF_CAFE_F00D,
    0xA5A5_5A5A_1357_9BDF,
    0x0000_0000_0000_0001,
];

/// Every message type the protocol defines (`research/network/STREAMING-PROTOCOL-SPEC.md`).
const ALL_TYPES: [MsgType; 10] = [
    MsgType::Hello,
    MsgType::DisplayCapabilities,
    MsgType::FrameBegin,
    MsgType::RectUpdate,
    MsgType::FrameEnd,
    MsgType::RefreshHint,
    MsgType::Ack,
    MsgType::InputEvent,
    MsgType::Ping,
    MsgType::Error,
];

/// The rectangle header a tile carries on the wire: eight bytes
/// (`encode_rect`).
const RECT_HEADER: usize = 8;

/// How many screens the budget property builds per seed. The number is
/// smaller than [`CASES`] because every case builds a whole stream of tiles
/// and a device frame holds 2 KiB — a screen is hundreds of tiles.
const BUDGET_CASES: usize = 40;

/// A tiny deterministic generator (xorshift64\*).
///
/// The crate has no dependencies and the tests must not add any, so the
/// generator lives here. It is seeded explicitly, so a failure is
/// reproducible from the seed printed in the assertion message.
struct Rng(u64);

impl Rng {
    /// Creates a generator for a seed.
    fn new(seed: u64) -> Self {
        // Zero is a fixed point of xorshift; nudge it away.
        Rng(if seed == 0 {
            0x9E37_79B9_7F4A_7C15
        } else {
            seed
        })
    }

    /// The next 64 random bits.
    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// The next 32 random bits.
    fn next_u32(&mut self) -> u32 {
        (self.next_u64() >> 32) as u32
    }

    /// A number in `0..n` (`n` must not be empty).
    fn below(&mut self, n: usize) -> usize {
        assert!(n > 0, "the range must not be empty");
        (self.next_u64() % n as u64) as usize
    }

    /// `len` random bytes.
    fn bytes(&mut self, len: usize) -> Vec<u8> {
        let mut out = Vec::with_capacity(len);
        for _ in 0..len {
            out.push((self.next_u64() >> 24) as u8);
        }
        out
    }
}

/// The seeds to run over: the fixed list, or the single seed from the
/// `STREAMING_PROPERTIES_SEED` environment variable (decimal or `0x`-hex).
fn seeds() -> Vec<u64> {
    match std::env::var("STREAMING_PROPERTIES_SEED") {
        Ok(raw) => {
            let trimmed = raw.trim();
            let parsed = if let Some(hex) = trimmed.strip_prefix("0x") {
                u64::from_str_radix(hex, 16)
            } else {
                trimmed.parse::<u64>()
            };
            match parsed {
                Ok(seed) => vec![seed],
                Err(_) => panic!("STREAMING_PROPERTIES_SEED is not a number: {raw:?}"),
            }
        }
        Err(_) => SEEDS.to_vec(),
    }
}

/// A frame with a random sequence number and a random payload.
fn random_frame(rng: &mut Rng, msg_type: MsgType, payload_len: usize) -> Frame {
    Frame {
        version: PROTOCOL_VERSION,
        msg_type,
        seq: rng.next_u32(),
        payload: rng.bytes(payload_len),
    }
}

/// Splits a byte stream into the frames it holds.
///
/// The protocol crate has no stream splitter of its own — the receiver in
/// `texet-remote-render` does that job — so the test does it the way a
/// receiver must: read the declared payload length out of the header and
/// take exactly that many bytes.
fn split_stream(stream: &[u8]) -> Vec<&[u8]> {
    let mut out = Vec::new();
    let mut at = 0usize;
    while at + HEADER_SIZE + 4 <= stream.len() {
        let declared = u32::from_le_bytes([
            stream[at + 8],
            stream[at + 9],
            stream[at + 10],
            stream[at + 11],
        ]) as usize;
        let total = HEADER_SIZE + declared + 4;
        if at + total > stream.len() {
            break;
        }
        out.push(&stream[at..at + total]);
        at += total;
    }
    out
}

/// Cuts a screen into row bands whose payload fits into `payload_budget`.
///
/// The protocol crate does not know about pixel formats (that is
/// `texet-eink-core`'s business), so the test counts one byte per pixel.
/// The property under test is the framing, not the raster.
fn tile_screen(screen_w: u16, screen_h: u16, payload_budget: usize) -> Vec<Rect> {
    let room = payload_budget.saturating_sub(RECT_HEADER);
    let rows = (room / screen_w as usize).max(1).min(screen_h as usize);
    let mut tiles = Vec::new();
    let mut y = 0u16;
    while y < screen_h {
        let h = rows.min((screen_h - y) as usize) as u16;
        tiles.push(Rect {
            x: 0,
            y,
            w: screen_w,
            h,
        });
        y += h;
    }
    tiles
}

/// The payload length a buffer's header declares, if the buffer is long
/// enough to hold a header at all.
fn declared_payload_len(buf: &[u8]) -> Option<usize> {
    if buf.len() < HEADER_SIZE {
        return None;
    }
    Some(u32::from_le_bytes([buf[8], buf[9], buf[10], buf[11]]) as usize)
}

/// **Property: no byte sequence can make the decoder panic.**
///
/// The real failure this catches: `Frame::decode` reads the magic, the
/// version, the type and the length out of a buffer the *peer* controls.
/// A single missing bounds check on one of those reads is an
/// index-out-of-bounds panic on the device — and with `panic = "abort"` in
/// the release profile that is not a catchable error but a dead reader.
/// The same holds for the rectangle decoder, which reads eight bytes out of
/// a payload of a length the peer also chooses.
#[test]
fn decoding_arbitrary_bytes_never_panics() {
    for seed in seeds() {
        let mut rng = Rng::new(seed);
        for case in 0..CASES {
            let len = rng.below(1024);
            let buf = rng.bytes(len);
            // The calls must *return*. A panic inside them fails the test.
            let decoded = Frame::decode(&buf);
            let _ = decode_rect(&buf);
            // A frame the decoder accepted must be the frame the buffer
            // holds: the payload it reports is the payload the header
            // declares, and the frame decodes again.
            if let Ok(frame) = decoded {
                assert_eq!(
                    Some(frame.payload.len()),
                    declared_payload_len(&buf),
                    "seed 0x{seed:016X} case {case} len {len}: the payload the decoder reports \
                     must be the payload the header declares"
                );
                assert!(
                    Frame::decode(&frame.encode().expect("a payload within the budget encodes"))
                        .is_ok(),
                    "seed 0x{seed:016X} case {case} len {len}: a frame the decoder accepted must \
                     decode again"
                );
            }
        }
    }
}

/// **Property: a hostile payload length is refused before the buffer is
/// touched.**
///
/// The peer chooses the `payload_len` field, and that field drives every
/// length arithmetic in the decoder. The real failure this catches is a
/// decoder that slices or allocates *before* comparing the declared length
/// against `MAX_PAYLOAD`: a twenty-byte frame could then make the device
/// allocate (or read) four gigabytes — on a reader with a small heap that
/// is a denial of service delivered by a single packet.
///
/// The order matters and is checked here: an over-budget length must be
/// reported as `PayloadTooLarge` even when the buffer is far too short,
/// because the budget check comes first.
#[test]
fn a_hostile_payload_length_is_refused_before_the_buffer_is_touched() {
    for seed in seeds() {
        let mut rng = Rng::new(seed);
        for case in 0..CASES {
            let declared = match case % 4 {
                0 => MAX_PAYLOAD as u32 + 1,
                1 => u32::MAX,
                2 => rng.next_u32(),
                _ => rng.below(MAX_PAYLOAD + 1) as u32,
            };
            // A buffer that is much shorter than the declared payload.
            let mut buf = rng.bytes(HEADER_SIZE + 4);
            buf[0..4].copy_from_slice(&MAGIC.to_le_bytes());
            buf[4] = PROTOCOL_VERSION;
            buf[5] = MsgType::RectUpdate as u8;
            buf[8..12].copy_from_slice(&declared.to_le_bytes());
            let result = Frame::decode(&buf);
            if declared as usize > MAX_PAYLOAD {
                assert_eq!(
                    result,
                    Err(ProtocolError::PayloadTooLarge),
                    "seed 0x{seed:016X} case {case}: a declared payload of {declared} is over \
                     the budget of {MAX_PAYLOAD} and must be refused before the buffer is read"
                );
            } else {
                assert!(
                    result.is_err(),
                    "seed 0x{seed:016X} case {case}: a buffer of {} bytes cannot hold a \
                     declared payload of {declared}",
                    buf.len()
                );
            }
        }
    }
}

/// **Property: a truncated frame is an error, never a panic.**
///
/// The real failure this catches: a TCP stream hands the decoder a *short*
/// buffer all the time — the frame has not arrived yet. A decoder that
/// trusts `payload_len` and slices the payload out of a buffer that does
/// not hold it yet reads past the end of the buffer. Every prefix of a
/// valid frame must therefore be refused, and only the complete frame may
/// decode.
#[test]
fn decoding_a_truncated_frame_never_panics() {
    for seed in seeds() {
        let mut rng = Rng::new(seed);
        for case in 0..CASES {
            let payload_len = 1 + rng.below(128);
            let frame = random_frame(&mut rng, ALL_TYPES[case % ALL_TYPES.len()], payload_len);
            let bytes = frame.encode().expect("a payload within the budget encodes");
            for cut in 0..bytes.len() {
                let prefix = &bytes[..cut];
                assert!(
                    Frame::decode(prefix).is_err(),
                    "seed 0x{seed:016X} case {case}: a {cut}-byte prefix of a {}-byte frame \
                     must not decode",
                    bytes.len()
                );
            }
            assert_eq!(
                Frame::decode(&bytes),
                Ok(frame),
                "seed 0x{seed:016X} case {case}: the complete frame must decode"
            );
        }
    }
}

/// **Property: a corrupted frame is an error, never a panic.**
///
/// The real failure this catches: the checksum exists for exactly this
/// case — a frame whose bits were flipped on the wire. A decoder that
/// flips bits in the *header* before it has verified the checksum would
/// index with attacker-controlled values, so the whole flip space is walked
/// here: every single-bit flip and every byte-wise inversion of a valid
/// frame must be refused, and none of them may panic.
#[test]
fn decoding_a_corrupted_frame_never_panics() {
    for seed in seeds() {
        let mut rng = Rng::new(seed);
        for case in 0..50 {
            let payload_len = 1 + rng.below(64);
            let frame = random_frame(&mut rng, ALL_TYPES[case % ALL_TYPES.len()], payload_len);
            let bytes = frame.encode().expect("a payload within the budget encodes");

            // Every single-bit flip.
            for byte in 0..bytes.len() {
                for bit in 0..8u32 {
                    let mut broken = bytes.clone();
                    broken[byte] ^= 1 << bit;
                    assert!(
                        Frame::decode(&broken).is_err(),
                        "seed 0x{seed:016X} case {case}: flipping bit {bit} of byte {byte} \
                         must be caught by the checksum"
                    );
                }
            }

            // Every byte inverted.
            let mut inverted = bytes.clone();
            for byte in inverted.iter_mut() {
                *byte = !*byte;
            }
            assert!(
                Frame::decode(&inverted).is_err(),
                "seed 0x{seed:016X} case {case}: an inverted frame must be refused"
            );
        }
    }
}

/// **Property: a repeated or padded stream is an error, never a panic.**
///
/// The real failure this catches: a peer that retransmits, or a receive
/// buffer that was not cleared between messages, hands the decoder bytes it
/// has already seen. The protocol demands *exact* framing — "no trailing
/// bytes" (`research/network/STREAMING-PROTOCOL-SPEC.md`) — so a doubled
/// frame, a frame with padding and a buffer full of one repeated byte must
/// all be refused rather than half-parsed.
#[test]
fn decoding_a_repeated_stream_never_panics() {
    for seed in seeds() {
        let mut rng = Rng::new(seed);
        for case in 0..CASES {
            let payload_len = 1 + rng.below(64);
            let frame = random_frame(&mut rng, ALL_TYPES[case % ALL_TYPES.len()], payload_len);
            let bytes = frame.encode().expect("a payload within the budget encodes");

            // The same frame twice.
            let mut doubled = bytes.clone();
            doubled.extend_from_slice(&bytes);
            assert!(
                Frame::decode(&doubled).is_err(),
                "seed 0x{seed:016X} case {case}: a doubled frame must be refused"
            );

            // The frame plus padding.
            let mut padded = bytes.clone();
            let pad_len = 1 + rng.below(16);
            let padding = rng.bytes(pad_len);
            padded.extend_from_slice(&padding);
            assert!(
                Frame::decode(&padded).is_err(),
                "seed 0x{seed:016X} case {case}: a padded frame must be refused"
            );

            // One byte, repeated.
            let filler = rng.below(256) as u8;
            let repeated = vec![filler; 1 + rng.below(512)];
            assert!(
                Frame::decode(&repeated).is_err(),
                "seed 0x{seed:016X} case {case}: a buffer of repeated bytes must be refused"
            );
        }
    }
}

/// **Property: the rectangle decoder never panics and reads the first eight
/// bytes only.**
///
/// The real failure this catches: a rectangle's bytes are read out of a
/// payload whose length the peer chooses; the payload of a `RECT_UPDATE` is
/// eight bytes of coordinates *followed by* the pixels, so a decoder that
/// insists on the payload being exactly eight bytes long would refuse every
/// real tile, and a decoder that does not check the length at all would
/// read past the end of a short payload.
#[test]
fn the_rect_decoder_never_panics_and_reads_the_first_eight_bytes() {
    for seed in seeds() {
        let mut rng = Rng::new(seed);
        for case in 0..CASES {
            let len = rng.below(24);
            let buf = rng.bytes(len);
            let result = decode_rect(&buf);
            if len < RECT_HEADER {
                assert_eq!(
                    result,
                    Err(ProtocolError::Truncated),
                    "seed 0x{seed:016X} case {case}: a {len}-byte payload holds no rectangle"
                );
            } else {
                let rect = result.expect("a payload of eight bytes or more holds a rectangle");
                assert_eq!(
                    decode_rect(&buf[..RECT_HEADER]),
                    Ok(rect),
                    "seed 0x{seed:016X} case {case}: the rectangle is read from the first \
                     eight bytes only"
                );
            }
        }
    }
}

/// **Property: everything the encoder writes, the decoder reads back.**
///
/// The real failure this catches: a header field that is written but not
/// read back (or the other way round). The symptom of such a drift is
/// subtle and expensive: the link works, the checksum passes, and the
/// *sequence number* is wrong, so the receiver loses track of the order of
/// the tiles. The property covers every message type of the protocol, with
/// a random payload and a random sequence number each time, and it also
/// pins the exact size of the message on the wire: a header plus the
/// payload plus the checksum, and nothing else.
#[test]
fn every_message_type_round_trips_through_the_wire() {
    for seed in seeds() {
        let mut rng = Rng::new(seed);
        for msg_type in ALL_TYPES {
            for case in 0..CASES {
                let payload_len = rng.below(1024);
                let frame = random_frame(&mut rng, msg_type, payload_len);
                let bytes = frame.encode().expect("a payload within the budget encodes");

                assert_eq!(
                    bytes.len(),
                    HEADER_SIZE + payload_len + 4,
                    "seed 0x{seed:016X} case {case}: the message must be header + payload + \
                     checksum and nothing else"
                );

                let decoded = Frame::decode(&bytes).unwrap_or_else(|error| {
                    panic!(
                        "seed 0x{seed:016X} case {case}: the decoder refused the encoder's own \
                         output: {error:?}"
                    )
                });
                assert_eq!(
                    decoded.msg_type, frame.msg_type,
                    "seed 0x{seed:016X} case {case}: the message type must survive the wire"
                );
                assert_eq!(
                    decoded.version, frame.version,
                    "seed 0x{seed:016X} case {case}: the version must survive the wire"
                );
                assert_eq!(
                    decoded.seq, frame.seq,
                    "seed 0x{seed:016X} case {case}: the sequence number must survive the wire"
                );
                assert_eq!(
                    decoded.payload.len(),
                    frame.payload.len(),
                    "seed 0x{seed:016X} case {case}: the payload length must survive the wire"
                );
                assert!(
                    decoded.payload == frame.payload,
                    "seed 0x{seed:016X} case {case}: the payload bytes must survive the wire"
                );
            }
        }
    }
}

/// **Property: a rectangle survives the wire.**
///
/// The real failure this catches: the coordinates are written little-endian
/// by `encode_rect` and read back by `decode_rect`; a swapped pair of
/// fields (x and y, or w and h) is invisible in a single example — a
/// 10×20 rectangle still looks plausible — and only shows up on the
/// device as a picture that is rotated or stretched. The property walks
/// the whole coordinate space, including the edges where `x + w` overflows
/// a `u16`.
#[test]
fn a_rectangle_survives_the_wire() {
    for seed in seeds() {
        let mut rng = Rng::new(seed);
        for case in 0..CASES {
            let rect = Rect {
                x: rng.next_u32() as u16,
                y: rng.next_u32() as u16,
                w: rng.next_u32() as u16,
                h: rng.next_u32() as u16,
            };
            let encoded = encode_rect(&rect);
            assert_eq!(
                encoded.len(),
                RECT_HEADER,
                "seed 0x{seed:016X} case {case}: a rectangle is eight bytes on the wire"
            );
            assert_eq!(
                decode_rect(&encoded),
                Ok(rect),
                "seed 0x{seed:016X} case {case}: the rectangle must survive the wire"
            );
        }
    }
}

/// **Property: the wire form is canonical — a frame the encoder produced
/// re-encodes to the very same bytes.**
///
/// The real failure this catches: a decoder that *reconstructs* a frame
/// instead of reading it out of the buffer. The field-level round trip
/// (`every_message_type_round_trips_through_the_wire`) would not see it: the
/// fields can all be right while the bytes differ — a header field that is
/// written twice, a reserved byte that is silently zeroed, a checksum
/// computed over a different range than the one the reader verifies. That
/// is exactly the class of bug that makes a relay corrupt a frame.
#[test]
fn a_decoded_frame_re_encodes_to_the_same_bytes() {
    for seed in seeds() {
        let mut rng = Rng::new(seed);
        for case in 0..CASES {
            let payload_len = rng.below(512);
            let frame = random_frame(&mut rng, ALL_TYPES[case % ALL_TYPES.len()], payload_len);
            let bytes = frame.encode().expect("a payload within the budget encodes");
            let decoded = Frame::decode(&bytes).unwrap_or_else(|error| {
                panic!(
                    "seed 0x{seed:016X} case {case}: the decoder refused the encoder's own \
                     output: {error:?}"
                )
            });
            assert_eq!(
                decoded
                    .encode()
                    .expect("a payload within the budget encodes"),
                bytes,
                "seed 0x{seed:016X} case {case}: the wire form must be canonical — a frame that \
                 goes on the wire comes back as the same bytes"
            );
        }
    }
}

/// **Property: a stream of frames comes back frame by frame.**
///
/// The real failure this catches: the framing arithmetic. If the header
/// size, the length field or the checksum size drifts by one byte, then a
/// receiver that splits a stream by the declared length reads the *next*
/// message at the wrong offset — and every message after the first one is
/// garbage. A single frame round trip cannot see that; a stream of them
/// can.
#[test]
fn a_stream_of_frames_round_trips_frame_by_frame() {
    for seed in seeds() {
        let mut rng = Rng::new(seed);
        for case in 0..50 {
            let count = 1 + rng.below(16);
            let mut frames = Vec::new();
            let mut stream = Vec::new();
            for index in 0..count {
                let msg_type = ALL_TYPES[index % ALL_TYPES.len()];
                let payload_len = rng.below(512);
                let frame = random_frame(&mut rng, msg_type, payload_len);
                stream.extend_from_slice(
                    &frame.encode().expect("a payload within the budget encodes"),
                );
                frames.push(frame);
            }

            let chunks = split_stream(&stream);
            assert_eq!(
                chunks.len(),
                frames.len(),
                "seed 0x{seed:016X} case {case}: the stream must split into exactly the frames \
                 that went into it"
            );
            for (index, (chunk, frame)) in chunks.iter().zip(frames.iter()).enumerate() {
                let decoded = Frame::decode(chunk).unwrap_or_else(|error| {
                    panic!(
                        "seed 0x{seed:016X} case {case}: message {index} of the stream did not \
                         decode: {error:?}"
                    )
                });
                assert_eq!(
                    decoded.msg_type, frame.msg_type,
                    "seed 0x{seed:016X} case {case}: message {index} changed its type"
                );
                assert_eq!(
                    decoded.seq, frame.seq,
                    "seed 0x{seed:016X} case {case}: message {index} changed its sequence number"
                );
                assert_eq!(
                    decoded.payload, frame.payload,
                    "seed 0x{seed:016X} case {case}: message {index} changed its payload"
                );
            }
        }
    }
}

/// **Property: a payload at or below the budget survives the wire.**
///
/// The real failure this catches: the budget is `MAX_PAYLOAD` (256 KiB) and
/// the decoder enforces it. A decoder that silently *truncates* an
/// over-budget payload instead of refusing it would hand the compositor a
/// half-tile — a picture that is wrong in a way nobody notices until a
/// reader shows a page with a stripe of garbage in it. The property walks
/// the whole range up to the budget and checks that every size survives
/// the wire, with the exact message size on the wire.
#[test]
fn a_payload_at_or_below_the_budget_survives_the_wire() {
    let sizes = [
        0usize,
        1,
        255,
        256,
        4095,
        4096,
        65535,
        MAX_PAYLOAD - 1,
        MAX_PAYLOAD,
    ];
    for seed in seeds() {
        let mut rng = Rng::new(seed);
        for size in sizes {
            let frame = random_frame(&mut rng, MsgType::RectUpdate, size);
            let bytes = frame.encode().expect("a payload within the budget encodes");
            assert_eq!(
                bytes.len(),
                HEADER_SIZE + size + 4,
                "seed 0x{seed:016X}: a {size}-byte payload must produce a message of exactly \
                 header + payload + checksum"
            );
            assert!(
                bytes.len() <= HEADER_SIZE + MAX_PAYLOAD + 4,
                "seed 0x{seed:016X}: a {size}-byte payload must not grow past the budget"
            );
            let decoded = Frame::decode(&bytes).unwrap_or_else(|error| {
                panic!(
                    "seed 0x{seed:016X}: a {size}-byte payload is within the budget and must \
                     decode: {error:?}"
                )
            });
            assert_eq!(
                decoded.payload.len(),
                size,
                "seed 0x{seed:016X}: a {size}-byte payload must come back whole"
            );
        }
    }
}

/// **Property: the budget is enforced on the decoder, not only on the
/// sender.**
///
/// The real failure this catches: the budget is checked in one place only.
/// If the check were missing on the decode side, a peer could push a
/// payload of any size into the reader and the device would allocate it —
/// the sender's own clamp (`texet-remote-render`) protects nothing when
/// the peer is the one talking. The property builds a message whose
/// *declared* length is over the cap and checks that the decoder refuses
/// it with `PayloadTooLarge`.
#[test]
fn an_over_budget_payload_is_refused_by_the_decoder() {
    for seed in seeds() {
        let mut rng = Rng::new(seed);
        for case in 0..CASES {
            let over = MAX_PAYLOAD + 1 + rng.below(4096);
            let mut buf = rng.bytes(HEADER_SIZE + 4);
            buf[0..4].copy_from_slice(&MAGIC.to_le_bytes());
            buf[4] = PROTOCOL_VERSION;
            buf[5] = MsgType::RectUpdate as u8;
            buf[8..12].copy_from_slice(&(over as u32).to_le_bytes());
            assert_eq!(
                Frame::decode(&buf),
                Err(ProtocolError::PayloadTooLarge),
                "seed 0x{seed:016X} case {case}: a declared payload of {over} is over the \
                 budget of {MAX_PAYLOAD} and must be refused"
            );
        }
    }
}

/// **Property: a stream built under a byte budget stays inside it — in the
/// number of tiles and in the number of bytes on the wire.**
///
/// The real failure this catches: the budget arithmetic. A tile's payload
/// is the eight-byte rectangle header plus the tile's rows, and the wire
/// cost of a tile is the payload plus the protocol's own twenty bytes. Get
/// either of them wrong — forget the rectangle header, forget the
/// checksum, count the last tile of a screen twice — and the stream
/// overruns the budget it was built for, which on the device means a frame
/// the network layer refuses to send (`MAX_FRAME`) and a picture that
/// never arrives.
///
/// The tile *cutting* itself is not the protocol crate's business — it
/// lives in `texet-network-core` (`DisplayCapabilities::tile_rect`) — so
/// the test cuts the screen itself and pins what the protocol crate owns:
/// the framing, the exact wire size, and the crate's own `validate_rect`
/// check on every tile.
#[test]
fn a_stream_built_under_a_byte_budget_stays_inside_it() {
    for seed in seeds() {
        let mut rng = Rng::new(seed);
        for case in 0..BUDGET_CASES {
            // The budget of a device frame minus the protocol's own overhead
            // (`research/unknown-aspects/REMOTE-RENDER-DEEP.md`).
            let budget = 64 + rng.below(2028 - 64);
            // The tile width is bounded by the budget: a tile that does not
            // fit is *refused* by the sender (`texet-remote-render`,
            // `TileSender::send_frame`), and that refusal is not reachable
            // from this crate — so the test only builds tiles that can be
            // sent at all.
            let screen_w = 1 + rng.below(budget - RECT_HEADER) as u16;
            let screen_h = 1 + rng.below(200) as u16;
            let tiles = tile_screen(screen_w, screen_h, budget);

            let mut stream = Vec::new();
            let mut payload_total = 0usize;
            for (index, tile) in tiles.iter().enumerate() {
                let payload_len = RECT_HEADER + tile.h as usize * screen_w as usize;
                assert!(
                    payload_len <= budget,
                    "seed 0x{seed:016X} case {case}: tile {index} carries {payload_len} bytes, \
                     the budget is {budget}"
                );
                let mut payload = vec![0u8; payload_len];
                payload[..RECT_HEADER].copy_from_slice(&encode_rect(tile));
                let frame = Frame {
                    version: PROTOCOL_VERSION,
                    msg_type: MsgType::RectUpdate,
                    seq: index as u32,
                    payload,
                };
                let bytes = frame.encode().expect("a payload within the budget encodes");
                assert!(
                    bytes.len() <= HEADER_SIZE + budget + 4,
                    "seed 0x{seed:016X} case {case}: tile {index} is {} bytes on the wire, the \
                     budget allows {}",
                    bytes.len(),
                    HEADER_SIZE + budget + 4
                );
                payload_total += payload_len;
                stream.extend_from_slice(&bytes);
            }

            // The wire size is exactly the tiles plus the framing — no hidden
            // overhead, no double counting.
            assert_eq!(
                stream.len(),
                payload_total + tiles.len() * (HEADER_SIZE + 4),
                "seed 0x{seed:016X} case {case}: the wire size must be the payloads plus the \
                 framing"
            );

            // Every tile is inside the screen, as the crate's own check says.
            for (index, tile) in tiles.iter().enumerate() {
                assert!(
                    validate_rect(tile, screen_w, screen_h),
                    "seed 0x{seed:016X} case {case}: tile {index} must be inside the screen"
                );
            }

            // The tiles cover the screen exactly once: no gap, no overlap.
            let covered: usize = tiles
                .iter()
                .map(|tile| tile.w as usize * tile.h as usize)
                .sum();
            assert_eq!(
                covered,
                screen_w as usize * screen_h as usize,
                "seed 0x{seed:016X} case {case}: the tiles must cover the screen exactly once"
            );

            // And the stream reads back as the same tiles.
            let chunks = split_stream(&stream);
            assert_eq!(
                chunks.len(),
                tiles.len(),
                "seed 0x{seed:016X} case {case}: the stream must hold every tile"
            );
            for (index, chunk) in chunks.iter().enumerate() {
                let decoded = Frame::decode(chunk).unwrap_or_else(|error| {
                    panic!("seed 0x{seed:016X} case {case}: tile {index} did not decode: {error:?}")
                });
                let rect = decode_rect(&decoded.payload[..RECT_HEADER]).unwrap_or_else(|error| {
                    panic!(
                        "seed 0x{seed:016X} case {case}: the rectangle of tile {index} did not \
                         decode: {error:?}"
                    )
                });
                assert_eq!(
                    rect, tiles[index],
                    "seed 0x{seed:016X} case {case}: tile {index} changed on the wire"
                );
            }
        }
    }
}

/// **Property: the rectangle check matches its own definition and never
/// overflows.**
///
/// The real failure this catches: `validate_rect` is the crate's answer to
/// the spec's "rect within screen and non-zero". Two ways it can go wrong:
/// it can disagree with the definition it implements (a rectangle that
/// reaches past the edge is accepted), and it can overflow — `x + w` in
/// `u16` wraps around, so a rectangle at x = 60 000 with a width of
/// 60 000 would wrap to 54 464 and *look* like it fits a 65 535-wide
/// screen. The crate does the arithmetic in `u32`, and this property is
/// what keeps it that way.
#[test]
fn the_rectangle_check_matches_its_definition_and_never_overflows() {
    for seed in seeds() {
        let mut rng = Rng::new(seed);
        for case in 0..CASES {
            let rect = Rect {
                x: rng.next_u32() as u16,
                y: rng.next_u32() as u16,
                w: rng.next_u32() as u16,
                h: rng.next_u32() as u16,
            };
            let screen_w = rng.below(1200) as u16;
            let screen_h = rng.below(1200) as u16;
            let expected = rect.w != 0
                && rect.h != 0
                && u32::from(rect.x) + u32::from(rect.w) <= u32::from(screen_w)
                && u32::from(rect.y) + u32::from(rect.h) <= u32::from(screen_h);
            assert_eq!(
                validate_rect(&rect, screen_w, screen_h),
                expected,
                "seed 0x{seed:016X} case {case}: the rectangle check must match its definition"
            );
        }
    }

    // The overflow case, spelled out: `x + w` wraps in `u16`, and the check
    // must still refuse the rectangle.
    let wrapping = Rect {
        x: 60_000,
        y: 0,
        w: 60_000,
        h: 1,
    };
    assert!(
        !validate_rect(&wrapping, u16::MAX, 100),
        "a rectangle that wraps around in u16 must not be accepted"
    );
}

/// **Property: the same seed gives the same bytes.**
///
/// The real failure this catches: an encoder that is not deterministic — a
/// CRC table built from uninitialised memory, a payload length that depends
/// on the allocator, an address-dependent hash. Such a drift is invisible
/// in a single example and fatal for a protocol: the sender's checksum
/// would not match the receiver's, and the link would drop every frame.
#[test]
fn the_same_seed_gives_the_same_bytes() {
    for seed in seeds() {
        let first = build_stream(seed);
        let second = build_stream(seed);
        assert_eq!(
            first, second,
            "seed 0x{seed:016X}: the same seed must give the same bytes on the wire"
        );
        // The generator must not be degenerate, or the test above proves
        // nothing.
        let other = build_stream(seed ^ 0xFFFF_FFFF_FFFF_FFFF);
        assert_ne!(
            first, other,
            "seed 0x{seed:016X}: a different seed must give different bytes"
        );
    }
}

/// **Property: decoding is a pure function of its input.**
///
/// The real failure this catches: a decoder that mutates the caller's
/// buffer (the receiver's reassembly buffer is reused, so a decoder that
/// writes into it corrupts the bytes that follow), and a decoder that
/// carries state between calls (a CRC accumulator left over from the
/// previous message — the classic bug in a hand-written checksum).
#[test]
fn decoding_is_a_pure_function_of_its_input() {
    for seed in seeds() {
        let mut rng = Rng::new(seed);
        for case in 0..CASES {
            let first_len = 1 + rng.below(256);
            let first = random_frame(&mut rng, ALL_TYPES[case % ALL_TYPES.len()], first_len);
            let second_len = 1 + rng.below(256);
            let second = random_frame(&mut rng, ALL_TYPES[case % ALL_TYPES.len()], second_len);
            let first_bytes = first.encode().expect("a payload within the budget encodes");
            let second_bytes = second
                .encode()
                .expect("a payload within the budget encodes");

            // The same bytes decode to the same thing, twice.
            let one = Frame::decode(&first_bytes);
            let two = Frame::decode(&first_bytes);
            assert_eq!(
                one, two,
                "seed 0x{seed:016X} case {case}: decoding must not depend on what was decoded \
                 before"
            );

            // Decoding another frame in between changes nothing.
            let _ = Frame::decode(&second_bytes);
            let three = Frame::decode(&first_bytes);
            assert_eq!(
                one, three,
                "seed 0x{seed:016X} case {case}: decoding another frame must not change the \
                 result"
            );

            // The caller's buffer is left alone.
            let buffer = first_bytes.clone();
            let before = buffer.clone();
            let _ = Frame::decode(&buffer);
            assert_eq!(
                buffer, before,
                "seed 0x{seed:016X} case {case}: the decoder must not write into the caller's \
                 buffer"
            );
        }
    }
}

/// **Property: an input of a given size is decoded in bounded time.**
///
/// The real failure this catches: a decoder that does not terminate — a
/// retry loop that never advances, a length that is re-read after every
/// byte. On the device that is not a slow link but a reader that stops
/// answering. The bound here is deliberately generous (the work below
/// takes milliseconds): the point is that the call *returns*, not that it
/// is fast. The sizes and the iteration counts are fixed inside the test,
/// so the work is bounded by construction.
#[test]
fn an_input_of_a_given_size_is_decoded_in_bounded_time() {
    const SIZE: usize = 1 << 20;
    const ROUNDS: usize = 20_000;
    const LIMIT: std::time::Duration = std::time::Duration::from_secs(30);

    // One large buffer.
    let big = vec![0xA5u8; SIZE];
    let start = std::time::Instant::now();
    let result = Frame::decode(&big);
    let elapsed = start.elapsed();
    assert!(
        result.is_err(),
        "a buffer of {SIZE} bytes that is not a frame must be refused"
    );
    assert!(
        elapsed < LIMIT,
        "decoding {SIZE} bytes took {elapsed:?}, the limit is {LIMIT:?}"
    );

    // Many small buffers.
    let small = vec![0x5Au8; 64];
    let start = std::time::Instant::now();
    for _ in 0..ROUNDS {
        let _ = Frame::decode(&small);
    }
    let elapsed = start.elapsed();
    assert!(
        elapsed < LIMIT,
        "decoding {ROUNDS} small buffers took {elapsed:?}, the limit is {LIMIT:?}"
    );
}

/// Builds the bytes of a small stream from a seed — the deterministic
/// witness of the determinism property.
fn build_stream(seed: u64) -> Vec<u8> {
    let mut rng = Rng::new(seed);
    let mut out = Vec::new();
    for index in 0..8 {
        let payload_len = rng.below(256);
        let frame = random_frame(&mut rng, ALL_TYPES[index % ALL_TYPES.len()], payload_len);
        out.extend_from_slice(&frame.encode().expect("a payload within the budget encodes"));
    }
    out
}

/// **Known finding F-1 — the encoder does not enforce the byte budget.**
///
/// The encoder must not produce a frame that its own decoder refuses: the
/// byte budget is enforced on the way **out** as well as on the way in.
///
/// This test used to fail (it was `#[ignore]`d as finding F-1): `encode()`
/// wrote the payload length into the header without looking at it, so a
/// payload over the budget produced a frame the peer would reject. The
/// encoder now refuses it — the finding is closed, and the test says so.
#[test]
fn an_encoded_frame_is_always_decodable() {
    let frame = Frame {
        version: PROTOCOL_VERSION,
        msg_type: MsgType::RectUpdate,
        seq: 1,
        payload: vec![0u8; MAX_PAYLOAD + 1],
    };
    assert_eq!(
        frame.encode().unwrap_err(),
        ProtocolError::PayloadTooLarge,
        "an over-budget payload must be refused by the encoder, not encoded and dropped later"
    );

    // ...and what the encoder accepts, the decoder accepts.
    let frame = Frame {
        version: PROTOCOL_VERSION,
        msg_type: MsgType::RectUpdate,
        seq: 1,
        payload: vec![0u8; MAX_PAYLOAD],
    };
    let bytes = frame
        .encode()
        .expect("a payload exactly at the budget encodes");
    assert!(Frame::decode(&bytes).is_ok());
}
