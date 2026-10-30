# Desktop Companion — teXet TB-176FL engineering console

A Tauri v2 + Svelte 5 (runes) + TypeScript console for developing the
bare-metal firmware **without the device**.

It is a *development tool*, never the product UI: the firmware has its own
native Rust compositor (ADR 0006). Nothing under `crates/` or `firmware/` may
depend on this app.

---

## What it does

| View | What it shows | Where the data comes from |
|---|---|---|
| **E-Ink preview** | The simulated 600×800 panel, rendered by the real rasteriser; grayscale / threshold / dithered views; a dirty-region overlay of the area the scheduler would drive; the scheduler's mode, waveform, region, changed-pixel count and estimated cost for each refresh intent. | `texet-eink-raster`, `texet-eink-compositor`, `texet-eink-simulator` |
| **Reader** | The parsed DocumentIR (block kinds and text) and the paginated page list, with page navigation. | `texet-document-formats`, `texet-text-layout` |
| **System** | The hardware facts with their confidence labels, read from the research documents and the factory parameter block — real data, not hard-coded strings. | `research/hardware/`, `research/factory-firmware/extracted/parameter.txt` |
| **Boot** | The boot milestone sequence, rendered from the same `texet-diagnostics` crate the kernel uses, so the list cannot drift. | `texet-diagnostics` |

---

## Build and run

```bash
cd apps/desktop-companion

# Frontend only (browser) — builds and runs against the mock dataset.
pnpm install
pnpm build
pnpm dev

# Native shell (Tauri v2)
cd src-tauri
cargo run
```

Backend checks from the repository root:

```bash
cargo check -p desktop-companion
```

### The mock fallback

The frontend talks to the backend through `src/lib/api.ts`, which calls
`window.__TAURI_INTERNALS__.invoke` directly — no `@tauri-apps/api`
dependency. When that global is absent (a plain browser, or a build served
statically) the bridge serves a **mock dataset of the same shape** instead of
failing. That is what makes the UI reviewable without launching the native
shell, and it is why `pnpm build` never depends on the Rust side.

The mock path is a development convenience, not a substitute for the real
backend: values shown under `BACKEND: MOCK` are samples, not measurements.

---

## Verification status

| Check | Command | Result |
|---|---|---|
| Frontend build | `pnpm build` | **pass** — 118 modules, `dist/` produced |
| Backend compiles | `cargo check -p desktop-companion` | **pass** |
| Backend commands exercised | — | **not verified** — the Tauri runtime was not launched in this environment |
| Native shell on macOS | `cargo run` (in `src-tauri`) | **not verified** — no display session was available |

The commands are real and they call the real domain crates:
`list_fixtures`, `load_document`, `paginate`, `render_page_pgm`,
`simulate_refresh`, `read_hardware_facts`, `read_boot_milestones`. The
backend contains **no** duplicated rendering or scheduling logic — if this
console and the CLI ever disagree, the fix belongs in the shared crate.

---

## Layout

```
apps/desktop-companion/
├── src/
│   ├── App.svelte            shell, navigation, status bar
│   ├── lib/api.ts            Tauri bridge + mock dataset + PGM decoder
│   └── lib/
│       ├── Preview.svelte    E-Ink preview, view modes, dirty overlay
│       ├── Reader.svelte     DocumentIR + pagination
│       ├── SystemInfo.svelte hardware facts with confidence
│       └── BootDiag.svelte   milestone timeline
├── src-tauri/
│   └── src/lib.rs            the commands (thin adapters over the crates)
└── package.json
```

The shared rasteriser lives in the workspace, not in this app:
`crates/eink-raster` (bitmap font + page → framebuffer + PGM encoder). Both
this console and `apps/simulator-cli` use it, which is what makes a
frame-by-frame comparison between them meaningful.
