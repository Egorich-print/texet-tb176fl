# Boot architecture — the advice, and the decision

**Date:** 2026-11-09 · **Board:** teXet TB-176FL (Rockchip **RK2906**) ·
**Status:** engineering advice, and the decision it led to — **option A**,
recorded in §6 and **ADR-0014** · **Device state:** the book sits in the
Rockchip loader — **no measurement was taken for this note**, and none of the
statements below is a new measurement.

**Evidence used:** `E-210` (the container in the EBC window at run time),
`E-209` (the container itself), `E-202` / `E-190` (the kernel does not read
NAND for the waveform), `E-205` (loader entry), `E-145` / `E-023` / `E-024` /
`E-027` (the handover contract), `E-146` / `E-187` / `E-203` (NAND geometry and
FTL), `E-165` / `E-166` / `E-167` / `E-168` (the NAND controller), `E-201` /
`E-147` (partitions), `E-211` (the kernel reading the window).

---

## 1. The conclusion

**Recommendation: option A — keep the factory Rockchip loader and replace only
the kernel.**

One decisive ground: **at the moment the loader hands over to the kernel, this
board's complete waveform container is already in RAM**, in the EBC window at
`0x6BE00000`, with a byte-identical second copy 256 KiB higher — `VERIFIED`
(`E-210`, `research/kernel/EBC-WINDOW-RUNTIME.md`). The factory kernel never
reads NAND for it — `VERIFIED` (`E-202`, `E-190`). So the capability option B
would buy with a NAND/FTL reader — delivering the panel's waveform to the OS —
is, on the boot path, **already being performed for us**, byte for byte.

Three further facts make option A cheap rather than merely attractive:

* the loader is reachable **unattended** — `reboot bootloader` →
  `0xFED000DC ← 6`, `VERIFIED` (`E-205`, `research/device/LOADER-ENTRY.md`) — so
  A's open questions cost one command instead of one pair of hands;
* A's first milestone is a RAM-only boot, which is the milestone the project's
  own rule already demands (`docs/MISSION-STATE.md` §6); B's first milestone is
  a NAND driver, whose chip-level semantics are still `INFERRED`
  (`E-167`, `E-168`);
* the one irreversible write in the project's catalogue — erasing/replacing the
  loader's ID block (`docs/flashing/IRREVERSIBLE-FAILURES.md` F1) — belongs to
  **B**, not to A.

**One caveat, stated up front:** option A removes the NAND reader from the
**boot path**; it does not remove it from the **product** (§2.4). The books
live on NAND — `VERIFIED` (`E-201`, `E-147`) — and either option eventually
needs a NAND reader for them.

---

## 2. The two options, side by side

### 2.1 Option A — the factory loader stays, only the kernel is replaced

**What already exists**

| Item | Status | Reference |
|---|---|---|
| The loader's DDR init for this part ("DDR3 … size=256MB", `Loader DDR Init Version 2.06`) | `VERIFIED` (live banner) | `E-205` live capture, `research/device/LOADER-ENTRY.md` §2 |
| The handover contract's addresses: ATAG `0x60000800`, kernel load `KERNEL_IMG=0x60408000`, `WAV_ADDR=0x6be00000` | `VERIFIED` (the device's own parameter block, 631 B) | `E-145`, `E-023`, `E-024` |
| The bootable image format: an `ANDROID!` bootimg in the `boot` partition, `kernel_addr=0x60408000`, payload at file `0x4000` | `VERIFIED` | `E-201`, `E-144` |
| The console the kernel gets: UART1, 115200n8n (`ttyS1`) | `VERIFIED` | `E-027`, `E-145` |
| The waveform, already in RAM, twice | `VERIFIED` | `E-210` |
| Our own parser for that window, `no_std`, dependency-free | in the repository | `crates/platform-rk29/src/waveform.rs:307` (`parse_window`), `firmware/kernel/src/display.rs:183`, `firmware/kernel/src/main.rs:64`–`90` |
| The physical read of the window, behind the `ebc-window` feature — and it is **executed** in CI: the smoke test preloads this board's real container into the model's stand-in window and boots (`E-212`) | in the repository | `firmware/kernel/Cargo.toml:62`, `firmware/kernel/src/main.rs` (`EBC_WINDOW_BASE`), `scripts/run-qemu-smoke.sh` |
| A kernel that boots end to end under QEMU `realview-pb-a8` and emits twelve milestones | in the repository | `research/kernel/ARMV7-BOOT-PATH.md`, `docs/MISSION-STATE.md` (2026-11-04) |

