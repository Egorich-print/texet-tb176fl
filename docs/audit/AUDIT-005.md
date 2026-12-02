# AUDIT-005 — the repository state, the branch tangle, and what the board actually did

**Date:** 2026-11-24 · **Scope:** the whole repository, its GitHub state, and the
last three weeks of live board evidence · **Result:** the branches are
**consolidated** (no forced merge, no history rewritten); **seven problems
are open**, and two of them — a panel regression that is still reproducible
from the history, and a contradiction in the record about the CPU core —
matter more than the branch tangle did.

Auditor: an MCode agent, with five independent sub-agents reading the tree
(branch topology and CI, the mission state, the 91 unpushed commits, the
reverse-engineering pass, the GitHub hygiene) and one reading the public web.
Every claim below is a command's output or a file's line; where the repository
only holds a hypothesis, it says **hypothesis**.

---

## 1. The state before this audit

`main` was stale by twelve days, and the whole of the work sat on a side
branch that had never been merged.

| Ref | Commit | Date | Relation |
|---|---|---|---|
| `origin/main` | `07bcbb7` | 2026-11-16 | 2 commits ahead of the local `main`; pushed from another machine |
| `main` (local) | `dfd6244` | 2026-11-10 | the common ancestor of **everything** below |
| `feature/seventh-image` | `cf6f803` | 2026-11-12 | **112 commits** past `dfd6244`; 91 of them never reached GitHub |
| `feature/sixth-image` | `7bf1753` | 2026-11-10 | an **ancestor** of `cf6f803` |
| `feature/phase-table-decode` | `de32791` | 2026-11-10 | an **ancestor** of `cf6f803` |
| `feature/panel-image-vcom` | `554eea2` | 2026-11-10 | an **ancestor** of `cf6f803` |

Two facts made the tangle harmless, and both were checked before anything was
merged:

1. **No branch had diverged.** Every one of the three small branches is an
   ancestor of `feature/seventh-image`, so they carry nothing that the big
   branch does not already contain. Nothing was lost by consolidating them.
2. **The two sides of the only real divergence touch disjoint files.**
   `origin/main`'s two commits change exactly two paths
   (`.github/workflows/release.yml` — deleted — and `Jenkinsfile`), and
   `feature/seventh-image` touched neither:

   ```
   $ git diff --name-only dfd6244 origin/main
   .github/workflows/release.yml
   Jenkinsfile

   $ git diff --name-only dfd6244 feature/seventh-image -- Jenkinsfile .github/
   (empty)
   ```

   `git merge-tree --write-tree origin/main feature/seventh-image` returned
   exit 0 and the tree `498c6c8b` — **no conflict to resolve**.

### 1.1 Who wrote the two commits on `origin/main`

The commits are signed `3g0r1ch <printedbyek@gmail.com>` — a name that is not
the repository's usual `texet-tb176fl <texet-tb176fl@local>`. It is the
owner's own account: `gh api user` for the authenticated account returns
`{"login": "Egorich-print", "name": "3g0r1ch"}`, and the same author had
already brought both files into the repository earlier —
`e7c9e3a` (2026-11-03) created the `Jenkinsfile`, `b427e1f` (2026-11-03)
created the `release.yml`. The risk of a third party's commits is therefore
**none**; the two commits are the owner's own CI work from another machine,
four days newer than the last branch commit.

---

## 2. What was done

```
git checkout main
git merge --ff-only feature/seventh-image     # dfd6244 -> cf6f803, linear, nothing rewritten
git merge origin/main --no-ff                 # -> 92c1f38, 'ort', no conflict
```

`main` is now `92c1f38`: **113 commits** ahead of `origin/main`, 0 behind.
The working tree is clean. The `Jenkinsfile` in the merged tree is the
owner's newer one (`timeout(time: 240, …)`, `env.REPO_HAS_RELEASE` as the
string `'yes'/'no'`, `env.REPO_RELEASE_HOOK`, `flock --close`).

---

## 3. The problems

### 3.1 The repository has no release mechanism of its own — and the one it had was **not** dead

