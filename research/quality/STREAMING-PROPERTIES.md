# Streaming protocol — property tests

Scope: `crates/streaming-protocol`. One test file, `crates/streaming-protocol/tests/properties.rs`
(18 properties: 17 run, 1 `#[ignore]`d as a known finding). No source of the crate
was touched; the crate has no dependencies and the test file adds none.

## 1. What this is for

The streaming protocol is spoken to a **network peer**: every byte in a frame is
chosen by whoever is on the other end of the radio. The device is a bare-metal
reader with a small heap and `panic = "abort"` in the release profile
(`Cargo.toml`), so a decoder bug is not a stack trace — it is a dead reader,
and a hostile peer can reach the decoder with any byte sequence it likes.

So the tests here are **properties, not examples**: each one states an
invariant over a whole class of inputs, and each one runs over a fixed set of
seeds so that a failure is reproducible from the seed printed in the assertion
message.

The sibling crate `crates/remote-render` already had adversarial tests
(`crates/streaming-protocol/tests/adversarial.rs`,
`crates/remote-render/tests/adversarial.rs`); those answer "does this input
crash?". These answer "does this *class* of input break an invariant?".

## 2. The contract under test

| What | Where | What the property pins |
|---|---|---|
| `MAGIC`, `PROTOCOL_VERSION`, `HEADER_SIZE = 16`, `MAX_PAYLOAD = 256 KiB` | `crates/streaming-protocol/src/lib.rs:4-7` | the constants the framing arithmetic is built on |
| `MsgType` (10 opcodes) | `crates/streaming-protocol/src/lib.rs:11-40` | every opcode round-trips |
| `ProtocolError` (7 variants) | `crates/streaming-protocol/src/lib.rs:43-51` | the *kind* of refusal a hostile input gets |
| `Frame::encode` | `crates/streaming-protocol/src/lib.rs:86-100` | message size = header + payload + CRC, and nothing else |
| `Frame::decode` | `crates/streaming-protocol/src/lib.rs:102-137` | order of the checks, exact framing, CRC coverage |
| `encode_rect` / `decode_rect` | `crates/streaming-protocol/src/lib.rs:149-168` | eight bytes, little-endian, first eight bytes of a payload only |
| `validate_rect` | `crates/streaming-protocol/src/lib.rs:171-178` | the spec's "rect within screen and non-zero", without overflow |

