# Module Boundaries — teXet TB-176FL

This document fixes who may depend on whom. The rule in §1 is non-negotiable
and is enforced by reviewing `Cargo.toml` dependency lists: firmware code
must never depend on Tauri, Svelte or host crates.

## 1. Hard rule

* `firmware/kernel` and any future driver crate must not depend on
  `apps/desktop-companion`, on Tauri, on any host GUI toolkit or on any
  crate that requires an OS.
* The companion application is the only crate that may link Tauri.
* Domain crates (`crates/*`) must stay `no_std`-capable: optional `alloc`
  only, default features off.

## 2. Per-crate table

| Crate | Responsibility | May depend on | Must not depend on |
|---|---|---|---|
| `common` | Geometry (`Dimensions`, `Rect`, `Point`), `Gray`, pixel helpers | nothing | any I/O, any UI |
| `diagnostics` | Boot milestone protocol (`Milestone`, `BootLog`, `CollectingSink`, `render_trace`) | `common` | alloc, MMIO, UI |
| `eink-core` | Framebuffer, dirty regions, refresh scheduler, `PanelState`, `SchedulerPolicy` | `common` | hardware, UI |
| `eink-compositor` | `Compositor`, `PanelBackend` trait, `Surface`, refresh orchestration | `common`, `eink-core` | hardware, UI, Tauri |
| `eink-simulator` | Host panel, `GhostingModel`, PGM/ASCII output, `PanelBackend` impl | `common`, `eink-core` | firmware MMIO, real HW |
| `document-core` | `DocumentIR`, `FixedDocument`, `Renderer`, `ParseError` | `common` | file I/O, fonts |
| `document-formats` | TXT / Markdown / JSON / CSV / EPUB / FB2 / DOCX / ODT / PNG parsers, and the single format list every caller asks | `document-core`, `common` | filesystem, network |
| `text-layout` | Line breaking, pagination, measurement interface | `document-core`, `common` | rendering, fonts |
| `media-core` | Media API, `DecoderBackend`, mock decoder, playback policy | `common` | any decoder, HW decode |
| `network-core` | `NetworkDevice`, `LoopbackDevice`, `DisplayCapabilities`, tiling | `common` | TCP/IP stack, Wi-Fi driver |
| `streaming-protocol` | Wire-format encode/decode for companion rendering | `common` (alloc) | transport, HTTP |
| `remote-render` | Tiles a frame to the device's budget and pushes it; the receiver assembles it back | `common`, `eink-core`, `streaming-protocol`, `network-core` | transport, HTTP |
| `eink-raster` | The rasteriser and the bitmap face | `common`, `document-core`, `text-layout` | MMIO, hardware |
| `platform-rk29` | The **verified-only** RK29 HAL: the EBC register block, the modes, the waveform codec | `common`, `eink-core` | any *unverified* address — every MMIO constant here is `VERIFIED` or `PROVISIONAL` and labelled |
| `ui-model` | The device's thirteen screens, their layout, the hit test and the navigation rules — what a touch *means* | `common` | hardware, UI toolkit |
| `ui-render` | Draws the interface into a frame | `common`, `eink-core`, `ui-model`, `eink-raster` | hardware |
| `ui-kit` | The content inside a panel: list rows, the status bar, a dialog, a progress view | `common`, `eink-core`, `eink-raster`, `ui-model` | hardware, I/O |
| `reader-state` | Position, bookmarks, history | `common` (alloc) | file I/O beyond the host adapter, any dependency |
| `ram-fs` | The bounded, RAM-backed file store: a named file is a sequence of bytes | `common` (alloc) | the flash, MMIO, any driver |
| `reader-app` | The reader itself: the shelf, opening a book, paging, find, and drawing the page into the interface's page panel | `common`, `document-core`, `document-formats`, `text-layout`, `eink-core`, `eink-raster`, `ui-model`, `ui-render`, `reader-state`, `ram-fs` | the flash, MMIO, any driver, Tauri |
| `firmware/drivers` | `Rk29Panel` — the real E-Ink register writes. **The only crate that may touch hardware registers** | `common`, `eink-core`, `platform-rk29` | apps, Tauri, all host crates |
| `firmware/kernel` | Bare-metal boot, vector table, UART, milestones | `common`, `diagnostics`, `firmware/drivers` via traits, `reader-app` | apps, Tauri, all host crates |
| `apps/simulator-cli` | Host reader + simulated panel output | all domain crates | none cross-boundary |
| `apps/desktop-companion` | Tauri/Svelte engineering console | domain crates via IPC | firmware |

