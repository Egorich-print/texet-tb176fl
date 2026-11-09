# Licence Decision

**Decision (2026-11-09, the owner):** the repository splits.

| Part | Licence |
|---|---|
| the **book's firmware** — `firmware/kernel`, `firmware/drivers`, and whatever they link | **GPL-3.0-or-later** |
| the domain crates (`crates/*`), the host tools, the research documents, the desktop companion | `Apache-2.0 OR MIT` (unchanged) |

Status: **decided** for the firmware; the permissive side is unchanged from the
proposal below.

## Amendment 2026-11-09 — the firmware becomes GPLv3, because it will link Vivanta

The original recommendation (below, with its reasoning intact) was
`Apache-2.0 OR MIT` for everything, on the grounds that *a GPL kernel forces
every derivative to be GPL* and that the strategic goal is a reusable
E-Ink platform.

Two facts changed that calculus:

1. The firmware is going to be built on **Vivanta** — the owner's own OS
   (`github.com/Egorich-print/vivanta`), which is **GPLv3**. See
   [`docs/adr/0013-vivanta-as-the-base.md`](adr/0013-vivanta-as-the-base.md).
   Linking GPLv3 code makes the firmware GPLv3; that is a fact of
   copyright, not a preference.
2. The decision to **start from the base** rather than write a second OS core
   is worth more than the permissive-licence story — the owner chose it
   explicitly, and the reuse story that the permissive licence was meant to
   protect (an E-Ink platform other people can build on) is served by the
   *E-Ink half* of this repository, which stays permissive and portable.

What did **not** change: the domain crates, the host tools and the companion
stay `Apache-2.0 OR MIT`. MIT and Apache-2.0 are GPL-compatible, so they may
be included in a GPLv3 work without changing their own terms — the firmware
is GPLv3, and the crates it links may still be reused permissively by others.

The original proposal is kept below as the record of the reasoning, with the
consequences section updated.


---

## 1. What the licence has to cover

The repository will eventually contain:

* the bare-metal kernel and the hardware-independent crates (`crates/*`,
  `firmware/kernel`) — the product;
* host tools: the simulator CLI, the firmware extractor, the benchmarks;
* the desktop companion (Tauri v2 + Svelte 5);
* research documents and scripts;
* **excluded** vendor blobs (proprietary, see `docs/THIRD-PARTY-LICENSES.md`).

The kernel is the part that matters most for the licence choice: it is the
thing other people might want to reuse on other E-Ink hardware.

## 2. Options considered

### A. Apache-2.0 OR MIT (recommended)

* Both are permissive, widely used and mutually compatible.
* MIT is short and maximally permissive — a barrier to nobody.
* Apache-2.0 adds an explicit patent grant and a patent-retaliation clause,
  which matters for a project that will (eventually) touch hardware
  interfaces where patent exposure is conceivable.
* Offering both lets a downstream project pick whichever fits its own
  policy — the Rust ecosystem convention.

**Against:** none material.

### B. Apache-2.0 only

* Cleaner for a project that wants one licence; stronger patent terms.
* **Against:** MIT is the more permissive option, and dual licensing costs
  nothing but a paragraph.

### C. GPL-3.0

* Would let the project reuse GPL code from KOReader, the PocketBook Touch
  Lux 3 driver and similar projects directly instead of reimplementing
  clean-room.
* **Against — and this is the decisive point:** the strategic goal is a
  *reusable* E-Ink platform, not a hobby fork of one. A GPL kernel forces
  every derivative to be GPL. That is a different project from the one
  described in the mission.
* **Against:** the reimplementation cost is real but bounded — the two
  genuinely valuable GPL references (the E-Ink control-frame mechanism and
  KOReader's reader organisation) are both *design* references, not code
  that would be pasted in.

### D. MIT only

* Most permissive.
* **Against:** no explicit patent grant. For a hardware-facing project that
  is a real, if small, disadvantage.

### E. Dual Apache-2.0 / GPL-3.0

* The usual "copyleft or permissive" hedge.
* **Against:** it complicates the reuse story for no benefit here, and it
  would be a strange fit for a project whose stated goal is permissive reuse.

## 3. Why the permissive choice does not block the research

The GPL-licensed material that informed this project was used as
*documentation*, never as a source of copied code:

| GPL source | How it was used | What we did instead |
|---|---|---|
| PocketBook Touch Lux 3 E-Ink driver (GPL-2.0) | Understood the DEBE / TCON0 control-frame mechanism and the panel-sync model. | Wrote our own panel backend from the recovered factory-ROM interface (`/dev/graphics/fb0` + `requestEpdMode` ioctl), which is what the teXet device actually uses. |
| KOReader (GPL-3.0) | Studied how a mature E-Ink reader separates document parsing, pagination, partial refresh and the widget layer. | Our own `DocumentIR` + `Renderer` + `PanelBackend` seams, written from scratch. |

Both are cited in `research/references/REFERENCES-MANIFEST.md` with commit
SHAs and licence verification.

## 4. Consequences

* The **firmware's third-party dependency graph stays empty**. It will link
  this project's own crates and **Vivanta's** — both the owner's code, both
  auditable in place — and nothing else. Every external crate remains
  confined to the desktop companion (`serde`, `serde_json`, `tauri`) and the
  frontend (MIT/Apache-2.0).
* **The firmware is GPLv3** (2026-11-09) and says so in its `Cargo.toml`.
  The companion and the tools stay permissive.
* If a permissive-but-not-MIT/Apache dependency is ever needed in the
  kernel (for example a specific `no_std` text-shaping crate), it must be
  added to `docs/THIRD-PARTY-LICENSES.md` **before** it is used.
* A GPL component may still be *run* as an external tool (for example an
  `ffmpeg` binary on the host during development). Linking is what matters,
  and separate processes do not impose the licence on this project.
* The proprietary vendor artefacts stay excluded from Git under any
  licence.

## 5. What this decision does *not* settle

* The **product name** is not decided here — see `docs/DECISIONS-REQUIRED.md`.
* Whether the desktop companion ships under the same licence as the kernel
  is reasonable (it does today) but is not a technical necessity.