**What still has to be written**

1. **The RAM-only boot path** — host → loader → SDRAM → our kernel, with the
   milestones checked on the real board (`docs/development/HARDWARE-BRINGUP.md`
   Phase 2, step 9). ⚠️ This path runs through `rkflashtool`'s `B` verb
   ("exec from SDRAM"), which the canonical destructive-verb table lists as
   **FORBIDDEN** (`docs/flashing/FLASHING-ROUTES.md:276`), while the bring-up
   plan calls exactly that path the preferred first experiment
   (`docs/development/HARDWARE-BRINGUP.md:144`). **That contradiction is
   unresolved in the repository and must be settled by the owner before the
   first experiment**, whichever option is chosen.
2. **A boot shim that honours the measured handover**: entry at the loader's
   load address, the ATAG block at `0x60000800`, the console on UART1, and the
   EBC window at `0x6BE00000` (the kernel's own resource table names that range
   `ebc buf` — `E-043b`, `VERIFIED`).
3. **A decision about the ATAG contents** — the DRAM size arrives there
   (`E-029b`, `VERIFIED`); our kernel must either parse it or ignore it
   deliberately. The *contents* are not yet read (`UNKNOWN`; see §5.2).
4. **An image the loader accepts** — the `ANDROID!` container our kernel goes
   into. Writing it is a **flash write**, gated as DESTRUCTIVE /
   NOT VERIFIED ON DEVICE (`docs/development/HARDWARE-BRINGUP.md` Phase 4).
5. **A book-storage path** — a NAND reader for the `user` partition, and a
   FAT32 driver for it (`E-201`, `VERIFIED`). Not on the boot path (§2.4).

**Failure risks**

* the loader refuses our image (format, size, or an integrity check the
  evidence does not cover — the loader prints `SecureBootEn = 0`, `VERIFIED` as
  a print, `E-205`; whether *any* integrity check is applied is `UNKNOWN`);
* the handover contract carries something our kernel cannot honour — the ATAG
  contents are the open item;
* the loader's behaviour depends on ID-block state we do not control
  (`INFERRED`: the ROM reads the ID block and loads the loader stage from it —
  `docs/research/BOOT-CHAIN.md` §1).

**What breaks if it goes wrong:** only the **boot path**. The kernel, the
compositor, the panel driver, the document engine and the waveform codec sit
*above* the handover and are loader-independent — by the crate boundaries
(`docs/architecture/MODULE-BOUNDARIES.md` §2), the loader starts
`firmware/kernel` and nothing below it changes. They survive the reversal to
option B unchanged.

### 2.2 Option B — our own loader, from scratch

**What has to be written, and what each item follows from**

