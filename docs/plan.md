# Plan — factory reset before Home

Use one board UI revision to run **OEM mode 5 over the full panel, then mode 3 for Home**. Make Home conditional on completion of the entire reset waveform. Use a white DMA image as the starting reference and use the same-cycle camera capture to establish whether the glass actually cleared.

### What the trace establishes

- **Mode 5 uses the same paired-image engine as mode 3.** The OEM writes the previous image to `0x24` and the current image to `0x28`. Mode 5 selects DSP group `0xD8030000` and LUT slot 1 (`0x91`, RST expansion). At 22 °C the board container decodes to 157 phases, 10,048 bytes, and vendor CRC `0xe3a9302a`. The OEM completion handler schedules another page while phases remain, so this band runs **64 + 64 + 29**. The current board path stages only page zero. [OEM LUT dispatch](../research/eink/EBC-PHASE-TABLE.md#L29) · [Board staging](../firmware/kernel/src/panel_hw.rs#L324)
- **Board76 is the mode-3 control.** The reconstructed UART shows 54 phases in 636 ms at 72 MHz, both sampled mux fields at function 1, and the previous/current addresses `0x6137A7C4` and `0x613BC1C4`. The OEM requests 80 MHz and uses a 600 × 800 visible window with 600 packed rows of 448 bytes each, including 48 bytes of white padding per row. Keep Board76’s clock, scan, mux and rail settings for this revision. The optical effect of RST on this unit remains open, and the later loader photo cannot establish what appeared during the Home interval. [Board76 bench report](../reports/board50-2026-12-07/REPORT.md#20-board76-the-mux-applied-and-the-glass-did-not-answer-2026-12-09) · [Image packing](../crates/platform-rk29/src/ebc.rs#L209) · [OEM clock setup](../crates/platform-rk29/src/bringup.rs#L776)

Mode 5’s IRQ table entry at factory file `0x19B81C` selects `0x19B8A0`: if the remaining count at `+0x04` is nonzero it schedules work at `+0x264`, entering `0x19A7BC`. Otherwise it clears the page index and completes the update. The continuation at `0x19AA6C` leaves the image pair alone. Its first TOP write preserves the running GO bit (`0x19AB1C`–`0x19AB74`, `0x19ABFC`–`0x19AC60`); the final page clears DSP bit 27 even when exactly 64 phases remain.

REA Reverse Engineering confirmed the IRQ byte read and nonzero branch on an ELF wrapper over the unchanged OEM bytes (file slice `0x19A000..0x19C000`, vendor VAs preserved). The branch observation at `0xC05A38A8` is evidence `ev_b384c5027f9b4f0371d03a0b0a51977a84c5180cc3485f338004aff6f596c067`; the 64-phase decrement at `0xC05A2B80` is `ev_068d59b30eb3dc23f651c93dfe2169fe95ba4bc27fec2beb34b5e7f44a3c666e`. These are static observations, not panel results.

### Plan

1. Add the reset at the board’s `ui-frame` entry point. Reuse the two packed image buffers, initially filled with OEM pool white (`0xFF`). Validate the full physical span of both DMA buffers before issuing GO. The current `img=ok` check covers the separate code buffer. After reset completion, retain the white previous image and pack Home into the current image. [DMA reporting](../firmware/kernel/src/display.rs#L1106)
2. Reuse the RST decoder, DSP aperture writer, bounded IRQ wait and power wrapper. Select the LUT from the board container at the run’s temperature. Keep the image pair stable across pages, acknowledge each fresh completion before staging the next page, and report reset completion after the final acknowledgement. Propagate failures through safe-off and gate the Home completion marker on Home’s own successful refresh. [Frame endings](../research/eink/EBC-FRAME-ENDING.md#L126) · [Power teardown](../firmware/kernel/src/vcom_hw.rs#L2420)
3. Run mission rules, host and kernel tests, touched-crate checks, and the full gate into a fresh log. Review the final diff and build through `scripts/build-board-image.sh`. Register and approve the exact SHA-256, hash a fresh live partition backup, and pass preflight against the live bytes. Make one deliberate write, then verify the whole-partition read-back against the intended image and the loader’s digest and the complete loader-rule check. [Device session procedure](../docs/flashing/DEVICE-SESSION.md#L190)

### Acceptance criteria

- A recording HAL proves full-window geometry, paired DMA addresses, and mode 5 before mode 3. At 22 °C it verifies the reset fingerprint and the `64 + 64 + 29` sequence, with the whole-page ending on the first two pages and the count ending on the last. Cover the exact-64 final-page boundary and retain the mode-3 and QEMU regressions.
- Missing or invalid LUT data, invalid DMA spans, stale status and a timeout on any reset page prevent Home from starting and exercise safe-off. A Home timeout produces an explicit failure. Non-UI and non-board paths retain their existing behavior.
- One boot yields time-aligned UART and images or video for baseline, post-reset before Home, and post-Home. Rebuild the UART lines before extracting timings. Compare the same panel areas for USB lettering and stripes. Record Home as readable only when the image shows readable Home content. Record an inconclusive or failed visual result explicitly.
- Commit and push the verified project changes and bench record, excluding `AGENTS.md`, proprietary binaries and private camera backgrounds.

This was a read-only review of the task, source, and available bench evidence.
