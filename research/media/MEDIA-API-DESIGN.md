# Media API Design — matched to crates/media-core

Source of truth: `crates/media-core/src/lib.rs`. No parallel API invented.

Pipeline (as in crate doc):
`CompressedStream -> Demux -> DecoderBackend -> DecodedFrame -> Grayscale/Resize -> E-Ink`

Seam: `trait DecoderBackend { name; decode(chunk)->Result<Option<DecodedFrame>,MediaError>; flush()->Result<Vec<DecodedFrame>,MediaError>; }`.
Frame unit: `DecodedFrame { dims: Dimensions, pts_ms: u64, pixels: Vec<u8> }` (8-bit gray).
Chunk unit: `CompressedChunk { codec: Codec, pts_ms, keyframe, data: Vec<u8> }`.

## Backends
- Hardware (RK VPU): struct implementing DecoderBackend; uses /dev/... VPU_service
  ioctls; produces DecodedFrame (CPU grayscale) — VPU yields YUV/RGB planes that
  must be converted to gray8 before wrapping.
- Software (openh264/dav1d/rav1d): same trait; on weak ARM returns behind schedule;
  policy decides drop.
- MockDecoder: ships in crate; emits no frames; used for end-to-end pipeline tests.

## Where grayscale/resize/dither/dirty-detection belong
- Grayscale conversion & resize: `DecodedFrame::to_gray4()` (8->4 packed) and
  `DecodedFrame::scale(target)` (nearest-neighbour) — these are frame methods,
  codec-agnostic, downstream of the backend.
- Dither (1-bit) and dirty-region detection: NOT in media-core today. They belong
  downstream — eink-compositor / eink-core (DirtyRegion tracker at lib.rs:252).
  Place the conversion at the handoff from DecodedFrame to the panel framebuffer.
- Policy: `PlaybackPolicy` (target_fps, max_frame, drop_non_keyframes,
  min_panel_interval_ms, should_display) belongs between backend output and
  panel push. Reduced modes become policy values, not code branches.
