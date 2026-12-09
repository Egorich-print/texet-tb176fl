# Task — full panel reset before the first Home frame

Board76 completes 54 phases in ~637 ms and confirms the EBC mux, but the control photo taken later in loader still shows vendor USB lettering and stripes, not readable Home. The goal is a single bench revision that first performs a factory-backed full-screen reset, then attempts Home with a known initial image. No UART marker alone proves what the glass shows.

- Trace OEM mode 5 (RST), LUT/engine dispatch, old/current payloads and the conditions required for applying it. Compare OEM timing, image packing and addresses with Board76; identify remaining gaps, don't bundle speculative electrical/register changes with the reset.
- Prefer existing mode-5 RST decoding, DMA validation, buffer reuse, power/interrupt/safe-off paths. If reset fails, do not report Home as updated. Preserve non-board and non-UI behavior unless diagnostic coverage explicitly calls for it. No proprietary binaries or private camera background in git.
- Test ordering, full-window geometry, correct mode table and completion/error handling; retain mode-3 and QEMU regressions. Run the full gate into a new log, review the final diff, build only via the board-image script. Use exact hash registration, live backup and preflight, one deliberate write, and loader-verified read-back.
- Capture baseline, reset and Home from a single cycle (UART time markers and images or timestamped video). Check visually for prior residues, and record a readable Home only if the physical evidence supports it. Commit and push verified project changes, never AGENTS.md.
