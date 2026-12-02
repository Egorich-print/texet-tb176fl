# Claims — what this project asserts, and how it is known

A claim is only worth reading if its label and its evidence travel with it.
This file is the short list of the load-bearing claims; the long record is
`docs/MISSION-STATE.md` and `research/EVIDENCE-INDEX.md`.

| Label | Meaning |
|---|---|
| `hardware-verified` | Observed on the board. The row cites an `E-` entry that `research/EVIDENCE-INDEX.md` records. |
| `qemu-verified` | Observed in the QEMU model. |
| `host-verified` | Observed on the host: a test, a gate stage, a tool. |
| `model` | A design decision or a projection, not a measurement. |
| `UNKNOWN` | Not established. The row says what is missing. |

The check is `scripts/check-claims.py`: an unknown label, a cited path that
does not exist, a hardware claim with no evidence entry, or a claim last
checked before the newest release tag all fail the gate.

| ID | Claim | Label | Evidence | Checked |
|---|---|---|---|---|
| C-01 | The SoC is an RK2906 whose core reports as a Cortex-A8 r3p2. | hardware-verified | `research/device/RK2906-SOFTWARE-RECON.md`; E-183 | 2026-12-02 |
| C-02 | The panel is 600x800 portrait, 4 bpp, sixteen grey levels. | hardware-verified | `crates/ui-model/src/lib.rs`; E-043b | 2026-12-02 |
| C-03 | The panel was driven at least once: on 2026-11-10 a frame completed with the vendor's waveform. The last probe session (2026-11-30) moved 0/480000 because the VCOM rail did not come up. | hardware-verified | `docs/KNOWN-LIMITATIONS.md`; E-258; E-291 | 2026-12-02 |
| C-04 | The panel driver's register sequence is the factory's own 28-register sequence. | host-verified | `firmware/drivers/src/lib.rs`; `crates/platform-rk29/src/ebc.rs` | 2026-12-02 |
| C-05 | The kernel boots in QEMU through all twelve milestones and prints TB176FL_BOOT_OK. | qemu-verified | `scripts/run-qemu-smoke.sh` | 2026-12-02 |
| C-06 | Touch is a CYTOPS at i2c-2 address 0x71, slot-less protocol A, 800x600 axes against a 600x800 panel; it is not wired into the product loop. | hardware-verified | `crates/platform-rk29/src/touch.rs`; E-185 | 2026-12-02 |
| C-07 | A read-only NAND driver exists and is not connected to the kernel's store. | host-verified | `crates/platform-rk29/src/nand_read.rs`; `docs/KNOWN-LIMITATIONS.md` | 2026-12-02 |
| C-08 | The NAND's ECC scheme and free-space translation layer are not established. | UNKNOWN | `crates/platform-rk29/src/nand_read.rs` | 2026-12-02 |
| C-09 | The factory kernel brings up an MMC0 device and reports no card in it; whether the SD slot is physically fitted on this board is not established. | UNKNOWN | `docs/KNOWN-LIMITATIONS.md`; E-178 | 2026-12-02 |
| C-10 | One script runs the whole gate: formatting, build, tests, clippy, the kernel's host tests, the board image and the QEMU smoke test. | host-verified | `scripts/gate.sh` | 2026-12-02 |
| C-11 | The thirteen screen frames in the golden corpus are host renders with pinned hashes, not device captures. | host-verified | `apps/ui-harness/src/main.rs`; `tests/golden/ui/screens.fnv` | 2026-12-02 |
| C-12 | A board image is linked only by the board build script, with the board's own linker script. | host-verified | `scripts/build-board-image.sh`; `firmware/kernel/linker/board.ld` | 2026-12-02 |
| C-13 | The Windows-1251 table matches Python's own codec for all 256 bytes. | host-verified | `scripts/check-cp1251-reference.py`; `crates/document-formats/src/cp1251.rs` | 2026-12-02 |
| C-14 | Where the system's decoder is available, the JPEG decoder agrees with CoreGraphics on at least 99.9 percent of the picture's pixels. | host-verified | `scripts/check-jpeg-reference.py` | 2026-12-02 |
| C-15 | A console capture is read as rebuilt lines, never searched as a raw log. | host-verified | `scripts/capture_lines.py`; `scripts/session-report.py` | 2026-12-02 |
| C-16 | No product budget has been measured on the board; the numbers in the performance file are targets. | UNKNOWN | `docs/PERFORMANCE.md` | 2026-12-02 |
| C-17 | The factory boot partition was restored and the board booted the factory's own stack. | hardware-verified | `docs/flashing/FACTORY-RESTORE.md`; E-352 | 2026-12-02 |
| C-18 | The widget kit's rows and buttons are never smaller than the 64-pixel touch minimum unless a caller says so and a test accepts it. | host-verified | `crates/ui-kit/src/lib.rs` | 2026-12-02 |
| C-19 | The reader's text is anti-aliased at every scale it uses (1, 2, 3, 4, 6, 8) from a 4-bit coverage atlas; an arbitrary other scale falls back to the bitmap face. | host-verified | `crates/eink-raster/src/font.rs`; `tests/golden/cyrillic-markdown-scale2.pgm` | 2026-12-02 |
| C-20 | The battery percentage is computed from the factory's own charge curve (3540→3610 … 4200→4120 mAh, empty below 3420 mV) and raw×5000/1024 mV; the ADC channel remains UNKNOWN. | host-verified | `crates/platform-rk29/src/battery.rs`; `research/kernel/BOARD-CONFIG.md` | 2026-12-02 |
| C-21 | The RTC is a HYM8563 at 0x51 on I²C bus 0; its time block is seven BCD bytes at 0x02..0x08, with bit 7 of the seconds register the VL flag. | host-verified | `crates/platform-rk29/src/rtc.rs`; `research/EVIDENCE-INDEX.md` | 2026-12-02 |
| C-23 | A card image's books reach the shelf: the import walks four directories deep, skips dot-files and pictures, copies what the store will take and counts what it will not. It has read card images in tests, never a card. | host-verified | `crates/reader-app/src/card.rs`; `crates/fat32/src/lib.rs` | 2026-12-02 |
| C-24 | The kernel's shelf is filled from a FAT32 card image compiled into the program: `scripts/make-card.py` builds `assets/card.img` from `assets/card/`, the boot imports it and opens the book by its Cyrillic long name, and the trace says `books=1 card=1`. Nothing has read a card out of a slot. | qemu-verified | `assets/card.img`; `firmware/kernel/src/reader.rs`; `scripts/run-qemu-smoke.sh` | 2026-12-02 |
| C-25 | The Files screen browses the card's tree from the import's snapshot: directories open, a book opens from its row, `back` walks up before it leaves the screen, and the entry is Settings → CARD. The snapshot is what it browses — the screen never holds the volume open. | host-verified | `crates/reader-app/src/lib.rs`; `crates/reader-app/src/card.rs`; `docs/UI-GUIDE.md` | 2026-12-02 |
| C-26 | A card image can be written: a file is created, replaced in the slot it already holds, renamed without ever being unnamed, and removed; a file cannot take a directory's name or slot; both FAT copies are updated and the device is flushed, and a cut between two writes keeps the first. Names that need a long name are refused. Nothing has written to a real card. | host-verified | `crates/fat32/src/write.rs`; `crates/fat32/src/tests.rs` | 2026-12-02 |
| C-27 | The reader's memory survives a remount: positions, bookmarks, history, the sort order and the typographic settings are written to `STATE.0`/`STATE.1` alternately with a generation and an FNV-1a checksum, and the newest slot that verifies wins. A cut between two saves keeps the other slot whole; a slot with a bad checksum is ignored; a save happens only when the memory differs from what was saved, so a screen move writes nothing. | host-verified | `crates/reader-app/src/persist.rs`; `crates/reader-state/src/lib.rs` | 2026-12-02 |
| C-28 | The booted kernel saves its memory to the card and reads it back from the bytes it just wrote: `state=1/1 marks=1` in the QEMU trace, with the two generations asserted equal and the bookmark asserted present. The save happens because the boot chose to make it. | qemu-verified | `firmware/kernel/src/reader.rs`; `scripts/run-qemu-smoke.sh`; `research/EVIDENCE-INDEX.md` (E-366) | 2026-12-02 |
| C-29 | A book on the shelf is shown under the title its own bytes declare — for a markdown book, its first heading without the hashes — and under its file name when the title is empty, when the book is over 2 MiB, or when it never came off a card. The Files screen keeps names. | host-verified | `crates/reader-app/src/card.rs`; `crates/document-formats/src/lib.rs` | 2026-12-02 |
| C-22 | A read-only FAT32 reader mounts a volume, lists 8.3 and long names, follows cluster chains and refuses a loop before reading it; it is exercised on a synthetic image, and no card has been read. | host-verified | `crates/fat32/src/lib.rs`; `docs/KNOWN-LIMITATIONS.md` | 2026-12-02 |
