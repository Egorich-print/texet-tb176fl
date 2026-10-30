# Hardware Bring-up Plan — teXet TB-176FL

Safe, ordered. **No step that writes flash or changes partitioning may run before the
RAM-only boot path works.** Each such step is flagged `DESTRUCTIVE / NOT VERIFIED ON DEVICE`.

Source: `docs/MISSION-STATE.md` §6, `research/boot/BOOT-CHAIN.md`,
`research/boot/FLASHING-PROCEDURE.md`, `research/hardware/HARDWARE-UNKNOWNS.md`.

## Phase 0 — Preparation (read-only)

1. Acquire device, UART probe/pins, and the parts kit (logic analyser, USB cable, known-good PSU).
2. Inventory assets already on hand: SHA-256 of factory image (E-003), extracted partition map,
   `rockusb` driver (Win2000–Win7, x86/x64), Upgrade Tool 1.5, Russian manual PDF.
3. Set up a Windows or Linux PC for Rockchip tools (rockusb driver needs Win/Win7 era driver;
   no macOS driver in repo).
4. Confirm the UART leads are accessible at console `ttyS1` (115200n8n) — inspect PCB/ribbons.
   Capture with a 3.3 V UART adapter; **verify logic levels before connecting**.

## Phase 1 — Read-only on-stock (no writes)

5. Power device normally; capture full UART boot log to confirm `ttyS1` is wired and timing.
6. On the stock Android system (if bootable), collect read-only diagnostics over UART/adb:
   - `/proc/iomem`, `/proc/mtd`, `/sys/class/.../brightness`, input handlers.
   - `dmesg` for `rk29_gpio`, `rk29fb`, `rk29_ebc`, `papyrus`/`tps65185`, `8188eu`, `cyttsp`.
   - `/sys/kernel/debug/gpio`; battery/power_supply state.
   - E-Ink update traffic: capture SPI/I2C around a full and a partial refresh (logic analyser).
7. Probe the panel: read the waveform/LUT blob at `WAV_ADDR = 0x6be00000` (E-024) from RAM/initrd.
8. Decode the board file (likely `board-rk29sdk.c`) from `/system` or kernel source (Q-002).

Output of Phase 1 feeds SOC-REGISTER-MAP.md / GPIO-PINMAP.md and E-Ink findings. **No writes yet.**

## Phase 2 — RAM boot only (our firmware, no flash write)

9. Load `tb176fl-kernel` into RAM via Rockchip LOADER mode (non-destructive "ldr"):
   - MASKROM/LOADER downloads the usbplug, then our binary; linker script already targets
     `firmware/kernel/linker/qemu.ld`.
   - Confirm UART milestones 00..11 emit on the real device before any flash activity.
10. On success, capture real device timings and indices: which milestones, panics, reset reasons.
11. Only after a successful RAM-only boot: review whether the board address provisional
    (`RK29_UART0_BASE_PROVISIONAL = 0x11000000`) is right on this device; do not write any other
    register until confirmed (ADR 0009).

## Phase 3 — Read flash safely (dump, not modify)

12. From MASKROM/LOADER mode, **dump** (read) kernel/boot/recovery/backup partitions to host
    with the Rockchip tool; store with SHA-256. Back up the full NAND dump.
13. Compare against `research/factory-firmware/extracted/MANIFEST.json` (offsets/hashes) to detect
    factory revisions; document any difference.

## Phase 4 — DESTRUCTIVE operations (gated, last)

Every step below writes to flash or wipes state. Run only after Phases 0–3 pass, with a verified
flash dump and a known-good image at hand.

- `DESTRUCTIVE / NOT VERIFIED ON DEVICE`: Enter MASKROM and run "Erase IDB" + Upgrade with the
  stock image (the stock flashing flow). Repeat only if a factory reset is truly needed.
- `DESTRUCTIVE / NOT VERIFIED ON DEVICE`: Repartition NAND or change mtdparts.
- `DESTRUCTIVE / NOT VERIFIED ON DEVICE`: Flash our kernel into the `kernel` partition.
- `DESTRUCTIVE / NOT VERIFIED ON DEVICE`: Any register write to RK2918 peripherals (GPIO, I2C,
  SPI, EBC, VPU) before ADDR is verified.
- `DESTRUCTIVE / NOT VERIFIED ON DEVICE`: Write waveform/LUT to SPI flash.
- `DESTRUCTIVE / NOT VERIFIED ON DEVICE`: Wipe `userdata`/`user`/`cache`.

## Stop conditions

- Any sign of voltage/clock anomaly, smoke, reset loop, or unresponsive UART/USB.
- If a flash dump does not match MANIFEST after a read (read path suspect); stop and reassess.
- If UART does not show milestones in order (vector-table/trampoline issue on real silicon).

## Cross-ref

`docs/hardware/HARDWARE-UNKNOWNS.md`, `docs/research/BOOT-CHAIN.md`, `docs/development/BUILD.md`.
