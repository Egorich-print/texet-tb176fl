# ADR-0012: The E-Ink panel is reached through the EBC's 8-bit parallel bus, not over SPI

## Status

Accepted (2026-11-04).

## Context

Until 2026-11-04 the project's E-Ink work was based on two assumptions that
turned out to be wrong, and the hardware bring-up (teardown photos plus the
factory kernel's own symbol table and board data) settled both:

* **"The panel is on SPI."** The kernel's pin-mux table gives the SoC's
  function names for all 144 pins. 22 of them sit on GPIO0 and every one of
  them carries an `ebc*` alias: `ebc_sddo0..7` (eight data lines),
  `ebc_sdclk`, `ebc_sdle` (latch enable), `ebc_sdce0..5` (six chip selects),
  `ebc_gdpwr0..2`, `ebc_vcom`, `ebc_border0/1`, `ebc_sdshr` and the
  `ebc_gd*` data/clock/output-enable lines (`E-100`, `E-102`,
  `research/hardware/RK29-PIN-FUNCTIONS.md`). That is a **parallel bus with a
  clock and a latch enable** — the same pins also have `smc*`/`hostdata*`
  aliases because the SoC's Static Memory Controller can be muxed onto them
  instead. Nothing on the panel path is SPI.
* **"The waveform is the only thing that crosses to the panel."** The kernel
  also contains a **complete JPEG2000 codec** — encoder *and* decoder, from the
  `tetraphilia`/OpenJPEG-derived tree, including an E-Ink-specific
  `JP2KEbcotDecodingPasses` module (`E-103`). So the host↔panel data path
  speaks JP2K, not raw greyscale planes.

Two more facts shape the decision: the EBC register block is declared by the
board itself (`0x10114000`, 16 KiB, IRQ 47 — device-verified, `E-113`), and the
driver's own architecture is now known from its 55 symbols: a *DSP buffer list*
(`ebc_add_to_dsp_buf_list`, physical/virtual buffer bases), a dedicated **TI
TPS65185** panel PMIC, a frame timeout, an **ADC battery guard**
(`rk29_adc_ebc_battery_check`) and a clock taken from `hclk_lcdc` with a
cpufreq notifier (`E-112`).

## Decision

The bare-metal E-Ink driver targets **the EBC**: its register block at
`0x10114000` (IRQ 47) and the 8-bit parallel panel bus on GPIO0.

* **No SPI panel driver is written.** If a future board revision turns out to
  use SPI, that is a different driver behind the same `PanelBackend` trait
  (ADR-0002), not a rewrite of the E-Ink core.
* **The EBC register map in `crates/platform-rk29/src/regs.rs` stays the
  authority** for what the firmware may touch (ADR-0009 still applies: no
  address that the factory driver does not touch is written).
* **The driver reproduces the vendor's sequencing, not just its registers:**
  the TPS65185 rail/VCOM sequence, the ADC battery guard before an update, the
  `hclk_lcdc`-derived clock, and the frame timeout.
* **Whether the panel accepts raw greyscale or requires JP2K is left open**
  and must be settled on the device. The compositor keeps emitting raw
  2/4-bit planes; the panel-facing stage is where an encoder would go if the
  answer turns out to be "JP2K only".

## Consequences

Positive:

* The pin-level plan is no longer guesswork: the driver can be written
  against a known 8-bit bus with a known chip-select and latch-enable protocol.
* The energy- and time-critical sequence (rail sequencing, VCOM, battery
  guard) is now on the checklist, which is what keeps a panel from being
  damaged by a refresh on a collapsing VDD.
* The open JP2K question is a bounded, single decision instead of an open
  architectural risk.

Negative / accepted risks:

* The parallel bus timing (setup/hold, the latch-enable protocol, how the
  panel's DSP consumes a buffer) is **not** yet known — it is only visible on
  the device or in a matching BSP. The driver cannot be written blind; it must
  be brought up against the real panel.
* A JP2K encoder may have to be implemented in bare metal (the vendor's is
  C++ inside the kernel and cannot be reused: third-party code must stay out
  of the kernel, ADR-0009). That is a sizeable, isolated piece of work.
* The 9 MiB `win1 buf` window the board declares above the waveform buffer is
  still unexplained; if it turns out to be the panel-DSP buffer pool, the
  buffer handling changes shape (`E-113`).

## References

* `research/eink/EBC-PANEL-INTERFACE.md` — the driver as the kernel implements it.
* `research/hardware/RK29-PIN-FUNCTIONS.md` — the pin-function map.
* `research/hardware/BOARD-DATA-RESOURCES.md` — the board's own resource table.
* `research/EVIDENCE-INDEX.md` — rows `E-100`…`E-113`.
* `crates/platform-rk29/src/regs.rs` — the EBC register map.
* ADR-0002 (compositor/panel-backend split), ADR-0009 (no fabricated MMIO).
