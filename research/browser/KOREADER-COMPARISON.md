# KOREADER-COMPARISON.md

KOReader: https://github.com/koreader/koreader. License: GPL-3.0 (and AGPL parts). Rendering: MuPDF (AGPL/commercial) + own LuaJIT widget toolkit + DjVu/PDF/CBZ/EPUB support. Architecture is a document reader, not a general web browser — it parses EPUB (HTML subset) + CSS subset + pagination.

Reusable lessons (not code, due to GPL): incremental/differential redraw scheduling for E-Ink, partial-refresh hints, MuPDF FFI strategy (MuPDF is C; can be bound from Rust via FFI but license must be honored), font fallback chains. Reusing MuPDF requires GPL-compatible licensing of the firmware or a commercial MuPDF license.

Verdict: KOReader confirms e-reader users want document reader, not web browser. For this project prefer Rust EPUB (foliate-style) + cosmic-text + tiny-skia for local path B, keeping license MIT/Apache.
