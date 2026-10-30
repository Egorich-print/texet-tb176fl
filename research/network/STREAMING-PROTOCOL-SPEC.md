# Remote E-Ink Streaming Protocol

Wire format: little-endian. Frame header 16 bytes:
MAGIC u32 (0x54423137) | version u8 | type u8 | reserved u16 | payload_len u32 | seq u32; then payload; then CRC32 (IEEE) u32.

Max payload 256 KiB. Exact frame length required (no trailing bytes).

## Opcodes
1 HELLO, 2 DISPLAY_CAPABILITIES, 3 FRAME_BEGIN, 4 RECT_UPDATE, 5 FRAME_END, 6 REFRESH_HINT, 7 ACK, 8 INPUT_EVENT, 9 PING, 10 ERROR.

## Version negotiation
HELLO carries client/server protocol version min/max; agree on min. Mismatch -> ERROR.

## Display capabilities
width u16, height u16, format u8 (0=1-bit, 1=4-bit), tile_w u8, tile_h u8.

## RECT_UPDATE payload
x u16, y u16, w u16, h u16 (8 bytes) + compression u8 + data_len u32 + bytes.

## Compression
Per-rect: 0=raw, 1=RLE, 2=zlib (proxy for LZ4 pending). Text frames delta-friendly.

## Sequence/flow
Monotonic seq per sender; ACK carries acked seq + bytes accepted. Flow control via credit (ACK). Backpressure: if buffer full, delay FRAME_BEGIN; adaptive frame rate by ACK latency. Resumption: HELLO includes last received seq; receiver requests retry from that.

## State machine
IDLE -> (HELLO) -> NEGOTIATED -> (DISPLAY_CAPABILITIES) -> READY -> FRAME (FRAME_BEGIN -> N RECT_UPDATE -> FRAME_END) -> READY. PING any state. ERROR -> IDLE.

## Validation (untrusted)
magic/version/type, lengths <= max, exact framing, CRC, rect within screen and non-zero, offsets, compression length matches, seq monotonic where required; reject unknown opcodes.