> ✅ **Resolved the same day (2026-11-24).** The repository has one now:
> `scripts/release.sh`, run by Jenkins's own hook. The rest of this section
> is the record of how it got that way — and it is why the script refuses to
> publish a tree that differs from HEAD, a tag that does not point at HEAD,
> and an existing release.

`origin/main`'s commit `071e9b8` removes `.github/workflows/release.yml`,
with the message *«убрать мёртвый release-workflow — релиз теперь у Jenkins»*.
Three facts, all measured:

* **The workflow was not dead.** GitHub holds exactly **one** `Release` run,
  and the release `v0.2.0` (published 2026-11-02) carries exactly the three
  assets that file built: `SHA256SUMS`, `tb176fl-kernel-armv7a.elf`,
  `tb176fl-sim-linux-x86_64`. The workflow worked.
* **Jenkins cannot replace it here.** `env.REPO_RELEASE_HOOK`
  (`Jenkinsfile:158`) looks for a repository-local **release.sh** script in
  `scripts/`. That file **has never existed** — not in the tree, and not
  anywhere in the history (`git log --all --name-only -- '*release*'`). The hook is always
  empty for this repository, so Jenkins falls back to its base asset set.
* **The base set does not ship the kernel.** Jenkins runs `cargo build
  --release` at the repository root; `firmware/kernel` is a **separate
  workspace** (`firmware/kernel/Cargo.toml:4`) and is not in the root's
  `default-members`, so the kernel is not built. The published set is
  `tb176fl-sim`, `eink-bench`, `ui-layout-dump`, `calibration-plan` and
  `SHA256SUMS` — host binaries under their cargo names, and **no
  `tb176fl-kernel-armv7a.elf` at all**.

Two more sharp edges in the Jenkins path, both visible in the file:

* `/srv/jenkins/archive/${JOB_NAME}` is **never cleaned** (`deleteDir()`
  appears only in the working directory's `post { always { } }`,
  `Jenkinsfile:368`), so a release can carry binaries of older commits.
* The trigger is **any tag** (`buildingTag()`, `Jenkinsfile:296-302`) where
  the deleted workflow answered only to `v*`.

One consolation, and it is a real one: the kernel ELF that `v0.2.0` published
was built with the **QEMU** linker (`firmware/kernel/.cargo/config.toml:15`
→ `-Tlinker/qemu.ld`, `ORIGIN 0x00000000`, `firmware/kernel/linker/qemu.ld:36`),
not the board's (`linker/board.ld`, `ORIGIN 0x60408000`). So the release that
is lost was a **QEMU image**, the very class of artefact `E-266` is about —
**no board kernel image has ever been published by anyone.**

### 3.2 GitHub Actions is disabled, and its last runs failed before doing anything

| Fact | Value |
|---|---|
| Actions at repository level | `enabled: true`, `allowed_actions: all` |
| The `CI` workflow | `state: disabled_manually` |
| Runs | 76 total — **10 success, 66 failure** |
| Last green run | 2026-11-03, `5070a52` |
| Last run | 2026-11-16, on the owner's own `07bcbb7` — **failed after 3 seconds with zero steps executed** |

A job that dies in three seconds without running a single step did not fail a
test — it failed to start (runner, quota, or workflow-level refusal). The
logs are gone (`404`, expired), so the cause is not recoverable from the API.
Since the workflow is disabled, **a push to `main` is checked by nothing on
GitHub**; the only gate is the owner's Jenkins, and the local gate.

### 3.3 A known-good panel configuration exists in the history — and the current tree cannot reproduce it

This is the finding that matters most, and it is not in any of the project's
own summaries.

On **2026-11-10** the board booted our kernel and the kernel reported a
**successful drive of the panel** (`research/boot/live/our-kernel-boot-20261110.txt`,
and the same capture in `loader-handover-attempt-20261110.txt`):

```
panel: hw=mmio mode=2 chunks=10 bytes=640 frame=done waveform=container.
panel: geometry=600x800 words=120000 irq=0x00000002 img=ok codes=1200000/10ph win=0x02580320
```

From the **fifth image** (2026-11-10, 12:44) onwards every boot says
something else (`research/boot/live/our-kernel-boot5-20261110.txt`,
`…-boot8-20261111.txt`, `…-boot15-20261112.txt`):

