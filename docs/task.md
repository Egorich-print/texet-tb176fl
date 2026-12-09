# Task — match the factory mode-3 DMA inputs

**Updated:** 2026-12-09. **Scope:** plan one bench candidate. This brief is not
an image approval. Keep the existing Board72 firmware and rollback available.

## Evidence

- Board72 showed no visible improvement in the owner's photograph. It did
  program 0x04 before the TPS65185 rail, and the controller completed all 54
  phases in 637 ms. No photo evidence supports a visible Home frame. See
  `reports/board50-2026-12-07/REPORT.md`, §14.
- Factory kernel SHA-256 8d4c01a89bd54ce12adfb9ab8b758a2003c077733c73f1178e64c54e52b74b5c.
  Factory mode 3 writes the physical addresses of the previous and current
  descriptor payloads into 0x24 and 0x28 via the op table, before loading the
  LUT. Its frame-start branch preserves both addresses. Mode 9, in contrast,
  replaces the pair with a transformed drive-code slice and zero. Offline ARM
  replay with stubbed LUT lookup corroborates this dispatch, not the hardware
  fetch or the panel response.
- In this kernel the mode-3 path builds one 6,480,000-byte phase-major code
  array for 600×800×54, then writes its address and zero (twice) in
  `firmware/drivers/src/lib.rs.` Factory window-pool slots are 268,800 bytes
  (600×896 at 4 bpp); enlarged storage is established, but the project's exact
  orientation, padding and treatment of the initial previous image need to
  be mapped against factory packing before driving the panel.

## The quantitative gap this brief is really about

The EBC's window register `0x2C` is `0x02580380`: 896 rows of 600 pixels.
Both this tree and the factory write it, but the factory sizes its buffers
from the window (`134 400` code bytes and `268 800` 4-bpp bytes per phase),
while this tree sizes them from the panel's 800 lines (`120 000` and
`240 000`). Row width agrees (300 bytes); the row **count** does not, so each
phase slice is 14 400 bytes short of the window the EBC scans.

The minimal one-variable candidate is therefore: same registers, same clock,
same LUT, same pre-rail `0x04`, same GPIOs, same `0x28` — **only** the buffer
geometry changes to 896 rows, the page goes into the first 800, and the last
96 rows carry a value chosen before the build. The two-address mode-3 path
below is the larger alternative, and it is not needed if the row count is the
fault.

## Candidate contract

1. Compare the factory pool layout and nibble order with the current project
   packer. Resolve the 896/800 distinction and prove how the first factory
   frame seeds both descriptors and which image is actually submitted. Do not
   default a previous tone without evidence. If that first-frame contract
   remains unknown, stop at host diagnostics, not scanning the panel.
2. If packing and initial history are established, design a mode-3-only
   bench path: two owned and non-overlapping 4-bpp buffers, validated as full
   DMA ranges in board RAM and kept alive through frame completion and safe
   shutdown. Program the pair once in factory order; do not overwrite 0x28
   with zero on this path. No copying arbitrary physical addresses, no
   descriptor dereference through MMIO, no change to other mode paths.
3. Keep the Board72 clock, LUT, pre-rail scan timing, GPIOs, pin diagnostics,
   waveform and VCOM provenance unchanged. Leave default host/QEMU observable
   behavior and old non-mode-3 paths unchanged. Do not refactor a generic HAL.

## Acceptance and stops

- Host tests: patterned Gray4 input with known nibble/row boundaries and pad;
  checked bounds/alignment; two-image address pair exactly once in order;
  no late zero overwrite. No DMA address from a failed allocation or bad
  range. Preserve Board72's rail-order and safe-off tests and pass full gate.
- A board candidate must have its own exact-hash registration and approval,
  live preflight plus full backup, full post-write read-back with loader
  verification, and capture opened before reset. Build only via
  `scripts/build-board-image.sh.` Do not turn a VCOM register value into a meter
  measurement or carry Board72's scoped exception to the next image by default.
- Compare in-room-light photos and UART from the same boot: distinct visible
  Home frame, correct pair and checked DMA ranges, controller completion,
  safe-off. UART and a predicted pixel count cannot prove a visible frame.
  On mismatch or refusal: stop, no automatic retry or second write.
