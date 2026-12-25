# References Manifest

**Every external repository this project cites is listed here, with the
licence read out of the repository's own licence file.**

This register used to be nine rows long and covered the E-Ink reader
landscape only. In 2026-11-12 it was found to be **incomplete in a way that
hid a GPL source**: the public Rockchip RK2918 tree — whose GPL-2.0 header
`vpu_service.h` is quoted verbatim in `research/media/VPU-SILICON-IDENTITY.md`,
and whose prebuilt blobs two of our own tools download — was cited in twenty
places in this tree and registered in none. See
`research/audit/LICENCE-REGISTER-AUDIT.md` (E‑327).

The hole is now closed **structurally**, not by a one-off edit: the gate
(`scripts/check-mission-rules.sh`, rule 19.5) fails if this tree cites a
repository that is not in this file, or if a GPL repository here is not
declared in `docs/THIRD-PARTY-LICENSES.md`.

## How to read a row

| Column | Meaning |
|---|---|
| **Repo** | `owner/repo`, exactly as it is cited in the tree |
| **Licence** | read from the repository's own licence file at the pinned ref — not from its description, and not from memory |
| **Ref** | the commit actually used, or the branch when the tree only ever looked at a branch |
| **Accessed** | the date of the research that read it |
| **Used for** | what was taken from it |
| **Status** | `LINKED` · `ASSET` · `REFERENCE` · `RESEARCHED` · `VENDOR` (see below) |

