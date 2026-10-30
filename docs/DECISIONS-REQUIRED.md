# Decisions Required from the Owner

These are the questions that **only the owner can answer**. Everything else —
architecture, crate layout, tooling, formats, test strategy — has been
decided by the engineering work and is recorded in `docs/adr/`.

Each item states the options, the engineering recommendation, and what
changes depending on the answer. Nothing is blocked until one of these is
answered, except where explicitly noted.

---

## D-01 — Project name and product identity

**Status:** open. **Blocks:** publishing, packaging, the product name in the
firmware UI.

The working name is `texet-tb176fl` (the repository). It describes the
*device*, not the *product*. The strategic goal in the mission is a
reusable E-Ink platform, which would outlive this one device.

| Option | Consequence |
|---|---|
| Keep `texet-tb176fl` | Clear, but ties the project to one device that will eventually be replaced. |
| Name the platform, keep the device as the first target | The right long-term shape, but needs a name that is not already taken. |
| Neutral working name, decide later | Keeps momentum; the repository can be renamed at any time. |

**Recommendation:** proceed under `texet-tb176fl` and decide the product
name before any external publication or packaging. The repository name is
not load-bearing for anything technical.

---

## D-02 — Licence of the project

**Status:** open (engineering recommendation prepared). **Blocks:** external
distribution.

**Recommendation:** `Apache-2.0 OR MIT`. Full reasoning and the rejected
alternatives (including GPL-3.0, which would force every derivative to be
GPL) are in [`docs/LICENSE-DECISION.md`](LICENSE-DECISION.md).

Decide before the first external release. Internal development is not
blocked by it.

---

## D-03 — Physical device access

**Status:** open. **Blocks:** every `BLOCKED_HARDWARE` item — the E-Ink
driver, the touch driver, the NAND driver, the Wi-Fi driver, the real
register map, and any performance claim.

The mission states that the device is not currently available. The question
is *when* it will be, because it changes the order of work:

| Option | Consequence |
|---|---|
| Device available now | Switch immediately to the M9 bring-up plan: RAM-boot first, dump the partitions, resolve the register map, capture the panel traffic. Much of the remaining work becomes concrete. |
| Device available in the future | Continue software-first: EPUB, fonts, golden tests, fuzzing, the desktop console. These are useful regardless. |
| Device not available for a long time | The project stays a research platform; the value is in the evidence and the reusable crates, and the hardware-specific work stays blocked. |

**Recommendation:** tell us when the device is reachable. The software-first
queue is already ordered and does not need an answer to continue.

---

## D-04 — Distribution intent for the firmware

**Status:** open. **Blocks:** the recovery and update strategy in
`docs/flashing/RECOVERY-PLAN.md`.

The engineering plan is RAM-boot-first and never writes flash until that
works. But the *product* intent changes the update story:

| Option | Consequence |
|---|---|
| Personal use only | A RAM-boot workflow plus manual flashing is sufficient. No signed updates needed. |
| Shared with other people | A recovery partition, a verified image format and a conservative update flow become product features, not research. |
| Open replacement firmware for the device | A distribution channel, licence clarity on any derived code, and a documented, non-bricking update path are required. |

This affects how much effort goes into the `recovery` partition and the
update tooling.

---

## D-05 — Scope of the first usable release

**Status:** open. **Blocks:** the ordering of the remaining document and
media work.

The document engine currently handles TXT, Markdown and JSON. EPUB is stubbed
and needs a ZIP reader plus an XML pull-parser. The options:

| Option | Consequence |
|---|---|
| TXT + Markdown + JSON + EPUB | A reader that can open most books people actually have. EPUB is the obvious next step. |
| Add FB2 as well | FB2 is the dominant Russian e-book format, and the update manual for this device is in Russian — the target audience is likely Russian-speaking. More work, higher value for that audience. |
| Add fixed-layout PDF | A second rendering model (ADR 0003) rather than an extension of the first. Significant additional work. |

**Recommendation:** EPUB, then FB2. PDF last, if at all — it is a different
rendering problem, not another parser.

---

## D-06 — Whether the desktop companion stays in this repository

**Status:** open. **Blocks:** nothing today.

The companion is a development console. It brings a Node/pnpm toolchain and
Tauri's native dependencies into the repository, which some maintainers
find undesirable in an embedded project.

| Option | Consequence |
|---|---|
| Keep it here (current) | One repository, one source of truth for the domain crates, and the console can never drift from the firmware's behaviour. |
| Move it to a sibling repository | The firmware repository stays Rust-only. The cost is version skew between the console and the crates it drives. |

**Recommendation:** keep it here. The console's whole value is that it calls
the *same* crates; splitting them guarantees drift. The toolchain cost is
real but the benefit is larger.

---

## D-07 — Goose: keep or drop the experiment

**Status:** open. **Blocks:** nothing.

The Goose experiment produced a real build result and an honest verdict
(`research/goose/GOOSE-FEASIBILITY.md`). It is isolated in `goose/` and is
never linked into the kernel.

| Option | Consequence |
|---|---|
| Keep the experiment folder | Preserves the evidence and the option value. Costs a little attention. |
| Drop it | Less to maintain. The verdict is already recorded in the research documents, so nothing is lost scientifically. |

**Recommendation:** keep it, but do not spend more engineering time on it
until the kernel has a real workload that would benefit.

---

## Summary

| ID | Question | Blocks progress? | Recommendation |
|---|---|---|---|
| D-01 | Product name | No | Decide before publishing |
| D-02 | Licence | No | Apache-2.0 OR MIT |
| D-03 | Device access | No (software queue continues) | Tell us when it is reachable |
| D-04 | Distribution intent | Partly (recovery effort) | Answer when known |
| D-05 | First-release format scope | No (ordering only) | EPUB, then FB2 |
| D-06 | Companion placement | No | Keep it in this repository |
| D-07 | Goose experiment | No | Keep, but stop investing |
