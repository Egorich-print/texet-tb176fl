# Browser Feasibility — teXet TB-176FL

Consolidates `research/browser/BROWSER-FEASIBILITY.md`, `CRATE-EVALUATION.md`,
`REMOTE-RENDERING-PROTOCOL.md`, `KOREADER-COMPARISON.md`, plus measured media costs
(VIDEO-BENCHMARK.md) and device RAM (≥ 192 MiB, likely 256 MiB — E-029b).

## Recommendation (unchanged)

**C (remote rendering) first. B (local lite HTML reader) deferred. A (native
full-browser) rejected.** Do not build a general web browser on the device.

## Architecture A — native (e.g. Firefox/Gecko) — REJECTED

- Requires OS services the bare-metal firmware does not provide today: pthreads, sockets + TLS,
  XPC, SpiderMonkey, GPU/DMABuf, fontconfig/freetype, sqlite, event loops, sandboxing.
- Memory footprint ~1.2–2 GB RSS — vastly exceeds the usable budget.
- ARMv7 reality: Mozilla dropped 32-bit Android (Fenix) at Firefox 119 (released
  2023-10-24) — see release tag `fenix-v119.0.0`. No "modern full Firefox" on ARMv7 anyway.
  Do not scope a product on a false premise.

## Architecture B — local lite HTML subset

- Feasible in no_std+alloc: HTML subset + CSS + layout + raster ≈ 6–12 MB resident.
- Fits local EPUB rendering and small pages; not a general browser.
- Top reusable crates (all require `alloc`; bare-metal runtime must provide a global allocator):
  - `cosmic-text` (text shaping/layout, no_std feature via hashbrown/libm) — RECOMMENDED.
  - `ttf-parser` (no_std default) — RECOMMENDED font parser.
  - `tiny-skia` (rasterizer with alloc; good fallback).
- `html5ever`/`markup5ever_rcdom`: NO no_std, NOT usable. `cssparser`: MPL-2.0, MARGINAL.
  `lightningcss`: no_std status unverified (DEFER/UNKNOWN). `resvg`: std-heavy (DEFER).
  `tiny-skia` raster; `vell`, `servo`: REJECT (GPU/huge).

## Architecture C — remote rendering — PRIMARY

- Heavy browser runs on a server; the device receives tiles plus structured text runs.
- Wire protocol: binary little-endian over TCP/WSS — HELLO/DISPLAY_CAPABILITIES/FRAME_BEGIN/
  RECT_UPDATE (PackedGray4 | Png | Raw1Bit + optional text runs)/FRAME_END (refresh hint)/ACK/
  INPUT_EVENT/PING/ERROR (REMOTE-RENDERING-PROTOCOL.md, design, not verified hardware).
- Tiles for unchanged regions are omitted; text runs allow reflow on the device.
- Offline: server-side cache for EPUB; air-gap fallback to B.
- Privacy trade-off: server sees visited URLs; user-controlled server mitigates.

## RAM budget (teXet device, ≥ 192 MiB and likely 256 MiB — do NOT claim 512 MB)

RK29xx-class DDR per some references is ~512 MiB; THIS device's DRAM is at least
192 MiB and most likely a 256 MiB part (base 0x60000000 is VERIFIED; the exact
total is UNKNOWN — budget against 192 MiB as the conservative figure).
Assumed OS/runtime ~120 MiB; app usable ~196–256 MiB budgeting uncertainty;
**browser app ≤ 96 MiB peak**:
- tile cache 40 MiB
- DOM/layout 24 MiB
- shaping 8 MiB
- network 16 MiB
- overhead 8 MiB
- CPU 1 GHz A8: layout 60–120 ms/page.

## Blockers / costs

- Device-side TLS unproven → keep server on LAN/VPN or terminate TLS at gateway.
- Exact DRAM size still UNKNOWN (Q-001 family; device has 128/possibly 256).
- Measured conversion costs (VIDEO-BENCHMARK.md at 600×800): gray8→gray4 102.1 µs, scale 272.5 µs,
  1-bit dither 710.9 µs, dirty compare 60.1 µs. Conversion is not the bottleneck; decode/refresh is.

## EPUB note

`document-formats` EPUB parser is currently a stub (`ParseError::Unsupported`); needs ZIP reader +
OPF + XHTML. A local reader B would build on that same parser.

## KOReader context

KOReader is GPL-3.0/AGPL and MuPDF AGPL/commercial; reusable lessons only (incremental display,
partial refresh, font fallback). Reusing MuPDF needs GPL-compatible firmware or a commercial licence.

Cross-ref: `docs/development/BUILD.md`, `docs/research/EINK-RESEARCH.md`.