## 3. Cross-boundary rules

* No MMIO in algorithm crates. MMIO registers are described only in
  firmware and driver leaves, behind feature gates.
* The **kernel** may read one *physical memory window* — the EBC window at
  `0x6BE00000`, where the loader has already staged this board's waveform
  container before the kernel runs (`E-210`) — and only behind the
  `ebc-window` feature. It is **not** MMIO: no register is touched, and the
  bytes are the loader's, not the kernel's. The driver leaves still own every
  register write.
* `PanelBackend` is the only route from compositor to panel hardware. Nothing
  above the compositor calls a panel directly.
* `DecoderBackend` is the only route from media to a codec. Nothing above
  media-core chooses a decoder.
* Parsers in `document-formats` return `DocumentIR` only; they never hold
  file descriptors or OS handles. Input is always `&[u8]`.
* `streaming-protocol` encodes and decodes byte buffers; it never performs
  I/O.
* `network-core` tiling and capability logic is pure; device traits live there
  but implementations live in firmware or in test fakes.
* The simulator must use the same compositor code path as firmware; no
  `#[cfg(host)]` forks inside the compositor.

## 4. Dependency direction

```text
          +---------------- application + companion layer ----------------+
          | apps/simulator-cli | apps/desktop-companion                    |
          +--------------------------+----------------------------------+
                                     |
              +----------------------v----------------------+
              |                 domain crates                |
              | document-core  document-formats  text-layout   |
              | media-core     network-core     streaming-... |
              | eink-core      eink-compositor  eink-simulator |
              +----------------------+-----------------------+
                                     |
              +----------------------v----------------------+
              |              firmware/kernel                  |
              |  common + diagnostics + trait interfaces     |
              +---------------------------------------------+
                                     |
                              physical device
```

Edges may only point down. A crate depending on something above it is a
defect, even if the build still succeeds.

## 5. Ownership notes

* `common` is the lowest common denominator and must stay trivially small.
* `diagnostics` is deliberately allocation-free and must remain so — it is
  used before the heap exists.
* `eink-compositor` is the one place where drawing policy lives; `eink-core`
  provides data structures and scheduling only.
## 6. Validation procedure

Before a change is merged, review these concrete checks:

* read every `[dependencies]` block touched by the PR;
* confirm no firmware crate gains `tauri`, `svelte`, `web-sys`,
  `tokio` (without explicit need), `std`, or any OS crate;
* confirm domain crates remain buildable with
  `cargo build -p <crate>` under `default-features = false`;
* confirm `firmware/kernel` still builds with
  `cargo build --release --target armv7a-none-eabihf`;
* confirm the QEMU smoke test still passes:
  `bash scripts/run-qemu-smoke.sh`.

If a new crate is added, it must be added to `Cargo.toml` (root), tagged
`default-features = false` if it is a domain crate, and listed in §2 of
this document in the same PR. A crate without an entry in §2 is rejected.

## 7. Anti-patterns explicitly forbidden

* Calling `PanelBackend` methods from code outside the compositor's refresh
  path, so the dirty-region tracker is bypassed.
* Storing a `std::fs::File` (or any OS handle) in `document-core` or in a
  parser; input must be `&[u8]`.
* Encoding/decoding wire bytes inside `network-core`; the protocol lives in
  `streaming-protocol`.
* Selecting a decoder inside `media-core` by matching on `Codec` in
  application code; selection happens only inside `DecoderBackend`
  implementations.
* Using `feature = "std"` on a domain crate to enable a hidden firmware-only
  fast path; feature flags may add capabilities but not change outputs.
* Measuring text against a different measurer than the one the rasteriser
  uses; `text-layout` takes a `TextMeasurer` precisely so the two agree.

## 8. Where ownership lives

* Hardware mechanism: firmware and, later, driver crates (not yet present).
* Policy (refresh orchestration, playback policy): compositor and
  `PlaybackPolicy` in `media-core`.
* Algorithm (layout, tiling, framebuffers): `text-layout`, `network-core`,
  `eink-core`.
* Application decisions (which page, which refresh intent): simulator-cli
  and desktop companion only.

Anything that cannot be placed in one of those buckets needs an ADR before
it gets a module.