```
vcom-probe: FAILED: the rail did not come up: Bus(Timeout)
panel: hw=mmio mode=0 chunks=0 bytes=0 frame=NO-DONE error=the VCOM rail failed: Bus(Timeout) waveform=container
panel: geometry=600x800 words=0 irq=0x00000000 img=BAD codes=0/0ph win=0x00000000
```

The reason is in the code, not in the board: the drive path is **gated** on
the rail probe — `firmware/kernel/src/panel_hw.rs:162-175` calls
`drive_with_rail` and turns a rail error into the panel's own failure
(`panel_hw.rs:171`). The rail probe has **never once succeeded on the
board**, so from image 5 on, the panel is not driven at all.

⇒ **Two questions are conflated, and the tree only asks one.** "Is the rail
up?" (hardware) and "may the panel be driven?" (software policy) were made
the same question by the gate. The last known-good drive came from the tree
of `ae1c7e2` (2026-11-10 03:02, *«our own kernel boots on the board and
drives the panel for real»*), which is still in the history — so the
comparison is a `git diff` away, not a rebuild from scratch.

*Hypothesis, not fact:* whether the rail is genuinely down or the probe is
wrong (bus, speed, address, timing) is still open. The repository holds no
measurement either way (`E-309`, `E-354` are `UNKNOWN` in substance).

### 3.4 The project's own record contradicts itself about the CPU core — and a conclusion rests on the wrong side

> **Resolved 2026-12-02.** The CPU is `VERIFIED` as **Cortex-A8 r3p2**
> (`E-183`), and the four documents named below have since been corrected to
> A8 (`ARMV7-BOOT-PATH.md`, `EVIDENCE-INDEX.md`, `MISSION-STATE.md`). This
> section is kept as the audit's dated record (2026-11-24); its quotes and
> line numbers are as they were then. A global A9→A8 replacement applied to
> this file on 2026-12-02 broke the record and has been reverted.

`E-183` is `VERIFIED` and reads the **live** device:

> the live `/proc/cpuinfo` reads `Processor : ARMv7 Processor rev 2 (v7l)`,
> `CPU implementer : 0x41`, `CPU variant : 0x3`, **`CPU part : 0xc08`**,
> `CPU revision : 2` — the ARM ID `0xC08` with variant `0x3` and revision `2`
> is **Cortex-A8 r3p2**
> (`research/EVIDENCE-INDEX.md:389`; also `research/hardware/HARDWARE-INVENTORY.md:6`,
> `research/device/LIVE-CONSOLE-FACTS.md:134`).

At the audit's date (2026-11-24) four documents said **Cortex-A9**:

| Place | What it said then |
|---|---|
| `research/kernel/ARMV7-BOOT-PATH.md:278` | *The RK2906 is a Cortex-A9: ARMv7-A, VFPv3, NEON.* |
| `research/kernel/ARMV7-BOOT-PATH.md:204` | a table row: *real Cortex-A9 (RK2906) … faulting PC in the report: **reliable*** — against *QEMU `realview-pb-a8` … **not reliable** (no frame)* |
| `docs/MISSION-STATE.md:204` | *All three are architectural, so they apply to the RK2906's Cortex-A9 exactly* |
| `research/EVIDENCE-INDEX.md:265` | *…so they apply to the RK2906's Cortex-A9 as much as to the …* |

And the project contradicts itself once more, in the other direction:
`docs/MISSION-STATE.md:544` reads *excluded (Cortex-A9 vs the factory kernel's
`mach-rk29`/Cortex-A8)* — the factory kernel is **A8** and the SoC is
**A8**, while the two documents above build a conclusion on **A9**.

⇒ **The contradiction is not cosmetic; it sits under a live hypothesis.**
`ARMV7-BOOT-PATH.md`'s table dismisses QEMU's `realview-pb-a8` as an
emulator artifact — *on a real A9 the faulting PC is reliable, on the QEMU A8
model it is not*. If the board **is** an A8, the two rows are the same
architecture and the distinction collapses: "not reliable under QEMU" would
apply to the board as well. That is exactly the open question of `E-355`,
where the handler **refuses to name the PC** and the frame reads as
`ambiguous` (`research/boot/live/our-kernel-loader-reboot-20261112.txt`).

