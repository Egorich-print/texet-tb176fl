# Licence Register Audit — what the gate did not check, and what it found

**Date:** 2026-11-12 · **Closes:** `research/audit/SOFTWARE-GAP-AUDIT.md` **#29** ·
**Evidence ID:** `E-327` · **Nothing was flashed, nothing was executed, no device was touched.**

---

## 1. The hole

`SOFTWARE-GAP-AUDIT.md` **#29** said, in one line, what was wrong:

> **The gate never checks that the licence register is current** — only that the
> two licence *documents* exist.

That was accurate, and the consequence was worse than the audit's own wording
suggested. The gate's rule 19.4 was:

```bash
for doc in docs/THIRD-PARTY-LICENSES.md docs/LICENSE-DECISION.md; do
    [ -f "$doc" ] && pass "licence document present: $doc" || fail "missing $doc"
done
```

Two existence checks. Nothing about **content**. So the register could fall
arbitrarily far behind the tree and the gate would still print
"all checks passed".

**How far behind it actually was.** The public **Rockchip RK2918 tree**
(`github.com/DJNoXD/rockchip-kernel-rk2918`) is cited in this repository
**seventeen times by name, across ten files** — in three research notes, in
the handoff, in the mission brief, in the evidence index, and in **two of our
own tools**, which download prebuilt blobs out of it:

| Tool | What it downloads |
|---|---|
| `tools/media/fetch-vpu-blobs.py` | `vpu_service.uu`, `vpu_mem.uu` — uuencoded ELF32 ARM relocatable objects |
| `tools/media/derive-clock-gates.py` | `cru.h` and the mach headers |

And — this is the part a name-based scan would miss — the tree is cited **by
commit SHA alone** in two more places, where the repository is never named:

* `crates/platform-rk29/src/regs.rs:8-10` — the kernel's own source header,
  which says only *"the public RK2918 Linux 3.0.8 tree, commit
  `39c3d4980d3a7451d5d7e0d7f64feb03f5516d72`"*;
* `tools/media/vpu-caps.py:26-29` — the tool that decodes the VPU's
  capabilities on the vendor's own machine code, whose header carries the
  same bare SHA;
* and `research/media/VPU-SILICON-IDENTITY.md` §1.3, which quotes the
  header verbatim.

That tree is **GPL-2.0-only**. Its header `vpu_service.h` is quoted
**verbatim** in `research/media/VPU-SILICON-IDENTITY.md` §1.3 (five
`#define` lines) and `research/media/RK29-VPU-REVERSE.md`. And it was in
**neither** `docs/THIRD-PARTY-LICENSES.md` **nor**
`research/references/REFERENCES-MANIFEST.md` — a grep for the repository's
name in either document returned **zero** hits.

A second GPL tree, `github.com/friendlyarm/kernel-rockchip`, was in the same
state: downloaded by `tools/media/fetch-vpu-regs.py`, registered nowhere.

## 2. The census

The repair could not be "add one row", because the manifest was a **stub for
a different question**. It held nine rows, all of them E-Ink reader-landscape
projects, all dated 2026-10-30. It said nothing about the SoC's own vendor
trees.

Every repository the tree cites — extracted mechanically from the tracked
sources and notes, lock files excluded — was **27** in number. **Five** of
them are GPL-family, and three of those five are the SoC's own vendor trees.

| | Count |
|---|---|
| repositories cited in the tree | **27** |
| of which GPL-family | **5** |
| of which held proprietary vendor binaries | **2** |
| present in the manifest before | **9** (and none of them were the vendor trees) |
| the manifest holds now | **33** rows across five tables |

## 3. Every licence was read out of the repository's own licence file

The point of a licence register is that the licence is **read**, not recalled
and not copied from the repository's description. Each entry was verified
against a primary source:

