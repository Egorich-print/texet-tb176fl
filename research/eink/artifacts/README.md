# Third-party artefacts — reference data, not source

This directory holds **reference artefacts** that the mission measured but does
**not** redistribute. Nothing here is linked into the firmware, and nothing here
is covered by the project's `Apache-2.0 OR MIT` licence.

**One excerpt is committed (2026-11-12, E‑327).** The *files* in this directory
are not — but **1912 bytes** of `waveform-tb176fl-board.rkf` are, as a
regression fixture in `crates/platform-rk29/src/waveform_vectors.rs`: the 256
de-obfuscated Huffman weights (1024 B), one 248-byte compressed record and its
640-byte decoded phase table. The fixture is kept because it catches a defect
a synthetic table cannot — the factory decodes that record *directly*, while
the slot model predicts `(phases + 3) / 4` bytes plus the RST expansion, and
the disagreement between them is the bug. The licence of the container is
**unknown**, so this is a **disclosure, not a clearance**; the full statement
is in `docs/THIRD-PARTY-LICENSES.md` §5a, and the derivation is
`tools/kernel-recover/make_phase_fixture.py`. The phase-count table
`VENDOR_PHASE_COUNTS` ships in the same crate and is a set of **measured
numbers**, not vendor data.

## `waveform-rk2906-oem.rkf` (not committed)

| | |
|---|---|
| What | Rockchip's RK2906 **OEM data packet** waveform — an E-Ink LUT container of the kind the bootloader copies to DRAM at `0x6be00000`. **⚠️ It is not this board's waveform (`E-204`):** the container declares the panel **`ED060XC5`**, a **1024×758** "Pearl" panel on the V220 FPL platform, while this board's panel is **800×600** (the V220E 800×600 "Pearl" family). Everything measured from it therefore describes a *different* panel |
| Size | 70 452 bytes (`0x11334`) |
| SHA-256 | `310a80a4c57766d812757ecb16f590e47779321b71e2ab66f8e38bdc8dafa877` |
| Source | `https://github.com/jerry2012/rk2906_tools` → `OemDataPacket/waveform.rkf` (fetched 2026-11-04) |
| Licence | **unknown** — the upstream repository ships no licence file, which is why the file is *not* committed here |

Re-fetch it with:

```bash
curl -sSL -o research/eink/artifacts/waveform-rk2906-oem.rkf \
  https://raw.githubusercontent.com/jerry2012/rk2906_tools/master/OemDataPacket/waveform.rkf
shasum -a 256 research/eink/artifacts/waveform-rk2906-oem.rkf
# 310a80a4c57766d812757ecb16f590e47779321b71e2ab66f8e38bdc8dafa877
```

The file is git-ignored; `crates/platform-rk29`'s real-blob test **skips itself**
when the artefact is absent, and runs when it is present.

## What was measured from it (2026-11-04)

