# MISSION-002 — RK2918 Hardware Reconstruction & EPD Driver Foundation

> ⚠️ **SUPERSEDED (2026-11-05).** This brief is kept as the mission's record,
> not as a task list. Everything below it was overtaken by later evidence:
>
> * the SoC is an **RK2906**, not an RK2918 (`E-002b` — the teardown read the
>   chip's top mark; the public RK2918 tree is the *wrong die*);
> * the physical part **is** in hand, and has answered over USB twice — as a
>   Rockchip LOADER (its own flash read out, `E-144`…`E-150`) and as a
>   recovery adbd;
> * the E-Ink register block, ioctl ABI, mode dispatch and waveform container
>   are recovered, and the driver exists (`crates/platform-rk29`,
>   `firmware/drivers`);
> * its acceptance criterion "leave the tree uncommitted" no longer holds —
>   the tree is a long way ahead of `origin`.
>
> For the current state, read `docs/MISSION-STATE.md`.

**Status:** superseded · **Date issued:** 2026-10-30 · **Owner:** Egorich
**Repository:** `/Volumes/Netac_SSD/ai-workstation/Projects/texet-tb176fl`

This is a self-contained mission brief. A new agent can pick it up, read this
file and the documents it names, and work without re-deriving anything from
MISSION-001.

---

## 0. Mission statement

Reconstruct the teXet TB-176FL's hardware as precisely as the available
evidence allows, and build the foundation of a real E-Ink driver on top of
that reconstruction.

The headline of this mission is **not** the number of tests or the number of
document formats. It is:

> **A proven path from the source framebuffer to the EPD controller, with
> every address and every mode either verified or explicitly marked unknown.**

The physical device is still not required. A large part of the driver can be
reconstructed from the factory firmware, the Rockchip RK29xx kernel tree and
the RK2918 datasheet — and that is what this mission does.

---

## 1. Corrected starting state

MISSION-001 ended with two overclaims, both corrected on 2026-10-30. Do not
regress them.

| Fact | Status | Where it comes from |
|---|---|---|
| SoC is **Rockchip RK29xx generation**, board model `rk29sdk` | `VERIFIED` | `PARMw` block @ `0x57640` **and** `RKAF` descriptor @ `0x2ae40` |
| The loader's `emSupportChip` = `0x50` = `RK29_DEVICE` — the **family**, no sub-chip selector | `VERIFIED` | `BOOTf` header @ `0x66`, field at byte +21 |
| The physical part is most likely **RK2918** | `INFERRED` (medium) | RK2818/RK2918 are the same silicon under two names; needs a hardware chip id |
| DRAM base `0x60000000` | `VERIFIED` | `RKAF` `BEGIN RAM` `base_addr=0x60000000`; kernel tree `RK29_SDRAM_PHYS` |
| DRAM size | **≥ 192 MiB** (likely 256 MiB; exact total `UNKNOWN`) | `INFERRED` (strong) | the kernel's `"ebc buf"` resource at `0x6BE00000..0x6BEFFFFF` requires DRAM ≥ `0x6BF00000`. The `RKAF` `size=128` is the SDK *template's* value, not this board's |
| `WAV_ADDR = 0x6be00000` | **RESOLVED** — the EBC waveform buffer base (`0x6BE00000..0x6BEFFFFF`), a genuine device address | `VERIFIED` |
| Storage is NAND-style MTD; the **physical part is `UNKNOWN`** | `VERIFIED` / `UNKNOWN` | the image carries both `mtd_id=rk28xxnand` and `mtdparts=rk29xxnand` — driver families, not parts |
| There are **two** partition tables: the device's (`PARMw`) and the SDK template's (`RKAF`, `rk2818sdk`) | `VERIFIED` | `research/rk29-reference/P0-FACTORY-EVIDENCE.md` |
| E-Ink interface: `/dev/graphics/fb0` + `requestEpdMode(int)` ioctl; partial-write path; frontlight via sysfs LED | `VERIFIED` | carved Android ELFs |
| E-Ink **controller type, register map, waveform format, refresh modes** | `UNKNOWN` | not recovered in MISSION-001 |

**Read first:**
* `research/EVIDENCE-INDEX.md` — every fact with its source and confidence.
* `research/rk29-reference/P0-FACTORY-EVIDENCE.md` — the corrected hardware story.
* `research/rk29-reference/RK29-CHIP-IDENTIFICATION.md`, `RK2918-MEMORY-MAP.md`, `RK2918-EPD-CONTROLLER.md`, `REFERENCE-MINING.md`, `RK2918-MEDIA-AND-NEON.md` — the external-reference mining, with commit SHAs.
* `docs/MISSION-STATE.md` — where the project stands.
* `docs/KNOWN-LIMITATIONS.md` — what does not work, and why.

---

## 2. References already identified

Use these; they are the highest-value public sources for this device class.

| Reference | What it gives | Commit / note |
|---|---|---|
| `github.com/DJNoXD/rockchip-kernel-rk2918` | Public **Linux 3.0.8 tree for RK2918**: clock tree, interrupt controller, NAND controller, **EPD/EBC display controller**, memory map, panel timing, DDR init | `39c3d4980d3a7451d5d7e0d7f64feb03f5516d72` |
| `github.com/hsw/onyx-rc2-ebc` | Detailed E-Ink driver **study** for Rockchip RK3026: ioctl ABI, LUT/waveform interpretation, refresh-engine sequences, update algorithms, Unicorn-based emulation of individual functions | `99ce0fbaa96741a66aabe50f5d877596111bdb7f` |
| Linux DRM **Rockchip EBC RFC** (infradead, 2022-04) | How upstream understands the EBC architecture: blocks, registers, workflows, DMA | Register map is for a **later SoC** — architecture only, **not** portable to RK2918 |
| **RK2918 Datasheet Rev. 1.0** | EPD controller chapter (~p.16): up to 2048×2048, 16 grey levels, programmable LUT, direct/LUT and full/differential update, window display, DMA frames, single- and multi-phase waveforms, source/gate driver interfaces. DRAM chapter (~p.7): base `0x60000000`, up to 1 GB per rank ×2. | `rockchip.fr/RK2918 datasheet V1.0.pdf` |
| Rockchip 2011 press release | RK2918 marketing claims: H.264/VP8 hardware decode, Cortex-A8 **with NEON**, 2D/3D graphics | `rock-chips.com` 2011-01-07 |

**Method notes carried forward from the reference mining:**

* The RK2918 kernel tree ships the VPU driver only as a **prebuilt binary blob** (`vpu_service.uu`) — no C sources. Expect to reverse it rather than read it.
* The **public RK2918 tree has no EPD register map.** That is the central gap this mission must close.
* The onyx-rc2-ebc study is a **different hardware generation** (RK3026). Its *method* transfers; its *registers* do not.

---

## 3. Work packages

### P0 — Hardware identification *(the gate for everything else)*

**Goal:** narrow the hardware to a specific part and a trustworthy address map, using the factory image first and the public tree second.

1. **Chip id.** Find a way to sub-identify the part beyond `emSupportChip = 0x50`:
   * the DDR-init parameter block in the `BOOTf` loader — decode it against the RK2918 tree's `ddr` init code and see whether it matches one part uniquely;
   * the kernel's `mach-rk29` / cpufreq / clock strings for part-specific evidence;
   * the `machine_id` values (`007` in the package header, `1616` in the SDK template) — find the authoritative mapping.
   * **Deliverable:** `research/rk29-reference/RK29-CHIP-IDENTIFICATION.md` extended with the final verdict: which part, on what evidence, with what residual uncertainty.
2. **DRAM size and address map.** ~~Reconcile the 128 MiB figure from `RKAF`~~ —
   **DONE**: the `size=128` is the SDK template's value; the board's DRAM is
   ≥ 192 MiB (likely 256 MiB), pinned by the kernel's `"ebc buf"` resource.
   Remaining: the exact total, which needs the device.
   * what address space is `0x6be00000` in, given it is above DRAM?
   * **Deliverable:** `research/rk29-reference/RK2918-MEMORY-MAP.md` — the full map with every region labelled `VERIFIED` / `INFERRED` / `UNKNOWN`, including the RAM window, the ATAG/kernel addresses, the EPD/LUT window and whatever else the datasheet and tree establish.
3. **Storage.** Determine the physical NAND from the kernel's NAND driver: the geometry tables, the `mtd_id` handling and the bootloader's NAND init in the RK2918 tree, cross-checked against the image. **Deliverable:** the NAND part/geometry with evidence, or an explicit statement that it stays `UNKNOWN`.
4. **Peripheral base addresses.** Build the map from the RK2918 kernel tree's `arch/arm/mach-rockchip/` and its `.dts` files — clock, interrupt controller, GPIO, I2C, SPI, PWM, ADC, **EBC/EPD**, VPU, USB, SDMMC. Every entry carries a source commit/path and a confidence label. **Do not** copy addresses from a different SoC.

### P1 — Deep EPD reconstruction *(the core of the mission)*

**Goal:** a proven path from the framebuffer to the EPD controller.

1. **Find the EPD kernel driver** in the RK2918 tree (the factory image's Android side is the user-space counterpart). Extract:
   * the ioctl ABI — every `ioctl` code, its arguments and its semantics (this is the interface the factory ROM's `requestEpdMode` calls into);
   * the **mode ids** — the full enumeration of refresh modes the driver supports (full, partial/differential, direct vs LUT, fast mono, clear…), with the exact numeric values;
   * the panel parameter structure: resolution, bpp, the source/gate driver timing, the waveform/LUT format;
   * the update sequences: what the driver writes, in what order, to start and complete an update.
2. **Recover the waveform/LUT format.** The factory ROM contains `epd_lut_from_nand_init` and `epd_lut_from_spi_init` — so the LUT comes from flash. Work out:
   * the container format (compare against the `fread-ink/inkwave` documentation already in `research/references/WAVETABLE-FORMAT.md`);
   * how the driver selects a waveform — by temperature, by mode, by a table in the driver;
   * whether the RK2918 EPD block computes the waveform itself (the datasheet's "LUT updatable", "single/multi-phase waveform" wording suggests **hardware-side** waveform generation — verify and document).
3. **Reconcile with the factory ROM.** The user-space side calls `requestEpdMode(int)`. Find the matching kernel ioctl and the mode-id mapping, so the ROM's behaviour is explained rather than merely observed. **Deliverable:** `research/eink/EPD-ABI-AND-MODES.md` — the ioctl table, the mode enumeration, the LUT format and the update sequences, each with an offset or a source path.
4. **Method transfer.** Document *how* the onyx-rc2-ebc study attacked the same problem on different silicon — the ABI reverse-engineering, the LUT interpretation and the Unicorn emulation of individual functions — as a reusable procedure (`research/eink/EPD-REVERSE-METHOD.md`). Explicitly separate method from register values.

### P2 — Typed RK2918 hardware abstraction

**Goal:** a HAL that is correct by construction and safe without hardware.

1. Create `crates/platform-rk29/` (`no_std`, zero third-party dependencies, like every other firmware crate):
   * a `mmio` module with typed volatile accessors and documented invariants;
   * a **register map** populated **only** with addresses that P0 verified — everything else stays `Option`/absent with a comment naming the evidence gap;
   * a clock-tree model (which unit gates which block) from the RK2918 tree;
   * an interrupt-controller description with the IRQ numbers the EPD and timer blocks actually use.
2. A **simulation backend** for the HAL, so the EPD driver can be exercised on the host exactly as `texet-eink-simulator` does today. This is the same seam that made the compositor testable, applied one layer down.
3. **No unverified MMIO writes.** The `rk2918` board package stays compile-only and off by default (ADR 0009). If P0/P1 do not close an address, the address does not appear in the HAL.

### P3 — E-Ink compositor v2

**Goal:** replace the artificial model with one grounded in the real hardware.

1. Extend `crates/eink-core` so the scheduler can express the modes the EPD block actually implements — in particular the distinction the datasheet draws between **direct/LUT** and **full/differential** update, and between **single-phase and multi-phase** waveforms. Whatever the real vocabulary turns out to be wins over the current generic `Full`/`Partial`/`FastMono`.
2. Replace the hand-tuned ghosting coefficients in `texet-eink-simulator` with a model derived from the recovered waveform data — and keep the existing pinning test so the change is explicit.
3. Keep the scheduler's *policy* (when to force a full refresh) separate from the *mechanism* (which waveform the panel will accept). A policy decision must not silently pick a mechanism the hardware lacks.
4. Golden-frame tests over the real waveform set, so a change in the update path cannot silently change rendering.

### P4 (raise priority after P1) — Hardware H.264

The owner's direction: **H.264 priority goes up after the E-Ink driver and the hardware bring-up.**

* The RK2918 datasheet substantiates **H.264 and VP8 hardware decode**, and the factory ROM contains a **Rockchip VPU service** — so the VPU is real, not a hypothesis.
* The RK2918 kernel tree ships the VPU driver only as a **prebuilt blob** (`vpu_service.uu`). That blob is the next reverse-engineering target after the EPD path.
* **Deliverable:** `research/media/RK29-VPU-REVERSE.md` — the blob's interface, the register/protocol surface, and what it means for a bare-metal decoder backend in `crates/media-core`.

### AV1 / Goose — unchanged

Keep the research branches; they must not block the kernel. No new engineering time unless P1 exposes a workload that would actually benefit.

---

## 4. Constraints

* **Evidence or it is not a fact.** Every claim carries a source (file path + offset, commit SHA + path, or URL) and a confidence level. Use the vocabulary in `research/EVIDENCE-INDEX.md`.
* **No fabricated registers.** An address that is not verified does not appear in code (ADR 0009).
* **Never write to the original firmware image.** Everything is derived through `tools/firmware-extract/extract_firmware.py`, which is extended as the reconstruction needs it.
* **No GPL code in the kernel.** The RK2918 kernel tree and the onyx study are GPL — study them, do not copy them. A clean-room reimplementation is required, and the clean-room reasoning must be recorded.
* **The firmware crates keep an empty third-party dependency graph.** `scripts/check-firmware-portability.sh` enforces it; keep it green.
* **No commits without the owner's permission.** Leave the tree uncommitted and say so in the report, listing the changed files.

---

## 5. Definition of done

| # | Criterion |
|---|---|
| 1 | The SoC is named as specifically as the evidence allows, with the residual uncertainty stated explicitly. `RK29xx` is the floor; RK2918 requires a discriminator. |
| 2 | A complete peripheral address map exists, each entry sourced and labelled; nothing is asserted that the datasheet and the kernel tree do not support. |
| 3 | The DRAM size, the address map and the fate of `WAV_ADDR 0x6be00000` are resolved — or explicitly narrowed to the remaining question, with the arithmetic shown. |
| 4 | The EPD ioctl ABI and the refresh-mode enumeration are recovered, with the factory ROM's `requestEpdMode` explained against them. |
| 5 | The waveform/LUT format is documented well enough to write a parser, and the waveform-selection rule is stated. |
| 6 | `crates/platform-rk29/` exists, is `no_std`, has zero third-party dependencies, and contains **no** unverified address. |
| 7 | The HAL is exercisable on the host through a simulation backend. |
| 8 | The compositor's refresh vocabulary matches the real hardware modes, and the ghosting model's **shape** is derived from the recovered waveform decomposition. *(Partially met: the calibration constants remain hand-tuned because the per-mode phase counts live in the waveform blob, which is not on the device — see `docs/audit/AUDIT-002.md` Finding 1.)* |
| 9 | `cargo build --workspace`, `cargo test --workspace`, `cargo clippy --workspace --all-targets`, `cargo fmt --all --check`, `scripts/check-firmware-portability.sh` and `scripts/run-qemu-smoke.sh` all pass. |
| 10 | `research/EVIDENCE-INDEX.md` is updated with every new fact and every corrected fact. |
| 11 | An independent verifier has audited the result and its findings are recorded and addressed. |
| 12 | The tree is left **uncommitted**, with the changed files listed in the report. |

---

## 6. Suggested execution order

```
P0.1 chip id            ─┐
P0.2 memory map          ├─► P1 EPD ABI ──► P2 HAL ──► P3 compositor v2 ──► P4 VPU
P0.3 NAND               ─┤        │              │            │
P0.4 peripheral map     ─┘        │              │            └─ golden frames
                                 │              └─ simulation backend
                                 └─ clean-room rule applied throughout
```

P0.2 and P0.4 are the long poles: they gate P1, which gates everything else.
Start them in parallel. If P0.4 yields an EPD register map from the public
tree, P1 shortens considerably; if it does not, P1 becomes a reverse-engineering
exercise on the factory binaries and the driver blob — which is still
worthwhile, and is exactly why P1's method transfer from onyx-rc2-ebc matters.

---

## 7. Useful commands

```bash
# Re-derive everything from the factory image (never modifies it)
python3 tools/firmware-extract/extract_firmware.py \
    research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img \
    research/factory-firmware/extracted

# Gates
cargo build --workspace && cargo test --workspace
cargo clippy --workspace --all-targets
cargo fmt --all --check
scripts/check-firmware-portability.sh
scripts/run-qemu-smoke.sh

# Host simulator with the current compositor
cargo run -p simulator-cli -- tests/fixtures/sample.md --format md --ascii --scale 2
```
