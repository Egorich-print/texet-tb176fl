# AV1 / H.264 Software Feasibility — RK2918

Consolidates `research/media/AV1-FEASIBILITY.md`. Cross-ref H264-VPU.md.

## rav1d (memorysafety/rav1d) — real attempt

- Version cloned: 1.1.1; license BSD-2-Clause; MSRV 1.85 (`rust-version`); project pins
  nightly-2026-02-05 (rustc 1.95.0-nightly).
- 32-bit ARM (`armv7-unknown-linux-gnueabihf`) is listed as a supported target (commented).
- **Cross-compile attempt failed with exit code 101**:
  ```
  rustup toolchain install nightly-2026-02-05 --target armv7-unknown-linux-gnueabihf
  cd /tmp/rav1d-test && cargo +nightly-2026-02-05 build --release --target armv7-unknown-linux-gnueabihf
  ```
  Failure: `error occurred in cc-rs: failed to find tool "arm-linux-gnueabihf-gcc"`.
  rav1d's build uses cc-rs to compile C glue/asm offsets and requires an ARM cross-C compiler; none
  installed (clang present but no ARM sysroot). The build did not even reach Rust compilation.
- Conclusion: rav1d needs nightly + ARM cross toolchain — both blockers for this project's pinned
  stable 1.99.1 and reproducible builds. Dependency list includes cc/nasm-rs build-deps.

## Comparisons

| Component | Notes | License |
|---|---|---|
| dav1d (C) | same codebase; needs cross gcc + NEON asm | BSD |
| openh264 (Cisco) | ~150–300 KiB; H.264 Main/High; real-time-ish on ~1 GHz Cortex-A8 only at small (QVGA-ish) resolutions | BSD |
| ffmpeg | LGPL 2.1+ (or GPL depending config); heavy RAM (tens of MB) risky on a ≥192 MiB board; licensing friction | LGPL/GPL |
| h264-reader / pure-Rust educational decoders | not production real-time on Cortex-A8 | varies |

## Honest verdict

Real-time H.264 or AV1 **software** decode on a single ~1 GHz Cortex-A8 with ≥192 MiB RAM is **not
plausible** at E-Ink panel resolutions (600×800 = 480 kpx; 2 fps = 960 kpx/s). A software H.264
decoder costs on the order of hundreds of cycles/pixel (~200–500) → 200 M–500 M cycles/s, exceeding
the ~1e9 budget before OS/IO overhead, with no confirmed SIMD help (RK2918 has NEON? unverified).
AV1 is heavier still.

## Realistic alternatives

1. Low resolution (e.g. 320×240) + low fps (1–2) + frame skipping via `PlaybackPolicy`.
2. 1-bit output path (dither) lowers panel cost, not decode cost.
3. Server-side transcoding to a trivial format / pre-rasterized frames (aligns with browser remote C).
4. Treat `PlaybackPolicy` as the throttle and keep `MockDecoder` seam for testing.

`crates/media-core` defaults are deliberately pessimistic (2 fps, frame dropping, 400 ms minimum panel
interval). Do not quote host measurements as Cortex-A8 measurements.

Cross-ref: `docs/research/H264-VPU.md`, `docs/research/BROWSER-FEASIBILITY.md`.

## What to publish in the README (honest)

State clearly: the project does not claim AV1/H.264 hardware decode on teXet today; reduced modes
and `PlaybackPolicy` are the supported story until Phase-4 bring-up resolves VPU capability
(Q-002 family, H264-VPU.md).

## Cross-ref

- `docs/research/H264-VPU.md` (VPU presence evidence)
- `docs/development/BUILD.md` (rav1d cross-compile env gap)

Note: hardware measurement claims above (decode budget) are analytical, not measured on RK2918.
