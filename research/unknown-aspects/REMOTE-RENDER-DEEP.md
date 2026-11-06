# Remote render — tile transport and frame budgets (deep validation)

Scope: research only. No source code was changed. This note validates the
remote-render transport against its actual binding constraint, the device
frame cap of 2 KiB (`MAX_FRAME = 2048`), and records the consequences for
Wi-Fi fallback and recompression.

Related files:
- `crates/network-core/src/lib.rs` (`MAX_FRAME`, `DisplayCapabilities`, `tile_rect`, `validate_rect`)
- `crates/remote-render/src/lib.rs` (`TileSender`, `TileReceiver`, `tile_rows`, `place_rows`)
- `crates/streaming-protocol/src/lib.rs` (`HEADER_SIZE`, `MAX_PAYLOAD`, CRC framing)
- `research/network/NETWORK-STACK-RECOMMENDATION.md`, `WIFI-HARDWARE-OPTIONS.md`
- `research/network/COMPRESSION-BENCHMARK.md`
- `research/network/STREAMING-PROTOCOL-SPEC.md`
- `research/browser/REMOTE-RENDERING-PROTOCOL.md`, `BROWSER-FEASIBILITY.md`

## 1. Question being answered

The remote-render pair (`crates/remote-render`) is tested host-side only. The
question for a future device port is narrower than "does the round trip work":
does every tile that the sender produces fit into a real device frame, and what
do tile count, packet count and latency look like for a 600×800 E-Ink screen
when the link's frame is capped at 2 KiB? The second question is whether
recompression and a Wi-Fi fallback change that answer enough to be worth
their cost.

## 2. Constants and the real budget

| Constant | Value | Source | Meaning |
|---|---:|---|---|
| `MAX_FRAME` | 2048 bytes | `crates/network-core/src/lib.rs:97` | Hard maximum a device frame may be. |
| `HEADER_SIZE` | 16 bytes | `crates/streaming-protocol/src/lib.rs:6` | Protocol header. |
| CRC32 | 4 bytes | `crates/streaming-protocol/src/lib.rs:87-98` | Trailing checksum. |
| Per-message overhead | 20 bytes | derived | Header + CRC. |
| `MAX_PAYLOAD` | 262144 bytes | `crates/streaming-protocol/src/lib.rs:7` | Protocol-level cap, **not** the binding one. |
| Rect header in `RectUpdate` | 8 bytes | `crates/remote-render/src/lib.rs:206` (`encode_rect`) | `x,y,w,h`. |

Derivation of the usable budget for a `RectUpdate`:

```
device frame:            2048
- protocol header:        -16
- CRC32:                  -4
= protocol payload:       2028
- rect coordinates:        -8
= row bytes per tile:     2020
```

`TileSender::new` correctly clamps `max_payload` to `min(MAX_PAYLOAD, MAX_FRAME - HEADER_SIZE - 4)`
(`crates/remote-render/src/lib.rs:179-185`), i.e. to 2028. The sender then checks the full
payload (`encode_rect(8) + rows`) against that clamped value
(`crates/remote-render/src/lib.rs:205-212`). So the *transport* side of the
budget is enforced twice and cannot silently exceed 2048 bytes on the wire.

`DisplayCapabilities`, however, does not know about the transport frame at all.
Its default `max_rect_bytes` is `64 * 1024`
(`crates/network-core/src/lib.rs:200-201`), i.e. 32× the device frame. With
that default, `tile_rect` produces one full-screen tile, and the
`TileSender` refuses it. The tiling has therefore only ever been exercised
with an artificially small `max_rect_bytes` (512 in the tests), and the
known limitations note says the budget "has never been checked against the actual link".

## 3. Validation result for the current code

**What passes today**

- `cargo test -p streaming-protocol -p texet-network-core -p texet-remote-render`
  is green: the round trip is byte-identical, an oversized tile is refused
  rather than truncated, a partial message waits for more bytes, and a frame
  with a hole is refused.
- `scripts/check-mission-rules.sh` is green.
- `tools/stream-bench/bench.py` reproduces the compression figures quoted in
  `research/network/COMPRESSION-BENCHMARK.md`.

**What does not follow from those tests**

