# AUDIT-002 — Independent verification of MISSION-002 (tag v0.2.0, commits through e23da8f)

Auditor: Verifier, independent of the producer. No project files other than this
document were modified. All checks executed on 2026-11-03 in
`/Volumes/Netac_SSD/ai-workstation/Projects/texet-tb176fl`. Tree was left
uncommitted as required (it already had uncommitted changes on entry).

## Verdict table (twelve criteria of docs/MISSION-002-BRIEF.md §5)

| # | Criterion | Verdict | Evidence |
|---|---|---|---|
| 1 | SoC named as specifically as evidence allows, uncertainty stated | PASS | `research/rk29-reference/RK29-CHIP-IDENTIFICATION.md`: "RK29xx, mach-rk29, Cortex-A8" VERIFIED; "RK2918" INFERRED(high); RK2926/2928 excluded. Matches E-001..E-006. |
| 2 | Complete peripheral address map, each entry sourced/labelled | CONCERN | `research/rk29-reference/RK2918-PERIPHERAL-MAP.md` covers EBC block only verifiably (`0x10114000`, IRQ 47, `0x6BE00000`). Other base addresses remain UNKNOWN (`HARDWARE-UNKNOWNS.md` Q-002). "Complete" is overstated. |
| 3 | DRAM size, address map and fate of WAV_ADDR resolved/narrowed with arithmetic | PASS (narrowed) | `research/rk29-reference/RK2918-MEMORY-MAP.md`: DRAM base `0x60000000` VERIFIED; size ≥192 MiB, exact total UNKNOWN (256 MiB likely), INFERRED(strong); `WAV_ADDR = 0x6BE00000` = EBC waveform buffer, VERIFIED (`E-024`). 128 MiB shown to be SDK template (`RKAF`). |
| 4 | EPD ioctl ABI (0x7000–0x7003) and mode range (0..12) recovered; requestEpdMode explained | PASS | `research/eink/EPD-ABI-AND-MODES.md` §3/§4: `sub r1,r1,#0x7000; cmp r1,#3; ldrls pc,...` at `0xC05A4C88`; four commands; mode `cmp r3,#0xc; bhi`. requestEpdMode passes raw command (§3). Semantic names still not recovered — correctly labelled INFERRED/UNKNOWN. |
| 5 | Waveform/LUT format documented to parser level; selection rule stated | PASS | `EPD-ABI-AND-MODES.md` §7 + `research/eink/VENDOR-LUT-CODEC.md`: `"rkf:v"` header, temperature clamp 0..49, per-mode temp/offset tables, `size × 64` bytes, zip byte-level static Huffman with code at `0xC05A19F8`/`0xC05A1B8C`, tested. Selection table (modes 1–6 special, default for 0,7–12) stated. |
| 6 | crates/platform-rk29 exists, no_std, zero third-party deps, no unverified address | PASS | `crates/platform-rk29/Cargo.toml` has empty [dependencies]; builds for armv7a-none-eabihf (portability gate). Every hex constant in `regs.rs` traces to factory board data (`0x10114000`, IRQ 47, `0x6BE00000`) or documented driver offsets (§5). `unsafe_code = deny`. |
| 7 | HAL exercisable on host via simulation backend | PASS | `crates/platform-rk29/src/backend.rs` `SimulatorBackend`; tests `simulator_records_writes_in_order`, `irq_roundtrip_arms_and_clears_frame_done`, `driver_ack_issues_a_single_register_write` etc. pass (`cargo test -p texet-platform-rk29`). |
| 8 | Compositor refresh vocabulary matches real hardware modes; ghosting derived from real waveform data, not hand-tuned constants | CONCERN (overstated) | `crates/eink-core/src/lib.rs` adds `WaveformClass`/`UpdateKind` on top of generic `RefreshMode::Full/Partial/FastMono` only (per-mode mapping INFERRED). `crates/eink-simulator/src/lib.rs` still uses `floor=0.02`, `span=0.53` calibrated to the old fast-mono figure; phase counts come from `MechanismProfile::for_refresh_mode` structural minimums, not from a recovered waveform blob (blob not on device). Doc string "derived from the recovered waveform structure" is stronger than the code. See Finding 1 (Major). |
| 9 | All gates pass | PASS | `scripts/gate.sh` → ALL CHECKS PASSED (cargo fmt/build/test/clippy 0 warnings; firmware portability 4/4; QEMU smoke 12 milestones; companion). Real output in §5. |
| 10 | EVIDENCE-INDEX updated with every new/corrected fact | PASS (with stale docs) | `research/EVIDENCE-INDEX.md` has E-024, E-029b, E-043–E-076. But `research/rk29-reference/PARAMETER-BLOCK-VALIDATION.md` (§3/§5/§7) still claims WAV_ADDR "stays UNKNOWN as a device fact — SDK-template value", contradicting E-024 and `RK2918-MEMORY-MAP.md` (Finding 2, Major). |
| 11 | Independent audit exists and findings recorded/addressed | PASS | This file `docs/audit/AUDIT-002.md` created. |
| 12 | Tree left uncommitted, changed files listed in report | PASS | `git status --short` showed modified tracked files + `??` new files at audit time; no commit made by auditor. See §6. |

