# Licence Decision

**Decision:** the project's own code is licensed `Apache-2.0 OR MIT`.

Status: **proposed** — this is an owner decision, see
[`docs/DECISIONS-REQUIRED.md`](DECISIONS-REQUIRED.md) item D-01. Everything
below is the engineering recommendation with the reasoning attached.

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

* The **kernel crates keep an empty third-party dependency graph**. Every
  external crate is currently confined to the desktop companion
  (`serde`, `serde_json`, `tauri`) and the frontend (MIT/Apache-2.0). This
  keeps the licence surface of the product trivially small.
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
