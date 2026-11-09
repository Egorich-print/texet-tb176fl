# ADR-0013: The firmware starts from Vivanta's base; the TB-176FL becomes a platform target

## Status

Accepted (2026-11-09) — the owner's decision.

## Context

Two repositories, one owner:

* **texet-tb176fl** (this one) — the E-Ink half of the product: the panel driver, the
  waveform codec, the compositor, the document engine, the desktop companion, and the
  research that measured this board down to the last register.
* **Vivanta** (`github.com/Egorich-print/vivanta`) — the owner's own `no_std`
  bare-metal OS: a physical memory manager, a virtual-memory layer with demand paging
  and copy-on-write, a kernel heap, a scheduler, a process model, an ELF loader, a
  syscall ABI and EL0 userland — plus the **boot architecture** that hands a kernel its
  world (`BootInfo`: the memory map, the MMIO regions, the interrupt controller, the
  DTB).

What is measured about the two, as of 2026-11-09:

* Vivanta is **AArch64-only**: `vivanta-boot/arch-armv7a` is a frozen eight-line stub
  (ADR-011 *there*). This board's SoC is a **RK2906 — a Cortex-A8, ARMv7-A**
  (`E-002b`).
* Vivanta's **portable** crates — `arch-api` (the ISA contract), `boot_common`,
  `boot-info` (the boot-time handover contract) and `vm` (the architecture-neutral VA
  allocator) — **build for `armv7a-none-eabihf` unchanged**. Measured, not assumed:
  the four crates compile for the target with no source change.
* Vivanta has **no drivers at all** — no storage, no network, no GPU, no display. The
  E-Ink half of this project is therefore not something Vivanta supplies; it is
  something Vivanta would *host*.
* The **E-Ink half of this repository is already portable**: `crates/platform-rk29`,
  `crates/eink-*`, `crates/document-*` and `firmware/drivers` are `no_std`,
  dependency-free and hardware-independent. Moving them into Vivanta as a driver is a
  packaging exercise, not a port.
* Vivanta is **GPLv3**. This repository's licence decision (D-01) was still "proposed"
  (`Apache-2.0 OR MIT`), and the mission's rules said "no GPL".

The owner's decision (2026-11-09): **start from the base** — beginning from an existing
foundation, even a small one, is easier than writing a second OS core; Vivanta should
be **configurable for this class of devices**; and the **book's firmware is GPLv3**.

## Decision

**The firmware is built on Vivanta's base, in two phases.**

### Phase 1 — the shared base (this repository)

* The **firmware** (`firmware/kernel`, `firmware/drivers`) is licensed **GPLv3**
  (`GPL-3.0-or-later`), because that is what it will become once it links Vivanta's
  GPLv3 code. The host side — the domain crates, the CLI, the benchmarks, the desktop
  companion — keeps the permissive licences; MIT and Apache-2.0 are GPL-compatible, so
  they may be included in a GPLv3 work without changing their own terms.
* The board's **handover contract** is expressed in Vivanta's shape: the memory map,
  the MMIO regions and the interrupt controller of this board, each entry citing the
  evidence ID it was measured from. That table is the source of truth for both
  repositories: Vivanta's `platform-*` crates consume it, and this repository keeps
  the measurements behind it.
* The **E-Ink half stays here** and stays portable: it is the part Vivanta does not
  have, and it is already written to be hosted.

### Phase 2 — Vivanta configurable for this class of devices (in the Vivanta repository)

* Vivanta's ARMv7-A support is **unfrozen** and filled in: `arch-armv7a` stops being a
  stub and becomes the port of the ISA contract (`arch-api`'s MMU, exceptions,
  interrupts) to ARMv7-A, so that a `platform-tb176fl` can exist.
* The portable crates are **built and gated for `armv7a-none-eabihf`** in Vivanta's own
  CI, so "Vivanta is configurable for such devices" is a checked fact, not a hope.
* The TB-176FL then becomes a **Vivanta platform target**, and this repository's
  firmware becomes the E-Ink **driver** that target carries.

### What is *not* decided here

* **Which boot architecture** the book uses — factory loader vs. a loader of our own —
  stays a separate decision (`docs/BOOT-ARCHITECTURE-DECISION.md`). Vivanta's boot
  architecture is a *candidate* for the handover contract, not a verdict.
* The **RAM-boot** itself, the panel's timings, and every hardware question still
  marked `BLOCKED_HARDWARE` — unchanged.

## Consequences

* The firmware's dependency graph is **no longer empty**: it will contain Vivanta's own
  crates. The mission rule that demanded an empty graph is amended to: *the firmware
  links only the project's own crates and Vivanta's — no third-party dependencies* —
  because both are the owner's code and both are auditable in place.
* The **licence of the shipped firmware changes** to GPLv3. The research documents, the
  tools and the companion stay permissive.
* Vivanta gains a **real hardware target** and an **E-Ink driver**; this repository
  gains a memory manager, a VM, a scheduler, a process model and a syscall ABI without
  writing them.
* The **cost** is stated plainly: Vivanta's kernel is AArch64-only today, so Phase 2 is
  real work — the VM and the EL0 model are the hard part, not the E-Ink half.

## Links

* `docs/BOOT-ARCHITECTURE-DECISION.md` — the boot-architecture advice (separate
  decision).
* `docs/LICENSE-DECISION.md` — the licence decision as it now stands.
* `docs/THIRD-PARTY-LICENSES.md` §1c — Vivanta as a linked work.
* `research/EVIDENCE-INDEX.md` — `E-002b` (the SoC), `E-210` (the window), `E-181`
  (the board's own memory map).
* Vivanta: `vivanta-boot/arch-api`, `vivanta-boot/boot-info`, `vivanta-boot/vm`,
  `vivanta-boot/arch-armv7a` (the stub), ADR-011 *there*.
