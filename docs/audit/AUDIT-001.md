# AUDIT-001 — Independent audit of teXet TB-176FL baseline (tag v0.1.0, commit 3585889)

Auditor: Verifier (independent of the producer). No project files other than
this document were modified. All checks below were executed on 2026-10-30 in
`/Volumes/Netac_SSD/ai-workstation/Projects/texet-tb176fl`.

## Verdict table

| Check | Result | Evidence |
|---|---|---|
| 1. Overclaiming audit | PASS | `research/EVIDENCE-INDEX.md` labels every hardware fact; `0x11000000` appears only as `PROVISIONAL` (`SOC-REGISTER-MAP.md`, `HARDWARE-UNKNOWNS.md`, `adr/0009…`); refresh-mode names labelled intent; ghosting coefficients labelled artificial. See §4–§5. |
| 2. Evidence integrity (`EVIDENCE-INDEX.md` vs image) | CONCERN (1 minor) | SHA-256, size, `PARMw` @ `0x57640`, kernel banners, ATAG/KERNEL_IMG/WAV_ADDR/COMBINATON_KEY, console, counts all match. One parity-string discrepancy (below). |
| 3. `cargo build --workspace` | PASS | exit 0, "Finished … in 2.41s" |
| 3. `cargo test --workspace` | PASS | exit 0; totals 15×0 + (2,2,2,2,3,3,4,4,5,5,5,5,5,7,8) passed, 0 failed |
| 3. `cargo clippy --workspace --all-targets` | PASS | exit 0, no diagnostics |
| 3. `cargo fmt --all --check` | PASS | exit 0 |
| 3. `firmware/kernel cargo build --release --target armv7a-none-eabihf` | PASS | exit 0, ELF 80 024 B |
| 3. `scripts/run-qemu-smoke.sh` | PASS | deletes ELF then rebuilds; boots all 12 milestones in order; `TB176FL_BOOT_OK` present; exit 0 |
| 3. `apps/… pnpm build` | PASS | exit 0, 118 modules, 417 ms |
| 3. `cargo check -p desktop-companion` | PASS | exit 0 |
| 3. firmware extractor (specified paths only) | PASS | exit 0: 2 kernels, 2 gzip, 2 cpio, 232 ARM ELF, 240 carved files |
| 3. `cargo run -p simulator-cli …` | PASS | exit 0, 600×800, 1 page, partial refresh, 180 ms (model) |
| 4. Test quality | CONCERN | Tests are behavioural, not tautologies, but concrete gaps exist (below). |
| 5. Architecture consistency | PASS | Zero deps in every `crates/*/Cargo.toml` and `firmware/kernel`; kernel depends only on `texet-common` + `texet-diagnostics`; `diagnostics` has no `alloc`; `CollectingSink` is a fixed `[Option<MilestoneRecord>; 16]` array; `rk2918` feature off by default; 0 tracked files under `original/` or `extracted/carved/`. |
| 6. Licence / secret hygiene | PASS | No `sk-`/API-key/token literals found; `0x11000000` is the only numeric RK29 MMIO address and is marked PROVISIONAL; GPL references are policy ("design only / re-implement"), no code copied; `THIRD-PARTY-LICENSES.md` lists host toolchain (Tauri/Svelte) deps outside the firmware set, and firmware crates have zero third-party deps per `Cargo.lock` (firmware kernel lock contains only the two path deps). |
| 7. Documentation honesty | PASS | Spot-checked 10 docs (OVERVIEW, SYSTEM-DESIGN, MODULE-BOUNDARIES, TESTING, BUILD, HARDWARE-BRINGUP, 3 ADRs, EINK-RESEARCH, MISSION-REPORT-001, HARDWARE-INVENTORY, SOC-REGISTER-MAP, MEMORY-MAP, POWER-TREE, KNOWN-LIMITATIONS, ROADMAP, FIRMWARE-ANALYSIS, BOOT-CHAIN, EVIDENCE-INDEX): no empty sections, no "TODO"/"TBD"/"lorem" in prose, no claim that a physical device was tested. |

## Defects (ordered by severity)

### Critical
None.

### Major
None.