| Repository | Licence | How it was verified |
|---|---|---|
| `DJNoXD/rockchip-kernel-rk2918` | **GPL-2.0-only** | the tree's `COPYING` (18 693 B) — the Linux kernel's own text, whose header says *"the only valid version of the GPL as far as the kernel is concerned is *this* particular version of the license (ie v2, not v2.2 or v3.x)"*. GitHub's own detector reports `NOASSERTION` here, which is why it was missed |
| `friendlyarm/kernel-rockchip` | **GPL-2.0-only** | the tree's `COPYING` (the same text, fetched and read) |
| `rockchip-linux/kernel` | **GPL-2.0-only WITH Linux-syscall-note** | `COPYING`: `SPDX-License-Identifier: GPL-2.0 WITH Linux-syscall-note` |
| `rockchip-linux/u-boot` | **GPL-2.0-only** | `Licenses/gpl-2.0.txt` (the tree's `COPYING` is absent on that branch) |
| `rockchip-linux/rkdeveloptool` | **GPL-2.0-only** | the repository's own licence file |
| `rockchip-linux/rkbin` | **proprietary** | Rockchip Electronics' own `LICENSE`: *"provided to you on an 'AS IS' basis … all rights reserved"* |
| `jerry2012/rk2906_tools` | **no licence file**; contents are **Rockchip proprietary binaries** | the repository ships no licence at all; its contents are `RK29xxLoader(L)_V2.30.bin`, `OemDataPacket`, `waveform.img`, `waveform.rkf` |
| `Egorich-print/vivanta` | **GPL-3.0-or-later** | the repository's `LICENSE` — *"either version 3 of the License, or (at your option) any later version"* (the licences document said simply "GPLv3") |
| `dejavu-fonts/dejavu-fonts` | Bitstream Vera + Arev + public domain | the release's `LICENSE` |
| `koreader/koreader` | **AGPL-3.0** | `COPYING` — the manifest had said so since 2026-10-30, but `docs/THIRD-PARTY-LICENSES.md` §4 said **GPL-3.0**, and that is now corrected (§4a of that document) |
| the other 17 | MIT / Apache-2.0 / BSD-2-Clause / MPL-2.0 / CC BY-NC 4.0 / no licence stated | each repository's own licence file |

Every row also records the **commit actually used** — not "master". For eight
repositories this tree had only ever read a branch, so the branch's HEAD at
the access date is pinned instead, in the form `branch <name> (HEAD <sha>)`.

**The pin was re-verified.** The header this repository quotes was re-fetched
and hashed: `arch/arm/mach-rk29/include/mach/vpu_service.h` at commit
`39c3d498…` is **SHA-256 `fa161e196855c7af7c8ca491b70d1e9f4da32c26308811df260351e5392666b8`**
— exactly the hash published in `VPU-SILICON-IDENTITY.md` §1.3. The cited
commit of the third-party E-Ink study (`hsw/onyx-rc2-ebc` @ `99ce0fba…`) was
confirmed to still resolve.

## 4. The repair: a rule, not a row

A row added by hand decays. The hole is closed **structurally** — gate rule
**19.5**, in `scripts/check-mission-rules.sh`:

* **(a)** every GitHub repository cited in the tracked sources and notes must
  have a row in `research/references/REFERENCES-MANIFEST.md`;
* **(b)** every GPL-family repository in that manifest must also be declared
  in `docs/THIRD-PARTY-LICENSES.md`;
* **(c)** every **40-hex SHA** in the tree must be accounted for: a commit of
  this repository, or a pin (or a declared data digest) in the manifest.

(a) is what closes the hole — a citation without a register entry now fails
the build. (b) keeps the two documents in step, so a GPL source cannot sit in
the manifest alone either. **(c) is the check that catches the citation that
names no repository at all** — the bare commit SHA in the kernel's own
source header and in `vpu-caps.py`. A rule built on repository *names* alone
would have left the very place the tree was cited open.

**The rule was tested negatively**, because a rule that only ever passes is
not a rule:

```
(a) a tracked note citing a repository that is in no register —
    here the owner and the name are written as placeholders, because a
    literal example would trip the rule that is being demonstrated:
    `github.com/<owner>/<repo>`
    → FAIL: external repositories cited in the tree but absent from
      research/references/REFERENCES-MANIFEST.md: <owner>/<repo>

(b) a manifest row | <owner>/<repo> | GPL-3.0-only (LICENSE) | …
    → FAIL: GPL repositories in the manifest but not declared in
      docs/THIRD-PARTY-LICENSES.md: <owner>/<repo>

(c) a tracked note carrying a 40-hex SHA that is in no register —
    again a placeholder, `deadbeef…`, for the same reason
    → FAIL: 40-hex SHA in the tree that is neither a commit of this
      repository nor registered in
      research/references/REFERENCES-MANIFEST.md: deadbeef…
```

All three fire; all three clear when the tree is restored. The check takes
about six seconds on the whole tree.

**The rule scans prose, and that bit back — once.** This section originally
wrote the negative examples as **literal** tokens (a real-looking repository
URL and a literal 40-hex SHA). The **pre-commit hook** then refused the
commit that introduced the rule, because the rule found its own
documentation. The fix is the one shown above: **the documentation of a
check uses placeholders, not examples that the check would catch.** A rule
that reads the tree reads the tree's prose too, and prose that *describes* a
violation is not a violation — but no mechanical rule can tell the two apart.

**What (c) costs.** Every 40-hex token in the tree must be accounted for,
and the tree holds **46** of them: **7** are commits of this repository, **33**
are the source pins now in the manifest, and **6** were neither. Five of
those six are **data digests**, not sources — the Rockchip image format
stores a SHA-1 of its own payload in the container header at `+0x240`, and
those five are that digest for our own images and for the device's `boot`
partition. They are now listed in the manifest under their own heading, so
the rule can tell a pin from a payload digest. The sixth is a **commit of
the owner's own Vivanta repository** (`9fa67032…`), cited by the handover
code — a genuine pin, now registered.

Lock files are excluded from (a) and (c): they are generated dependency
manifests, not citations — the crates.io dependencies are registered in
`docs/THIRD-PARTY-LICENSES.md` §1.

## 5. What the census found besides the hole

### 5a. A false statement in the register (corrected)

`docs/THIRD-PARTY-LICENSES.md` §5 said of the vendor waveform blobs:

> Proprietary. **Not committed.** … the bytes are not redistributed.

**That was not true.** The *files* are indeed not committed — but
**1912 bytes of this board's own waveform container are**, in
`crates/platform-rk29/src/waveform_vectors.rs`: the 256 de-obfuscated
Huffman weights (1024 B), one 248-byte compressed record, and its 640-byte
decoded phase table. The phase-count table `VENDOR_PHASE_COUNTS` ships in the
same crate.

**Why they are kept.** The fixture exists to catch a defect a synthetic table
cannot: the factory decodes that record *directly*, while the slot model
predicts `(phases + 3) / 4` bytes plus the RST expansion — the two disagree,
and the disagreement *is* the bug. `research/eink/artifacts/README.md` says
the same thing from the other side, and its own header ("a third-party
binary, not committed") is accurate about the file but silent about the
excerpt.

**What was done.** §5a of the licence document now states exactly what is
committed, from where it was derived, and how to reverse it. The manifest
carries the same entry. **This is a disclosure, not a licence clearance** —
the container's licence is unknown, and 1912 bytes of it are in the tree.

### 5b. Two proprietary repositories in the census

`rockchip-linux/rkbin` and `jerry2012/rk2906_tools` are cited in this tree
only as **negative findings** ("no RK29xx binaries here") and for one
`config.ini`. Both hold proprietary Rockchip binaries. Neither is committed;
both are now in the register with that status, and `rkbin`'s proprietary
licence is quoted in the licence document.

### 5c. Two rows that cannot be reproduced

`docs/THIRD-PARTY-LICENSES.md` §4 also lists **IronFox / Gecko** (MPL-2.0)
and the **PocketBook Touch Lux 3 driver** (GPL-2.0, `linux-sunxi`). Neither
URL is recorded anywhere in this tree, so neither can be pinned and neither
was verified from a licence file. They stay in §4 as claims; the manifest
says plainly that they are not reproducible sources. No code was copied from
either and nothing was downloaded from either.

## 6. What the repair does **not** claim

* It does not clear the vendor waveform data — it **declares** it.
* It does not assert that reading a GPL tree is lawful in every jurisdiction;
  it asserts that the read is **recorded**, with the licence, the commit and
  the hash, so that the question is answerable instead of invisible.
* It does not cover sources that are not GitHub repositories. The rule is
  scoped to GitHub because that is where every download in this tree comes
  from; other sources (the Rockchip DDR-support PDF, the vendor's Russian
  update PDF) are registered in the licence document by name.

## 7. The state of the other audit rows, re-checked on 2026-11-12

| # | Finding | Status now |
|---|---|---|
| 22 | the `qemu` feature's comment named the wrong machine | **already closed** — `firmware/kernel/Cargo.toml` now says `realview-pb-a8` and explicitly warns against `versatileab` |
| 28 | the "no listening socket" rule did not cover `firmware/` | **already closed** — the grep path set includes `firmware/` (`scripts/check-mission-rules.sh:101-103`) |
| 29 | the gate never checks that the licence register is current | **✅ CLOSED by this note** — rule 19.5, negatively tested |
| 30 | the gate can print "ALL CHECKS PASSED" with its strongest stages unrun | **already closed** — `scripts/gate.sh:362-373` now counts the skipped stages, names them on stderr and **fails** unless `--allow-skips` is passed explicitly |
| 31 | the `AlReaderTexet` APK analysis is partial | the audit row is **stale**: the analysis is no longer partial. `E-216` (2026-11-09) did the structural pass — the DEX was disassembled, the Onyx SDK's **Java source** was read out of the RAR the APK ships, and the negatives (no `lib/`, no `.so`, no `ioctl`, no `/dev/`) are exhaustive. **And on 2026-11-12 (`E-328`) the last item marked `BLOCKED_HARDWARE` was closed**: the modified framework **and the reader that ships on this board** are both in the factory image, so the six `View.EPD_*` numbers, the reader's own call (`requestEpdMode(1)` = `EPD_FULL`) and the native end of the chain (`epd.rk29board.so` → `/dev/ebc`) were read offline. The audit's own claim — *"the APK is in the tree (`research/factory-firmware/original/`)"* — was **wrong**: it is not in `original/`, it is on the owner's machine (`/Users/egorich/Downloads/Telegram Desktop/`), and the licence document correctly says it is not committed |
| 32 | the VPU's codec register semantics are not decoded | the **register** half is closed by `E-326` (the capability registers are decoded on the vendor's own machine code, and the "HW ID → capability table" turns out not to exist); the **software** decode of H.264/AV1 bitstreams is a separate project (`research/media/AV1-FEASIBILITY.md`), not a gap in this repository |
| 34 | five empty directories in the firmware tree | **already closed** — `firmware/{arch-armv7,boot,linker,targets,platform-a13}` do not exist on disk |
| 33 | the `rk2918` feature still gates the board path | **still open** — unchanged: the feature is a deliberate legacy name (ADR 0009) and the peripheral map beyond EBC needs `/proc/iomem` (`Q-002`) |

---

## Related

* `research/references/REFERENCES-MANIFEST.md` — the register itself (33 rows).
* `docs/THIRD-PARTY-LICENSES.md` §4a — the GPL-family sources; §5a — the
  waveform disclosure; §6.5 — the new rule.
* `research/EVIDENCE-INDEX.md` — `E-327`.
* `scripts/check-mission-rules.sh` — rule 19.5.