1. `DisplayCapabilities::tile_rect` (`crates/network-core/src/lib.rs:205-220`)
   computes the bytes per pixel as `(bits_per_pixel).div_ceil(8)`, which is 1
   for Mono1 and 1 for Gray4. That is the bits-per-pixel rounded up, not the
   packed row cost. `PixelFormat::bytes_per_row` (`crates/eink-core/src/lib.rs:56-59`)
   uses `width * bits_per_pixel / 8`, i.e. 75 bytes for 600 px Mono1 and
   300 bytes for 600 px Gray4. The consequence is that a transport-safe
   `max_rect_bytes` applied to `tile_rect` *under*counts tile height by a
   factor of up to 8 for Mono1:

   | Format | Packed bytes/row | Conservative `tile_rect` bytes/row | Real max rows @2020 B | `tile_rect` max rows if cap set to 2020 |
   |---|---:|---:|---:|---:|
   | Mono1 | 75 | 600 | 26 | 3 |
   | Gray4 | 300 | 600 | 6 | 3 |

   With the cap set to the correct 2020 B, the current formula therefore
   produces 267 tiles for both formats instead of 31 / 134. That is an 8.6×
   inflation for Mono1 and a 2× inflation for Gray4. This is a tiling bug, not
   a budget problem; it should be fixed before any real link is attached.
   `validate_rect` (`crates/network-core/src/lib.rs:229-242`) uses the correct
   `w * h * bits / 8` arithmetic, so validation and tiling currently
   disagree with each other for Mono1.

2. `max_rect_bytes` is rows-only, while `TileSender` enforces header + rect
   bytes. A caller that sets `max_rect_bytes = 2020` exactly still passes in
   the implementation as it stands, because rows *plus* the 8-byte rect must
   be ≤ 2028, and rows ≤ 2020 gives ≤ 2028. But that leaves no slack for a
   future per-rect compression flag, and the two notions of "budget" (rows vs.
   wire payload) should be unified.

3. `TileReceiver` decodes a `ProtocolFrame` and accepts any `MsgType::
   RectUpdate`, but `TileReceiver::next_update` rejects *non*-RectUpdate
   messages as `UnknownType` (`crates/remote-render/src/lib.rs:288-290`).
   The sender emits *only* RectUpdates — there is no `FrameBegin`/`FrameEnd`
   or ACK in the path, and no frame id. Assembly works by full-pixel coverage,
   which is a workable definition of "complete frame", but the wire format's
   documented state machine (`research/network/STREAMING-PROTOCOL-SPEC.md`)
   assumes frame boundaries and sequence/credit flow control that the
   current pair does not exercise. Tile and message sequence numbers do
   increase (`TileSender.seq`), but nothing correlates them into a frame.

## 4. Frame budgets at the 2 KiB cap

Panel geometry: 600 × 800. Overhead per tile is 20 bytes. Effective row
budget 2020 bytes.

| Format | Frame size (raw) | Bytes/row | Max tile height | Tiles (full screen) | Protocol packets |
|---|---:|---:|---:|---:|---:|
| Mono1 (1 bpp) | 60 000 B (58.6 KiB) | 75 | 26 rows | 31 | 31 |
| Gray4 (4 bpp) | 240 000 B (234.4 KiB) | 300 | 6 rows | 134 | 134 |

Reading the numbers:

- A full Gray4 page at the 2 KiB cap is 134 distinct device frames. At one ACK
  per frame and even a modest round-trip, a full refresh is a
  multi-hundred-millisecond to second-scale event on the radio link. This is
  consistent with an E-Ink *full* refresh being a heavy operation, but it
  argues for partial updates for anything interactive.
- A full Mono1 page is only 31 device frames — 4.3× fewer. The bench data
  strongly suggests Mono1 for text pages.
- The protocol overhead is small: `31 × 20 = 620 B` (1.0 % of 60 KiB) and
  `134 × 20 = 2 680 B` (1.1 % of 240 KiB). Packet count, not overhead,
  is the cost.
- Partial updates dominate the interactive case. The compositor's dirty
  region is a rectangle, and a small region (a menu, a status line) is a
  single tile: at ≤ 2020 row-bytes that is one device frame regardless of
  format, as long as `width × bytes_per_row PixelFormat ≤ 2020`.