* It **passes the kernel's own validation** — `tools/kernel-recover/validate_lut_blob.py`:
  size field `0x11330` (≤ the kernel's `0x40000` limit), `rkf:v` at `+8`,
  `Einks` at `+0x1C`, and the trailing CRC-32 (`0xC907F383`) computed with the
  kernel's own algorithm — measured bit-exactly against the emulated
  `crc_32` (`tools/kernel-recover/verify_crc_emulation.py`).
* **All 70 records decode** with the recovered codec
  (`tools/kernel-recover/decode_waveform.py`): 5 mode paths × 14 temperature
  bands, boundaries 3, 6, 9, …, 43 °C.
* The de-obfuscated weight table at `+0x6D0` sums to 138 096 — the frequency
  count of the encoded corpus, exactly what the encoder would have written.
* Panel code at `+0x2C`: `V220_C105_60_WN5E21_ED060XC5_CTC`.

What it does **not** prove: that this is *this board's* file. It is the RK2906
reference packet's waveform; the device's own NAND copy is still to be read
(`scripts/rkflashtool-nand-hunt.py`, read-only, in Rockchip LOADER mode).

## `waveform-tb176fl-board.rkf` (not committed) — **this board's own**

| | |
|---|---|
| What | **This reader's own** E-Ink waveform container — the one the loader stages into the EBC window at `0x6BE00000` and the kernel parses at run time. Recovered from the device's NAND on 2026-11-09 (`E-209`). It is **not** the OEM packet below: it declares the panel **`ED060SCET1`** (800×600), not `ED060XC5` (1024×758) |
| Size | 38 680 bytes (`0x9718` = **38 676** payload + 4 bytes of trailing CRC-32) |
| SHA-256 | `e9c3b97d4eb1a9694d1fdf06ce850c4b556842d83d6119893b3f8e971d8ddea7` |
| Source | the device itself, read-only — see below |
| Licence | **vendor data** — the file itself is not redistributed, like the file above; **but 1912 bytes of it are** — see the note below |
| Panel code (`+0x2C`) | `V220_C200_60_WN8231_ED060SCET1_B` |
| Container version (`+0x0C`) | `v1.0.108/16/13` |

Re-read it from the book with the loader (read-only verbs only — the
destructive ones stay forbidden):

```bash
# 1. enter the loader from the running board, with no hands
python3 scripts/uart-console-exec.py "reboot bootloader" --listen 45

# 2. read the ID block: 96 raw NAND pages = 528 bytes each (512 data + 16 spare)
python3 scripts/loader-container-pull.py --wait 60 --mem-chunks 0 --idb-pages 96 \
        --out research/device/rkflashtool/live-$(date +%Y%m%d)

# 3. cut the container: strip the 16-byte spare area of every page, keep
#    size_field + 4 bytes (the payload plus its trailing CRC-32)
python3 - <<'EOF'
import struct
raw = open('research/device/rkflashtool/live-YYYYMMDD/idb-datastream.bin','rb').read()
size = struct.unpack_from('<I', raw, 0)[0]
open('research/eink/artifacts/waveform-tb176fl-board.rkf','wb').write(raw[:size+4])
EOF
shasum -a 256 research/eink/artifacts/waveform-tb176fl-board.rkf
# e9c3b97d4eb1a9694d1fdf06ce850c4b556842d83d6119893b3f8e971d8ddea7
```

The file is git-ignored; `crates/platform-rk29`'s real-blob tests **skip
themselves** when the artefact is absent and run when it is present.

## What was measured from **this** container (2026-11-09)

* It **passes the kernel's own validation** — size field `0x9714` (≤ the
  kernel's `0x40000` limit), `rkf:v` at `+8`, `Einks` at `+0x1C`, the header
  checksum 5429, and the trailing CRC-32 (`0x054AB46B`) computed with the
  kernel's own algorithm.
* The **layout proof**: the *raw* 528-byte-stride page stream **fails** that
  CRC, while the stream with each page's 16-byte spare area stripped
  **passes** it — so the payload lives in the pages' 512-byte data areas.
* **All 70 records decode** with the recovered codec
  (`tools/kernel-recover/decode_waveform.py`): 5 mode paths × 14 temperature
  bands, boundaries 3, 6, 9, …, 43 °C. 56 of them carry a waveform; the 14
  `Mode3` records declare **zero phases**, so the driver asks for zero bytes
  there and they decode to an empty table. The de-obfuscated weight table sums
  to **76 743** (the OEM packet's is 138 096).
  ⚠️ **Corrected 2026-11-09 (E-214):** this line used to say *"69 of the 70
  records decode"*, which reproduced with neither codec.
* **The `Mode3` path is empty on this board** — its 14 records are a zeroed
  region and every band declares 0 phases, so the mode that reads it
  (`EPD_PART_GLD16`, mode 10) has no waveform here.
* **The phase counts are now this panel's** — they replaced the OEM packet's
  in `crates/platform-rk29/src/waveform.rs` → `VENDOR_PHASE_COUNTS`.

## Comparing containers: what is in them, mode by mode

A container's tables are what the EBC stamps into its own memory, and the mode
the driver picks decides **which** table that is. There was no way to look at
them; there is now:

```text
cargo run -p texet-platform-rk29 --example waveform-report -- \
  research/eink/artifacts/waveform-tb176fl-board.rkf [temperature-c]
```

It prints, for every vendor mode, the phase count, the table's byte count, its
non-zero count and its CRC — the same fingerprint the kernel prints on the
console as `nz=... crc=...`, so a board line can be matched to a file here.

**The two files are not the same table, and that is expected.** At 22 °C the
modes 1/3/4/7/8/9/11 table reads `0x0AAC1D35` (3 361 non-zero bytes) in
`waveform-tb176fl-board.rkf` — the file **taken off this unit** — and
`0xBCF24BE8` (3 329) in `waveform-rk2906-oem.rkf`. The OEM file did **not** come
from this book: it is a public RK2906 tools package (see its section above), so
the difference says the two files describe different devices, not that the
factory drives another table than ours.

Board63's console printed `nz=3361 crc=0x0aac1d35` for mode 3, which is the
**board's own** file: the loader stages it into the EBC window before the
handover (`E-210`), and that is the table this kernel drives with.
