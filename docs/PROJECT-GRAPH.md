# Project graph — what connects to what

[20 декабря: карта переносов и факты](EXPERIMENTS.md) · [Локальная сверка](../scripts/local-inventory.py)

This is the navigation layer. The [complete generated inventory](PROJECT-INVENTORY.md)
accounts for every tracked file; this graph explains which nodes to open for a
particular job and how code, evidence and hardware runs connect.

## Start by intent

| Intent | Route |
|---|---|
| Understand the project and its present limits | [README](../README.md) → [current mission state](MISSION-STATE.md) → [known limitations](KNOWN-LIMITATIONS.md) |
| Run a book without hardware | [Quick start](../README.md#quick-start) → `apps/simulator-cli` → [simulator research](../research/simulator/SIMULATOR-REVIEW.md) |
| Resume hardware work | [Latest mission section](MISSION-STATE.md) → [evidence index](../research/EVIDENCE-INDEX.md) → [prepared-image registry](../research/device/prepared-images.json) |
| Change the reader UI | `crates/ui-model` → `crates/reader-app` → `crates/ui-render` → UI golden tests in `tests/golden` |
| Change parsing or page layout | `crates/document-formats` → `crates/document-core` → `crates/text-layout` → `crates/eink-raster` |
| Change refresh behaviour | `crates/eink-core` → `crates/eink-compositor` → host `crates/eink-simulator`; board code is separate in `firmware/drivers` and `crates/platform-rk29` |
| Prepare or audit a board image | [Board build safety](../AGENTS.md) → `scripts/build-board-image.sh` → `scripts/board-write-preflight.py` → [recovery plan](flashing/RECOVERY-PLAN.md) |
| Port another reader | [Porting guide](../PORTING.md) → [port registry](ports/README.md) → [contribution rules](../CONTRIBUTING.md) |
| Verify a hardware claim | [Evidence index](../research/EVIDENCE-INDEX.md) → cited file under `research/` → live record or reproducible tool |
| Join without previous context | [Current handoff](HANDOFF.md) → [latest mission section](MISSION-STATE.md) → cited evidence |
| Understand project history | [Mission state](MISSION-STATE.md) and dated mission reports; historical claims retain their original date and scope |

## Runtime graph

Arrows show data or control flow, not maturity. A working host path does not
prove the physical panel path.

```mermaid
flowchart LR
    FS[Document bytes] --> DF[document-formats]
    DF --> DC[document-core]
    DC --> TL[text-layout]
    TL --> ER[eink-raster]
    ER --> RA[reader-app]
    UM[ui-model] --> RA
    RS[reader-state] --> RA
    RAM[ram-fs] --> RA
    RA --> UR[ui-render]
    UR --> EC[eink-compositor]
    EK[eink-core] --> EC
    EC -->|PanelBackend| SIM[eink-simulator]
    EC -->|PanelBackend| FD[firmware/drivers]
    FD --> PR[platform-rk29]
    PR --> FK[firmware/kernel]
    FK --> BOARD[TB-176FL hardware]
```

The desktop companion is an observer and controller of the **host** path, not a
firmware dependency:

```mermaid
flowchart LR
    SV[Svelte 5 UI] --> TA[Tauri v2 commands]
    TA --> HOST[Host reader and simulator]
    TA --> REG[Prepared-image and evidence registries]
    TA --> LOGS[Committed console evidence]
```

## Verification graph

```mermaid
flowchart TD
    SRC[Source and fixtures] --> FMT[fmt / clippy / host tests]
    SRC --> GOLD[Golden frames and external oracles]
    SRC --> SIM[Simulator pages]
    SRC --> QEMU[QEMU boot: 12 milestones]
    SRC --> BUILD[Board-only image build]
    BUILD --> STAMP[Stamp + SHA-256 + prepared registry]
    STAMP --> APPROVAL[Exact-hash approval]
    BACKUP[Live full backup] --> PRE[Live preflight]
    APPROVAL --> PRE
    STAMP --> PRE
    PRE --> WRITE[Deliberate manual write command]
    WRITE --> READBACK[Read-back + loader digest/rules]
    READBACK --> UART[UART capture]
    UART --> LINES[Reconstructed lines, never raw-chunk grep]
    LINES --> EVIDENCE[Evidence index + mission state]
```

The single full check is `scripts/gate.sh`; the inventory completeness check is
one of its documentation stages. `cargo test` alone does not exercise the board
linker, QEMU, parser oracles, image registry or hardware evidence.

## Ownership by directory

| Node | Responsibility | Must not silently become |
|---|---|---|
| `crates/` | Portable document, UI, refresh, state and protocol libraries | A collection of RK29 register writes |
| `crates/platform-rk29/` | RK29-specific board/SoC implementation and evidence-backed MMIO | A generic cross-SoC HAL |
| `firmware/drivers/` | Board panel driver and waveform/sink seams | Host-only refresh policy |
| `firmware/kernel/` | Separate ARMv7-A bare-metal workspace, entry, exceptions and board/QEMU paths | A default host-workspace member |
| `apps/` | Simulator, benchmarks, dumpers and Tauri/Svelte engineering console | A runtime dependency of the book |
| `scripts/` | Reproducible builds, checks, captures and read-only device operations | Unattended flash writers |
| `tools/` | Factory extraction, recovery and analysis | Executors of untrusted vendor artefacts |
| `tests/` | Shared documents, malformed inputs, golden frames and visible PNGs | Personal books or private device dumps |
| `docs/` | Architecture, decisions, runbooks, limitations and dated state | Unlabelled hardware proof |
| `research/` | Evidence, reproducible analysis and confidence labels | A licence to commit proprietary blobs |
| `goose/` | Isolated Goose integration experiment | A firmware dependency |

## Tracked versus local-only artefacts

`git ls-files` is the inventory's authority. These common local paths are
**not missing** when absent from it:

| Local location | Meaning | Durable index |
|---|---|---|
| `build/` | Board images, read-backs and temporary generated reports | `research/device/prepared-images.json` stores identity and hashes |
| `target/`, `firmware/kernel/target/` | Rust build products | Rebuilt from Cargo manifests |
| `apps/desktop-companion/dist/`, `node_modules/` | Frontend build products and dependencies | `package.json` and lockfile |
| `research/device/uart/` | Raw/chunked UART captures | Redacted or selected evidence is cited from `research/EVIDENCE-INDEX.md` |
| `research/device/backups/` and external backup directories | Private/current NAND contents | Exact backup hash in the prepared-image write record |
| `research/factory-firmware/original/` and excluded extraction products | Proprietary vendor bytes | Extraction manifests, offsets and SHA-256 records |
| `.venv/`, `scratch/` | Local tooling and temporary work | Not project source |

Do not add local backups, credentials, vendor originals or raw personal data to
make the inventory “complete”. Completeness means every **tracked** file is
accounted for and every local artefact class has a named home.
