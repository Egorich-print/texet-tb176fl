# Hardware Unknowns — teXet TB-176FL

Consolidated from `research/hardware/HARDWARE-UNKNOWNS.md` and `research/EVIDENCE-INDEX.md`
section 6 (Q-001 .. Q-007). Every item here requires the physical device or its datasheet;
the factory image alone did not settle it.

> ⚠️ **Superseded 2026-10-31 (MISSION-002):** the 128 MiB figure is the RKAF *SDK template's* value, not this board's DRAM. The board's DRAM must cover `0x6BF00000` (≥ 192 MiB, likely a 256 MiB part), and `WAV_ADDR 0x6BE00000` is the EBC waveform buffer. See `research/rk29-reference/RK2918-MEMORY-MAP.md` and `research/EVIDENCE-INDEX.md` (`E-029b`, `E-024`).
>
> ⚠️ **Updated 2026-11-03 (teardown):** DRAM is **256 MiB** (`INFERRED`, strong), the NAND is a **Micron 4 GB x8 MLC TSOP-48** (`VERIFIED`), the SoC is an **RK2906** (`VERIFIED`), and the board has **UART console pads** `TX/RX/3.3V/GND`. See `research/device/TEARDOWN-EVIDENCE.md`.

## Blockers (settling list)

> **The teardown changed the tool available for every item below (2026-11-03).**
> The board carries four gold test pads silkscreened `TX`, `RX`, `3.3V`, `GND`
> (`E-091`) — a 3.3 V serial console that matches the factory cmdline
> `console=ttyS1,115200n8n`. A 3.3 V USB-TTL adapter on those pads turns every
> "read it on the device" row into a five-minute job, with **no ADB, no USB
> driver and no network service** — the three routes that are currently closed.
> See `research/device/TEARDOWN-EVIDENCE.md` §6.

| ID | Question | How to settle | Status |
|---|---|---|---|
| `Q-001` | NAND **geometry** (page size, OOB, block count) and the partition layout actually in force | `/proc/mtd` + `dmesg` over the UART console. Density is solved: **4 GB** Micron x8 MLC (`E-008b`) | `BLOCKED_HARDWARE` → *needs one UART session* |
| `Q-002` | **RK2906** peripheral base addresses (UART, GPIO, I2C, SPI, ADC, PWM, EBC, VPU) | `/proc/iomem` over the UART console; cross-check an RK2906 TRM. The RK2918-tree map (`E-048`) is RK2918-flavoured and must be re-derived | `BLOCKED_HARDWARE` → *needs one UART session* |
| `Q-003` | E-Ink panel part number, controller type, register map, waveform format | **Part number: answered 2026-11-09 (`E-209`)** — this board's own waveform container was recovered from the NAND and its panel code reads **`V220_C200_60_WN8231_ED060SCET1_B`**, i.e. the **`ED060SCET1`** panel. The controller is the board's own **EBC** (`E-095`, `E-172`); the register map and the waveform format are decoded (`E-191`). **Still open: the panel's timings** (VCOM, borders, drive levels) — the panel module is not opened | `PARTIAL` |
| `Q-004` | Which refresh modes the panel really implements and timings | Time full/partial updates with logic analyser | `BLOCKED_HARDWARE` |
| `Q-005` | Frontlight PWM channel, brightness levels, wiring | Read backlight driver on device; step drive and observe | `BLOCKED_HARDWARE` |
| `Q-006` | Touch controller resolution and report rate | The COG controller on the `-01A-V2` flex is illegible in the photos (`E-094`); read the input driver on device | `BLOCKED_HARDWARE` |
| `Q-007` | Battery capacity, charger IC behaviour, power rails | Read `/sys/class/power_supply` | `BLOCKED_HARDWARE` |

## Additional unknowns (from research)

### GPIO / pinmux
- Which pad serves power key, reset, EPD control, frontlight PWM, touch IRQ, Wi-Fi enable,
  SD card (if any), USB ID. (GPIO-PINMAP.md.) No recovery from image (RK29 mux table absent).

### Power
- Rail list, regulator topology, charger IC, fuel gauge, frontlight PWM freq, VCOM handling.
  (POWER-TREE.md.)

### Storage / media
- NAND **part and density are known** (Micron 4 GB x8 MLC, `E-008b`); what is still
  open is the **geometry** the driver reports at probe (page size, OOB, block count)
  and whether it matches the `rk28xxnand`/`rk29xxnand` driver assumptions.
- Whether RK2906's VPU actually decodes video on this kernel build: strings show
  `VPU_SERVICE: Compatible HW found` (CORROBORATED) but no codec USERSPACE component verified
  (`docs/research/H264-VPU.md`). Runtime decode capability is UNVERIFIED.
- Galcore `baseAddress` is a runtime config, not a fixed map. (Galcore = Vivante —
  this is the GPU of RK2906, and the cross-check that refuted "RK2918".)

### E-Ink
- Controller register map / opcodes (E-043; no `epdc` string in carved ELF).
- Panel **part number** (still unknown). The panel **size** is known: **600x800,
  portrait** — the factory's own `set_epd_info` carries `0x320` = 800 scan
  lines and `0x258` = 600 pixels per line, and the device shows a portrait
  screen.
- ~~Waveform/LUT location (NAND vs SPI)~~ **resolved**: NAND → the 1 MiB window at `0x6BE00000` (E-024); the SPI-flash path in the driver is unused on this board. The *format* is recovered (E-043, E-044); the *container* details are in `research/eink/EBC-PANEL-INTERFACE.md`.
- Fast mono (A2/DU), ghost-removal sequences, temperature compensation — NOT evidenced (E-044).
- Exact `requestEpdMode(int)` ioctl number/struct (host interface only, UNKNOWN nr).
- e-ink boot console `KDSETMODE` path exists in `elf_10`; whether usable for bring-up UNKNOWN.

### Wi-Fi / network
- The module is a **Realtek RTL8188EUS on USB** (`VERIFIED`, teardown). Still unknown:
  the USB bus address it enumerates at, the antenna layout (an `EARF` element is
  fitted), and the regulatory calibration. No bare-metal driver exists.

### Asset unknowns carried in
- `SRC-APK` (AlReader teXet build) not yet analysed; may document the E-Ink ioctl in far more detail.
- Factory image contains two kernel copies; whether `backup` partition holds a duplicate is UNVERIFIED.
- RAM is **≥ 192 MiB** (likely a 256 MiB part; exact total `UNKNOWN`), but how much of it is reserved for the EBC waveform buffer
  and the VPU (`vpu_mem`) is UNKNOWN.

## Items explicitly NOT in scope here

- Peripheral/register base addresses → `SOC-REGISTER-MAP.md`.
- Individual pin assignments → `GPIO-PINMAP.md`.

Nothing in this repository writes to RK2918 silicon. `HARDWARE REQUIRED` until the device appears.
