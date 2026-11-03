# Roadmap

> ⚠️ **SoC correction (2026-11-03, teardown):** the SoC on this board is a **Rockchip
> RK2906** — `VERIFIED`, from the chip's top mark `Rockchip RK2906 APSB284 1347` —
> **not** an RK2918. RK2906 and RK2918 are different dies, so every address mined
> from the public RK2918 tree is *RK2918-flavoured* and unconfirmed for this board.
> The NAND is a **Micron 4 GB x8 MLC TSOP-48**, the DRAM is **256 MiB**, and the
> board carries `TX/RX/3.3V/GND` serial-console pads. Full evidence:
> `research/device/TEARDOWN-EVIDENCE.md`; index rows `E-002b`, `E-008b`, `E-029b`,
> `E-090`–`E-095`.

Where the project goes from the first autonomous pass. Phases are not a
waterfall: items in different phases can proceed in parallel, and the
**hardware** column marks work that cannot start until the device is
available.

Legend: **✅** done · **▶** in progress · **○** not started · **🔒** blocked on hardware

---

## M0 — Workspace and environment · ✅ done

* ✅ Repository on the Netac SSD, following the vault's project template.
* ✅ `rustc 1.99.1` pinned; `armv7a-none-eabihf` and `armv7a-none-eabi` targets.
* ✅ Obsidian vault rules read (not modified).
* ✅ Heterion Router, REA, LSP and Exa MCP all exercised.

## M1 — Hardware and firmware intelligence · ✅ done

* ✅ Firmware recovered from the vendor archive (RAR5 → `unar`).
* ✅ RKFW container parsed; **RK2918 identified**; the Allwinner premise refuted.
* ✅ `PARMw` parameter block decoded; the **NAND partition map** recovered verbatim.
* ✅ 232 ARM ELF binaries carved; the E-Ink interface recovered.
* ✅ RK29 external peripheral blocks catalogued; **base addresses marked UNKNOWN**.
* ✅ Boot chain, RKFW format, official flashing procedure, recovery plan.
* ▶ Analyse `AlReaderTexet_*.apk` — a teXet-specific reader that may document
  the E-Ink ioctl interface in more detail than the system image does.

## M2 — Build and boot infrastructure · ✅ done

* ✅ ARMv7 bare-metal kernel: vector table, `.bss`/`.data` init, 16 distinct
  vector handlers, panic handler, allocation-free boot log.
* ✅ Linker script, per-target cargo config, assembly reset trampoline.
* ✅ **QEMU smoke test passes** on `realview-pb-a8` (Cortex-A8) — 12/12
  milestones in order.
* ○ Timer / interrupt plumbing on the QEMU target (the milestone currently
  reports `pending`).
* 🔒 Real-board bring-up: UART discovery, RAM-boot, register map.

## M3 — E-Ink software stack · ✅ core done

* ✅ Framebuffer, dirty-region tracker, refresh scheduler with
  ghosting-pressure escalation.
* ✅ Compositor with the `PanelBackend` seam.
* ✅ Host simulator with an explicitly artificial ghosting model.
* ✅ Shared rasteriser used by both the CLI and the desktop app.
* ▶ **Golden-frame tests** — fix the renderer output so refactors cannot
  change it silently.
* ▶ Real font: embed a small typeface subset, measure the size and shaping cost.
* 🔒 The actual panel driver — controller protocol, waveform handling, safe
  state on failure.

## M4 — Document engine · ▶ in progress

* ✅ DocumentIR (reflowable) and `FixedDocument` (fixed layout).
* ✅ TXT, Markdown, JSON parsers with explicit limits.
* ✅ Line breaking, pagination, `TextMeasurer` seam.
* ○ **EPUB** — ZIP reader (including DEFLATE), `container.xml`, OPF, XHTML.
  Currently `ParseError::Unsupported`.
* ○ **FB2** — the dominant Russian format, and this device's audience is
  likely Russian-speaking.
* ○ CSV, images (PNG/JPEG), HTML, RTF.
* ○ DOCX / ODT via a zip + XML path; the old binary DOC/XLS formats only if
  there is a reason.
* ○ PDF — a **separate** renderer (ADR 0003), not another parser.
* ○ Property and fuzz tests over untrusted documents.

## M5 — Media and networking · ▶ research done, implementation not started