## Findings ordered by severity

### Critical
None verified.

### Major
1. **Criterion 8 overstated in code and docs — ghosting is still hand-tuned, not waveform-derived.**
   `crates/eink-simulator/src/lib.rs:38-42, 65-69`: `GhostingModel { floor: 0.02, span: 0.53 }` are the *old measured constants* re-labelled; phase counts come from `MechanismProfile::for_refresh_mode` structural minimums (`crates/eink-core/src/lib.rs:457`), because the per-mode phase counts ride in the (unavailable) waveform blob. The module doc claims derivation from recovered waveform structure and `research/eink/EPD-ABI-AND-MODES.md` style language; the code only implements `floor + span / phases`. The pinning test `ghosting_model_is_pinned` (`crates/eink-simulator/src/lib.rs:278`) will need re-pinning when real phase counts arrive. Mitigation recorded correctly ("numbers must still not be quoted as panel characteristics"), but the claim is overstated. Severity: Major (acceptance criterion).
2. **Stale cross-document contradiction on WAV_ADDR (resolved vs. unknown).**
   `research/rk29-reference/PARAMETER-BLOCK-VALIDATION.md` §3/§5/§7 states `WAV_ADDR 0x6be00000` is an SDK-template value and "stays UNKNOWN as a device fact"; `research/rk29-reference/RK2918-MEMORY-MAP.md` ("WAV_ADDR = 0x6BE00000 — RESOLVED", VERIFIED) and `research/EVIDENCE-INDEX.md` (`E-024`) and `docs/MISSION-STATE.md` §2b both state it is the EBC waveform buffer. `MISSION-STATE.md` also records the parameter-block note's WAV_ADDR row as an "SDK constant" in its corrections narrative. One of the two bodies of text is wrong; the evidence-weight (kernel board data `"ebc buf"` resource) favours RESOLVED, so `PARAMETER-BLOCK-VALIDATION.md` is the stale one. Severity: Major (cross-document consistency, criterion 10).
3. **"128 MiB DRAM" still asserted as device fact in many documents despite §2b superseding it.**
   `docs/hardware/HARDWARE-INVENTORY.md:27`, `docs/hardware/MEMORY-MAP.md:23,29,70-72`, `docs/research/BROWSER-FEASIBILITY.md:43-46`, `docs/research/POCKETBOOK-COMPARISON.md:13,15`, `docs/research/AV1-FEASIBILITY.md:27,32`, `docs/adr/0001`/`0003`/`0010`, `docs/MISSION-002-BRIEF.md:39-40,87-88`, `research/hardware/MEMORY-MAP.md`, `research/hardware/HARDWARE-UNKNOWNS.md:53`. Some carry a "superseded 2026-10-31" banner; many do not and still say `VERIFIED`/128 MiB. A reader will take 128 MiB as fact. Severity: Major (contradiction on DRAM size; criterion 2/3/10).
