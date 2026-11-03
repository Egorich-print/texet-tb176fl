# BROWSER-FEASIBILITY.md

(See prior recommendation.)

## Recommendation
Build **C (remote render) first**, defer **B (local lite HTML)**, reject **A (full Firefox)**.

## Architecture A — Native
Gecko needs OS services: pthreads, sockets+TLS, XPC, SpiderMonkey, GPU/DMABuf, fontconfig/freetype, sqlite, event loops, sandboxing. Memory ~1.2–2 GB RSS. Cannot fit ≤256 MB.
ARMv7: Mozilla dropped 32-bit Android (Fenix) at Firefox 119 (released 2023-10-24). Source: https://github.com/mozilla-mobile/firefox-android/releases/tag/fenix-v119.0. Wikipedia template shows Android ARM64 only. So "full modern Firefox" claim is FALSE.

## Architecture B — Light local
HTML subset + CSS + layout + raster in no_std+alloc. Feasible 6–12 MB resident. See CRATE-EVALUATION.md. Local EPUB content fits.

## Architecture C — Remote rendering
Heavy browser on server; device gets tiles + structured text runs. Protocol: see REMOTE-RENDERING-PROTOCOL.md. Offline: export EPUB to server cache; air-gap fallback to B.

## KOReader
Uses MuPDF + own LuaJIT widgets; GPL-3.0. Reusable: incremental redraw, partial refresh scheduling. See KOREADER-COMPARISON.md.

## Budgets
**REFERENCE-PLATFORM DATA, NOT THIS DEVICE:** the figures below come from an RK28xx-class
reference with ~512 MB DDR — the teXet TB-176FL is an **RK29xx part with ≥ 192 MiB** (likely 256 MiB) (see
`docs/research/BROWSER-FEASIBILITY.md` for the device budget).

RK28xx ~512 MB DDR; OS/runtime ~120 MB; app usable ~196–256 MB; browser app ≤96 MB peak (tile cache 40, DOM/layout 24, shaping 8, net 16, overhead 8). CPU 1 GHz A8: layout 60–120 ms/page.
Blocker: device-side TLS unproven; keep server on LAN/VPN or terminate TLS at gateway. UNKNOWN exact DRAM size.