* `LINKED` — a dependency of the build (this project's own projects only).
* `ASSET` — the source of an asset **committed** here.
* `REFERENCE` — read for facts or design; nothing copied.
* `RESEARCHED` — evaluated and written down; not used.
* `VENDOR` — the repository holds **proprietary vendor binaries**; nothing
  from it is committed.

## The GPL-family sources

| Repo | Licence | Ref | Accessed | Used for | Status |
|---|---|---|---|---|---|
| DJNoXD/rockchip-kernel-rk2918 | GPL-2.0-only (COPYING) | 39c3d4980d3a7451d5d7e0d7f64feb03f5516d72 | 2026-10-31 | the RK2918/RK2906 BSP tree: clock tree, iomux, DDR-init blob, EPD/EBC, memory map, and the **VPU service** — the `vpu_service.h` register names and the prebuilt `vpu_service.uu`/`vpu_mem.uu` blobs | REFERENCE |
| friendlyarm/kernel-rockchip | GPL-2.0-only (COPYING) | branch `release-4.4` (HEAD 30d3e1c2470a7282f37b96fdd4354314dda69aa3) | 2026-10-31 | `rk3288_vpu_regs.h` — the word→offset register table the RK29xx VPU blob copies | REFERENCE |
| rockchip-linux/kernel | GPL-2.0-only WITH Linux-syscall-note (COPYING) | branch `develop-6.1` (HEAD 77168c8d5ab82399f65a80e9f807b50ba37cf483) | 2026-11-03 | **negative finding only** — the public BSP tree is rk3x/px30-era and has no RK29xx | REFERENCE |
| rockchip-linux/u-boot | GPL-2.0-only (`Licenses/gpl-2.0.txt`) | branch `next-dev` (HEAD 1c535d65b8509f388d09e49fb6961f49fda35a1d) | 2026-11-03 | **negative finding only** — no `arch/arm/arm-rockchip/`; board dirs start at `evb_rk1808` | REFERENCE |
| rockchip-linux/rkdeveloptool | GPL-2.0-only | branch `master` (HEAD 304f073752fd25c854e1bcf05d8e7f925b1f4e14) | 2026-11-03 | `DefineHeader.h` — the loader's command-word table (`RK29_DEVICE = 0x50`) | REFERENCE |
| koreader/koreader | AGPL-3.0 (COPYING) | 54eb77e09dc0d9f895512089e4383ba0c502c031 | 2026-10-30 | architecture: MuPDF, fonts, waveform ioctl, partial refresh; design only | REFERENCE |
| fread-ink/inkwave | GPL-2.0-only | ebc27ae10a3ede08a417549421ba68a19327a7bd | 2026-10-30 | WBF/WRF container format spec (re-implemented, not copied) | REFERENCE |
| pocketbook/Platform_A13 | GPL-2.0 (Kernel/COPYING) | 92e3ebdfc4db2a3f641e53ecf908063dbeb313ee | 2026-10-30 | E-Ink on Allwinner A13 Linux integration (different SoC) | REFERENCE |
| pkoscik/pb515-bsp | (kernel GPL implied) | 4097e6c80e63f9a0eb08fec788f6fd984f75d791 | 2026-10-30 | mainline BSP attempt for PB515 (e-ink unsolved) | REFERENCE |
| Egorich-print/vivanta | GPL-3.0-or-later (LICENSE) | branch `main` (HEAD ffdd4cdeac5fdb5d3e1b293a838f49965e453b71); the portable-boot revision cited by the handover code is `9fa670329793de30ca066f842c542971cbe232fe` | 2026-11-09 | **the owner's own OS base** — the portable crates are *linked*, not copied | LINKED |

## Other sources read for facts

| Repo | Licence | Ref | Accessed | Used for | Status |
|---|---|---|---|---|---|
| linux-rockchip/rkflashtool | BSD-2-Clause (`rkflashtool.c` licence header; repo has no separate COPYING file) | branch `master` (HEAD fc2181c577ef3fb1e821818dfd07e0dac0575b74) | 2026-12-25 | cited in `reports/oem-full-20261220/INDEX.md` for the read-sector loop behaviour of `rkflashtool` (`rkflashtool.c` lines 510–518); nothing copied | REFERENCE |
| TalismanDesign/PocketMage_PDA | Apache-2.0 | c34925954c39abc69cd2af34f98cf6d631e6c1d0 | 2026-10-30 | display+input+power+apploader partition; ESP32 S3 16MB/8MB specs | REFERENCE |
| penk/penkesu | MIT | 6f41aca045205de2c44e62aad6f0885910db5539 | 2026-10-30 | industrial design reference only | REFERENCE |
| unkyulee/micro-journal | CC BY-NC 4.0 | 99985fa56d81a1e50500f62073f52e5e810f0d52 | 2026-10-30 | layout/input ideas (non-commercial, code NOT reused) | REFERENCE |
| crosspoint-reader/crosspoint-reader | MIT | d663dcc6fee1c9ddd5c0db2f1db1101953aed300 | 2026-10-30 | embedded E-Ink reader code ref; font loading, refresh cadence | REFERENCE |
| pkoscik/pb515-doc | no LICENSE stated | f3fcb20f0746d5dcbdeadac793aad6b3842ae1ed | 2026-10-30 | HW init docs (AXP209 PMIC, MMC, RTC, buttons) | REFERENCE |
| hsw/onyx-rc2-ebc | MIT | 99ce0fbaa96741a66aabe50f5d877596111bdb7f | 2026-10-31 | E-Ink driver **study** for RK3026: ioctl ABI, LUT/waveform, refresh-engine sequences, Unicorn emulation | REFERENCE |
| rockchip-android/RKDocs | no licence stated (documentation) | branch `rk3399-box-7.1` (HEAD 7a59e45665825cb735c58a15ee73d5097a1ae292) | 2026-11-03 | the authoritative RK DDR support list PDF | REFERENCE |
| neo-technologies/rockchip-mkbootimg | no licence stated | branch `master` (HEAD 2348690523faee6ce3cea9eb9ff47e8b8d5e1df6) | 2026-11-03 | `img_maker.c` — how Rockchip packs the update image | REFERENCE |
| developing-today/hardware-doc | no licence stated | branch `main` (HEAD 79917dfe5dca79490f1d2b5442a7ed9423f409fa) | 2026-11-11 | public E-Ink/AMEPD documentation | REFERENCE |
| DorianRudolph/pinenotes | no licence stated | branch `main` (HEAD 2006da2c2e9346f176d3f67b236da729eb6f4e58) | 2026-11-03 | an older BSP's `panel_refresh_mode` enum, for comparison with the factory's | REFERENCE |
| Ralim/ebc-dev-reverse-engineering | no licence stated | branch `main` (HEAD 1a089fc524840cc9107f2b0b69f6bbb09d83d3e2) | 2026-11-03 | RK3566 EBC reverse-engineering notes — context only, different SoC | REFERENCE |
| mozilla-mobile/firefox-android | MPL-2.0 | branch `main` (HEAD fe8a71cd70ad5674abe1824fe11dc78372b736c2) | 2026-10-30 | the Fenix-119 drop of 32-bit Android — the evidence behind rejecting a native Firefox | RESEARCHED |
| servo/servo | MPL-2.0 | branch `main` (HEAD 38a3819232b20182d555abf94220e0f0115e2f7f) | 2026-10-30 | the Gecko stack's size and licence — the same decision's evidence | RESEARCHED |
| 4thel00z/pdfboss | Apache-2.0 | branch `main` (HEAD 1c70e0c3b1f881fa02bbdda1d04fe21977846d4a) | 2026-11-06 | PDF engine candidate survey | RESEARCHED |
| LaurenzV/hayro | Apache-2.0 | branch `main` (HEAD de4019dacdfafe44d83cce36a658a75286a818e1) | 2026-11-06 | PDF/DjVu rendering candidate survey | RESEARCHED |
| matyushkin/djvu-rs | MIT | branch `main` (HEAD 8f23571575e697a2e224d6950fdd2d8aac85a212) | 2026-11-06 | DjVu decoder candidate survey | RESEARCHED |
| pathscale/pdf-toolkit | MIT | branch `master` (HEAD 08738537498cc3788da4e237e5ea72bdb7741cfd) | 2026-11-06 | PDF parser candidate survey | RESEARCHED |
| special-eureka/cbz | Apache-2.0 | branch `main` (HEAD 2ac8750e8117a9ad71001381de9252c1612f7310) | 2026-11-06 | CBZ container candidate survey | RESEARCHED |
| aardappel/goose | Apache-2.0 | branch `master` (HEAD d5ae5bbda990923fa4129f969c7f853c20d4d1e6) | 2026-10-30 | an isolated experiment; never linked into the kernel | RESEARCHED |
| memorysafety/rav1d | BSD-2-Clause | branch `main` (HEAD 2e7216c20ac2a75de204d6c8d7268b75a45959b4) | 2026-11-06 | AV1 software-decoding feasibility | RESEARCHED |
| hsw/onyx-rc2-hardware | MIT (LICENSE) | branch `main` (HEAD 28d8988ad01dc579fa01d75146abb3eabc390a5c) | 2026-11-24 | **an independent confirmation of this board's map** — the ONYX BOOX Robinson Crusoe 2 (RK3026) carries the same chip set: EBC at `0x10114000`, TPS65185 on `0x68`, ACT8931 on `0x5B`; and the cure for its E-Ink hanging under DRAM load — the EBC fetch clock (`hclk_disp_pre`) — which is a **second** suspect for our own hang | REFERENCE |
| hsw/onyx-rc2-ebc | MIT (LICENSE) | branch `main` (HEAD 0e69e33c4e2c4f6a565348a1c8dd2db49fcd2ee1) | 2026-11-24 | the same reader's stock EBC driver, described from its kernel binary — **EBC registers `0x10114000`–`0x10117FFF`, LUT SRAM at `+0x1000..+0x1FFF`, "done" = status bit 1**, an independent match for our own aperture | REFERENCE |

## Sources of assets that **are** committed here

| Repo | Licence | Ref | Accessed | Used for | Status |
|---|---|---|---|---|---|
| dejavu-fonts/dejavu-fonts | Bitstream Vera + Arev Fonts (LICENSE) | release `version_2_37` — `dejavu-fonts-ttf-2.37.zip`, SHA-256 `b4a6c3e4faab8773f4ff761d56451646409f29abedd68f05d38c2df667d3c582` | 2026-11-09 | the reader's only typeface → the committed bitmap table (`crates/eink-raster/src/font_table.rs`), renamed "Texet Mono" as the licence requires | ASSET |

## Repositories that hold **proprietary vendor binaries**

Nothing from these is committed. They are listed because the tree cites them
and because "not committed" is a claim that has to be checkable.

| Repo | Licence | Ref | Accessed | Used for | Status |
|---|---|---|---|---|---|
| rockchip-linux/rkbin | **proprietary** (Rockchip Electronics, "AS IS", all rights reserved) | branch `master` (HEAD 3e288fe814e059dd06833495f845cab04ac20a5c) | 2026-11-03 | **negative finding only** — 800 entries, no RK29xx/RK2906 DDR or loader binaries | VENDOR |
| jerry2012/rk2906_tools | no licence stated; the contents are **Rockchip proprietary binaries** | branch `master` (HEAD a8e426d87482098d47c310321dacc4d37b8d8116) | 2026-11-03 | `OemDataPacket/config.ini`; the RK2906 OEM data packet — its `waveform.rkf` (70 452 B, SHA-256 `310a80a4…`) is **not committed** (see `research/eink/artifacts/README.md`) | VENDOR |
| onyx-intl/boox-opensource | no LICENSE stated | branch `master` (HEAD ed692078e45628b018e04b4d113b545d4b47dd65) | 2026-11-03 | the Onyx open-source scope (application only) — context for the AlReader stack | REFERENCE |

## Vendor data that comes from the device, not from a repository

| What | Licence | Provenance | Used for | Status |
|---|---|---|---|---|
| this board's E-Ink waveform container | **vendor data** (Rockchip), licence unknown | read from the device's own NAND on 2026-11-09 (`E-209`); SHA-256 `e9c3b97d…`; the file itself is **not committed** | the container's **1912 bytes** — the 256 de-obfuscated Huffman weights, one 248-byte compressed record and its 640-byte decoded phase table — are committed as a regression fixture in `crates/platform-rk29/src/waveform_vectors.rs`; the phase-count table `VENDOR_PHASE_COUNTS` ships in the same crate | VENDOR |
| the factory's CPU-SRAM reset stub | **GPL-3.0** (the device's own Linux/Vivanta kernel) | copied verbatim from the device's kernel image, 10 280 B, with hashes and a re-derivation script in `firmware/kernel/data/factory_sram_stub.provenance.md` | the firmware's hand-back to the Rockchip loader (`E-262`) — the one deliberate copy of GPL code in this tree, and the firmware is GPLv3 because of it | ASSET |
| the device's parameter block | the device's own data (631 B) | read from the device's flash, `research/device/probes/device-parameter.bin` | the boot-time command line and the board's configuration (`E-230`) | ASSET |

