# ADR-0004: Media API separated from decoder backends

## Status

Accepted.

## Context

`crates/media-core` already defines a `Codec` enum, a `DecoderBackend`
trait, a `MockDecoder`, `CompressedChunk` → `DecodedFrame` conversion,
and `PlaybackPolicy` (2 fps default, frame dropping, 400 ms minimum panel
interval). Hardware decode through the RK2918 VPU is unconfirmed
(`research/media/H264-VPU.md`, evidence `E-050`), and software AV1/H.264
on a single Cortex-A8 is not assumed to be feasible
(`research/media/AV1-FEASIBILITY.md`). The panel also needs a media frame
mapped to 4-bit grey and scaled to its dimensions.

## Decision

The media layer exposes an API only. Decoders are injected through the
`DecoderBackend` trait, so the real hardware decode, software fallback and
mock/test backends are interchangeable implementations. `MockDecoder` is
the current implementation and the only one that is built. The API does not
mention a specific codec's register set, DMA, or firmware blob.

## Consequences

Positive:
- Tests run with `MockDecoder`; media logic is verifiable without video
  hardware.
- Policy (frame dropping, panel interval) lives in `PlaybackPolicy`, not
  in any decoder.
- A future hardware or software backend implements one trait.

Negative / cost:
- No decoder ships today; media features remain stubbed.
- Performance claims about video cannot be made until a backend exists.
- Software fallback, if ever pursued, must be benchmarked separately against
  the panel refresh budget.

## Alternatives considered

1. Direct hardware decode against the RK29 VPU. Rejected for now: hardware
   decode is unverified on this SoC (`E-050`), and there is no device to
   probe. Coupling the API to it would again speculate on registers
   (ADR-0009).
2. Software AV1/H.264 on the Cortex-A8. Rejected as the assumption: there
   is no evidence that a single A8 can decode in real time, and the panel's
   refresh rate, not CPU time, is the actual bottleneck. Keep it as a
   measured future option, not a default.
3. A single combinational decoder enum with feature flags. Rejected:
   matching on codec inside the API couples the application to codec
   details and makes test stubs harder to swap. A trait solves this without
   extra state.
4. Merge media into the document renderer. Rejected: media has a different
   pacing model (time-based frames vs. page-based) and must obey the panel
   refresh policy independently of text layout.
