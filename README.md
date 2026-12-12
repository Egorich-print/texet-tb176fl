<div align="center">

# teXet TB-176FL

**An open reader environment built for electronic paper.**<br>
A reusable document and UI core, a persistent E-Ink simulator, and a<br>
bare-metal ARMv7-A reference port written in Rust.

[![Rust 1.100](https://img.shields.io/badge/Rust-1.100.0-24292f?logo=rust)](rust-toolchain.toml)
[![ARMv7-A](https://img.shields.io/badge/ARMv7--A-bare--metal-497959)](firmware/kernel)
[![Licence](https://img.shields.io/badge/licence-GPL--3.0%20%2F%20Apache--2.0%20%2F%20MIT-476582)](LICENSE)

[Quick start](#quick-start) · [Port your reader](PORTING.md) · [Project map](docs/PROJECT-GRAPH.md) · [Current status](#hardware-status)

</div>

> [!WARNING]
> **Development firmware, not an installer.** The kernel boots on the reader,
> but the physical display has not shown a readable Home screen. The default
> panel path requests a PMIC EEPROM write. Do not flash or reboot Board92
> to try the UI. Use the host simulator instead.

## A reader designed around E-Ink

Documents, pagination, rasterisation, interface state and refresh planning share
one portable core. The same rendering path can run on the host, in the panel
simulator, under QEMU and in the bare-metal reference port.

<div align="center">
  <img src="tests/golden/ui-home.png" alt="Reader library screen" width="30%">
  <img src="tests/golden/ui-reader.png" alt="Book reading screen" width="30%">
  <img src="tests/golden/ui-settings.png" alt="Reading settings screen" width="30%">
  <br>
  <sub>Home, reader and settings rendered on the host. These are not photographs of the device.</sub>
</div>

- **Real documents:** TXT, Markdown, EPUB, FB2, DOCX, JSON, CSV, PNG and JPEG.
- **E-Ink-aware rendering:** dirty regions, refresh modes and persistent simulated glass.
- **Portable by construction:** hardware policy stays separate from document and UI code.
- **Evidence-led hardware work:** emulator results are never presented as physical-device proof.

## Quick start

Rust **1.100.0** is pinned in [`rust-toolchain.toml`](rust-toolchain.toml).

The terminal demo needs no reader, vendor firmware or desktop companion.
The optional gallery also uses Python 3.

```bash
# From the root of your local checkout:

# Read a document in the terminal simulator
cargo run -p simulator-cli -- tests/fixtures/sample.md --format md --ascii

# Render the bundled library and open its visual page gallery
python3 scripts/sim-play.py --all --open

# Run the default host tests and the offline display model
cargo test
python3 tools/kernel-recover/ddr_model.py
```

For the bare-metal emulator, board-image tooling and the complete verification
suite, follow the [project graph](docs/PROJECT-GRAPH.md). No attached device is
needed for the host tools, tests or simulator.

## Hardware status

**12 December 2026 · First readable Home**

| Question | Evidence so far |
| --- | --- |
| Does the board boot? | Yes. The kernel reports boot completion over UART. The front light and loader round trip have worked on hardware. |
| Does the ink move? | Yes. Illuminated photographs show different light and dark fields. Board92 still produced no legible Home labels. |
| Are the pixels packed correctly? | The [offline model](tools/kernel-recover/ddr_model.py) reconstructs the archived Board83 frame exactly. This checks what the CPU wrote, not how the display controller read it. |
| Can the same boot render twice? | Host tests reuse the frame buffers across reset → Home pairs. The real 16 MiB heap and the second physical refresh remain untested. |
| Is another run safe? | Not established. The opt-in `vcom-held` path is an offline experiment, not clearance to power the panel. The voltage sweep remains on hold. |

The next milestone is a lit, timed photograph showing **ЧАСЫ**, **НЕДАВНИЕ**
and **БИБЛИОТЕКА** in their expected positions. A successful interrupt, a CRC
or a darker screen is not a substitute. See the [experiment report](reports/home-2026-12-12/REPORT.md),
[Board83 observations](docs/BOARD83-STATUS.md) and [emulator plan](docs/EMULATOR-PLAN.md).

## Port your reader

The reusable core is useful before any device-specific code exists. A new port
adds its own boot contract, memory map, panel power path, waveform provenance,
input drivers and recovery procedure.

1. **Identify the hardware** and establish a non-destructive recovery path.
2. **Build a host model** using the existing document, UI and refresh seams.
3. **Add an emulated boot**, then proceed to read-only physical diagnostics.
4. **Treat installation separately:** exact image hashes, backups and read-back
   verification are mandatory.

Start with the [porting guide](PORTING.md), browse the [port registry](docs/ports/README.md),
or [open a new-port issue](../../issues/new?template=new-port.yml). The RK2906
implementation is a reference, not a universal HAL or a drop-in image for other
readers.

## Reference hardware

| | teXet TB-176FL |
|---|---|
| **Processor** | Rockchip RK2906 · single Cortex-A8 · ARMv7-A |
| **Memory** | 256 MiB RAM |
| **Display** | 600 × 800 greyscale E-Ink |
| **Storage** | 4 GB MLC NAND |
| **Desktop companion** | Tauri v2 · Svelte 5 · TypeScript |

## Find your way around

| I want to… | Start here |
|---|---|
| Understand components and workflows | [Project graph](docs/PROJECT-GRAPH.md) |
| Locate a particular source file | [Complete file inventory](docs/PROJECT-INVENTORY.md) |
| Follow current hardware work | [Home report](reports/home-2026-12-12/REPORT.md) · [Dated history](docs/MISSION-STATE.md) |
| Understand the architecture | [Architecture overview](docs/architecture/OVERVIEW.md) |
| Contribute code or a port | [Contributing guide](CONTRIBUTING.md) |
| Report a security concern | [Security policy](SECURITY.md) |

## Licence

Portable libraries, host tools and research documents use **Apache-2.0 OR MIT**.
The board firmware and its combined image use **GPL-3.0-or-later**. See the
[licence guide](LICENSE) for the exact boundaries and third-party terms.