## Two rows that cannot be reproduced

`docs/THIRD-PARTY-LICENSES.md` §4 also lists **IronFox / Gecko** (MPL-2.0)
and the **PocketBook Touch Lux 3 driver** (GPL-2.0, `linux-sunxi`). Neither
URL is recorded anywhere in this tree, so neither can be pinned here and
neither was verified from a licence file. No code was copied from either and
nothing was downloaded from either; they are recorded as claims, not as
sources. (The Touch Lux 3 work is described at `linux-sunxi.org`.)

## Data digests — 40-hex SHA-1s that are **not** source pins

The gate's rule 19.5(c) requires every 40-hex token in the tree to be
accounted for: either a commit of this repository, or listed here. These
rows are **digests of our own images and of the device's containers** — the
Rockchip image format stores a SHA-1 of its own payload in the header at
`+0x240`, and that is what they are. They are data, not sources, and they
are listed here so the rule can tell the difference.

| SHA-1 | What it digests |
|---|---|
| `1c58b3d5fcecb4329b9b1a099be7e45721bf8a68` | the `boot` partition container's header id — recomputed over the image's own bytes and byte-for-byte equal to the digest stored at `+0x240` |
| `d71ad2503a292400431805992c79959149b5fac3` | the `recovery` partition container's header id — the same digest taken over the recovery container's own bytes (`research/factory-firmware/extracted/BOOT-IMAGES.md` §1) |
| `e763d56c15150851aaffc98f775dc96135a67b95` | the header id of the **read-back** of a written image (`E-256`) |
| `040e2be782fcfc7b26c839ea9b857dcd3decb901` | the RAM-boot payload image `our-boot.bin` (327 680 B build) — its header id |
| `09b337a33efaad6e26e2d02b1065ffe423d059f1` | the RAM-boot payload `/tmp/ram-boot/our-boot.bin` (311 296 B) — its header id |
| `4bfad979539bb685d7741e6d51b9464a3554f481` | the RAM-boot payload `our-boot-ebcw.bin` (327 680 B) — its header id |
| `f83e6d71d95f3a1a94ee38507b2d3ccaa82a5766` | the header id of the **fifteenth image** (`board15-vcom-probe`) as the board holds it — the loader's own digest over the written bytes, byte-for-byte equal to the digest the container stores at `+0x240` (`E-354`) |
| `7c79a4b75e98c6bac3c03d11e7812b90f9cbf631` | the header id of the **sixteenth image** (`board16-i2c-scan`) read back on 2026-11-30 — the loader's digest over the written bytes, equal to the container's stored id at `+0x240` |
| `dbe14b115f0ccc51c3f38be2e76290bd7eddbb80` | the header id of the **seventeenth image** (`board17-early-trace`) read back on 2026-11-30 |
| `c162f946eb811cdea3b2a0e9ec7ec376a1a1eaca` | the header id of the **eighteenth image** (`board18-render-trace`), built on 2026-11-30 |
| `4fe353ead6f4f9d5dc49360b88f73b560a641b60` | the header id of the **twenty-second image** (`board22-i2c-scan`) as read back from the board on 2026-12-02 |
| `1d2c8303c6e3f2661d4c3503616b90f552db2799` | the header id of the **twenty-third image** (`board23-i2c-matrix`) as read back from the board on 2026-12-03 |
| `9cf8e178aa9fecc1abaec43c88972d5647a68672` | the header id of the **twenty-fourth image** (`board24-i2c-prestate`) as read back from the board on 2026-12-03 |
| `e58216607a595a5ef8480daf3aefb534e6af3de7` | the header id of the **twenty-fifth image** (`board25-i2c-phase`) as read back from the board on 2026-12-03 |
| `962daafcf26c01b29ad49be16614388873099fa3` | the header id of the **twenty-sixth image** (`board26-i2c-isolated`) as read back from the board on 2026-12-03 |
| `50b2af88d97ff7c43946f27d2bf440570abe567c` | the header id of the **twenty-seventh image** (`board27-observe`) as read back from the board on 2026-12-03 |
| `fb2c13f6311153cad50997c82bfed77d93fd11c0` | the header id of the **twenty-eighth image** (`board28-hold`) as read back from the board on 2026-12-04 |
| `33ae5ce94d85dd7f1c983c96b17d1849ef76d401` | the header id of the **twenty-ninth image** (`board29-clear`) as read back from the board on 2026-12-04 |
| `1eef739d17d8cd3a2bd2ed1877e3914e79e4878d` | the header id of the **thirtieth image** (`board30-hold-matrix`) as read back from the board on 2026-12-04 |
| `df1f525656891e7895b8d5f8ae155251488b4c40` | the header id of the **thirty-first image** (`board31-clear-run`) as read back from the board on 2026-12-04 |
| `c9f7c3da8a1a34b2c0191b9ccdf72aefc4c8c100` | the header id of the **thirty-second image** (`board32-clean-bus`) as read back from the board on 2026-12-04 |
| `892521c93d4fc5bebf236f03ade7a99c6d5e9113` | the header id of the **thirty-third image** (`board33-pad-timing`) as read back from the board on 2026-12-04 |
| `298d9964d66015aa65940320fc3f399787838791` | the header id of the **thirty-fourth image** (`board34-edge-gap`) as read back from the board on 2026-12-04 |
| `942510b313c6b15b62192f953967d97ee247e5c9` | the header id of the **thirty-fifth image** (`board35-factory-gap`) as read back from the board on 2026-12-04 |
| `7aaa692f5f79cc48581158fc5f6b3feb8aef9d3f` | the header id of the **thirty-sixth image** (`board36-ask-why`) as read back from the board on 2026-12-04 |
| `d457991a9fa0d949a2f38fe0f27e286754cdd43b` | the header id of the **thirty-seventh image** (`board37-status`) as read back from the board on 2026-12-04 |
| `35f5a862f4e17b56e72fa3de178d741e399e837f` | the header id of the **thirty-eighth image** (`board38-two-messages`) as read back from the board on 2026-12-04 |
| `a43a9097949157a713724ffa4e3cda5d893e7755` | the header id of the **thirty-ninth image** (`board39-split-read`) as read back from the board on 2026-12-04 |
| `2ceb64973e13cf81a1c0c01f9a03d4ab7e091190` | the header id of the **fortieth image** (`board40-panel-frame`) as read back from the board on 2026-12-04 |
| `a9c83ca5ca0ec6f3a8b631a0fc91e4c24032492c` | the header id of the **forty-first image** (`board41-panel-edge`) as read back from the board on 2026-12-04 |
| `76121e54239190bbc1316217db107c3d0ad97495` | the header id of the **forty-second image** (`board42-watch-poll`) as read back from the board on 2026-12-04 |
| `b30006864f26aa9ee1d7a9f8ad182881869c126c` | the header id of the **forty-third image** (`board43-tight-poll`) as read back from the board on 2026-12-04 |
| `32f615a1765f7bc1c8caace27f6f9f45957fd915` | the header id of the **forty-fourth image** (`board44-scheduled-poll`) as read back from the board on 2026-12-04 |
| `8c55045912629997358804e237699b5f5bde8428` | the header id of the **forty-fifth image** (`board45-both-reads`) as read back from the board on 2026-12-04 |
| `acb81b94a28471eefcbc4895dc99cd7a8aed7335` | the header id of the **forty-sixth image** (`board46-regdump`) as read back from the board on 2026-12-05 |
| `6341edd4a72c7001caa33d0230580c37d3950616` | the Rockchip loader digest verified over the Board72 boot partition after writing `board72-pre-rail-scan` on 2026-12-09; matches the image header id |
| `b452e5b41f5f242422fd47982487cbe8417e62fb` | the Rockchip loader digest verified over the Board73 boot partition after writing `board73-window-896` on 2026-12-09; matches the image header id |
| `00aae4fc1048a37adf1b09a71f008557a0435b3d` | the Rockchip loader digest verified over the Board74 boot partition after writing `board74-mode3-pair` on 2026-12-09; matches the image header id |
| `ba29522bd6125a4983e79202d4383b2e42df5f82` | Rockchip loader digest from the [panel series read-back log](../eink/AUTONOMOUS-RUN-2026-12-17.md#L54) |
| `eef16121416f47144a2b801d7c19bd36a3090249` | Rockchip loader digest from the [panel series read-back log](../eink/PANEL-NOISE-2026-12-17.md#L206) |
| `7549f22a385b036fca800940267c4e806dd0a9ee` | Rockchip loader digest from the [panel series read-back log](../eink/PANEL-NOISE-2026-12-17.md#L214) |
| `53419c165f2ab4897571653f4d44e1323afc0355` | Rockchip loader digest from the [panel series read-back log](../eink/PANEL-NOISE-2026-12-17.md#L220) |
| `ec991d1d7158dfd6f9295d1ed470fe2f2de7d2e3` | Rockchip loader digest from the [panel series read-back log](../eink/PANEL-NOISE-2026-12-17.md#L226) |
| `56b5074249b58aa7910a6c4e2b0519ff87ae0c7a` | Rockchip loader digest from the [panel series read-back log](../eink/PANEL-NOISE-2026-12-17.md#L234) |
| `860f437d41e855869933044b53bfa8dc49cf2e55` | Rockchip loader digest from the [panel series read-back log](../eink/PANEL-NOISE-2026-12-17.md#L242) |
| `19640bea21e69df5b46895fd4b36eb0020a9e57c` | Rockchip loader digest from the [panel series read-back log](../eink/PANEL-NOISE-2026-12-17.md#L248) |
| `b07bfd23f6aa9ab14237cb5dc8b83d0c30eb686e` | Rockchip loader digest from the [panel series read-back log](../eink/PANEL-NOISE-2026-12-17.md#L256) |
| `8fbb9d0b4435aacbafd3e6b903846338b72882e2` | Rockchip loader digest from the [panel series read-back log](../eink/PANEL-NOISE-2026-12-17.md#L442) |
| `88f303d2b2e949923aa65ceb951b122987cf0fe8` | Rockchip loader digest from the [panel series read-back log](../eink/PANEL-NOISE-2026-12-17.md#L462) |
| `e6063fa35366f449583d430c1511df1f594d906a` | Rockchip loader digest from the [panel series read-back log](../eink/PANEL-NOISE-2026-12-17.md#L472) |
| `c05670a81d19a43e2a683a2ca6458e0a1526e038` | Rockchip loader digest from the [panel series read-back log](../eink/PANEL-NOISE-2026-12-17.md#L480) |
| `ce2e92549fcfa8fe569aa215b4b94c2d3f799a30` | Rockchip loader digest from the [panel series read-back log](../eink/PANEL-NOISE-2026-12-17.md#L488) |
| `bef5a4113187dc9cac0b1cdf1bd938345625df46` | Rockchip loader digest from the [panel series read-back log](../eink/PANEL-NOISE-2026-12-17.md#L536) |
| `9e80b8f862995ab954c9f27076afe719e12bfdfd` | Rockchip loader digest from the [panel series read-back log](../eink/PANEL-NOISE-2026-12-17.md#L641) |
| `5d15e73c93821559e18835e1be7cf9578e7beb2e` | the Rockchip loader digest verified over the boot partition after writing `panel-v96-colgrad-stride800` (v96 — colgrad on the 800-stride fix, panic-free Home) on 2026-12-19; equals the image header id the container stores at `+0x240` |
| `5143441bd15b81c4d4ff073c73e29f3daed22f69` | the Rockchip loader digest verified over the boot partition after writing `panel-v97-real-home-stride800` (v97 — real Home UI, no colgrad, panic-free) on 2026-12-19; equals the image header id the container stores at `+0x240` |
| `1b50bb472fb179d4568686be08e535fcdc45eaf9` | Rockchip loader digest verified over the boot partition after writing `panel-v102-home` (v102) on 2026-12-21; cited in `reports/oem-full-20261220/audit-100.md`, `reports/oem-full-20261220/v102/astra-review.md` and `reports/oem-full-20261220/v102/flash-model.md` |
| `8ee8ee229262654b0026878ae866716c16d17d22` | negative-control Rockchip loader digest (container variant with `0x00`→`0xFF` page fill), explicitly rejected by `check_loader_digest`; cited in `reports/oem-full-20261220/v102/flash-model.md` |
