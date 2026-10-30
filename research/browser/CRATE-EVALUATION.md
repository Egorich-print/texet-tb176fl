# CRATE EVALUATION (version/license/no_std/weight/verdict) — teXet TB-176 browser study

| crate | version | license | no_std? | dep weight | verdict | source |
|---|---|---|---|---|---|---|
| html5ever | 0.40.1 | MIT OR Apache-2.0 | NO (no `#![no_std]`; lib.rs has no cfg_attr) | mid (memchr, phf, encoding_rs via tendril) | NOT usable in no_std; needs alloc+std shims | crates.io/crates/html5ever; raw Cargo.toml https://raw.githubusercontent.com/servo/html5ever/main/Cargo.toml |
| markup5ever_rcdom | 0.40 (workspace) | MIT OR Apache-2.0 | NO | low-mid | NO (DOM uses std RefCell/Rc; not no_std) | servo/html5ever |
| cssparser | 0.38.0 | MPL-2.0 | NO (no no_std feature) | low (smallvec, itoa, dtoa-short) | MARGINAL — license (MPL) + std; usable only with MPS-compatible policy | crates.io/crates/cssparser |
| lightningcss | latest ~1.0 | MPL-2.0 | UNKNOWN (not verified) | high | DEFER — check no_std before committing | crates.io (not verified) |
| servo | n/a | MPL-2.0 | NO | huge | REJECT — too big for target | https://github.com/servo/servo |
| tiny-skia | 0.12.0 | MIT/Apache-2.0 (BSD-3 of skia upstream shim) | largely yes with alloc; skia deps may pull std | mid | USABLE with alloc; good raster fallback | crates.io/crates/tiny-skia |
| cosmic-text | 0.19.0 | MIT OR Apache-2.0 | YES via `no_std` feature (hashbrown, libm, skrifa/libm) | mid (skrifa, harfrust, fontdb default-features off) | RECOMMENDED text shaper/layout | crates.io/crates/cosmic-text; Cargo.toml features shown |
| swash | 0.2.10 | MIT OR Apache-2.0 | yes-ish (libm feature) | mid | OK as cosmic-text dep; not standalone needed | cosmic-text dep |
| rustybuzz | ~0.20 | MIT | partial (alloc) | mid | OK but cosmic-text uses harfrust preferred | crates.io |
| resvg | 0.x | Apache-2.0/MIT | NO (std heavy) | high | DEFER/HIGH cost | crates.io |
| ttf-parser | ~0.25 | MIT/Apache | YES (no_std default) | low | RECOMMENDED font parser | crates.io |
| wuffs/woff2 | n/a | Apache-2.0 (wuffs) | likely no Rust crate mature | unknown | DEFER — decompress woff2 via foreign C library is heavy | unknown; mark UNKNOWN |
| vello | 0.x | MIT/Apache | NO (GPU/wgpu) | huge | REJECT — needs GPU compute | crates.io |

Top-3 reusable: cosmic-text, ttf-parser, tiny-skia. Constraint: all require `alloc`; bare-metal runtime must provide a global allocator. UNKNOWN: lightningcss no_std status not verified in this pass.
