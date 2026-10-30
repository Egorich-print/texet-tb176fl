# ADR-0007: QEMU realview-pb-a8 (Cortex-A8) as the verification target

## Status

Accepted.

## Context

The kernel must be verifiable before any device arrives. Three candidate
machines were available in QEMU: `versatileab` (ARM926EJ-S), `realview-pb-a8`
(Cortex-A8) and "no emulation, run on hardware only". The kernel's first
build used `versatileab`; it then failed because `movw` (an ARMv7
instruction) is not supported on ARM926EJ-S, and the real device's CPU is
a Cortex-A8. The linker script (`firmware/kernel/linker/qemu.ld`) therefore
targets `realview-pb-a8` with RAM at 0x0 and the PL011 at 0x10009000, and
`scripts/run-qemu-smoke.sh` runs it there. The smoke test confirms all 12
milestones and `TB176FL_BOOT_OK`.

## Decision

Use `qemu-system-arm -M realview-pb-a8 -m 128` (ARM Cortex-A8) as the
primary verification target for the boot path. The Cortex-A8 is the same
core family as the RK2918 (`E-009`), which is the closest available
architecture match without the physical board. Results are tagged
`qemu-verified`, not `hardware-verified`.

## Consequences

Positive:
- ARMv7 instruction set (including `movw`/`movt`) executes correctly.
- The smoke test gives deterministic, fast feedback in CI/local builds.
- Three real bugs were caught by running it (vector table SP slot, QEMU
  ELF loader not setting SP, ARM926 vs Cortex mismatch) — documented in
  `docs/MISSION-STATE.md` §3.5.

Negative / cost:
- It proves only what the kernel actually exercises; panel, touch, Wi-Fi
  and NAND remain unrunnable.
- Machine-specific quirks (reset vector layout, MMIO map) do not transfer
  to the RK2918 board.
- It does not exercise the RK2918 feature; that path stays compile-only.

## Alternatives considered

1. `versatileab` (ARM926EJ-S). Rejected: the kernel requires ARMv7
   instructions that ARM926 does not implement; staying there would force
   either downgrading the instruction set or an emulation-infaithful build.
2. real device only. Rejected: no device is available, and this would put
   the entire boot path, including the milestone protocol, untested. That
   defeats the purpose of a verification-first approach.
3. No emulation, manual code review. Rejected: three separate bugs were
   found only by running the code, which proves review alone is
   insufficient for a bring-up.
4. A different Cortex-A8 board model (e.g. `vexpress-a9`). Rejected for
   the current pass: `realview-pb-a8` was the available, working machine and
   ships the PL011 at a documented address; switching would re-derive the
   test harness without benefit.
