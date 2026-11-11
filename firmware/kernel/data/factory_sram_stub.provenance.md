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

The two blocks are the factory's own bytes with **74 four-byte words
translated** — see *The patch* below. Nothing else is changed: the decoded
**instruction stream is byte-identical** to the factory's (checked by
`tools/kernel-recover/analyze_sram_stub.py`, which re-disassembles the blob
after the patch and compares).

## Where the bytes come from

| | |
|---|---|
| **source file** | `research/device/rkflashtool/kernel-from-device.bin` |
| **source identity** | sha256 `8d4c01a89bd54ce12adfb9ab8b758a2003c077733c73f1178e64c54e52b74b5c`, 5 339 176 bytes — the kernel carved out of the device's own flash |
| **factory load base** | `0xC0408000` — every "factory file offset" below is `vaddr − 0xC0408000` |

The **factory's own** ranges, before the patch:

| part | factory file offset | factory vaddr | sha256 of the range |
|---|---|---|---|
| the code block | `0x515000` | `0xC091D000` | `c0561b6f45eed5855a20fa68d958189c933685cb3faf35605bd0f52215e8f4b0` |
| the data block | `0x517600` | `0xC091F600` | `ebee32b079fb02c2fe6c20b78a0a6dd0730200309c5dcd3c273355e83fefccb0` |
| **the factory's whole binary** | — | — | `6c22e503d8e2391debb68ab9c728a86ce65ef6eb0b887ac95886c973d0d3b4ef` |

**What is committed here**, after the patch:

| part | sha256 of the committed bytes |
|---|---|
| the code block | `295bef5e7c81e945f8d04416fd65db5679b80778000942e84283895f114ded9d` |
| the data block | `c2f625bbbe7a52938002b1283fcd8ec74809ea114432338102a2b76a6fb253b3` |
| **the whole binary** | `ee5fba7b8d2f0189e9d289d5af3e46fbe8ec7bc0ab9c704f87e68346a07a5d40` |

## The patch — why the stub is not copied verbatim any more

**The reason.** The factory wrote this stub for a kernel that runs **with the
MMU on**, and it addresses the peripherals through that kernel's **virtual**
windows (`0xFExx_xxxx`). This kernel runs **without an MMU**, so every address
is physical, and `0xFE00_0000`–`0xFFFF_FFFF` is unmapped: the stub's own
reads of `0xFED0_4010` and `0xFED0_401C` would raise a **Data Abort** before
the hand-over could finish (`E-293`).

**What the patch does.** Every literal in the stub that names a **device
window** is replaced by that window's **physical** base. The factory's iomap
is *affine with equal window sizes* — a window `[v, v+size)` maps onto
`[p, p+size)` with `p = (v − v_base) + p_base` — so for any literal `L` inside
a window and any offset `d` the code forms,

```
(L − v_base) + p_base + d  ==  physical(L + d)
```

and the substitution therefore preserves **every** address the code reaches,
including the negative offsets the masked-pointer form uses (the low 28 bits
are unchanged). `VERIFIED` — `research/boot/SRAM-STUB-ANALYSIS.md` §4.

**The scope.**

* **67** words in the **code block** — the literal pool;
* **7** words in the **data block** — the device-base table the code reads at
  run time (file offsets `0x27EC`…`0x2804`);
* **one word is deliberately left alone**: the literal at file offset `0x1894`
  (`0xFEF031CC`). It is **not** an address — it is the *addend* of the pair
  `0xFEF031CC + 0x11230000 = 0x101331CC`, and the sum is what the code
  dereferences. Translating it would break the very read it exists for.

**How to reproduce it** — the derivation and the patch, from the device's own
kernel:

```sh
# 1. the factory's own bytes
python3 - <<'PY'
import hashlib, pathlib
blob = pathlib.Path('research/device/rkflashtool/kernel-from-device.bin').read_bytes()
code = blob[0x515000:0x515000+0x2600]
data = blob[0x517600:0x517600+0x228]
assert hashlib.sha256(code).hexdigest() == 'c0561b6f45eed5855a20fa68d958189c933685cb3faf35605bd0f52215e8f4b0'
assert hashlib.sha256(data).hexdigest() == 'ebee32b079fb02c2fe6c20b78a0a6dd0730200309c5dcd3c273355e83fefccb0'
pathlib.Path('/tmp/stub-factory.bin').write_bytes(code + data)
PY

# 2. the byte-exact patch list, and the check that no instruction is touched
python3 tools/kernel-recover/analyze_sram_stub.py --patch
```

The analysis script reads the factory's iomap rows out of the recovered
factory kernel (`/tmp/texet-work/kernel_0.Image`), prints **every** edit with
its offset, its old bytes and its new bytes, and prints the three hashes
above.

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
hashes, so that the derivation is reproducible — and the patch is a
**modification** of GPL code, which the same licence covers.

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