* ✅ VPU question answered for the factory ROM; honest software-decode verdict.
* ✅ Media pipeline API with hardware / software / mock backends.
* ✅ Network device abstraction, loopback device, capability tiling.
* ✅ Streaming wire format with validation.
* ✅ Measured compression candidates for 1-bit and 4-bit content.
* ○ A real TCP/IP stack (`smoltcp` is the leading candidate) — only once the
  Wi-Fi part is known.
* ○ A Wi-Fi driver — needs the exact part number.
* ○ A remote-render sender/receiver pair that actually moves tiles.
* 🔒 USB networking as a diagnostic alternative.

## M6 — UI and companion · ▶ mostly done

* ✅ Tauri v2 + Svelte 5 (runes) console with four views.
* ✅ The console calls the **same** domain crates as the firmware.
* ▶ Wire up the remaining views' interaction (page navigation already works;
  the refresh switcher needs live re-render).
* ▶ Verify the native shell launches on macOS (the frontend build and the
  backend compile are verified; the Tauri runtime was not launched).
* ▶ Design the on-device UI: the E-Ink visual language, the twelve screens
  listed in the mission, large touch targets, minimal animation.
* 🔒 On-device UI validation.

## M7 — Goose experiment · ✅ done

* ✅ Real build attempt on macOS ARM64, generated C inspected, ARM32
  cross-compilation attempted, licence verified (Apache-2.0).
* ✅ Verdict recorded. Isolated in `goose/`; never linked into the kernel.

## M8 — Independent audit · ▶ in progress

* ✅ Build, test and clippy gates are green and reproducible.
* ✅ Documentation rewritten to a measurable content bar after a first
  attempt produced stubs.
* ▶ A dedicated verifier pass over the claims: every statement in the docs
  checked against the code, the image or a cited source.
* ▶ Licence audit of anything added since the register was written.

## MISSION-002 — RK2918 hardware reconstruction & EPD driver foundation · ▶ ready to run

Full brief: [`docs/MISSION-002-BRIEF.md`](MISSION-002-BRIEF.md). The headline
of this phase is **not** the test count but the **quality of the hardware
reconstruction** — specifically a proven path from the source framebuffer to
the EPD controller.

* ▶ **P0 — hardware identification.** Chip id beyond the family-level
  `emSupportChip = 0x50`; the DRAM map and the fate of `WAV_ADDR =
  0x6be00000`; the physical NAND; the peripheral address map from the public
  RK2918 tree.
* ▶ **P1 — deep EPD reconstruction.** The EPD ioctl ABI, the refresh-mode
  enumeration, the waveform/LUT format, and the factory ROM's
  `requestEpdMode` explained against them.
* ▶ **P2 — typed RK2918 HAL.** A `no_std`, zero-dependency `crates/platform-rk29/`
  containing only verified addresses, with a host simulation backend.
* ▶ **P3 — E-Ink compositor v2.** The scheduler's vocabulary replaced by the
  hardware's real modes; the ghosting model's *shape* derived from the real
  waveform decomposition (calibration constants still hand-tuned)
  instead of hand-tuned constants; golden frames over the real waveform set.
* ▶ **P4 — hardware H.264** *(priority raised by the owner)*. The VPU is
  real — the RK2918 datasheet substantiates H.264/VP8 decode and the factory
  ROM carries a Rockchip VPU service. The kernel tree ships only a prebuilt
  blob (`vpu_service.uu`); that blob is the next reverse-engineering target
  after the EPD path.

## M9 — Hardware bring-up · 🔒 blocked

* 🔒 Safe, RAM-only bring-up. **No flash write before a RAM boot works.**
* 🔒 Partition dump, `/proc/iomem`, `/proc/mtd`, `/proc/cpuinfo`.
* 🔒 Resolve the register map (`E-048`).
* 🔒 Capture panel SPI/I²C traffic; recover the controller protocol and
  waveform format (`E-043`, `E-044`).
* 🔒 Real refresh-mode timings, frontlight control, touch geometry, battery.
* 🔒 A first real E-Ink driver, with a safe state on failure.

---

## Cross-cutting principles

1. **Evidence or it is not a fact.** Every hardware claim carries a
   confidence label and an evidence ID.
2. **The hardware-independent core stays hardware-independent.** The
   compositor, the document engine and the media API must run unchanged on
   the host.
3. **Bounded untrusted input.** Size and nesting limits everywhere.
4. **Vertical slices before breadth.** EPUB and a real font matter more than
   a scheduler or a VFS.
5. **Reproducible.** Every claim in the documentation is backed by a command
   whose output is in the repository.
