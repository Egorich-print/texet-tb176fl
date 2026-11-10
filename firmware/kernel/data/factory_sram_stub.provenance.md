# The factory's CPU-SRAM reset stub — provenance

**This file is the provenance of `factory_sram_stub.bin`, the binary the
kernel embeds and copies into the always-on CPU SRAM before it hands the board
over to the Rockchip loader.**

## What the binary is

`factory_sram_stub.bin` is **10 280 bytes**, in this order:

| # | part | length | file offset in this binary |
|---|---|---|---|
| 1 | the factory's **CPU-SRAM code block** | `0x2600` (9 728) | `0x00000` |
| 2 | the factory's **CPU-SRAM data block** | `0x228` (552) | `0x02600` |

The two blocks are copied verbatim, with **no** change of a single byte.

## Where the bytes come from

| | |
|---|---|
| **source file** | `research/device/rkflashtool/kernel-from-device.bin` |
| **source identity** | sha256 `8d4c01a89bd54ce12adfb9ab8b758a2003c077733c73f1178e64c54e52b74b5c`, 5 339 176 bytes — the kernel carved out of the device's own flash |
| **factory load base** | `0xC0408000` — every "factory file offset" below is `vaddr − 0xC0408000` |

| part | factory file offset | factory vaddr | sha256 of the range |
|---|---|---|---|
| the code block | `0x515000` | `0xC091D000` | `c0561b6f45eed5855a20fa68d958189c933685cb3faf35605bd0f52215e8f4b0` |
| the data block | `0x517600` | `0xC091F600` | `ebee32b079fb02c2fe6c20b78a0a6dd0730200309c5dcd3c273355e83fefccb0` |
| **the whole binary** | — | — | `6c22e503d8e2391debb68ab9c728a86ce65ef6eb0b887ac95886c973d0d3b4ef` |

## Where the bytes go

| part | destination (physical) | destination (virtual, the factory's own) |
|---|---|---|
| the code block | `0x0000_0000` | `0xFEF0_0000` |
| the data block | `0x0000_3000` | `0xFEF0_3000` |

The factory's `rk29_sram_init` (factory file `0x005950`) does exactly this:
`memset(0xFEF00000, 0, 0x3000)`, `memcpy(0xFEF00000, 0xC091D000, 0x2600)`,
`memset(0xFEF03000, 0, 0x1000)`, `memcpy(0xFEF03000, 0xC091F600, 0x228)`.
Its iomap row (factory file `0x01EA94`) puts virtual `0xFEF00000` at **PFN 0**,
so virtual `0xFEF00000` **is** physical `0x00000000` — the always-on CPU SRAM's
low alias. The routine the factory then calls lives at **block offset
`0x1760`**, which is physical `0x10131760` through the SRAM's high alias.

## Licence

The factory kernel is **GPL** and this repository's firmware is **GPLv3**
(`docs/LICENSE-DECISION.md`, ADR-0013), so the bytes may be copied into it.
The copy is **attributed here**, with the source, the offsets and the
hashes, so that the derivation is reproducible:

```sh
# re-derive this binary from the device's own kernel
python3 - <<'PY'
import hashlib, pathlib
blob = pathlib.Path('research/device/rkflashtool/kernel-from-device.bin').read_bytes()
code = blob[0x515000:0x515000+0x2600]
data = blob[0x517600:0x517600+0x228]
assert hashlib.sha256(code).hexdigest() == 'c0561b6f45eed5855a20fa68d958189c933685cb3faf35605bd0f52215e8f4b0'
assert hashlib.sha256(data).hexdigest() == 'ebee32b079fb02c2fe6c20b78a0a6dd0730200309c5dcd3c273355e83fefccb0'
pathlib.Path('firmware/kernel/data/factory_sram_stub.bin').write_bytes(code + data)
PY
```

**The licence policy.** `docs/THIRD-PARTY-LICENSES.md` states that "no GPL
code is copied into this repository — Vivanta is *linked*, not copied". This
file is the first **copy** of GPL code into the tree. The licence itself is
compatible (the firmware is GPLv3); the *policy* sentence needed the
owner's amendment — and it has one: amended 2026-11-10 (`E-262`),
`docs/THIRD-PARTY-LICENSES.md` names this file and this copy, and the
domain crates, the host tools and the desktop companion stay
`Apache-2.0 OR MIT`.

## How the build uses it

`firmware/kernel/src/loader_reboot.rs` embeds this file with
`include_bytes!` — a core macro, **no dependency**, and **no generator step**:
the binary is committed, so a clean checkout builds.