The public sources agree with the device and against the four documents: the
RK2906 is a **cost-reduced RK2918**, and the RK29x generation is
**Cortex-A8 + Vivante GC800** — Cortex-A9 being the RK292x line
(<https://en.wikipedia.org/wiki/List_of_Rockchip_products>,
<https://distyparts.com/product/rk2906>, <https://w.atwiki.jp/china_pad/pages/166.html>).

A second, smaller contradiction rides along: `firmware/kernel/.cargo/config.toml:3`
says *The Cortex-A8 in the RK2918 has VFPv3 but **no NEON*** — the RK2908
datasheet (Rev 1.0, July 2011) integrates **one NEON coprocessor**, and the
project's own `research/rk29-reference/RK2918-MEDIA-AND-NEON.md:6` says so.

### 3.5 The way into the loader is the owner's hand — and the board needs the loader

The factory loader itself is healthy: the captures show `Boot ver:
2013-03-08#2.37`, `wav_addr = 6be00000`, `wav = 9714`,
`Starting kernel...@0x60408000`. What fails is **our** hand-over: the kernel
installs the factory's stub into SRAM (verified in both aliases:
`e3510000 13a0c001 …` instead of the loader's `e59ff018`), enters the
factory's reset routine at `0x10131760`, and takes
`EXCEPTION slot=4 … EXCEPTION_HALT`
(`research/boot/live/our-kernel-loader-reboot-20261112.txt`).

This closes a circle: `board16-i2c-scan` is `approved` and **not written**
(`research/device/prepared-images.json`), writing it needs loader mode, and
the only remaining way into loader mode is the owner's hand
(`research/device/BRING-UP-RUNBOOK.md:69-80`). The VCOM number, which must
be read **before** the scan (the scan's power edge clears the chip's
registers), needs the factory's stack — which also needs the loader.

### 3.6 `.gitignore` hides text evidence by a blanket rule

The file's own comment says the text reports *«are evidence and ARE
committed»* and that only the raw dumps are not. But the rule `*.log`
catches every log, and the tree bears it out:

* tracked `.log` files: **0**
* ignored `.log` files on this machine: **13** — `research/device/detectors.log`,
  `research/device/lan-dhcp.log`, `research/device/tpl-watch.log`,
  `research/device/adb/poll.log`, `research/device/rkflashtool/{hunt,watch}.log`,
  `research/boot/live/uart-*.log`, and others

`research/device/detectors.log` is a readable record of the watchers being
armed and of the commands that need root — and **nothing in the tree
references it**, so a clone loses it silently. The vendor blobs are excluded
**on purpose** and their hashes are recorded (`MANIFEST.json`,
`BOOT-IMAGES.md`); the small text logs are excluded **by accident of a
glob**.

### 3.7 The handover documents are stale where a reader looks first

`docs/MISSION-STATE.md` now runs to §105 (2026-11-12) and is 7 672 lines
long, but its front matter still points at the past:

| Line | Says | Should |
|---|---|---|
| `MISSION-STATE.md:12` | *Last updated: 2026-11-08* | 2026-11-12 |
| `MISSION-STATE.md:19` | *§0 Where the project stands (2026-11-05)* | 2026-11-12, and the phase is now the board work (§102–§105) |
| `MISSION-STATE.md:494` | *§1 Current phase* → *MISSION-002 executed* (2026-10-31) | the board campaign |
| `MISSION-STATE.md:856` | *§6 Next actions* → still leads with MISSION-002's offline list, and still asks for the RAM-boot first (it failed on 2026-11-09) | the loader/VCOM order |
| `README.md:76` | *RK2918 board drivers — Compile-only. MMIO addresses are UNKNOWN.* | RK2906; the addresses are confirmed by the device |

The repository's own rule says a new session should be able to continue from
`MISSION-STATE.md` **without re-running any research** — today it cannot,
because the summary at the top describes October.

### 3.8 The outside world confirms the map — and offers a second suspect for the hang

A public search (Exa Search) turned up an **independent** teardown of a
Rockchip e-Ink reader, the ONYX BOOX Robinson Crusoe 2 (RK3026), which
carries the same chip set:

| What the project found on this board | The same thing, independently |
|---|---|
| EBC window `0x10114000`–`0x10117FFF`, DSP aperture at `base+0x1000…0x2000` (4 KB) | **EBC registers `0x10114000`–`0x10117FFF`, LUT SRAM at `+0x1000..+0x1FFF` (4 KB)**, "done" = status bit 1 — <https://github.com/hsw/onyx-rc2-ebc>, <https://github.com/hsw/onyx-rc2-hardware> |
| ACT8931 on I²C `0x5B`, TPS65185 on `0x68` | the same two parts, the same two addresses |
| the wave container's CRC polynomial `0x04C10DB7` (`E-077`) — one bit off the standard CRC-32 | the same polynomial in Rockchip's own `cmd/bootrkp.c`, and in a second public write-up on the same EBC |
| the loader's chip code `0x50` = the RK29 family | Rockchip's `RKFW` header lists `RK29 = 0x50` |
| ACT8931 = **SoC** PMIC (3 DC/DC + 4 LDO), TPS65185 = the e-paper PMIC (`E-047`, `E-171`) | the ACT8931A datasheet (29-Nov-12) shows exactly 3 step-downs + 4 LDO, and its only thermal input is a **battery** thermistor — the panel's temperature belongs to the TPS65185's `TS` pin |

⇒ The register map is **independently corroborated**, and the project's own
reading of the chip roles is **correct** (the mission brief's "ACT8931 is the
e-paper converter" was the wrong one).

Two things are worth the owner's attention from the same search:

* **A second candidate for the hang.** On that other reader, E-Ink failing
  under DRAM load was cured by **raising the EBC fetch clock**
  (`hclk_disp_pre` 132 MHz → 213/256 MHz) and writing the NoC CPU's QoS
  ports to 0 at start. The project currently has one such suspect,
  `hclk_ebook` (`E-241`); the display-side clock is a **second, untested
  one** — and a panel that never starts looks the same from the inside.
* **One contradiction about the factory's VCOM sequence.** The stock driver
  on that reader **writes `UPSEQ0/1 = 0x39/0x11`** before powering the rail;
  the project holds that the factory **never** writes them
  (`E-309` §5.4, `research/unknown-aspects-wave2/VCOM-RAIL.md` §5.1) and
  that the values `0xE1/0x55/0x1B/0xC0` found on the board are a stub the
  factory never applies. That is **readable on the board**: the registers
  `0x20` / `0xAF` / `0x6F` and the `PG` bit can be read before and after the
  project's own probe.

One clarification worth writing down: **`0x55AA` is not a Rockchip boot-image
magic.** The real ones are `RKFW` (`0x57464B52`), `RKAF`, `BOOT`/`LDR`/`BOOTf`,
`KRNL`/`PARM` and `ANDROID!`. Every `0x55AA` in the tree is the **XOR
obfuscation of the LUT codec's weights**, not an image validator — so the
search for the image check belongs with `RKFW`/`PARMw`/`KRNL`, which
`research/boot/RKFW-FORMAT.md` already does.

---

## 4. What is established (not a hypothesis)

* **SoC RK2906**, DRAM 256 MiB, NAND Micron 4 GB, 10 partitions, UART pads —
  `README.md:3-10,40-50`, `research/device/TEARDOWN-EVIDENCE.md`.
* **Our kernel boots on the real board** — 12 milestones, `TB176FL_BOOT_OK`,
  the loader handing over at `0x60408000`
  (`research/boot/live/our-kernel-boot15-20261112.txt`).
* **The panel was driven successfully once** (2026-11-10) — `img=ok`,
  `codes=1200000/10ph`, the real waveform container (§3.3).
* **The factory loader is healthy** and loads our kernel correctly
  (§3.4).
* **The partition map matches the repository**, and the factory `recovery`
  image passes all nine of the loader's rules
  (`docs/MISSION-STATE.md:7360-7369`).
* **The write is machine-guarded**: a live read-back preflight, a backup with
  its own sha256, and a post-write read-back plus the loader's digest and all
  nine rules (`research/device/write-authorisation.json`, `E-352`).
* **The QEMU-vs-board link base cannot be got wrong by accident** — the
  preflight refuses a QEMU-linked image (`E-266`, `E-312`).
* **A console capture must be read as lines** — the `per-phase=` number
  occurs **zero** times in the raw log (`E-314`, `scripts/capture_lines.py`).
* **The SoC is a Cortex-A8 r3p2** — the live `/proc/cpuinfo` (`CPU part :
  0xc08`), `E-183`, `VERIFIED`. Not a Cortex-A9 (the four documents were
  corrected to A8 on 2026-12-02).
* **The register map is independently corroborated** by another reader with
  the same chip set (§3.8): EBC `0x10114000` + LUT SRAM at `+0x1000`, the
  CRC polynomial `0x04C10DB7`, `RK29 = 0x50`.

---

## 5. Options

### 5.1 The branches — done, and it is the only free choice

| Option | What it does | Verdict |
|---|---|---|
| **A. Consolidate into `main`** | fast-forward `main` onto the work, merge the CI commits, delete the merged branches | **done** — no force, no history rewritten, no commit lost |
| B. Keep the four branches and make `main` a copy | `main` moves to `cf6f803`, the branches stay as they are | rejected: the branches are ancestors of each other, so they add nothing but confusion |
| C. Rewrite `main` onto `origin/main` | `reset --hard` + cherry-pick + force-push | rejected: it loses 113 commits and needs a force-push to the branch another working clone also pushes to |

What remains for the owner: whether the four merged branches and the stale
worktree record should be **deleted** on GitHub (their commits live in
`main` either way, so deleting them is reversible by re-creating a pointer).

### 5.2 The release mechanism — three ways, and they differ in what they publish

> ✅ **Resolved the same day (2026-11-24), option C.** The owner chose it and
> `scripts/release.sh` now exists: Jenkins's own hook (`Jenkinsfile:158`,
> `:321-334`) runs it with the tag, and the repository decides the assets.
> What it publishes, and what it refuses to publish, is in the script's own
> header — the short version: the kernel is linked **for the board** (the
> QEMU-linked ELF that `v0.2.0` shipped is not), the image is checked by
> `scripts/ram-boot-image.py --board` and the loader's nine rules before it
> is published, the variant follows the environment (the **panel** one when
> the voltage was measured, the **probe** one otherwise — it has not been,
> so the probe it is), and the notes say which one it is. The gate gained a
> stage for it (`--self-test`).

| Option | Where the release comes from | What it publishes | Risk |
|---|---|---|---|
| **A. As merged** (Jenkins base set) | Jenkins | host binaries only, **no kernel**; stale binaries may leak in; triggers on any tag | the repository's kernel is not published — as it was not before |
| **B. Restore `release.yml`** | GitHub Actions | the named assets incl. the kernel ELF | **silent no-op today**: Actions is `disabled_manually`, so a `v*` tag would publish nothing at all |
| **C. Add a repository-local release script** — `release.sh` in `scripts/`, a file that does not exist yet | Jenkins's own hook | whatever the repository chooses, through the mechanism the owner just built | needs the file to be written, and the kernel ELF it would publish must be the **board** image (`build-board-image.sh`), not the QEMU one `v0.2.0` shipped |

*Recommendation:* **C**, and re-enable the `CI` workflow in parallel if
GitHub Actions is meant to stay in the picture. C is the only option that
publishes a **board** kernel image, and it uses the Jenkins hook the owner
wrote on 2026-11-16 rather than fighting it. Until then, the repository
should say plainly in `MISSION-STATE.md` that **no board image is published
anywhere** — a fact that is currently true and nowhere stated.

### 5.3 The panel gate — the one that unblocks the board

| Option | What it does | Cost |
|---|---|---|
| **A. Separate the two questions** (recommended) | the probe keeps measuring; the panel drive decides for itself whether to proceed, and the report says what it saw | a small change to `panel_hw.rs`; the "fail closed" behaviour of `554eea2` is given a mode, not removed |
| B. Go back to the `ae1c7e2` tree | reproduce the known-good drive exactly | loses a month of fixes; the rail would still be unmeasured |
| C. Fix the probe first | keep the gate, and make the probe succeed | needs the board: the chip's real bus/speed/address, and a VCOM reading on the factory's own stack |

A and C are not exclusive: A restores the ability to *measure* the panel
again, C is what will eventually explain the rail. What A costs is one
build; what it buys is the `img=ok` line back in the log, and with it a
panel that can be photographed.

### 5.4 The CPU contradiction — a correction that should precede any new board work

> **Resolved 2026-12-02:** option A was taken; the four documents were
> corrected to Cortex-A8. The table below is the audit's original
> recommendation, kept as a dated record.

| Option | What it does | Cost |
|---|---|---|
| **A. Correct the four places** (recommended) | *Cortex-A8 r3p2*, per `E-183` and the public RK29x facts; rewrite §5 of `ARMV7-BOOT-PATH.md`, because its table's QEMU-vs-real contrast no longer distinguishes anything | four one-line edits plus a re-reading of one conclusion — and the re-reading may **explain** `E-355`'s `ambiguous` frame |
| B. Leave it | the documents keep saying A9 | every future session re-derives the same contradiction, and the `E-355` hypothesis is argued on the wrong premise |
| C. Chase the A8 question on the board | read the id again, plus the frame's contents | needs the board; and `E-183` already *is* the board's answer |

*Recommendation:* **A**, before the next board session. The correction is
not a matter of taste: one of the four places carries a **conclusion**, and
that conclusion is the one that dismisses the emulator's behaviour as
irrelevant to the hardware.

---

## 6. What was checked, and how

| Check | Result |
|---|---|
| `bash scripts/check-mission-rules.sh` | **all checks pass** (14 rules, incl. 19.1) |
| `bash scripts/gate.sh` | see the commit message — the gate ran on the merged tree |
| `git merge-tree --write-tree origin/main feature/seventh-image` | exit 0, tree `498c6c8b` — no conflict |
| `git log --all --format='%an <%ae>' \| sort \| uniq -c` | four identities; `3g0r1ch` is the owner's own account |
| `gh api repos/…/actions/workflows` | `CI` — `disabled_manually` |
| `gh api repos/…/actions/runs?per_page=100` | 76 runs: 10 success, 66 failure; last green 2026-11-03 |
| `gh api repos/…/releases` | `v0.2.0` with `SHA256SUMS`, `tb176fl-kernel-armv7a.elf`, `tb176fl-sim-linux-x86_64` |
| `git ls-files '*.log'` | 0 files |
| `git ls-tree -r -l HEAD \| sort -k4 -nr` | largest tracked blob 622 KB (`research/EVIDENCE-INDEX.md`); `.git` 12 MB; nothing near GitHub's 100 MB limit |
| `git log --all -S<secret-term>` | no credential in the tree or in the history |
| `scripts/check-doc-links.py` | 3 631 citations checked, every cited path exists |
| Exa Search + `web_fetch` on primary sources | the RK29x core, the ACT8931A/TPS65185 split, the EBC window, the CRC polynomial, the RockUSB and RKFW formats (§3.8) |

**Not verified, and said so here rather than implied:** the exact reason the
GitHub Actions job refused to start (its logs are expired); whether Jenkins'
container has a `flock` with `--close`; the real VCOM voltage; the true
timings of the panel's bus; and the cause of the residual artefacts on the
glass. Each of those needs the board or the owner's Jenkins.

**One tool could not be used as intended.** REA was pointed at the device's
own images — `research/device/rkflashtool/kernel-from-device.bin` (2.7 MB),
`research/factory-firmware/extracted/boot/kernel.bin` (2.7 MB) and
`firmware/kernel/data/factory_sram_stub.bin` — and **refused all three**:
they are headerless raw images, not the ELF/PE/Mach-O forms REA imports, and
the headerless interpretation it offers is fixed to `dos-com`. The
disassembly in this repository was therefore not reproduced by a second
engine; it was read from the repository's own tools
(`tools/kernel-recover/analyze_sram_stub.py`, `decode_waveform.py`) and from
the live captures. The loader's own strings and addresses below come from
those captures, not from REA.