| # | Component | Why it is needed (evidence) |
|---|---|---|
| 1 | **NAND controller driver** | The controller window is `rk29xxnand 0x10500000`–`0x10503FFF` (`E-165` and the live `/proc/iomem` in `Q-002`, both `VERIFIED`). The command set is read at the *controller* level (`E-166`), but what those bytes mean at the **chip** level is `INFERRED` and the Micron read-retry path is located but **not yet read** (`E-167`), and which of the two command pairs the fitted part uses is open (`E-168`). |
| 2 | **ECC engine, 18 bit** | The running kernel programs the chip at **18-bit** ECC / 32 ns (`VERIFIED`, `E-187`); the USB loader's own table says 24 bit / 30 ns (`E-146`) — two drivers, two answers, and the kernel is the one that programs the chip. |
| 3 | **FTL: block mapping, bad blocks, wear levelling, the sys-protected tail** | The FTL block stride is **2 MiB** (`E-203`, `VERIFIED`); the FTL covers 1902 of the chip's 2048 blocks, and the pair `0x7FE`/`0x7FF` sits outside the loader's logical map and is reached through a loader-specific sys-protected path (`E-206`). The container lives in that pair, at byte `0xFFC00000` (`E-209`, `VERIFIED`). |
| 4 | **ID-block (IDB) writer** | The BootROM reads the ID block from NAND and loads the loader stage from it (`CORROBORATED`, `docs/research/BOOT-CHAIN.md` §1). Replacing the loader therefore means **writing that block** — the project's one irreversible write (`docs/flashing/IRREVERSIBLE-FAILURES.md` F1). |
| 5 | **DDR init for this part** | The RK2906 lacks the A15 address pin the RK2918 has; an init sequence for the wrong die hangs the DDR controller (`docs/flashing/IRREVERSIBLE-FAILURES.md` F3). The part is a WINS `VP5TQ2G1635FFP-F9`, 2 Gbit DDR3 (`E-092`, `VERIFIED`). The working sequence lives inside the vendor loader binary — the one `tools/kernel-recover/recover_loader.py` decrypts (`research/kernel/LOADER-NAND-RECOVERY.md`); that it can be extracted and reused as it stands is `INFERRED`. |
| 6 | **RKFW / parameter parsing and resource placement** | The parameter block is plain `key:value` text and carries the load addresses (`E-201`, `research/kernel/WAVEFORM-CONTAINER-SCAN.md` §5); the RKFW container has its own header and entry table (`research/boot/RKFW-FORMAT.md`). Under B our loader would write **its own** parameter block — a second structure to get right, and the failure mode the project already names: "a wrong parameter block makes the loader read the wrong geometry or jump to the wrong address" (`docs/flashing/IRREVERSIBLE-FAILURES.md` F4). The EBC window additionally carries RKFW resource slots — `poweroff.rkl` at `+0x84800`, `lowpower.rkl` at `+0xE3800` (`E-096`, `E-210`). |
| 7 | **Handover to our kernel** | ATAG and load address (`E-023`, `E-145`, `VERIFIED`) — under B we choose the contract instead of matching it. |
| 8 | **Reproducing the EBC-window staging** | The loader places the container at `+0` and a second copy at `+0x40000` (`E-210`, `VERIFIED`); our loader would have to do the same, or define a new contract with our own kernel. |

**Failure risks**

* a NAND driver that is subtly wrong — the highest-risk item on the list,
  because the chip-level semantics are still `INFERRED` (`E-167`) and the
  read-retry path is unread (`E-167`);
* a DDR init for the wrong die (F3);
* an IDB that the ROM will not accept — the project has no writer for it, and
  the vendor's "Erase IDB" + "Upgrade" flow is **vendor-only, never run here**
  (`docs/flashing/FLASHING-ROUTES.md` Route A).

**What breaks if it goes wrong:** the ID block. Its recovery is the vendor's
maskrom dance — outside this project. The debugging loop is also slower than
A's: the loader accepts only a **512-byte** `m` read; 1024/2048-byte reads hang
it, and a wedged loader can only be recovered by a power cycle
(`E-208`, `VERIFIED`, `docs/flashing/RECOVERY-PLAN.md` §"Recovering a wedged loader").

### 2.3 Side by side

| | **A — factory loader + our kernel** | **B — our own loader** |
|---|---|---|
| What is already done | DDR init, waveform delivery, ATAG/load-address contract, `ANDROID!` image format, console parameters — all `VERIFIED` above | the NAND chip's identity and geometry (`E-008b`, `E-146`, `VERIFIED`); the controller window (`E-165`, `VERIFIED`) |
| What must be written | a boot shim, a RAM-boot path, an accepted image container, a book-storage path | 8 components (§2.2), of which the NAND/FTL/ECC set is the hard one |
| First milestone | RAM-only boot of our kernel (already required by `docs/MISSION-STATE.md` §6) | a NAND reader that survives bad blocks |
| The irreversible step | none — the loader is left alone | writing the ID block (F1) |
| If it fails | the boot path; the kernel survives | the loader itself; recovery is vendor-only |
| Known open gaps in it | the ATAG contents; whether the loader checks the image | chip-level NAND semantics (`E-167`, `E-168`); the IDB format; bad-block behaviour |

