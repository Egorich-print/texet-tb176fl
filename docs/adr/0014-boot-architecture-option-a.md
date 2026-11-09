# ADR-0014: The factory loader stays; only the kernel is replaced

## Status

Accepted (2026-11-09) — the owner's decision. The owner delegated the choice to
the engineering recommendation ("я не разбираюсь, мне без разница"), so the
recommendation in `docs/BOOT-ARCHITECTURE-DECISION.md` §1 becomes the decision:
**option A**.

## Context

There are two ways this project can own the boot path of the teXet TB-176FL
(Rockchip **RK2906**, Cortex-A8, ARMv7-A):

* **A — the factory Rockchip loader stays, and only the kernel is replaced.**
* **B — we write our own loader, with our own NAND/FTL reader**, and the
  factory loader is replaced or bypassed.

The full comparison is `docs/BOOT-ARCHITECTURE-DECISION.md` (the engineering
advice, with the evidence and the cost of being wrong). What decided it was one
measured fact:

* **At the moment the factory loader hands over to the kernel, this board's
  complete waveform container is already in RAM** — in the EBC window at
  `0x6BE00000`, with a byte-identical second copy 256 KiB higher (`E-210`,
  `VERIFIED`, `research/kernel/EBC-WINDOW-RUNTIME.md`).
* **The factory kernel never reads NAND for it** (`E-202`, `E-190`,
  `VERIFIED`).

So the capability that option B would buy with a NAND/FTL reader — *delivering
the panel's waveform to the OS* — is, **on the boot path, already being done for
us**, byte for byte.

Three further facts make A cheap rather than merely attractive:

* the loader is reachable **unattended** — `reboot bootloader` →
  `0xFED000DC ← 6` (`E-205`, `VERIFIED`, `research/device/LOADER-ENTRY.md`) —
  so A's open questions cost one command instead of one pair of hands;
* A's first milestone is a **RAM-only boot**, which is the milestone the
  project's own rule already demands (`docs/MISSION-STATE.md` §6); B's first
  milestone is a **NAND driver**, whose chip-level semantics are still
  `INFERRED` (`E-167`, `E-168`);
* the one irreversible write in the project's catalogue — erasing or replacing
  the loader's ID block (`docs/flashing/IRREVERSIBLE-FAILURES.md` F1) — belongs
  to **B**, not to A.

## Decision

**Option A. The factory Rockchip loader stays; the project replaces only the
kernel.**

The bootloader owns the NAND bring-up, the FTL, the parameter block and the
staging of the waveform container into the EBC window; the project's own kernel
owns everything above the handover. The handover contract is already measured
(`E-145`, `E-023`, `E-024`, `E-027`) and is the shape ADR-0013 adopts for
Vivanta's `BootInfo`.

**One caveat, stated here because it outlives this decision:** option A removes
the NAND reader from the **boot path**; it does not remove it from the
**product**. The books live on NAND (`E-201`, `E-147`, `VERIFIED`), so a NAND
reader is needed for the library either way — it is simply not on the critical
path to the first boot.

### The `B` verb, and what the first attempt may use

The project's rules forbid the destructive `rkflashtool` verbs (`w`, `j`, `P`,
`e`, `M`, `B`, `b`) — in `AGENTS.md` itself and in the canonical table in
`docs/flashing/FLASHING-ROUTES.md`. The boot brief had named a RAM-boot
attempt that uses `B` ("exec from SDRAM") as the preferred first experiment,
which contradicted that table.

**The prohibition wins, and it wins on its own — not by delegation.** `B` is
listed in `AGENTS.md`'s hard constraints, so the first attempt may use only the
read-only verbs (`v`, `n`, `p`, `r`, `i`, `m`) plus the loader-entry helpers
(`l` / `L`, which are gated behind human approval because they write device RAM
even though they do not touch flash).

That has one concrete consequence, and it is the right one to write down rather
than discover later: **executing our own kernel needs `B`, and therefore needs
an explicit, separate amendment to `AGENTS.md` by the owner.** Until that
amendment exists, the project's first hardware attempt is *loader-mode entry
plus read-only collection* — which is exactly the work this repository has
already done — and the RAM-boot milestone stays a **planned** milestone, not an
attempt.

`docs/development/HARDWARE-BRINGUP.md` carried the contradiction; it has been
corrected to match the canonical table.

## Consequences

* The kernel's first job is to be *our* kernel at the factory loader's handover
  address (`0x60408000`, `KERNEL_IMG`, `E-145`) in an `ANDROID!` boot image
  (`E-144`, `E-201`) — not to bring NAND up.
* The waveform path loses its last open question: the container is in RAM
  before the kernel runs (`E-210`), so the E-Ink half of the firmware needs no
  NAND code at all on the boot path.
* The irreversible-failure catalogue shrinks: F1 (the loader's ID block) is B's
  risk, and B is not happening.
* **Vivanta's ARMv7-A port becomes the gating work**, not a NAND driver: the
  portable base already builds for `armv7a-none-eabihf` (ADR-036, in the
  Vivanta repository), and `arch-armv7a` there is still a frozen stub.
* The RAM-boot attempt is **not yet authorised**; it needs the owner's explicit
  amendment of `AGENTS.md`, which is the one thing this ADR deliberately does
  not decide for them.

## Links

* `docs/BOOT-ARCHITECTURE-DECISION.md` — the advice, the evidence, the cost of
  being wrong (§4), and the measurements that would refute the recommendation
  (§5).
* ADR-0013 — the firmware's base, and the `BootInfo` handover contract this
  decision's shape comes from.
* `docs/flashing/FLASHING-ROUTES.md` — the canonical verb table.
* `docs/flashing/IRREVERSIBLE-FAILURES.md` — the failure catalogue.
* `docs/development/HARDWARE-BRINGUP.md` — the corrected bring-up route.
* `research/EVIDENCE-INDEX.md` — `E-023`, `E-024`, `E-027`, `E-145`, `E-147`,
  `E-167`, `E-168`, `E-190`, `E-201`, `E-202`, `E-205`, `E-210`.