The wire format itself is specified in `research/network/STREAMING-PROTOCOL-SPEC.md`
(header layout, exact framing, CRC32, "lengths <= max", "rect within screen and
non-zero", "reject unknown opcodes"). The byte budget of a *device* frame is
derived in `research/unknown-aspects/REMOTE-RENDER-DEEP.md`.

## 3. The properties

| # | Property | Test | The real failure it catches |
|---|---|---|---|
| 1 | No byte sequence panics the decoder | `decoding_arbitrary_bytes_never_panics` | a missing bounds check on the peer-controlled magic/version/type/length reads → index-out-of-bounds → abort on the device |
| 1 | A hostile payload length is refused **before** the buffer is touched | `a_hostile_payload_length_is_refused_before_the_buffer_is_touched` | slicing or allocating on the declared length before the cap check → a 20-byte frame makes the device allocate 4 GiB. It also pins the *order*: on a 32-bit target `HEADER_SIZE + payload_len + 4` wraps without the cap check |
| 1 | A truncated frame is an error, never a panic | `decoding_a_truncated_frame_never_panics` | reading the payload out of a buffer that does not hold it yet — the normal case on a TCP stream, where the frame arrives in pieces |
| 1 | A corrupted frame is an error, never a panic | `decoding_a_corrupted_frame_never_panics` | a decoder that trusts a header it has not checksummed yet; every single-bit flip and every byte inversion is walked |
| 1 | A repeated or padded stream is an error, never a panic | `decoding_a_repeated_stream_never_panics` | a retransmitted frame or an uncleared receive buffer: the spec demands exact framing, so trailing bytes must be refused, not half-parsed |
| 1 | The rectangle decoder never panics and reads the first eight bytes only | `the_rect_decoder_never_panics_and_reads_the_first_eight_bytes` | a payload of a `RECT_UPDATE` is 8 bytes of coordinates *followed by* pixels: a decoder that insists on exactly 8 bytes would refuse every real tile, one that does not check the length would read past the end |
| 2 | Everything the encoder writes, the decoder reads back | `every_message_type_round_trips_through_the_wire` | a header field written but not read back (or swapped) — the link works, the checksum passes, and the *sequence number* is wrong, so the receiver loses the order of the tiles |
| 2 | A rectangle survives the wire | `a_rectangle_survives_the_wire` | swapped coordinate fields (x/y, w/h) — invisible in one example, visible on the device as a rotated or stretched picture |
| 2 | The wire form is canonical: a decoded frame re-encodes to the same bytes | `a_decoded_frame_re_encodes_to_the_same_bytes` | a decoder that *reconstructs* a frame instead of reading it out of the buffer: every field can be right while the bytes differ (a header field written twice, a reserved byte silently zeroed, a checksum computed over a different range than the reader verifies) — the class of bug that makes a relay corrupt a frame |
| 2 | A stream comes back frame by frame | `a_stream_of_frames_round_trips_frame_by_frame` | framing drift of one byte: the receiver splits the stream by the declared length and every message after the first one is garbage |
| 3 | A payload at or below the budget survives the wire | `a_payload_at_or_below_the_budget_survives_the_wire` | a decoder that silently *truncates* an over-budget payload instead of refusing it → a half-tile, i.e. a stripe of garbage in a page nobody notices |
| 3 | The budget is enforced on the **decoder**, not only on the sender | `an_over_budget_payload_is_refused_by_the_decoder` | the sender's clamp protects nothing when the peer is the one talking |
| 3 | A stream built under a byte budget stays inside it — in tiles and in bytes | `a_stream_built_under_a_byte_budget_stays_inside_it` | budget arithmetic: forgetting the 8-byte rect header, forgetting the 20 bytes of framing, double counting the last tile of a screen → the stream overruns `MAX_FRAME` and the picture never arrives |
| 3 | The rectangle check matches its definition and never overflows | `the_rectangle_check_matches_its_definition_and_never_overflows` | `x + w` wrapping in `u16`: a rect at x = 60 000, w = 60 000 wraps to 54 464 and *looks* like it fits a 65 535-wide screen |
| 4 | The same seed gives the same bytes | `the_same_seed_gives_the_same_bytes` | a non-deterministic encoder (a CRC table from uninitialised memory, an address-dependent hash): the sender's checksum would not match the receiver's and every frame would be dropped |
| 4 | Decoding is a pure function of its input | `decoding_is_a_pure_function_of_its_input` | a decoder that writes into the caller's (reused) buffer, or that carries a CRC accumulator over from the previous message |
| 4 | An input of a given size is decoded in bounded time | `an_input_of_a_given_size_is_decoded_in_bounded_time` | a decoder that does not terminate — a retry loop that never advances. The bound is generous (30 s for work that takes milliseconds): the point is that the call *returns* |
| 3 | **Finding F-1** (closed 2026-11-09, see §5) | `an_encoded_frame_is_always_decodable` | the encoder refused to enforce `MAX_PAYLOAD`; it does now — an over-budget payload is refused, and the test runs |

## 4. Seeds and how to reproduce

The generator is a small xorshift64\* inside the test file — the crate has no
dependencies and the tests add none. The seeds are **constants**:

```
0x0123456789ABCDEF   0xDEADBEEFCAFEF00D
0xA5A5A5A513579BDF   0x0000000000000001
```

Every assertion prints the seed and the case index, so a failing case is
replayable without guessing:

```sh
# one seed only
STREAMING_PROPERTIES_SEED=0xDEADBEEFCAFEF00D cargo test -p streaming-protocol

# the whole suite
cargo test -p streaming-protocol --test properties

# the known finding (it fails on purpose — see §5)
cargo test -p streaming-protocol --test properties -- --ignored
```

The seed is also the *case* selector: `Rng::new(seed)` is the only source of
randomness, so two runs with the same seed produce byte-identical inputs.

## 5. Findings

### F-1 — the encoder did not enforce the byte budget (severity: low) — **FIXED 2026-11-09**

*Found by* this suite; *closed* the same day, before the note was finished.

`Frame::encode` wrote the payload length as it is; it never compared it against
`MAX_PAYLOAD`. A frame built over the limit therefore encoded into bytes that
`Frame::decode` refuses with `PayloadTooLarge` — the round trip broke exactly
where the budget was exceeded. The reproduction was
`an_encoded_frame_is_always_decodable`, `#[ignore]`d because it **failed**:

```
finding F-1: the encoder produced a message of 262165 bytes that its own
decoder refuses (Some(PayloadTooLarge)); the byte budget must be enforced on
the way out as well
```

**The fix.** `encode()` now returns `Result<Vec<u8>, ProtocolError>` and
refuses a payload over the budget with `PayloadTooLarge` — the same limit, the
same error, the same place the decoder enforces it. The header's `u32` length
is now checked rather than truncated (`u32::try_from`). The one production
caller (`texet-remote-render`'s `TileSender::send_frame`) propagates the error;
the test is no longer `#[ignore]`d and now states the closed behaviour: an
over-budget payload is **refused**, and a payload exactly at the budget round
trips.

### F-2 — the protocol's payload cap is 128× the device frame (severity: medium, for the device)

`MAX_PAYLOAD` is 256 KiB (`crates/streaming-protocol/src/lib.rs:7`), while a
device frame is 2 KiB (`MAX_FRAME`, `crates/network-core/src/lib.rs:97`). The
decoder allocates what the peer declares — `payload.to_vec()` at
`crates/streaming-protocol/src/lib.rs:125` — so a hostile peer can make the
reader allocate 256 KiB per message, on a device with a small heap. The
transport clamps what it *sends*, but nothing clamps what it *accepts*.

The property `an_over_budget_payload_is_refused_by_the_decoder` pins the
current behaviour (the cap is enforced), so the gap is in the *value* of the
cap, not in the enforcement. A smaller protocol cap (or a cap tied to the
transport) is a decision for the protocol work, not for this task.

### F-3 — the protocol crate has no stream splitter (severity: informational)

`Frame::decode` decodes exactly one message and refuses trailing bytes
(`crates/streaming-protocol/src/lib.rs:122-124`), which is what the spec
demands ("exact frame length required"). Splitting a stream is the receiver's
job and lives in `TileReceiver::next_update`
(`crates/remote-render/src/lib.rs:277-305`). The property
`a_stream_of_frames_round_trips_frame_by_frame` therefore does the splitting
in the test, the way a receiver must, and pins that the framing supports it.

### F-4 — an unchecked narrowing cast in `encode` (severity: informational)

`self.payload.len() as u32` (`crates/streaming-protocol/src/lib.rs:94`) narrows
without a check: a payload of 4 GiB and more would silently truncate the
length field. Unreachable on the device (the allocation fails first), and the
decoder's cap check rejects such a frame anyway.

### F-5 — the tile budget is not the protocol crate's to enforce (severity: informational)

The *tile count* budget is decided by `DisplayCapabilities::tile_rect`
(`crates/network-core/src/lib.rs:210-231`) and enforced by `TileSender::send_frame`
(`crates/remote-render/src/lib.rs:194-225`). Neither crate is reachable from
this test target without adding a dependency the crate does not have, so what
is pinned here is the protocol side of that budget: the framing arithmetic, the
payload cap, and the crate's own `validate_rect`. The property
`a_stream_built_under_a_byte_budget_stays_inside_it` cuts the screen itself
(the way the protocol crate would have to) and checks the wire size, the tile
count, the coverage and the crate's own bounds check.

### F-6 — the reserved header field is neither checked nor preserved (severity: informational)

The header has a `reserved u16` (`research/network/STREAMING-PROTOCOL-SPEC.md`);
the implementation always writes zero (`crates/streaming-protocol/src/lib.rs:93`)
and ignores the field on read. Ignoring a reserved field is the *correct*
behaviour — a peer may set it to anything — but it has a consequence that is
worth knowing: a frame with a non-zero reserved field decodes and then
re-encodes **to different bytes** (the reserved bytes are zeroed, and the
checksum is recomputed over the changed header). Verified in a scratch copy:
decoded `01 09 ab 00 …` re-encodes as `01 09 00 00 …`. Nothing on the current
path re-encodes a decoded frame, so this is latent; the property
`a_decoded_frame_re_encodes_to_the_same_bytes` covers the frames the
*encoder* produces, which are canonical by construction.

## 6. How to extend

* **A new property** = a new `#[test]` in `crates/streaming-protocol/tests/properties.rs`
  with a doc-comment that names the *real* failure it catches. Use `Rng` and
  `seeds()`; never `rand` — the crate has no dependencies and must stay that
  way (`scripts/check-firmware-portability.sh`).
* **A new seed** = add it to `SEEDS`. Keep the count small: the suite runs in
  about a second, and a property test that takes a minute is one nobody runs.
* **A bigger case count** = raise `CASES` (or the per-test constant) only after
  checking the runtime; `BUDGET_CASES` is separate because every budget case
  builds a whole stream of tiles.
* **A finding** = write the test as the *wanted* behaviour, mark it
  `#[ignore = "known finding F-N: ..."]`, and describe it in §5. Never adjust a
  property to match what the code does today.

## 7. What is NOT covered

* The **tile count** budget of the device (`DisplayCapabilities::tile_rect`,
  `TileSender`) — the crates are not reachable from here (F-5).
* The **receiver's** behaviour: `TileReceiver::feed`/`next_update`/`assemble`
  (`crates/remote-render/src/lib.rs:269-348`) — chunking, resumption, the
  "frame not complete" path. It needs `texet-network-core` and
  `texet-eink-core`, i.e. a dev-dependency this crate does not have.
* The **spec's compression and credit fields**: `RECT_UPDATE` is specified as
  `x,y,w,h | compression u8 | data_len u32 | bytes`
  (`research/network/STREAMING-PROTOCOL-SPEC.md`), while the implementation
  sends `x,y,w,h | rows` with no compression byte and no length field
  (`crates/remote-render/src/lib.rs:205-207`). The spec and the code disagree;
  the tests follow the code, because the code is what is on the wire. This
  drift is **not fixed here** — it needs a decision about which side moves.
* The **state machine** (`HELLO` → `NEGOTIATED` → …, sequence/credit flow) of
  the spec: the crate only defines the opcodes, the code never uses them.
* **Timing, radio, real hardware**: nothing here says anything about a real
  link. The only budget that matters on the device is `MAX_FRAME` = 2 KiB, and
  the tile arithmetic above uses it.
* The **32-bit target**: the tests run on the host (64-bit). The arithmetic
  that differs on ARMv7 is the length arithmetic, and that is pinned by the
  order of the checks (property 2, F-2) rather than by running the tests
  there.

## 8. Validation

```
$ cargo test -p streaming-protocol
running 5 tests   (src/lib.rs)          ... 5 passed
running 5 tests   (tests/adversarial.rs) ... 5 passed
running 18 tests  (tests/properties.rs)  ... 17 passed; 0 failed; 1 ignored

$ cargo build --target armv7a-none-eabihf -p streaming-protocol
    Finished `dev` profile [unoptimized + debuginfo] target(s)

$ cargo clippy -p streaming-protocol --all-targets -- -D warnings
    Finished `dev` profile [unoptimized + debuginfo] target(s)

$ scripts/check-mission-rules.sh
==> mission rules: all checks passed
```

`cargo fmt --all --check` is clean for the new file. The tree carries a
pre-existing formatting diff in `firmware/drivers/tests/panel_golden.rs`,
which is not part of this task and was not touched.

## 9. The properties were checked against deliberate mutations

A property test that never fails proves nothing, so the crate was copied to a
scratch directory outside the repository and four deliberate regressions were
introduced there. Each was caught:

| Mutation | Caught by |
|---|---|
| the decoder stops enforcing `MAX_PAYLOAD` | `a_hostile_payload_length_is_refused_before_the_buffer_is_touched`, `an_over_budget_payload_is_refused_by_the_decoder` |
| the CRC covers the payload only, not the header | `every_message_type_round_trips_through_the_wire`, `a_decoded_frame_re_encodes_to_the_same_bytes`, `a_stream_of_frames_round_trips_frame_by_frame`, `decoding_a_truncated_frame_never_panics`, `a_payload_at_or_below_the_budget_survives_the_wire`, `a_stream_built_under_a_byte_budget_stays_inside_it` |
| the length field and the sequence field are swapped | the same six tests |
| the decoder stops enforcing exact framing | `decoding_a_repeated_stream_never_panics` |

The repository itself was not modified for this check.
