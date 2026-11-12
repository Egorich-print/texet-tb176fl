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
| **E-Ink preview** | The **session glass**: the simulated 600×800 panel, drawn by the reader application the firmware uses — the status bar, the panels and the book's own page, laid out for the page panel and rasterised by the real rasteriser. The console shows **two** pictures: the **glass** (what the panel shows, the ghost included) and the **target** (what the page asked for) — the difference between them *is* the ghost. Grayscale / threshold / dithered views; a dirty-region overlay of the area the scheduler would drive; the scheduler's mode, waveform, region, changed-pixel count, the pixels the panel's own table moved, the ghost left behind and the refresh's **cost in memory** for each refresh intent. A **refresh queue** (steps run one after another against the same glass), a **timed refresh** (an idle refresh every N seconds), a **clean glass** button, and an **export** of the two frames as test frames. | `texet-reader-app`, `texet-eink-raster`, `texet-eink-compositor`, `texet-eink-simulator`, `texet-platform-rk29` |
| **E-Ink panel** | **This board's own E-Ink facts**: the panel's model and code (`ED060SCET1` / `V220_C200_60_WN8231_ED060SCET1_B`), the waveform container's version, size and SHA-256, the EBC window and its second copy — and the **measured phase table** of that container: every refresh mode against every one of the fourteen temperature bands, with the empty `Mode3` path marked (`EPD_PART_GLD16` is not selectable on this panel). | `texet-platform-rk29` |
| **Registers** | **The EBC's register map**: the block (base, size, IRQ), the DSP RAM aperture and the two RAM windows; all 18 registers with their offsets, absolute addresses, what each is, its confidence, **when the factory writes it** (bring-up, power-up, per frame — or never, for the border) and where that claim comes from; and the **31 writes our own driver makes**, in order, with their values. The map is the firmware's own table (each row's offset *is* the constant, so the address cannot drift); the sequence is the **driver's own recording**, pinned in `tests/golden/panel-sequence.txt` and checked against the driver by the gate — not a second copy of the list. | `texet-platform-rk29` (`regs`), the pinned driver recording |
| **Images** | **The prepared board images**: what each one is for, its status (`prepared` / `approved` / `written` / `superseded`), the **voltage it carries and whether that voltage was measured** — the number the decision stands on — the source it was built from, the files it describes and whether they are on this machine, and the **approval**: the date, who gave it (the owner's own, or — since 2026-11-12 — the agent's, under the standing authorisation, `E-352`), its scope and the **SHA-256 it is bound to** — an approval is bound to a hash, not to a name (`E-271`), so the hash *is* the fact. Every image carries a **stamp** (the variant, the VCOM, the source, the hashes), and the stamp is what the manifest is built from; the gate checks the manifest, including the kernel's own rule that a panel image may not carry an unmeasured voltage. | `research/device/prepared-images.json` (the manifest, with the stamps and the approvals embedded) |
| **Reader** | The parsed DocumentIR (block kinds and text) and the paginated page list, with page navigation. | `texet-document-formats`, `texet-text-layout` |
| **Interface** | The device's own twelve screens, their panels, where they sit on the 600×800 panel and which may take a partial update — plus a touch emulation that asks the *model* which panel is under the point. | `texet-ui-model` |
| **System** | The hardware facts with their confidence labels, read from the research documents and the factory parameter block — real data, not hard-coded strings. | `research/hardware/`, `research/factory-firmware/extracted/parameter.txt` |
| **Boot** | The boot milestone sequence, rendered from the same `texet-diagnostics` crate the kernel uses, so the list cannot drift. | `texet-diagnostics` |
| **Console** | A captured console log, **read back**: the watcher's own notes are stripped (a note that lands inside a kernel line is what shredded the first captures), the log is cut into the boots it holds, and the console says **where the boot stopped** and **what the panel did** — the twelve milestones with the missing ones marked, the boot's verdict, and the panel's own lines. Paste a capture, or open one of the captures on this machine. | `texet-diagnostics` (`console`), `research/device/uart/` |
| **Hardware tests** | The **hardware-test suite**: every test with its status, what it probes, how it is run and which open question it would settle — and the shortlist of the tests that still need the book. This is the checklist for the session with the device. The manifest is the suite's single source of truth and is read, not copied. | `research/device/hardware-tests.json` |

---

## Build and run

```bash
cd apps/desktop-companion

# Frontend only (browser) — builds and runs against the mock dataset.
pnpm install
pnpm build
pnpm dev

# Native shell (Tauri v2) — the real backend, not the mock.
# Needs the Tauri CLI: `cargo install tauri-cli --version '^2'`
pnpm tauri:dev          # == cargo tauri dev
pnpm tauri:build        # == cargo tauri build  (produces the .app bundle)
```

### The window that carries its own frontend

`cargo tauri dev` starts the Vite dev server on **port 1420** (fixed, because
the shell's `devUrl` points at it) and then launches the native window. A
plain `cargo build` of the package does **not**: without Tauri's
`custom-protocol` feature the shell still loads its `devUrl`, so when the dev
server is not running the window opens, shows its title bar and stays
**white** — the console looks alive and says nothing.

The build that is meant to be *run* therefore embeds the frontend:

```bash
cd apps/desktop-companion
pnpm build                                        # the frontend
cd ../../
cargo build -p desktop-companion --features custom-protocol
./target/debug/desktop-companion                  # no dev server needed
```

`scripts/check-tauri-launch.py` keeps that honest: it asks the **binary**
whether it carries the frontend it was built with (the hashed asset names of
`dist/index.html` are in its bytes), and it has a self-test that proves the
question can be answered "no". The gate builds the companion this way before
it runs the check.

The window's status bar reads `BACKEND: LIVE` when the native backend answered
and `BACKEND: MOCK` when it did not — so which path is running is visible
without reading the logs.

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

The **E-Ink panel** view is the exception, and deliberately so: its mock is
*generated* from `crates/platform-rk29`, so the browser and the native shell
show the same measured numbers. Regenerate it after changing the crate:

```bash
cargo run -p desktop-companion --bin dump-eink-facts \
    > apps/desktop-companion/src/lib/eink-facts.mock.json
```

The **Registers** view is generated the same way — from the same crate and
from the driver's own pinned recording:

```bash
cargo run -p desktop-companion --bin dump-register-map \
    > apps/desktop-companion/src/lib/register-map.mock.json
```

The **Images** view is generated from the project's own manifest, so the
browser and the native shell show the same images:

```bash
cargo run -p desktop-companion --bin dump-prepared-images \
    > apps/desktop-companion/src/lib/prepared-images.mock.json
```

#### The mocks are checked by the gate

A dump is a **copy of a source**, and copies rot. These four once did: the
prepared-images mock held **3 of the manifest's 11** images, and the image
the owner had just approved was not among them. The native shell reads the
manifest **live**, so the rot was invisible in the window and visible only in
the browser — the path `pnpm build` ships.

So the gate ties each mock to its source mechanically
(`scripts/check-companion-mocks.py`):

```bash
python3 scripts/check-companion-mocks.py --images   # the manifest, projected as the backend projects it
python3 scripts/check-companion-mocks.py --dumps    # the other three, byte-for-byte what their dumpers print
```

`--images` needs **no cargo** and runs in the gate everywhere; `--dumps`
needs the companion in scope and runs where the companion is built. Both
were proved to fail before they were believed (`E-330`,
`research/quality/COMPANION-MOCK-DRIFT.md`).

The one number the crate does not carry is the container's **SHA-256** — it
is a property of the recovered *file*, not of the board — so it lives in the
companion's backend (`BOARD_CONTAINER_SHA256`) with its source:
`research/eink/artifacts/README.md` and
`research/device/rkflashtool/live-20261109/ebc-window-verify.json`
(evidence row `E-209`).

---

## Verification status

| Check | Command | Result |
|---|---|---|
| Frontend build | `pnpm build` | **pass** — 134 modules, `dist/` produced |
| Backend compiles | `cargo check -p desktop-companion` | **pass** |
| Backend commands exercised | `cargo test -p desktop-companion` | **pass** — the repository root, the fixtures, a rendered page at 600×800, the scheduler's decision, **the glass remembering between refreshes**, **the refresh queue running its steps in order**, **the refresh reporting the device's own cost**, **the frames being exported**, the interface's twelve screens, the facts against the evidence index, the milestones, the base64 vectors |
| Native shell on macOS | `cargo tauri dev` | **pass** — launched and screenshotted: the window opens, the header reads `BACKEND: LIVE` / `TARGET: ROCKCHIP RK2906` / `HARDWARE: NOT RUN`, and the preview draws a real page (the golden fixture) through the real paginator, rasteriser and scheduler — `Partial` waveform, region `354x186+8+8`, 3 772 changed pixels, 65 844 driven |

### What the native launch found

The native shell had **never been launched** before this: `src-tauri/src/`
had no binary target at all (only a library), the bundle identifier carried
a space (`com.texet.desktop companion`), and the configuration had no
`devUrl`. All three are fixed, and `src-tauri/src/main.rs` now exists.

With the shell running, a second bug surfaced that the gate could not see:
`repo_root()` climbed two levels out of `src-tauri` and landed in `apps/`,
where there is no `tests/fixtures` and no `research/`. The native shell
therefore offered **no documents** and drew a blank panel, while the browser
— which serves the mock — looked fine. The path resolution is now pinned by
a test (`the_repository_root_is_the_repository_root`).

The same pass found three **stale facts** in the native backend that
contradicted the evidence index: the SoC was named RK2918 (rejected — the
teardown read RK2906, `E-002b`), the DRAM was given as 128 MB (it is
256 MiB, `E-092`), and the E-Ink controller and the waveform container were
still listed as "not recovered" (both were recovered from the factory
kernel). The browser's mock already carried the corrected SoC; both paths
now carry the same rows, and a test keeps them there.

The commands are real and they call the real domain crates:
`list_fixtures`, `load_document`, `paginate`, `render_page_pgm`,
`simulate_refresh`, `panel_pgm`, `reset_panel`, `queue_refresh`,
`clear_refresh_queue`, `read_refresh_queue`, `run_refresh_queue`,
`export_frames`, `read_hardware_facts`, `read_hardware_tests`,
`analyse_console_log`, `read_console_capture`, `read_console_captures`,
`board_eink_facts`, `board_register_map`, `read_prepared_images`,
`read_boot_milestones`. The backend contains **no**
duplicated rendering or scheduling logic — if this console and the CLI ever
disagree, the fix belongs in the shared crate.

The **session glass** is the one piece of state the console keeps: the
simulated panel *is* the glass, so it keeps what the last refresh left
behind, ghost included, and the next refresh is planned against what the
driver last wrote. A fresh panel per call — what this console used to do —
cannot ghost at all.

`board_eink_facts` is the same rule applied to the hardware: it answers out
of `texet-platform-rk29`, the crate the firmware uses, so the console shows
the board's own panel, container and phase table rather than a second copy
of them.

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
│       ├── EinkFacts.svelte  this board's panel, container, phase table
│       ├── Registers.svelte  the EBC's register map and the driver's writes
│       ├── Images.svelte     the prepared board images and what they carry
│       ├── SystemInfo.svelte hardware facts with confidence
│       └── BootDiag.svelte   milestone timeline
├── src-tauri/
│   └── src/
│       ├── lib.rs            the commands (thin adapters over the crates)
│       ├── main.rs           the native shell's entry point
│       └── bin/
│           ├── dump-eink-facts.rs     generates the E-Ink mock dataset
│           ├── dump-register-map.rs  generates the register-map mock dataset
│           └── dump-prepared-images.rs  generates the prepared-images mock dataset
└── package.json
```

The shared rasteriser lives in the workspace, not in this app:
`crates/eink-raster` (bitmap font + page → framebuffer + PGM encoder). Both
this console and `apps/simulator-cli` use it, which is what makes a
frame-by-frame comparison between them meaningful.
