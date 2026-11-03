# Hardware Unknowns — teXet TB-176FL

Consolidated from `research/hardware/HARDWARE-UNKNOWNS.md` and `research/EVIDENCE-INDEX.md`
section 6 (Q-001 .. Q-007). Every item here requires the physical device or its datasheet;
the factory image alone did not settle it.

> ⚠️ **Superseded 2026-10-31 (MISSION-002):** the 128 MiB figure is the RKAF *SDK template's* value, not this board's DRAM. The board's DRAM must cover `0x6BF00000` (≥ 192 MiB, likely a 256 MiB part), and `WAV_ADDR 0x6BE00000` is the EBC waveform buffer. See `research/rk29-reference/RK2918-MEMORY-MAP.md` and `research/EVIDENCE-INDEX.md` (`E-029b`, `E-024`).

## Blockers (settling list)

| ID | Question | How to settle | Status |
|---|---|---|---|
| `Q-001` | Exact NAND size, geometry and `user` partition size | NAND id + `/proc/mtd` over UART | BLOCKED_HARDWARE |
| `Q-002` | RK2918 peripheral base addresses (UART, GPIO, I2C, SPI, ADC, PWM, EBC, VPU) | `/proc/iomem` + board file on device; cross-check TRM (E-048) | BLOCKED_HARDWARE |
| `Q-003` | E-Ink panel part number, controller type, register map, waveform format | Carve EPDC driver from device `/system` or capture SPI/I2C traffic | BLOCKED_HARDWARE |
| `Q-004` | Which refresh modes the panel really implements and timings | Time full/partial updates with logic analyser | BLOCKED_HARDWARE |
| `Q-005` | Frontlight PWM channel, brightness levels, wiring | Read backlight driver on device; step drive and observe | BLOCKED_HARDWARE |
| `Q-006` | Touch controller resolution and report rate | Read input driver on device | BLOCKED_HARDWARE |
| `Q-007` | Battery capacity, charger IC behaviour, power rails | Read `/sys/class/power_supply` | BLOCKED_HARDWARE |

## Additional unknowns (from research)

### GPIO / pinmux
- Which pad serves power key, reset, EPD control, frontlight PWM, touch IRQ, Wi-Fi enable,
  SD card (if any), USB ID. (GPIO-PINMAP.md.) No recovery from image (RK29 mux table absent).

### Power
- Rail list, regulator topology, charger IC, fuel gauge, frontlight PWM freq, VCOM handling.
  (POWER-TREE.md.)

### Storage / media
- Whether NAND controller geometry matches `rk28xxnand` driver assumptions (page size, OOB).
- Whether RK2918 VPU actually decodes video on this kernel build: strings show
  `VPU_SERVICE: Compatible HW found` (CORROBORATED) but no codec USERSPACE component verified
  (`docs/research/H264-VPU.md`). Runtime decode capability is UNVERIFIED.
- Galcore `baseAddress` is a runtime config, not a fixed map.

### E-Ink
- Controller register map / opcodes (E-043; no `epdc` string in carved ELF).
- Panel part number and size (only "600x800 grayscale panel" from user spec; image has no panel size).
- Waveform/LUT format and location (NAND vs SPI) (WAVEFORMAT source comparison only).
- Fast mono (A2/DU), ghost-removal sequences, temperature compensation — NOT evidenced (E-044).
- Exact `requestEpdMode(int)` ioctl number/struct (host interface only, UNKNOWN nr).
- e-ink boot console `KDSETMODE` path exists in `elf_10`; whether usable for bring-up UNKNOWN.

### Wi-Fi / network
- RTL8188EU(S) is USB-attached (likely), but controller bus address, antenna layout and
  regulatory calibration UNKNOWN. No bare-metal driver exists.

### Asset unknowns carried in
- `SRC-APK` (AlReader teXet build) not yet analysed; may document the E-Ink ioctl in far more detail.
- Factory image contains two kernel copies; whether `backup` partition holds a duplicate is UNVERIFIED.
- RAM is **≥ 192 MiB** (likely a 256 MiB part; exact total `UNKNOWN`), but how much of it is reserved for the EBC waveform buffer
  and the VPU (`vpu_mem`) is UNKNOWN.

## Items explicitly NOT in scope here

- Peripheral/register base addresses → `SOC-REGISTER-MAP.md`.
- Individual pin assignments → `GPIO-PINMAP.md`.

Nothing in this repository writes to RK2918 silicon. `HARDWARE REQUIRED` until the device appears.