### 2.4 The caveat: option A does not make the NAND reader disappear

The books live in the `user` partition — a **FAT32** volume labelled `TB-176FL`
of 2628 MiB (`E-201`, `E-147`, `VERIFIED`). Reading them needs a NAND reader
*and* a FAT32 driver, **under either option**. What option A changes is *where*
that work sits:

* under **A**, it is **off the boot path**: the loader has already handed the
  OS the one boot-time resource that lived on NAND (the waveform, `E-210`,
  `VERIFIED`), so a device that boots, displays and renders can be reached
  without a NAND driver at all;
* under **B**, the NAND reader is the **first** thing that must work, before
  anything else can be shown.

This is a statement about the *order* of the work, not about its size. The
project's storage plan (`crates/ram-fs`) is a RAM filesystem; how the book
library reaches it is a separate decision that this note does not make.

---

## 3. The decisive facts

| Fact | Evidence | How it moves the choice |
|---|---|---|
| The EBC window holds the **complete** container at run time — 38 676 B + CRC — and a byte-identical copy 256 KiB higher; 14 sampled blocks matched byte for byte | `E-210`, `VERIFIED` | Removes the NAND reader from the boot path under A. Under B it becomes work to be re-implemented and re-verified. |
| The container itself is recovered and validated: 38 680 B, stored CRC `0x054AB46B` = computed, panel code `V220_C200_60_WN8231_ED060SCET1_B` (800×600) | `E-209`, `VERIFIED` | The waveform is a known quantity; neither option has to find, fetch or validate it. |
| The factory kernel performs **no** NAND access for the waveform — `epd_lut_from_nand_init` is a pure RAM parser, and the SPI path is dead on this board (`get_lut_position()` returns 1) | `E-202`, `E-190`, `VERIFIED` | The loader is the waveform's only courier. Whoever owns the loader owns that delivery — under A it is already measured; under B it is ours to build. |
| The loader is enterable from the running board with one command (`reboot bootloader` → `0xFED000DC ← 6`) | `E-205`, `VERIFIED` | A's open questions are cheap to settle. B's need the device *and* a working driver, which is the thing that does not exist yet. |
| The handover contract is known in addresses: ATAG `0x60000800`, kernel `0x60408000`, `WAV_ADDR 0x6be00000`, console `ttyS1` 115200n8n | `E-145`, `E-023`, `E-024`, `E-027`, `VERIFIED` | A's boot shim can be written against measured values now. Under B we would define our own. |
| The NAND is a Micron 4 GB x8 MLC, page 4 KiB, erase block 1 MiB, 18-bit ECC; FTL stride 2 MiB; the OTP pair `0x7FE`/`0x7FF` sits outside the FTL map | `E-008b`, `E-146`, `E-187`, `E-203`, `E-206`, `VERIFIED` | B's NAND/FTL/ECC set is real work with a partly `INFERRED` specification; A inherits a working implementation of it. |
| Replacing the loader means writing the BootROM's ID block | `CORROBORATED` — `docs/research/BOOT-CHAIN.md` §1; `docs/flashing/IRREVERSIBLE-FAILURES.md` F1 | B contains the project's only irreversible step, whose recovery is vendor-only. |
| The project's own order is RAM-boot first, no flash write before a RAM-only boot works | `docs/MISSION-STATE.md` §6 | A's first milestone coincides with the required one; B's does not. |
| The books are on NAND (FAT32 in `user`, 2628 MiB) | `E-201`, `E-147`, `VERIFIED` | The NAND reader is needed under both options — A only takes it off the boot path (§2.4). |

---

## 4. What changes if the decision is wrong

**If A is wrong** (the loader will not take our kernel, or its contract turns
out to be unusable): the fallback is B, and its price is the eight components of
§2.2. The sunk cost is bounded and worth stating plainly: **the kernel is not
thrown away.** The compositor, the panel driver, the document engine and the
waveform codec are loader-independent — the loader only *starts* the kernel. So
reversing A → B re-opens the **boot path only**, which is the smallest and most
testable part of the system. The expensive part of the reversal is not the
code, it is the ID block: once B's loader is written into it, the factory
loader is gone, and the project's own recovery route for that is the vendor's
flow, which this project does not run.

