# Measured on host (Apple Silicon, release build)

Tool: `tools/media-bench/` (standalone crate, uses texet-media-core + common).

| Operation | Cost (us/frame) | Notes |
|---|---:|---|
| gray8 -> gray4 (600x800) | 102.1 | DecodedFrame::to_gray4 |
| scale 640x480 -> 600x800 | 272.5 | DecodedFrame::scale NN |
| 1-bit threshold dither | 710.9 | naive per-pixel |
| dirty pixel compare | 60.1 | full-frame |

Framebuffer memory (bytes) @ 600x800:
- 1-bit: 60000
- 4-bit: 240000
- 8-bit: 480000

Conclusion: conversion/dither costs are sub-millisecond and not the bottleneck;
the decode and panel refresh are. 2 fps = 960k px/s throughput target.
