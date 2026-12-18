# teXet TB-176FL · A Rust reader for E-Ink

Read a document in a terminal, inspect the rendered pages, or follow a frame
from the reader UI to a real Rockchip display controller. This project combines
a portable Rust reader, a persistent E-Ink simulator and an experimental
bare-metal port for the teXet TB-176FL.

[Quick start](#quick-start) · [Hardware status](#hardware-status) · [v92 report](reports/home-v92-2026-12-18/REPORT.md) · [Porting guide](PORTING.md) · [Documentation](docs/INDEX.md)

> [!WARNING]
> **Use the simulator to try the reader.** The board boots and moves ink, but
> Home is still unreadable on the physical panel. Shutdown also reports a clock
> gate mismatch. This is research firmware, not an installer or a release.
> The default panel path can request a PMIC EEPROM write.

<p align="center">
  <img src="tests/golden/ui-home.png" width="31%" alt="Home with clock, recent books and library">
  <img src="tests/golden/ui-reader.png" width="31%" alt="A paginated book in the reader">
  <img src="tests/golden/ui-settings.png" width="31%" alt="Reader settings">
  <br>
  <sub>Home · Reader · Settings — digital reference frames rendered on the host, not photographs.</sub>
</p>

## Quick start

Install [rustup](https://rustup.rs/), clone this repository and run the
example from the project root. The repository [pins Rust 1.100.0](rust-toolchain.toml). The first
build downloads the toolchain and dependencies. No reader, factory firmware
or desktop companion is needed for these examples.

```bash
cargo run --locked -p simulator-cli -- tests/fixtures/sample.md --format md --ascii
```

The simulator parses and paginates the Markdown fixture, renders it and
reports how it would refresh the simulated panel. To see the pages as images,
use the optional Python 3 gallery. To compare the interface with the checked-in
references, run the UI harness instead.

```bash
# Render the bundled documents and open a local gallery
python3 scripts/sim-play.py --all --open

# Check 30 UI frames, including empty states, menus and search results
cargo run --locked -p ui-harness -- --check tests/golden/ui/screens.fnv
```

## How a page reaches the screen

| Stage | What it does | Source |
| --- | --- | --- |
| Documents | Parse text and structured documents, lay out lines and paginate. The [fixtures](tests/fixtures) include TXT, Markdown, EPUB, FB2, DOCX, JSON, CSV, PNG and JPEG. | [Formats](crates/document-formats) · [Layout](crates/text-layout) |
| Reader | Track the library, current page, bookmarks and notes. Turn input into screen state. | [Application](crates/reader-app) · [State](crates/reader-state) · [UI model](crates/ui-model) |
| Rendering | Draw text and controls into a greyscale frame and plan which regions need refreshing. | [UI](crates/ui-render) · [Rasteriser](crates/eink-raster) · [Compositor](crates/eink-compositor) |
| Simulation | Keep the previous simulated page and inspect refresh modes, regions and phase costs. | [Panel model](crates/eink-simulator) · [CLI](apps/simulator-cli) · [UI harness](apps/ui-harness) |
| Reference board | Prepare the previous and current frame buffers, sequence panel power and drive the E-Ink display controller (EBC). | [RK29 platform](crates/platform-rk29) · [Drivers](firmware/drivers) · [Kernel](firmware/kernel) |

The [desktop companion](apps/desktop-companion) is a separate Tauri v2,
Svelte 5 and TypeScript application. A working host screen or input event does
not establish that the matching device driver works on the reader.

## Hardware status

**18 December 2026 · v92 · physical run 94**

The TB-176FL uses a **Rockchip RK2906** (Cortex-A8, ARMv7-A), 256 MiB of RAM,
4 GB of Micron MLC NAND and a 600 × 800 portrait E-Ink panel. The factory
kernel exposes a 190 MiB memory window. The historical Rust feature
`rk2918` is not the chip identification. See the [teardown evidence](research/device/TEARDOWN-EVIDENCE.md).

The kernel boots, reports over UART and controls the front light. A return to
RockUSB has been demonstrated. The open question is why a digitally correct
Home frame still produces bands, geometric distortion and a dark lower region.

| Test | Result | What it establishes |
| --- | --- | --- |
| Digital reference | The Home frame and both packed planes matched v91 in v91p and v92. | The input to the experiment stayed the same. |
| Controller read-back | In v92 the two base registers held the same white buffer after reset, then separate previous and current addresses after Home. | The new address sequence reached the EBC registers. It does not show which bytes DMA fetched. |
| Camera, synchronised with UART | Neither v91p nor v92 showed **ЧАСЫ**, **НЕДАВНИЕ** and **БИБЛИОТЕКА** legibly in the expected positions. | Both runs failed optical acceptance, despite completed interrupts. |
| Shutdown | `CLKGATE3` read `0x000003C7` instead of `0x002003C7` under the check mask. | A separate shutdown issue remains open. |

The [v92 report](reports/home-v92-2026-12-18/REPORT.md) compares the v91p
probe (run 93) with v92 (run 94). These version names belong to the panel
series, not the [older Board92 experiment](reports/home-2026-12-12/REPORT.md).
The opt-in `vcom-held` path was used on hardware. Its register checks do **not**
measure panel voltage. The 22 °C waveform selection was configured, and the
72 MHz pixel clock is calculated, not measured.

### Inspect the evidence

- [Run ledger](research/eink/PANEL-RUNS-2026-12-17.tsv) and [lab notebook](research/eink/PANEL-NOISE-2026-12-17.md) — chronological records, including repeated runs and negative results. The first ledger column is a version, not a run number.
- [Register map](reports/v92-audit/map.html) — open the local HTML file in a browser to compare all 256 EBC reads. The [v91p](reports/v92-audit/v91p.txt) and [v92](reports/v92-audit/v92.txt) summaries are plain text.
- [Factory comparison](reports/v92-audit/oracle.py) and [output](reports/v92-audit/oracle.txt) — selected ARM routines with a simulated successful waveform callback, not a boot of the factory OS. The actual FIFO contents, electrical signals and panel temperature remain unknown.

Factory images, waveform payloads, private flash backups and camera captures
are not distributed. Some lab scripts require those local inputs. A prepared
image [register entry](research/device/prepared-images.json) identifies a
build; it is not permission to install one.

## Development and porting

```bash
cargo test --locked
cargo test --locked --manifest-path firmware/kernel/Cargo.toml
bash scripts/check-mission-rules.sh
```

The bare-metal kernel is separate from the default host workspace. The QEMU
and board linker layouts differ: a QEMU executable is **not** a board image.
See the [link address notes](research/boot/BOARD-LINK-BASE.md) and
[recovery plan](docs/flashing/RECOVERY-PLAN.md) before any hardware work.
The [contributing guide](CONTRIBUTING.md) covers the full validation gate;
some checks need local vendor inputs not present in a public clone.

For another reader, start with the [port template](docs/ports/PORT-TEMPLATE.md)
and [port registry](docs/ports/README.md). Reuse the document and UI layers,
but establish the new board's own memory map, panel power sequence, waveform
source and recovery path before testing it.

[Architecture](docs/architecture/OVERVIEW.md) · [Project graph](docs/PROJECT-GRAPH.md) · [File inventory](docs/PROJECT-INVENTORY.md) · [Security policy](SECURITY.md)

## Licence

Portable crates, host tools, the desktop companion and research documentation:
**Apache-2.0 OR MIT**. The kernel, drivers and combined firmware image:
**GPL-3.0-or-later**. See [licensing boundaries](LICENSE) and
[third-party notices](docs/THIRD-PARTY-LICENSES.md).