**If B is wrong** (the NAND/FTL proves unattainable, or the IDB write bricks
the board): the device's bootloader is the one artefact the project cannot put
back by itself (`docs/flashing/IRREVERSIBLE-FAILURES.md` F1; recovery is the
vendor's "Erase IDB" + "Upgrade" flow, `docs/flashing/FLASHING-ROUTES.md`
Route A — **vendor-only, never run here**). The time is lost; the kernel work
is not, provided B is abandoned *before* the ID block is written. **This
asymmetry is the practical stake of the decision**: A's failure mode is
recoverable and cheap, B's touches the one write the project calls
irreversible.

**One reason to prefer B that this note cannot weigh:** under A the vendor's
loader binary stays in the product's boot path. If the owner requires a boot
chain that is entirely the project's own — for licensing, provenance or
security reasons — that reason outweighs everything measured here, and the
correct response is to take B and pay for it knowingly.

**And one reason the decision need not be taken today:** the work common to
both options is the kernel, the compositor and the drivers
(`docs/architecture/MODULE-BOUNDARIES.md` §2) — that is where the project's
effort goes. The decision gates only the boot shim's ABI. It is not on the
critical path of the current queue; deferring it costs the shim a rewrite, not
the system.

---

## 5. What still has to be measured to refute this recommendation

Each item below is a measurement that would **falsify** part of §1. Items 4 and
5 are **static** — they can be done on the host, without the book; the rest are
device-bound.

1. **Is the container still in the window when a kernel runs?**
   `E-211` marks this `INFERRED`: the window was measured on the *loader's*
   SDRAM (`E-210`), not on a running kernel, and the window is a separate
   resource region that `/dev/mem` cannot even serve
   (`research/kernel/EBC-WINDOW-SOURCE.md` §5). The strongest existing indirect
   evidence is that the factory kernel's own CRC over 38 676 bytes passes at
   probe time — its failure `printk` is unconditional and is absent from the
   live boot capture (`E-202`, `E-210`). The direct test is our own kernel
   behind `ebc-window` on the board, printing `waveform=container` instead of
   `waveform=synthetic`. **If the window is not intact at kernel entry, the
   E-Ink half of option A collapses** and the waveform has to travel by another
   route. *Why before the decision:* it is the single fact on which A's main
   benefit rests, and it is cheap once RAM-boot works.
2. **What does the loader actually hand over?** The ATAG block's contents, and
   the kernel-load path the loader takes. Read-only and available through a
   door that already works: `rkflashtool m 0x60000800 512` — the `m` verb
   reaches the loader's SDRAM in 512-byte reads (`E-208`, `E-210`).
   **If the handover demands more than "a kernel at `0x60408000`", A's shim
   grows and the comparison in §2.3 shifts.**
3. **Does the loader accept a foreign kernel image?** No evidence either way
   today. The loader's banner prints `SecureBootEn = 0` (`VERIFIED` as a print,
   `E-205`), which is *suggestive* but not a measurement of what the loader
   validates. Settle it statically in the decrypted loader
   (`tools/kernel-recover/recover_loader.py` already decrypts `FlashBoot`) and,
   later, with a RAM-only experiment.
   **If the loader enforces an integrity check we cannot satisfy, A needs the
   check bypassed — which is not a small thing.**
4. **The chip-level NAND semantics, to price B.** The read-retry path
   (`E-167`), which of the two command pairs the fitted Micron part uses
   (`E-168`), the bad-block behaviour, and the FTL's own mapping rules
   (`E-203`, `E-206`). **This is the cheapest way to convert option B from an
   unknown into a written list of tasks, and it needs no device at all.**
5. **The IDB contract, to establish whether B is feasible.** What the loader
   writes into the ID block at the end of an update, and whether the ROM
   accepts a non-vendor block. The repository parses RKFW and the parameter
   block, but has no IDB writer (`research/boot/RKFW-FORMAT.md`; F1).
   **If the ROM only accepts the vendor's block, option B is not a project
   decision at all — it is a vendor-tool decision**, and this should be known
   before the owner invests in it.
