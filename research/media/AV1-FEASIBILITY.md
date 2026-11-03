# AV1 / H.264 Software Feasibility — RK2918

## rav1d (memorysafety/rav1d)
- Version cloned: 1.1.1
- License: BSD-2-Clause
- MSRV: 1.85 (rust-version field); but the project's own rust-toolchain.toml pins
  nightly-2026-02-05 (rustc 1.95.0-nightly).
- Dependencies: assert_matches, atomig, av-data, bitflags, cfg-if, libc, parking_lot,
  paste, raw-cpuid, static_assertions, strum, to_method, zerocopy; build-deps cc,
  nasm-rs.
- 32-bit ARM: listed as a supported target (armv7-unknown-linux-gnueabihf) in the
  commented targets list.

### Cross-compile attempt (real result)
Command:
```
rustup toolchain install nightly-2026-02-05 --target armv7-unknown-linux-gnueabihf
cd /tmp/rav1d-test && cargo +nightly-2026-02-05 build --release --target armv7-unknown-linux-gnueabihf
```
Result: failed with exit code 101.
Failure: `error occurred in cc-rs: failed to find tool "arm-linux-gnueabihf-gcc"`
Toolchain root cause: rav1d's build uses cc-rs to compile C glue / asm offsets and
requires an ARM cross-C compiler; none is installed. clang is present but no ARM
sysroot. So the build did not even reach Rust compilation. rav1d needs **nightly**
and an ARM cross toolchain — both blockers for this project's pinned 1.99.1 stable.

## Comparisons
- dav1d: same codebase in C; needs cross gcc + NEON asm. License BSD.
- openh264 (cisco): BSD, ~150-300 KB code size, H.264 Main/High; real-time-ish
  on ~1GHz Cortex-A8 only at small resolutions (QVGA-ish). GPL/LGPL: none.
- ffmpeg: LGPL 2.1+ (or GPL depending config). Heavy RAM (~tens of MB) — risky
  on a ≥ 192 MiB board. Licensing friction for embedded product.
- h264-reader / Rust decoder crates: typically pure-Rust, slower, educational;
  not production real-time on Cortex-A8.

## Honest verdict
Real-time H.264 or AV1 software decode on a single ~1 GHz Cortex-A8 with ≥ 192 MiB
RAM is **not plausible** at E-Ink panel resolutions. Arithmetic: 600x800 = 480k
pixels; at 2 fps = 960k px/s. A software H.264 decoder on Cortex-A8 costs on the
order of hundreds of cycles/pixel (~200-500) => ~200M-500M cycles/s, exceeding
the ~1e9 cycle budget before OS/IO overhead and with no SIMD help (RK2918 has
NEON? unverified). AV1 is heavier still.

## Realistic alternatives
- Low resolution (e.g. 320x240) + low fps (1-2) + frame skipping via PlaybackPolicy.
- 1-bit output path (dither) lowers panel cost, not decode cost.
- Server-side transcoding to a trivial format / pre-rasterized frames.
- Treat PlaybackPolicy (already in crates/media-core) as the throttle, and keep the
  MockDecoder seam for testing.
