# Third-Party Licenses

This project intends to be usable under a permissive licence. That only
holds if the components it depends on are compatible with it, and if **no
GPL code is copied into the new kernel**.

Status legend: `USED` — a dependency of the current build; `RESEARCHED` —
evaluated and documented, not linked; `REFERENCE` — read for design
inspiration, not copied.

---

## 1. Build dependencies actually linked today

| Component | Version | Licence | Role | Compatibility |
|---|---|---|---|---|
| `serde` | 1.0.229 | MIT OR Apache-2.0 | serialisation for the Tauri IPC boundary | Compatible |
| `serde_json` | 1.0.154 | MIT OR Apache-2.0 | JSON for the IPC boundary | Compatible |
| `tauri` | 2.12.5 | MIT OR Apache-2.0 | desktop companion shell | Compatible |
| `svelte` | 5.x | MIT | desktop companion frontend | Compatible |
| `vite` | 5.4.x | MIT | frontend bundler (dev only) | Compatible |
| `typescript` | 5.6.x | Apache-2.0 | frontend type checking (dev only) | Compatible |

The **firmware** crates (`crates/*`, `firmware/kernel`) have **zero**
third-party dependencies. That is deliberate: the bare-metal build pulls in
nothing but `core` and `alloc`, so there is no licence surface in the kernel
at all.

## 2. Rust standard library and toolchain

* `rustc` / `std` / `core` — MIT OR Apache-2.0.
* `compiler_builtins` — MIT OR Apache-2.0.

## 3. Components evaluated but NOT linked

| Component | Licence | Status | Note |
|---|---|---|---|
| **Goose** (github.com/aardappel/goose) | **Apache-2.0** | `RESEARCHED` | Permissive and compatible. Kept as an isolated experiment (`goose/`), never linked into the kernel. See `research/goose/GOOSE-FEASIBILITY.md`. |
| **rav1d** (github.com/memorysafety/rav1d) | BSD-2-Clause | `RESEARCHED` | Permissive. Cross-compile to `armv7-unknown-linux-gnueabihf` was attempted and failed for toolchain reasons, not licence reasons. |
| **dav1d** | BSD-2-Clause | `RESEARCHED` | Permissive, but C with a libc dependency — poor fit for `no_std`. |
| **openh264** | BSD-2-Clause | `RESEARCHED` | Permissive. C, needs libc; would need a C toolchain in the bare-metal build. |
| **ffmpeg** | LGPL-2.1 (GPL if configured with GPL parts) | `RESEARCHED` | **Avoid in the kernel.** Only acceptable as an external, separately-licensed tool. |
| **smoltcp** | MIT OR Apache-2.0 | `RESEARCHED` | Compatible and `no_std`; the leading candidate once a Wi-Fi part is identified. |
| **pnet** / **etherparse** | MIT | `RESEARCHED` | Compatible. |
| **rustls** (no TLS provider) | Apache-2.0 OR ISC OR MIT | `RESEARCHED` | Compatible, but device-side TLS is not yet proven. |
| **cosmic-text** | MIT | `RESEARCHED` | Compatible; has a `no_std` feature. Leading text-shaping candidate. |
| **ttf-parser** | MIT OR Apache-2.0 | `RESEARCHED` | Compatible, `no_std` by default. Leading font-parsing candidate. |
| **tiny-skia** | Apache-2.0 OR MIT | `RESEARCHED` | Compatible, needs `alloc`. |
| **html5ever / markup5ever / cssparser / select** | MIT OR Apache-2.0 | `RESEARCHED` | Compatible. |
| **zip** | MIT | `RESEARCHED` | Compatible; needed for EPUB. |
| **quick-xml** | MIT | `RESEARCHED` | Compatible; needed for EPUB/FB2. |

## 4. Reference projects — read, not copied

These are the projects whose designs informed the architecture. **No code was
copied from any of them into this repository.** Full manifest with commit
SHAs and licence-file verification:
`research/references/REFERENCES-MANIFEST.md`.