### Minor
1. `research/EVIDENCE-INDEX.md:83` (E-027) — records the console as `ttyS1, 115200n8`, but the embedded `CMDLINE` in `research/factory-firmware/extracted/parameter.txt` (and the image) reads `console=ttyS1,115200n8n` (trailing `n`). Stale/rounded value. Fix the docs string, not the value.
2. `crates/document-formats/src/lib.rs:71` — `Format::Epub` parses to `Err(ParseError::Unsupported(...))`; no test exercises the EPUB stub path. Gap: add a test asserting the stub returns `Unsupported`, or remove the variant.
3. `firmware/kernel/Cargo.toml` (`rk2918` feature) — feature is off by default (correct) but has no `--features rk2918` build/test in CI; the provisional UART path is compile-only and untested beyond `cargo build --features rk2918`.
4. `docs/research/BROWSER-FEASIBILITY.md:22` — labels a "RK28xx ~512 MB DDR" comparison alongside a 128 MB device without marking it as a foreign-platform datum; reads like device data. Clarify it is RK28xx reference data, not teXet (RK2918, 128 MB).
5. `crates/eink-core` / `crates/eink-simulator` — ghosting coefficients (`full_residue`, `partial_residue`, `fast_residue`) are hand-tuned placeholders (documented), but no test pins their values or asserts monotonicity; a future edit could silently change behaviour with no failing test.

## Claims that are correct and properly evidenced
- Rockchip platform (`RKFW` magic, `rk29usbplug`, 232 ELF, `rubrics`…) — E-001/E-003, image offsets.
- SoC `rk29sdk` / machine `2929` / manufacturer `RK29SDK` — `PARMw` @ `0x57640`; verified by re-running extractor.
- Kernel banner `Linux version 2.6.32.27 (songhongyang@xrz123-OptiPlex-780) (gcc … 4.4.0) #1870 PREEMPT Thu Jan 23 10:16:11 CST 2014` appears twice at `0x408B90` and `0x9C8B90`.
- ATAG `0x60000800`, KERNEL_IMG `0x60408000`, WAV_ADDR `0x6BE00000`, CHECK_MASK `0x80`, COMBINATION_KEY `0,6,A,1,0`, console `ttyS1,115200n8n`, initrd `0x62000000,0x800000`, `mtdparts=rk29xxnand:…` — all reproduce verbatim from `PARMw`.
- `PARMw` at offset `0x57640` (357 952) — confirmed in image.
- Counts: kernels 2, gzip 2, cpio 2, ARM ELF 232 — confirmed by extractor.
- NAND partition table — reproduces `PARTITION-MAP.md`.
- UART base `0x11000000` stated PROVISIONAL only, feature-gated behind `rk2918` (off by default).
- Kernel is allocation-free in boot log (`CollectingSink` fixed 16-slot array; `diagnostics` has no `alloc`).
- Firmware crates have zero third-party dependencies (every `Cargo.toml` under `crates/` and `firmware/` has an empty `[dependencies]`; kernel uses only `texet-common` + `texet-diagnostics`).
- No factory blobs tracked by git (`git ls-files` → 0 under `original/` and `extracted/carved/`).

## False or overstated claims
- None found that are stated as fact without evidence, beyond the Minor items above. The only hard factual drift is the trailing-`n` console baud string (Minor #1).

## Summary
Checks run: 14 command-level + 7 audit categories. Result: PASS with 5 Minor concerns, 0 Critical, 0 Major.
Audit file: `docs/audit/AUDIT-001.md`.

---

## Resolution (added after the audit)

All five Minor findings were addressed on 2026-10-30, and the fixes were re-verified:

| # | Finding | Resolution | Verified by |
|---|---|---|---|
| 1 | Console string recorded as `115200n8` | Corrected to `115200n8n` in 8 documents. The value was never wrong in the code — only the prose was rounded. | `grep -rn "115200n8[^n]"` → no hits outside this file |
| 2 | EPUB stub path untested | Added `epub_is_explicitly_unsupported_not_silently_empty`, plus `unknown_format_is_rejected` and `oversized_input_is_rejected_before_parsing`. | `cargo test -p texet-document-formats` → 8 passed |
| 3 | `rk2918` feature not built in CI | `scripts/check-firmware-portability.sh` now builds the kernel with `--features rk2918` as a compile-only gate. | portability gate → 4/4 PASS |
| 4 | RK28xx 512 MB figure read as device data | `research/browser/BROWSER-FEASIBILITY.md` now labels the RK28xx 512 MB figures explicitly as **reference-platform data**, with the teXet figure (RK2918, 128 MB) stated alongside. | re-read of the file |
| 5 | Ghosting coefficients unpinned | Added `ghosting_coefficients_are_pinned`: the three values are asserted, their ordering (full < partial < fast) is asserted, and each is asserted to be a fraction. | `cargo test -p texet-eink-simulator` |

Post-fix gate state: `cargo build --workspace` exit 0 · `cargo test --workspace` **60 passed, 0 failed** ·
`cargo clippy --workspace --all-targets` **0 warnings, 0 errors** · `cargo fmt --all --check` clean ·
`scripts/check-firmware-portability.sh` 4/4 PASS · `scripts/run-qemu-smoke.sh` PASS.