## 5. Wi-Fi fallback

Hardware status: the exact Wi-Fi module on the TB-176FL is still unknown
(`research/network/WIFI-HARDWARE-OPTIONS.md`). The plausible parts are
FullMAC SDIO chips, whose driver plus firmware blob is the realistic
minimum; there is no TCP/IP stack and no Wi-Fi driver in the tree yet. The
network layer is intentionally only a `NetworkDevice` seam and a loopback.

Three scenarios, and what each implies for the tile budget:

1. **Wi-Fi is identified and a FullMAC driver exists.** The managed-mode
   driver presents Ethernet frames, and the standard IP MTU on such a link
   is usually 1500 bytes (1492 under PPPoE). `MAX_FRAME = 2048` is then not
   the real cap; it is the *loopback's* cap. A 2048-byte `TileSender` payload
   cannot be pushed as a single unfragmented Ethernet frame. Either:
   - `MAX_FRAME` is made a property reported by `NetworkDevice` (rather than
     a compile-time constant) and re-derived at init, in which case the
     budgets become:

     | Format | Cap 2048 → frames | Cap 1500 → frames |
     |---|---:|---:|
     | Mono1 | 31 | 43 |
     | Gray4 | 134 | 200 |

   - or the transport is moved onto `smoltcp` TCP and the protocol messages
     become stream content, in which case `MAX_FRAME` is only a chunk size
     and `smoltcp` handles TCP segmentation against the link MTU.

   Both options are real; the second needs the stack that
   `NETWORK-STACK-RECOMMENDATION.md` proposes (smoltcp 0.14.0) and is still
   blocked on the module number.
   For user-facing fallback, if neither Wi-Fi nor a stable link exists,
   `BROWSER-FEASIBILITY.md` is right to keep a local lite reader (track B)
   as the offline path; the remote-render device does not work without a
   link.

2. **No Wi-Fi (or not bring-up-able).** USB tethering (RNDIS/NCM) is the
   diagnostic alternative and provides a reliable development link, often
   with a 1514-byte MTU. It is a good *test* path but not a user feature on
   a reader that has no PC. It must never be treated as the product default.

3. **Link works but stalls or is bursty.** Backpressure in the current code
   is only implicit: `device.send` returns an error and `TileSender` propagates
   it. There is no credit-based flow control and no frame retry beyond the
   receiver's `Incomplete` return. The documented `HELLO`/`DISPLAY_CAPABILITIES`
   handshake has a `last received seq` field on paper but is not
   implemented in `TileSender`. That gap matters more for a Wi-Fi link than
   for loopback.

## 6. Recompression

Measured facts (Python reference, `tools/stream-bench/bench.py`; zlib stands
in for LZ4 pending the module availability — see
`COMPRESSION-BENCHMARK.md`):

| Content | Format | Raw bytes | RLE | RLE ms | zlib | zlib ms |
|---|---|---:|---:|---:|---:|---:|
| text 1 | Mono1 | 60 000 | 3 624 | 4.36 | **1 027** | 4.09 |
| image 1 | Mono1 | 60 000 | 60 000 | 10.03 | 60 026 | 1.22 |
| text 4 | Gray4 | 240 000 | 174 544 | 41.97 | 89 753 | 440.64 |
| image 4 | Gray4 | 240 000 | 240 000 | 37.96 | 240 081 | 5.80 |

Implications for the transport:

- **Mono1 text is the case where recompression changes the game.** A whole
  page compresses to ~1 KiB, which fits in *one* 2 KiB device frame instead of
  31. A full Mono1 page refresh becomes one packet plus framing if the server
  emits a single `RectUpdate` with the zlib payload. This removes the tile
  count problem entirely for text-heavy pages.
- **Gray4 text is worth compressing on the wire but not on the latency.** zlib
  reduces 240 KiB to 90 KiB (2.7×, ~44 packets at the 2 KiB cap), at a
  measured 441 ms of CPU on the reference machine. That is a real saving
  provided the server is not starved, and provided the device's decode cost is
  acceptable (zlib/LZ4 decode on Cortex-A9 is modest but must be measured on
  the target binary).