6. **Does the loader stage anything else our kernel needs?** The window also
   carries RKFW resource slots (`poweroff.rkl`, `lowpower.rkl` — `E-096`,
   `E-210`). Whether the factory kernel consumes them *from the window* is
   `UNKNOWN`; our kernel may simply ignore them.

---

## 6. Decision

**Decided 2026-11-09: option A — the factory Rockchip loader stays, and the
project replaces only the kernel.** The owner delegated the choice to the
engineering recommendation ("я не разбираюсь, мне без разница"), so §1
becomes the decision. The reasoning is recorded in **ADR-0014**
(`docs/adr/0014-boot-architecture-option-a.md`).

The decision settles **which** boot path this project owns. It does **not**
authorise the RAM-boot attempt: that needs the `B` verb, and `B` is on the
project's forbidden list in `AGENTS.md` and in the canonical table in
`docs/flashing/FLASHING-ROUTES.md`. The contradiction this note surfaced — the
same document naming `B` as the preferred first experiment — is resolved in
favour of the prohibition; `docs/development/HARDWARE-BRINGUP.md` has been
corrected to match.

Recorded here for the record:

| | |
|---|---|
| Question | Keep the factory Rockchip loader and replace the kernel (A), or write our own loader, with its own NAND/FTL reader (B)? |
| Engineering recommendation | **A** — on the ground of `E-210`: the loader already places the complete waveform container in RAM before the handover, and the factory kernel never reads NAND for it (`E-202`, `E-190`). |
| Decision | **A**, taken 2026-11-09 by the owner's delegation to the recommendation. **ADR-0014.** |
| Decisive open measurement | §5.1 — the window's state at kernel entry (`E-211`, `INFERRED`). It does not change the choice; it changes what the kernel must verify at start-up. |
| Status | **closed** |
| Date of this note | 2026-11-09 |

When the owner decides, the decision belongs in an ADR (the ADR series already
carries the runtime and the verification target: `docs/adr/0001-…`,
`docs/adr/0007-…`), the outcome belongs in `docs/DECISIONS-REQUIRED.md`, and
the evidence rows that moved the choice belong in
`research/EVIDENCE-INDEX.md`. Nothing in this note is a decision, and no
measurement in it is new.

---

## 7. Sources

* `research/EVIDENCE-INDEX.md` — rows `E-023`, `E-024`, `E-027`, `E-029b`,
  `E-043b`, `E-092`, `E-145`, `E-146`, `E-147`, `E-165`–`E-168`, `E-187`,
  `E-190`, `E-201`, `E-202`, `E-203`, `E-205`, `E-206`, `E-209`, `E-210`,
  `E-211`.
* `research/kernel/EBC-WINDOW-RUNTIME.md` — the window at run time (`E-210`).
* `research/kernel/EBC-WINDOW-SOURCE.md` — the kernel does not write the window
  (`E-202`).
* `research/device/LOADER-CONTAINER-FIND.md` — the container's recovery
  (`E-209`).
* `research/device/LOADER-ENTRY.md` — unattended loader entry (`E-205`).
* `research/boot/RKFW-FORMAT.md`, `docs/research/BOOT-CHAIN.md` — the update
  container and the boot chain.
* `crates/platform-rk29/src/waveform.rs:307`, `firmware/kernel/src/display.rs:183`,
  `firmware/kernel/src/main.rs:64`–`90`, `firmware/kernel/Cargo.toml:62` — the
  window reader in this repository.
* `docs/flashing/RECOVERY-PLAN.md`, `docs/flashing/IRREVERSIBLE-FAILURES.md`,
  `docs/flashing/FLASHING-ROUTES.md` — the destructive-verb table, the failure
  modes (F1, F3, F4, F5) and the recovery routes.
* `docs/MISSION-STATE.md` §6, `docs/development/HARDWARE-BRINGUP.md` — the
  RAM-boot-first rule and the bring-up phases.