| Project | Licence | Status | Note |
|---|---|---|---|
| PocketBook `pb515-bsp` / `pb515-doc` | no LICENSE stated in the repo | `REFERENCE` | Architecture reference for E-Ink Linux integration on a **different SoC** (Allwinner A13). No code copied; no facts transferred to teXet conclusions. |
| PocketBook `Platform_A13` | — | `REFERENCE` | Same caveat: different hardware. |
| KOReader | GPL-3.0 | `REFERENCE` | **GPL.** Used to understand how a mature E-Ink reader is organised (MuPDF + widget layer, partial refresh handling). **No code copied.** Copying GPL code into a permissively-licensed kernel would force a licence change. |
| PocketMage PDA | see repository | `REFERENCE` | ESP32 firmware; architecture ideas only, no portability to ARMv7 assumed. |
| Penkesu Computer | see repository | `REFERENCE` | Ergonomics and open-hardware documentation practice. |
| Micro Journal | see repository | `REFERENCE` | E-Ink + keyboard device organisation. |
| CrossPoint Reader | see repository | `REFERENCE` | Approach to an independent reader firmware. |
| `fread-ink/inkwave` | see repository | `REFERENCE` | Wave-table container format documented in `research/references/WAVETABLE-FORMAT.md`. The format is documented and will be **re-implemented**, not copied. |
| IronFox / Gecko | MPL-2.0 (Mozilla) | `RESEARCHED` | Native Gecko was **rejected** for bare-metal use. MPL-2.0 is file-level copyleft, so any future derived file would need its own licence declaration. |
| PocketBook Touch Lux 3 driver (linux-sunxi) | GPL-2.0 | `REFERENCE` | **GPL.** Studied for the E-Ink control-frame mechanism (DEBE / TCON0). **Not copied.** A clean-room reimplementation is required for any derived code. |

## 5. Vendor artefacts — excluded from Git

| Artefact | Owner | Status |
|---|---|---|
| `teXet_TB-176FL_firmware_v1.0.img` and the whole vendor archive | teXet / Rockchip | **Proprietary. Not committed.** Hashes and offsets live in `research/factory-firmware/extracted/MANIFEST.json`; the extraction is reproducible from the vendor archive. |
| `teXet FW updater.exe` | teXet / Rockchip | **Proprietary. Not committed.** |
| `rockusb` Windows drivers | Rockchip | **Proprietary. Not committed.** |
| `AlReaderTexet_*.apk` | teXet / AlReader | **Proprietary. Not committed.** |
| The Russian firmware-update PDF | teXet | Proprietary; used as a research source, **not committed**. |
| Waveform/LUT blobs extracted from the factory image | Rockchip | Proprietary. **Not committed.** Their address (`WAV_ADDR = 0x6be00000`) is documented; the bytes are not redistributed. |

This is why `research/factory-firmware/original/` and
`research/factory-firmware/extracted/carved/` are in `.gitignore`.

## 6. Rules for anything added later

1. **Nothing GPL enters the kernel.** A GPL algorithm must be reimplemented
   clean-room from its published description, or the project's licence
   changes — and that is an owner decision, not an engineering one.
2. **Record the licence at the moment of dependency**, not later. The table
   above is the register.
3. **A vendored blob needs a source, a hash and a licence.** Without all
   three it does not enter the repository.
4. **The firmware dependency graph stays empty.** Every external dependency
   added to `crates/*` or `firmware/kernel` must be listed here first.

## 7. Project licence

The project's own code is **Apache-2.0 OR MIT** (`LICENSE-DECISION.md`
records why both are offered).

---

### Related

* [`LICENSE-DECISION.md`](LICENSE-DECISION.md) — the licence decision and the reasoning.
* [`research/references/REFERENCES-MANIFEST.md`](../research/references/REFERENCES-MANIFEST.md) — commit SHAs and licence-file verification for every reference project.