- **Pictures and scanned pages do not compress** with either scheme
  (`+26 B` for zlib on a 60 KiB image). Sending compressed form there only
  adds CPU and framing. A decision based on measured per-tile entropy, with
  "raw" as the fallback when compressed is not smaller by a margin, is the
  right rule. The STREAMING-PROTOCOL-SPEC already allows per-rect
  compression (`0=raw`, `1=RLE`, `2=zlib`), but the crate currently carries
  no compression field in its `Rect` helper — the document and code do not
  yet agree; this needs resolving before the field is used.
- **Partial refresh vs. recompression conflict.** The bench reports a byte
  delta of only 1 737 changed bytes (2.9 %) for a second page of the same
  text, but its coarse 40×50 tile grid reports *all* 240 tiles as touched.
  That means the value of partial updates comes from dirty *rectangles* sized
  by the compositor, not from a fixed grid: a small moved cursor is already
  one tile, and compressing it would be pure overhead. Compression is worth
  running only on tiles whose raw payload exceeds a threshold (roughly
  > 512 B at the 2 KiB cap) or on whole-page Mono1 snapshots.
- **Cache, don't recompute.** A browser-driven server re-sending the same page
  (prev/next) should memoise the compressed form keyed by a tile/content hash
  instead of recompressing. This is server-side and does not touch the kit.
- **Trade-off to state plainly:** compression is server CPU and an extra
  failure mode (a corrupted compressed tile is unrecoverable locally
  without the server). Given the device's own RAM (256 MiB) and the lack of
  TLS in v1, the safe default is: Mono1 + zlib for full-page snapshots, raw
  Gray4 for UI regions, and raw everywhere if the server is slow.

## 7. Recommended sequence (design, no code)

1. Add a transport-budget concept to (or derived from) `DisplayCapabilities`
   that is rows *and* protocol overhead together, defaulting to the device's
   real frame cap rather than 64 KiB.
2. Fix `tile_rect` to use packed row bytes (as `validate_rect` already does),
   so Mono1 tiles become 26 rows high instead of 3.
3. Make `NetworkDevice` report its maximum frame (or have the driver set
   `MAX_FRAME`), and derive the tiling budget from it, so the 1 500 / 1 492
   byte link cases do not need a recompile.
4. Resolve the `RectUpdate` payload definition (whether the compression byte
   and length field exist) between `STREAMING-PROTOCOL-SPEC.md` and
   `streaming-protocol` before enabling compression.
5. Enable per-tile compression in `TileSender` with a "send compressed only if
   smaller by a margin" rule, with Mono1 page snapshots being the first
   target.
6. Keep partial updates raw and tile-sized by the compositor's dirty rect;
   add frame boundaries / ACK credit before the link is anything other than
   loopback.
7. Keep the local lite reader (track B) as the documented offline fallback
   per `BROWSER-FEASIBILITY.md`.

## 8. Open unknowns (do not present as facts)

- Exact Wi-Fi module and its frame/MTU characteristics.
- CPU budget on the Cortex-A for zlib decode (the Python/PC timings here
  are ceilings for the encode cost, not the device).
- Whether the panel's practical refresh interval for 134 Gray4 frames is
  acceptable to a reader.
- Link RTT and loss rate, which dominate tile count more than byte count.
- Whether a 256 MiB device with no TLS termination on-board will route to a
  user-controlled server or require a TLS terminator at the gateway (see
  `BROWSER-FEASIBILITY.md`).

## 9. Validation performed

- `cargo test -p streaming-protocol -p texet-network-core -p texet-remote-render`
  — all suites pass (round trip, fit, refusal, partial stream, assembly
  refusal, adversarial decode safety).
- `scripts/check-mission-rules.sh` — all checks pass.
- `python3 tools/stream-bench/bench.py` — reproduced the compression table
  used in §6.
- The arithmetic in §2, §4 and §5 was re-derived from the source constants
  listed in §2; the mismatch in §3.1 was found by comparing
  `DisplayCapabilities::tile_rect` (line 216) with `PixelFormat::bytes_per_row`
  (eink-core line 56).
No code was edited. The only artefact produced by this task is this file.
