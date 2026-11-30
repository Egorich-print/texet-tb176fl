## What changes?

<!-- Keep the PR focused. Link the issue and port document where applicable. -->

## Evidence and hardware scope

- Device / board revision:
- Evidence IDs or source references:
- Highest demonstrated level: `HOST_TESTED` / `EMULATOR_BOOT` / `HARDWARE_BOOT` / `PANEL_VERIFIED`
- Tested image SHA-256 (if any):

<!-- Host and emulator results are not physical-panel verification. -->

## Verification

- [ ] `cargo test`
- [ ] `bash scripts/check-firmware-portability.sh`
- [ ] `bash scripts/run-qemu-smoke.sh`
- [ ] `bash scripts/check-mission-rules.sh`
- [ ] `bash scripts/gate.sh`
- [ ] Responsive UI checked at desktop and narrow widths (UI changes)
- [ ] Not run / not applicable items are explained below

Actual results, skips and remaining failures:

## Safety, architecture and licensing

- [ ] No command added to the default workflow writes attached hardware.
- [ ] No guessed MMIO, GPIO, voltage, partition map or real-panel waveform is introduced.
- [ ] Recovery and explicit write authorisation are documented for hardware execution.
- [ ] New crates are registered in the workspace and `MODULE-BOUNDARIES.md`.
- [ ] New dependencies/references have source, version and licence records.
- [ ] No proprietary originals, personal dumps, credentials or private keys are included.
- [ ] The contribution can use the licence applicable to each changed area (`GPL-3.0-or-later` firmware; `Apache-2.0 OR MIT` portable/host side).

## Known limitations and follow-up

<!-- State what remains UNKNOWN and the next safe test. -->