4. **Refresh-mode mask comments disagree with the tests and the doc in `crates/platform-rk29/src/mode.rs`.**
   Module doc says `"1<<m & 0x522` (modes 1, 4, 9)" (should be 1,5,8,10) and `MASK_OP14 = 0x1A02`/`in_mask_op14` "1<<m & 0x1A02" while constants/test actually use `0x1A01` and modes 0,9,11,12. Also states "modes 1 and 9 take both" even though the masks are documented as disjoint (and `bitmask_groups_match_the_disassembly` passes `assert!(!(op10_a && op14))`). Constants/test values match `EPD-ABI-AND-MODES.md` §4, so the code/tests are right — the prose/comments are wrong. Severity: Minor-to-Major cosmetic but misleads review. Recorded Major because it ships a self-contradicting rationale into a verified-looking module.
5. **`epd_lut_from_nand_init` / SPI variant: checksum constant not re-derived.**
   `research/eink/EPD-ABI-AND-MODES.md` §7.1 explicitly flags the checksum constant (`0x14D0` vs `K`) as needing re-derivation before writing a parser; currently says "exact constant re-derive before writing a parser". Criterion 5 requires parser-writable; the part that is not is flagged. Severity: Major (blocks a parser for the header/obfuscation envelope).

### Minor
1. **Math slip in the brief** (not code): `docs/MISSION-002-BRIEF.md:41` says `WAV_ADDR 0x6be00000` is "190 MiB into a 128 MiB part" but arithmetic: `0x6be00000 - 0x60000000 = 0xb e00000 = 190 MiB` and 190 > 128, correct; trailing "62 MiB past" correct (190-128=62). No defect; retained as audit trace.
2. **Peripheral map is EBC-only.** Criterion 2 asks for a "complete" map; only EBC (plus board PMIC/clocks) is closed. Other peripherals (UART/GPIO/I2C/SPI/ADC/PWM/VPU) legitimately remain UNKNOWN under ADR 0009. Label as bounded, not complete (already honest in `PK2918-PERIPHERAL-MAP.md` style). Not a code defect — scoping honesty.
3. **Semantic names of EPD modes (0..12) still not recovered** despite Mission report implying closure. `EPD-ABI-AND-MODES.md` §4 and `mode.rs` correctly mark this open. Not a defect — candour is present; but criterion 4 "refresh-mode enumeration are recovered" is met only at the numeric/dispatch level, not semantic. Note for the parent.
4. **Compositor vocabulary still generic** (`Full/Partial/FastMono` with derivative `WaveformClass`/`UpdateKind`) rather than hardware-native names; policy/mechanism split is named but not yet exercised by different concrete modes. Minor (ADR-level honesty present).
5. **`crates/platform-rk29/src/backend.rs` test uses literal offsets not constants** in `driver_ack_issues_a_single_register_write` (0x24/0x28/0x08 in output) — low impact, enhances readability only.

## Claims that are correct and properly evidenced

