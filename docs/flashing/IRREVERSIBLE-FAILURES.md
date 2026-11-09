# Irreversible failure modes — what can permanently damage this device

**Date:** 2026-11-04 · **Scope:** the teXet TB-176FL (Rockchip **RK2906**, 600×800
E-Ink, TPS65185 panel PMIC, ACT8931 charger/PMIC, Micron 4 GB NAND).

The mission's firmware rules require the possible **irreversible** failures to be
described separately from the recoverable ones. This is that document. Every
entry states what breaks, how it is recognised, and what the project does to
avoid it.

Nothing described here has been attempted on the device. The repository's
write-side is inert: `scripts/rkflashtool-watch.sh` only ever calls
`rkflashtool v`, `n`, `p` and `r` (read-only). The destructive set
(`w`, `j`, `P`, `e`, `M`, `B`, `b`) is defined only in the canonical table
in `FLASHING-ROUTES.md` and is never invoked.

---

## 1. The panel itself — the expensive failure

| # | Failure | Why it is irreversible | How it is avoided here |
|---|---|---|---|
| P1 | **VCOM / rail voltages driven out of spec** | The panel's gate drivers are specified for a narrow window; over-driving VGH/VGL/VCOM can permanently destroy the display's transistors | The TPS65185 is programmed over I²C — we never touch it until its register map is verified from the datasheet, and the project's rules forbid guessing voltages or power-on sequences |
| P2 | **A refresh with a wrong or missing waveform** | The waveform defines the grey-level drive sequence; a mismatched waveform bakes the wrong levels into the panel's bistable cells | **Implemented**: the scheduler knows which waveforms the panel has (`WaveformAvailability`) and degrades to the slowest available mode, or refuses the update entirely (`BackendError::NoWaveform`) — and the firmware ships no waveform of its own, it reads the device's own `rkf` blob |
| P3 | **Partial refresh against an unknown residual image** | Partial updates assume a known starting state; if the residual is wrong, the ghosting accumulates in the glass | **Safe state** (implemented): after `max_consecutive_failures` failed refreshes the panel is declared faulted and is not driven again — `crates/eink-core` (`RefreshScheduler::report_failure`), `crates/eink-compositor` (`Compositor::refresh` returns `BackendError::PanelFaulted` before touching the backend) |
| P4 | **Refresh with a collapsing battery** | E-Ink refreshes are long and draw real current; a refresh that starts at a low battery and finishes flat can leave permanent artefacts | The vendor driver checks the battery through the SoC's **ADC** before an E-Ink operation (`rk29_adc_ebc_battery_check`); the same guard is required of our runtime |
| P5 | **Ignoring temperature** | The waveform is temperature-indexed (0–49 °C); the wrong temperature band gives a washed-out or stuck image, and repeated abuse is not recoverable | The LUT codec keeps the per-mode temperature tables (`research/eink/VENDOR-LUT-CODEC.md` §7.2) and the driver clamps the range |
| P6 | **Driving the 8-bit panel bus on GPIO0 wrongly** | The bus is a *parallel* interface (data + clock + latch enable + six chip selects) — a SPI-style driver would put arbitrary levels on the panel's address/data lines | ADR-0012: the driver targets the EBC's 8-bit bus, not SPI; the bus timing is still `UNKNOWN` and is listed as a device-side open item |

**Recovery:** none of P1–P6 is recoverable. A damaged panel means a dead
reader. This is the reason the whole E-Ink path in this project is gated on
device-verified waveforms.

## 2. The flash and the loader

| # | Failure | Why it is irreversible | How it is avoided here |
|---|---|---|---|
| F1 | **Erasing the IDB (ID block)** | The vendor's own flow ("Erase IDB") throws away the loader's factory ID block; if the replacement is not exactly right, the device stops booting into its loader | Never invoked here — `rkflashtool` is used read-only, and the erase step belongs to the vendor updater, not to this project |
| F2 | **Writing the factory image's partition layout** | The factory image's RKAF table is the SDK's `rk28xxnand` layout (system = 112 MiB) while the device's own parameter block declares `rk29xxnand` (system = 256 MiB, 10 partitions). A reflash that installs the image's table would lay the flash out differently from what the shipped device expects — and the `user` partition holds the books | The prepared SD-card image is built to be **verified byte-identical** to the factory update, and the partition difference is documented (`research/factory-firmware/extracted/PARTITION-MAP.md`, `RKAF.json`) so it is never silently assumed compatible |
| F3 | **A DDR init blob for the wrong part** | The RK2906 lacks the A15 address pin that the RK2918 part has; an init sequence written for the wrong die can hang the DDR controller, and repeated attempts stress the DRAM | No DDR init blob is loaded from this project today. The SoC is **RK2906** (`E-002b`), and the loader for it is the one inside the factory image. The RAM boot proposed in `docs/flashing/RAM-BOOT-BRIEF.md` would load **that** blob — the factory's own, for this die, pinned by a SHA-256 — and never a foreign one; it is a one-shot experiment, because repeated attempts stress the DRAM |
| F4 | **A wrong parameter block** | The parameter block carries the NAND identity, the ATAG address, the kernel load address and the cmdline. A wrong one makes the loader read the wrong geometry or jump to the wrong address | `rkflashtool p` only *reads* it; the repository's own parameter block is the extracted factory one, never a rewritten one |
| F5 | **NAND wear from repeated writes** | The `user` partition is the book library; the `cache` and `userdata` partitions are written on every boot | No write path exists in this project at all |
| F6 | **Powering the SoC through the wrong USB path** | Feeding VBUS into a rail that is not meant to be fed can latch the PMIC into a protection state | The board's own charger (ACT8931) manages VBUS; the project never drives the USB port's power |

**Recovery:** F1–F4 are recoverable only through the Rockchip MASKROM/LOADER
path (the vendor's "Erase IDB" dance), which needs a Windows `rockusb` driver or
a from-scratch MASKROM tool. F5–F6 are not recoverable at all.

## 3. The two ways this project could still cause damage

Both are *avoidable by construction*, and both are worth naming explicitly:

1. **A wrong waveform applied to the real panel.** Mitigated by the waveform
   guard in the driver and by never shipping a guessed waveform.
2. **A blind RAM-boot with a foreign DDR init.** Mitigated by never loading a
   foreign DDR blob: today none is loaded at all, and the RAM boot proposed in
   `docs/flashing/RAM-BOOT-BRIEF.md` loads only the blob the factory image ships
   for this SoC, pinned by a hash and run once.

Everything else in the repository is read-only by construction: the firmware
crates have no MMIO writes at all (ADR-0009), the tools write only into
`research/` and `/tmp`, and the device-facing scripts touch the device with
`cat`, `ls`, `dmesg`, `dd` (read) and `rkflashtool v/n/p/r` — all reads.

## 4. What is still unknown about the damage model

* The panel's absolute voltage limits (the datasheet for this panel is not in
  the factory image; the TPS65185 register map is public, the *panel's* limits
  are not).
* Whether the panel tolerates a refresh at the very bottom of the 0–49 °C band
  the driver clamps to.
* How the ACT8931's `ACT_DCDC3` (declared by the board, not by the kernel's
  driver table) is actually used — `E-114`.

Cross-ref: `docs/flashing/FLASHING-ROUTES.md`, `docs/flashing/RECOVERY-PLAN.md`,
`docs/adr/0009-refuse-to-fabricate-rk2918-mmio-addresses.md`,
`research/eink/EBC-PANEL-INTERFACE.md`, `research/device/TEARDOWN-EVIDENCE.md`.
