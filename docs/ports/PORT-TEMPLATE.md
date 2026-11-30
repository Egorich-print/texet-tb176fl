# <Vendor> <model> port

> Copy this file to `<vendor>-<model>.md`. Replace every placeholder. Keep
> unknowns as `UNKNOWN`; do not fill gaps from a similar device.

* **Status:** `PROPOSED | RESEARCH | HOST_TESTED | EMULATOR_BOOT | HARDWARE_BOOT | PANEL_VERIFIED`
* **Tracking issue:** <URL>
* **Maintainer/tester:** <GitHub handle or “unassigned”>
* **Exact model / board revision:** <value + evidence>
* **Last verified:** <YYYY-MM-DD>
* **Tested image SHA-256:** <hash or N/A>

## 1. Hardware inventory

| Component | Exact value | Confidence | Evidence / method |
|---|---|---|---|
| SoC and CPU/ISA |  | `UNKNOWN` |  |
| RAM origin, size, reserved windows |  | `UNKNOWN` |  |
| Storage type, geometry and partitions |  | `UNKNOWN` |  |
| Panel size, resolution and grey levels |  | `UNKNOWN` |  |
| E-Ink controller / interface |  | `UNKNOWN` |  |
| Waveform source and format |  | `UNKNOWN` |  |
| PMIC, panel rails, VCOM, temperature |  | `UNKNOWN` |  |
| Touch and physical keys |  | `UNKNOWN` |  |
| Frontlight |  | `UNKNOWN` |  |
| Wireless / USB |  | `UNKNOWN` |  |
| UART / other debug interface |  | `UNKNOWN` |  |

## 2. Boot and recovery

* Factory boot chain and image/container format:
* Loader entry procedure:
* UART parameters and safe electrical connection:
* Factory update/reset route:
* Tested recovery route and result:
* Factory backup locations and SHA-256 (do not attach private/proprietary dumps):
* Known irreversible operations and how they are avoided:

## 3. Memory and platform contract

* ISA/ABI and target:
* Reset/handover registers or boot-info structure:
* Linker origin and stack location:
* RAM/reserved regions:
* Interrupt controller and timer:
* Pinmux, GPIO and clock sources:

Every MMIO constant needs a target-specific evidence reference. List only
verified/provisional definitions here; guessed addresses do not enter code.

## 4. Panel and power contract

* Source framebuffer format and DMA requirements:
* Dirty-region/partial/full refresh modes:
* Mode IDs and phase/temperature mapping:
* Waveform provenance and redistribution permission:
* Power-on/off order and timing evidence:
* VCOM source, value selection and verification:
* Safe fault state:

Synthetic waveforms are host/emulator-only and must never be presented as a
real-panel implementation.

## 5. Implementation map

| Layer | Crate/module/file | Notes |
|---|---|---|
| Reused domain crates |  |  |
| SoC platform |  |  |
| Board definition |  |  |
| Boot/linker/packaging |  |  |
| Panel backend |  |  |
| Input/network/media backends |  |  |
| Host simulator/fakes |  |  |

If a crate is added, update the root `Cargo.toml` and
`docs/architecture/MODULE-BOUNDARIES.md`.

## 6. Verification matrix

| Check | Command / procedure | Result | Evidence |
|---|---|---|---|
| Host tests | `cargo test` | Not run |  |
| Firmware portability | `bash scripts/check-firmware-portability.sh` | Not run |  |
| Emulator boot |  | Not run |  |
| Hardware boot |  | Not run |  |
| Panel waveform/VCOM |  | Not run |  |
| Visible refresh |  | Not run |  |
| Recovery |  | Not run |  |
| Full gate | `bash scripts/gate.sh` | Not run |  |

Record skips separately. A host or emulator result does not prove physical
hardware behaviour.

## 7. Fixtures and third-party material

List sources, versions/commits, licences, hashes and redistribution terms. Do
not commit proprietary originals, personal data or secrets. Link the relevant
entries in `docs/THIRD-PARTY-LICENSES.md` and the reference manifest.

## 8. Open problems and non-goals

| ID | Problem / unsupported feature | Evidence | Next safe experiment |
|---|---|---|---|
| P-001 |  | `UNKNOWN` |  |

## 9. Change log

* `<YYYY-MM-DD>` — port proposed; no hardware execution claimed.