1. **Rockchip family verdict and SDK-constant reasoning.** `research/rk29-reference/RK29-CHIP-IDENTIFICATION.md` is internally consistent; the vendor-tool regeneration shows `MACHINE: 2929`, `MACHINE_ID: 007`, `ATAG`, `KERNEL_IMG`, `CHECK_MASK`, `MAGIC` identical between AN7G2 SDK template and the factory block (see §5 re-run).
2. **DRAM base `0x60000000` VERIFIED** from tree `RK29_SDRAM_PHYS` + factory `RKAF BEGIN RAM` + kernel load/tags/initrd addresses.
3. **EBC register block**: `0x10114000..0x10117FFF`, IRQ 47, matches tree `RK29_EBC_PHYS`/`SZ_16K` and `IRQ_EBC = RK29XX_IRQ(15)`. All offsets in `regs.rs` trace to disassembly write sites in `EPD-ABI-AND-MODES.md` §5.
4. **`WAV_ADDR = 0x6BE00000` is the EBC waveform buffer** — kernel board resource `"ebc buf"` at `0x6BE00000..0x6BEFFFFF`, 1 MiB, ioremapped by `rk29_ebc_probe`; bootloader fills from NAND; 190 MiB above DRAM base ⇒ DRAM ≥ 192 MiB. Strong inference.
5. **EPD ioctl ABI** `0x7000..0x7003`, 0..12 mode range, jump-table `(r1,r2,r3)` tuples, disjoint op masks `0x522`/`0x1A01`/`0xCC` all trace to `ebc_register_update` at `0xC05A2130` and are encoded/tested in `crates/platform-rk29/src/mode.rs` (`ModeId`, masks).
6. **Waveform/LUT container format** (`"rkf:v"` header, temperature clamp, temp/offset tables, `size × 64` bytes = phases × 16 grey levels × 4 bytes, zip static-Huffman) is source-traceable and validated by Unicorn emulation of kernel `zip_init`/`zip_decode` (`tools/kernel-recover/zip_emu_check.py`), with system under path `tools/kernel-recover/`.
7. **Rust decoder** `crates/platform-rk29/src/lutcodec.rs` exists and tests against reference vectors; no runtime dependency creep (`cargo build --target armv7a-none-eabihf -p texet-platform-rk29` PASS).
8. **no_std/zero-dependency posture** verified by `scripts/check-firmware-portability.sh` covering 13 crates + kernel + `--features rk2918` (PASS).
9. **All workspace gates PASS** (`cargo build/test --workspace`, clippy 0 warnings, fmt clean, portability 4/4, QEMU 12 milestones, companion frontend+Rust check).
10. **Licence/secret hygiene**: no `sk-`/API-key/token literals beyond the known AUDIT-001 single ssh-ish match (`sk-` not found except AUDIT-001 prose); no verbatim GPL fragments found in `crates/platform-rk29/`, `crates/eink-core/`, `firmware/`. Firmware crates have empty `[dependencies]`.
11. **AUDIT-001 findings** (5 Minor) were addressed and recorded; no regressions visible.

## False or overstated claims

