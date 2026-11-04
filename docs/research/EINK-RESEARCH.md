# E-Ink Research — teXet TB-176FL

Consolidates `research/eink/*.md` and adds E-Ink reference context from
`research/references/EINK-READER-LANDSCAPE.md`, `WAVETABLE-FORMAT.md`.

## What the factory firmware confirms (VERIFIED)

- Display surface: `/dev/graphics/fb0` (strings in carved `elf_10` @ 0x018C1A40, `elf_15` @ 0x0197E240).
- Extension: `android::DisplayHardware::requestEpdMode(int)` and
  `android::FramebufferNativeWindow::requestEpdMode(int)` (demangled) — an Android extension EPD mode
  that reconfigures the panel controller over ioctl (exact nr/struct UNKNOWN).
- Partial update path: `"+++ LOG: write partial (%d of %d)"` (`elf_11` @ 0x018F2240).
- Frontlight: sysfs LED `/sys/class/leds/lcd-backlight/brightness` (+ `/als`, `/registers`) (`elf_00` @ 0x0172CE40).
- SurfaceFlinger graphics init and VT ioctls (KDSETMODE/KD_GRAPHICS, VT_ACTIVATE) in `elf_10`.
- Panel LUT base address declared by `WAV_ADDR = 0x6be00000` (kernel parameter).

## What is NOT recovered (UNKNOWN / INFERRED)

- Panel part number, controller type, register map, command opcodes — kernel EPDC driver is NOT
  in the carved user-space portion (no `epdc` string across ~17 ELF blobs) (E-043).
- Fast monochrome (A2/DU), ghost-removal sequences, temperature compensation — NOT evidenced (E-044).
- Which refresh modes actually exist and their timings — UNKNOWN.
- Frontlight PWM channel/levels, touch geometry, temperature compensation — UNKNOWN (Q-004, Q-005).
- Waveform/LUT mechanism and medium (NAND vs SPI) — `epd_lut_from_nand_init`/`from_spi_init` both exist
  but the actual source is UNKNOWN.

Panel size "600x800 grayscale" from the user spec is right: the image's own
`set_epd_info` carries `0x320` = 800 scan lines and `0x258` = 600 pixels per
line - height first - and the device shows a portrait 600x800 screen.

## Waveform reference (contingent, not teXet-confirmed)

`research/references/WAVETABLE-FORMAT.md` (fread-ink/inkwave) documents the WBF (.wbf on SPI flash of
certain E Ink panels) and WRF (i.MX 508 EPDC input) containers: header (CRC, filesize, serial, mode/temp
tables, pointer layout), 12 update modes (INIT, DU, GC16, GC16_FAST, A2, GL16, GL16_FAST, DU4, REAGL,
REAGLD, GL4, GL16_INV), manufacturer codes (PVI/EIH 0x33..0x3C, LGD 0xA0..0xA8), checksum CRC-32
(poly 0xedb88320). This is a **format spec from a different ecosystem**; before applying any waveform
we must know the panel's exact controller. Treat as reusable background only.

## Reader-landscape lessons (design, not code)

From `research/references/EINK-READER-LANDSCAPE.md` + `REUSABLE-PATTERNS.md`: KOReader provides
AGPL-licensed design reference (waveform ioctls, partial refresh scheduling, MuPDF strategy — but MuPDF
is AGPL/commercial); CrossPoint reader (MIT) is the most valuable embedded reference (refresh cadence,
font loading); PocketMage PDA gives the Display/Input/Power module partition. KOReader is AGPL and cannot
be linked without source publication.

## Host software already built against this unknown

`crates/eink-core` exposes a hardware-independent `PanelBackend` trait; refresh scheduler names
(Full/Partial/FastMono) describe intent, not a confirmed teXet capability. `crates/eink-simulator` models
ghosting with 3 hand-tuned coefficients as placeholders (NOT measurements). Hardware I/O is exercised
only through host simulation and QEMU; the real driver does not exist.

## Next real work (with device)

1. Carve EPDC driver from device `/system` (Q-003).
2. Capture panel SPI/I2C traffic during full + partial updates (Q-004).
3. Read LUT blob at `WAV_ADDR = 0x6be00000` (E-024).
4. Analyse `SRC-APK` AlReader teXet build — may document ioctl/refresh behaviour.

Cross-ref: `docs/hardware/HARDWARE-UNKNOWNS.md`, `docs/development/HARDWARE-BRINGUP.md`.

Note: E-Ink numbers in related docs are placeholders, not measurements.