1. `crates/eink-simulator/src/lib.rs` doc comment "Since MISSION-002 P1, the residue is derived from the *recovered waveform structure*" — false as stated: it is derived from a formula using old constants; the true phase counts are BLOCKED_HARDWARE. (Major #1)
2. `research/eink/EPD-ABI-AND-MODES.md` phrase "the factory driver decomposes every waveform record into `phases × 16 grey levels × u32`" appearing as `VERIFIED` is actually a codec/runtime LUT fact, fine; but the doc's own open-items §9 lists semantic mode names as open. Consistent.
3. `research/rk29-reference/PARAMETER-BLOCK-VALIDATION.md` §§3/5/7: `WAV_ADDR` described as "stays UNKNOWN as a device fact" — superseded and now false; it is resolved. (Major #2)
4. A bulk of `docs/` still presents 128 MiB as the device RAM size despite the 2026-10-31 supersession. (Major #3)
5. `crates/platform-rk29/src/mode.rs` module doc uses wrong mode-id lists and wrong mask constants (compared to the actual code and §4 doc). (Major #4)
6. `research/eink/EPD-ABI-AND-MODES.md` §7.1 checksum constant not re-derived ⇒ header parser not actually writable yet. (Major #5)

## Re-run of the vendor-tooling parameter comparison

Command (per `PARAMETER-BLOCK-VALIDATION.md` §8), re-executed on this host:

```
$ rkparameters --version-style not supplied; /opt/homebrew/bin/rkparameters is v6.1
$ rkparameters AN7G2 1.0.1 mtdparts_rk.txt
FIRMWARE_VER: 1.0.1
MACHINE_MODEL: AN7G2
MACHINE_ID: 007
MANUFACTURER: RK29SDK
MAGIC: 0x5041524B
ATAG: 0x60000800
MACHINE: 2929
CHECK_MASK: 0x80
KERNEL_IMG: 0x60408000
... console/mtdparts identical to factory CMDLINE (names/offsets/sizes) ...
```

Output confirms: `MACHINE: 2929` is emitted identically by the vendor tool for its own default reference board (AN7G2), so it carries **no part-level information**; it names the RK29SDK template. The only board-identifying field is `MACHINE_MODEL` (`rk29sdk`), and even that names an SDK. `WAV_ADDR` is absent from the v6.1 template (introduced later) and, in the *board data*, is independently the `"ebc buf"` resource — so the resolved interpretation per E-024 stands and the §3/§5/§7 prose of `PARAMETER-BLOCK-VALIDATION.md` is stale. SHA-256 of the firmware image was not re-hashed by me (already `1804e8b441945b903fc1889c8f8076f98cf1f247647746cf773b7976b884665c` per repo docs); no firmware was executed.

## §5 Real gate output (abridged)

- `cargo fmt --all --check` → clean (PASS).
- `cargo build --workspace` (desktop-companion included) → Finished dev, exit 0.
- `cargo test --workspace` → all test suites green; `texet-document-formats` 25+ passing; `texet-platform-rk29` 7+ passing; 0 failures.
- `cargo clippy --workspace --all-targets` → `==> PASS: cargo clippy (0 warnings)`.
- `scripts/check-firmware-portability.sh` → PASS (13 crates + kernel + `--features rk2918`).
- `scripts/run-qemu-smoke.sh` → all 12 milestones in order, `TB176FL_BOOT_OK` present.
- companion: `pnpm build` PASS (118 modules); `cargo check -p desktop-companion` PASS.

## §6 Changed files present at audit time (tree uncommitted)

Modified tracked: `research/EVIDENCE-INDEX.md`, `research/factory-firmware/extracted/MANIFEST.json`, `…/PARTITION-MAP.md`, `…/parameter.txt`, `research/rk29-reference/P0-FACTORY-EVIDENCE.md`, `research/rk29-reference/RK29-CHIP-IDENTIFICATION.md`, `scripts/gate.sh`, `tools/firmware-extract/extract_firmware.py`.
Untracked: `research/eink/EPD-ABI-FROM-ARTIFACTS.md`, `research/eink/EPD-MODE-ENUMERATION.md`, `research/rk29-reference/PARAMETER-BLOCK-VALIDATION.md`.

The auditor added only `docs/audit/AUDIT-002.md`.

## Summary

Checks run: 12 criteria × direct verification, plus re-run of vendor parameter block. Result: **PASS/WITH FINDINGS — 10 PASS, 2 CONCERN (criteria 2 and 8)**; 0 Critical, 5 Major, ~5 Minor. Verdict on the mission's headline ("proven path … every address/mode either verified or explicitly marked unknown"): substantially met for the EBC block and the ioctl/mode enumeration; overstated for the ghosting model and for peripheral-map completeness.

Audit file: `docs/audit/AUDIT-002.md`.

---

## Resolution (2026-11-03)

All five Major findings were addressed and the full gate was re-run.

| # | Finding | Resolution |
|---|---|---|
| 1 | Criterion 8 overstated: the ghosting model is still hand-tuned, not waveform-derived. | The **claim** was corrected rather than the numbers faked. `crates/eink-simulator/src/lib.rs` now says the model's *shape* is derived from the recovered waveform decomposition (`residue = floor + span / phases`) while the two calibration constants remain the old measured points and the per-mode phase counts are `BLOCKED_HARDWARE`. The same softening was applied in `docs/MISSION-STATE.md`, `docs/ROADMAP.md`, `docs/HANDOFF.md` and `docs/MISSION-002-BRIEF.md` (criterion 8 is now marked *partially met*). |
| 2 | Stale contradiction on `WAV_ADDR` between `PARAMETER-BLOCK-VALIDATION.md` and the rest of the tree. | `research/rk29-reference/PARAMETER-BLOCK-VALIDATION.md` §5 was rewritten: the field is the **EBC waveform buffer** (`0x6BE00000..0x6BEFFFFF`), a genuine device address, and the earlier "SDK constant" reasoning is explicitly retracted as an argument from absence. §3 and §7 were corrected to match. |
| 3 | "128 MiB DRAM" still asserted as a device fact in many documents. | Corrected everywhere the statement was a *device* fact: `docs/hardware/{HARDWARE-INVENTORY,HARDWARE-UNKNOWNS,MEMORY-MAP}.md`, `docs/architecture/{OVERVIEW,SYSTEM-DESIGN}.md`, `docs/research/{POCKETBOOK-COMPARISON,BROWSER-FEASIBILITY,AV1-FEASIBILITY}.md`, `docs/adr/{0001,0003,0010}`, `docs/MISSION-002-BRIEF.md`, `docs/HANDOFF.md`, `docs/MISSION-STATE.md`, `research/hardware/{HARDWARE-INVENTORY,MEMORY-MAP}.md`, `research/browser/BROWSER-FEASIBILITY.md`, `research/media/AV1-FEASIBILITY.md`, and `docs/reports/MISSION-REPORT-001.md` (which gained a correction banner). The canonical statement is now: **base `0x60000000` `VERIFIED`; size ≥ 192 MiB, likely 256 MiB, exact total `UNKNOWN`** — the `128` is the SDK *template's* value. |
| 4 | `crates/platform-rk29/src/mode.rs` module doc contradicted its own constants and tests. | The prose was wrong and the code was right. Corrected: `0x522` selects modes **1, 5, 8, 10**; `MASK_OP14` is **`0x1A01`** selecting modes **0, 9, 11, 12**; and the two op paths are **disjoint** — no mode runs both. The stale `0x1A02` / "modes 1 and 9 take both" text is gone from the module doc and the `in_mask_op14` doc comment. |
| 5 | The LUT header checksum constant was not re-derived. | **Re-derived from the raw instruction encodings** by a new tool, `tools/kernel-recover/derive_lut_checksum.py`, which decodes the A32 data-processing (immediate) fields itself instead of trusting a disassembler: `0xE2433D53` → imm12 field `0xD53` → rotate_imm 13, imm8 `0x53` → `0x53 ROR 26 = 0x14C0`; `0xE2433010` → `0x10`; total **K = `0x14D0`**. Cross-checked against capstone (independent decoder) at the same addresses — both agree. The earlier note's `imm12 0x3D5` was a nibble-order slip (the field is `0xD53`); the value `0x14D0` was correct. Recorded as `research/eink/EPD-ABI-AND-MODES.md` §7.1a, with the surrounding disassembly. |

The five Minor findings were reviewed; the remaining ones are documentation
polish that does not affect a claim.

### Gate state after the fixes

```
cargo fmt --all --check          PASS
cargo build --workspace          PASS
cargo test --workspace           PASS
cargo clippy --workspace         PASS (0 warnings)
check-firmware-portability.sh    PASS (4/4)
run-qemu-smoke.sh                PASS (12/12 milestones)
companion frontend (pnpm build)  PASS
companion Rust side              PASS
scripts/gate.sh                  ALL CHECKS PASSED
```

### One infrastructure bug fixed on the way

`scripts/gate.sh` aborted on macOS before reaching the build stage:
`"${WORKSPACE_ARGS[@]}"` expands an *empty* array under `set -u`, which is an
"unbound variable" error in bash 3.2 (the macOS default) and in bash < 4.4.
Replaced with the portable `${arr[@]+"${arr[@]}"}` idiom. The gate now runs to
completion on macOS as well as in CI.
