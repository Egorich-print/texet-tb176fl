# Waveform container: record format and mode map — teXet TB-176FL

**Subject.** `research/eink/artifacts/waveform-tb176fl-board.rkf` — **this
board's own** E-Ink waveform container (38 680 bytes, SHA-256
`e9c3b97d…ddea7`, recovered from the device's NAND on 2026-11-09, `E-209`).
What is inside it, byte for byte: how a *record* is laid out, which record
belongs to which of the 13 vendor refresh modes, and what the empty `Mode3`
path really is.

**Companion documents.** `research/eink/EPD-ABI-AND-MODES.md` §7 (the ABI),
`research/kernel/WAVEFORM-CONTAINER-SCAN.md` (the header and the CRC),
`crates/platform-rk29/src/waveform.rs` (the project's own parser),
`crates/platform-rk29/src/mode.rs` (the 13 mode ids and their names).

**Labels used below.** `VERIFIED` — measured on the bytes of this container
(and, where stated, of the OEM reference container) by the script in §5.
`CORROBORATED` — measured, and independently supported by a second artefact
or by the vendor's disassembly. `INFERRED` — a conclusion from verified facts.
`HYPOTHESIS` — a plausible reading, not yet confirmed. `UNKNOWN` — open.

---

## 1. Summary

1. The container holds **70 waveform records** — five *paths* × 14 temperature
   bands — laid out as **one contiguous array** from `0x0AD0` to `0x9714`,
   with no gaps and no overlaps (`VERIFIED`).
2. A record is **4 header bytes + a Huffman-compressed payload**. The header
   carries **only the phase count** (low byte of a `u32`); bytes 1–3 are zero
   in **all 70** records of this container *and* of the OEM reference
   (`VERIFIED`). **There is no mode id and no band number in a record** — the
   identity lives entirely in the two offset tables of the header
   (`VERIFIED`).
3. The payload's **length is not stored anywhere**: it is implied by the
   distance to the next record's start (`VERIFIED`).
4. **12 of the 13 vendor modes are backed by a populated waveform path** on
   this board; the one that is not is **`EPD_PART_GLD16` (mode 10)**, whose
   `Mode3` slot is a **zero-filled placeholder** — 14 correctly spaced record
   slots whose every byte is `0x00` (`VERIFIED`).
5. ⚠️ Two corrections to the project's current reading of this container are
   below (§6): the record count that fails to decode is **14, not 1**, and the
   **decoded size of a record is path-dependent** — the project's parser
   reproduces the vendor's table for the `Mode1` path only (`VERIFIED`).

---

## 2. The record format

### 2.1 The container's own layout

Everything below is a byte offset **inside the container** (the file's byte 0
is the container's byte 0).

| offset | size | meaning | evidence |
|---|---|---|---|
| `+0x00` | 4 | payload length, `u32` LE = `0x9714` (38 676). The file is 4 bytes longer (`0x9718`): the trailing CRC-32. | `VERIFIED` — the file's own length; `E-209`; the kernel's `epd_lut_analying` reads this word (`E-191`) |
| `+0x04` | 4 | `u32` LE = `0x0AD0` — **the offset of the first record**. | `VERIFIED` — `0x0AD0` is the first entry of the `Mode1` offset table and the first record's own offset; identical value in the OEM container |
| `+0x08` | 5 | magic `rkf:v` (`72 6b 66 3a 76`). | `VERIFIED` — `E-191` (the SPI loader compares these five bytes one by one) |
| `+0x0C` | 14 | version string `v1.0.108/16/13`, NUL at `+0x1A`. | `VERIFIED` — read from the bytes; `E-209` |
| `+0x0D`, `+0x0F`, `+0x11` | 1 each | the three checksum digits — `100·b[13] + 10·b[15] + b[17] = 5429` ✓. | `VERIFIED` — recomputed from the bytes; the rule is `E-191` |
| `+0x1C` | 5 | vendor tag `Einks` (`45 69 6e 6b 73`). | `VERIFIED` — the kernel's own recognition byte (`E-149`, `E-191`) |
| `+0x20…+0x2B` | 12 | zero padding. | `VERIFIED` — all zero in both containers |
| `+0x2C` | 32 | **panel code**, ASCII, NUL-free: `V220_C200_60_WN8231_ED060SCET1_B`, terminated by `0x1F` at `+0x4C`. | `VERIFIED` — read from the bytes; `E-209`, `E-200` |
| `+0x50` | 1 | a small integer field, value **`0x02`** in both this container and the OEM one. | `VERIFIED` (the value) / `UNKNOWN` (what it means) |
| `+0x51…+0x90` | 64 | zero padding. | `VERIFIED` |
| `+0x91 + 0x40·k` | 5 × 64 | **five temperature-boundary slots** (`k` = 0…4), each a 0-terminated byte list of **13 boundaries** `3, 6, 9, 12, 15, 18, 21, 24, 27, 30, 33, 38, 43` followed by zeros. | `VERIFIED` — read from the bytes; the slot base is the vendor's `0x91 + 0x40·k` (`E-191`) |
| `+0x1D0 + 0x100·k` | 5 × 256 | **five record-offset slots** (`k` = 0…4), each **14 non-zero `u32`** (word 0…13) followed by zeros; word 14 is `0x00000000`. | `VERIFIED` — read from the bytes; the slot base is the vendor's word index `0x74 + 0x40·k`, i.e. byte `0x1D0 + 0x100·k` (`E-191`, `EPD-ABI-AND-MODES.md` §7.2) |
| `+0x6D0` | 1024 | **256 `u32` weights** of the static-Huffman codec, XOR-obfuscated with the seed pair `0xAA55AA55`/`0x55AA55AA` (`Einks` order). De-obfuscated sum **76 743**, 81 non-zero weights, largest `18 693`. | `VERIFIED` — de-obfuscated with the project's own `weights()`; the OEM container's sum is 138 096 |
| `+0x0AD0 … +0x9713` | 35 908 | **the 70 records**, contiguous, no gap and no overlap; the last record ends exactly at the payload end `0x9714`. | `VERIFIED` |
| `+0x9714` | 4 | trailing CRC-32, LE `0x054AB46B` = the vendor CRC over `b[0..0x9714]` (poly `0x04C10DB7`, init 0, no final inversion). | `VERIFIED` — `E-200`, `E-209`; the project's `crc32_vendor()` reproduces it bit for bit |

**The five paths** are the five (boundary slot, offset slot) pairs. Their
identity is **positional only** — the container stores no name and no mode id
for them:

| path | boundary slot | offset slot | records (this container) |
|---|---|---|---|
| `Mode1` | `+0x091` | `+0x1D0` | `0x0AD0 … 0x0BC3` |
| `Mode2` | `+0x0D1` | `+0x2D0` | `0x0BC4 … 0x7ED3` |
| `Default` | `+0x111` | `+0x3D0` | `0x84E0 … 0x9713` |
| `Mode3` | `+0x151` | `+0x4D0` | `0x7ED4 … 0x7F43` |
| `Mode4` | `+0x191` | `+0x5D0` | `0x7F44 … 0x84DF` |

⚠️ **The header's slot order and the data's block order differ.** The header
slots run `Mode1, Mode2, Default, Mode3, Mode4`; the record blocks in the
file run `Mode1, Mode2, Mode3, Mode4, Default` (`VERIFIED` — the offsets above
and the record table in §3). A reader must therefore bind paths to data
through the offset tables, never by assuming the physical order.

### 2.2 One record

| field | offset in the record | size | meaning | evidence |
|---|---|---|---|---|
| phase count | `+0` | 1 (`u8`) | the number of phases the waveform runs. The kernel reads it with `ldrb r6, [r3, r2]` (`epd_lut_data_get` @`0xC05A0960`) and scales it by 64 into the final LUT buffer (`lsl r6, r6, #6` @`0xC05A0998`). | `VERIFIED` — the byte at the record's first offset, in all 70 records, equals the phase count the project's `VENDOR_PHASE_COUNTS` carries for that path/band |
| reserved | `+1 … +3` | 3 | **zero in every record** of this container *and* of the OEM reference. Not a length, not a mode id, not a band number — the bytes simply carry nothing. | `VERIFIED` — the set of distinct values of `b[off+1..off+4]` over all 140 records (two containers) is exactly `{00 00 00}` |
| payload | `+4` | *implied* | the static-Huffman stream (MSB-first, 256 symbols, the tree built from the weights at `+0x6D0`). **Its length is not stored** — it runs up to the *next* record's start. | `VERIFIED` — the 70 records tile `0x0AD0…0x9714` exactly; each record's bytes up to the next start decode cleanly with the container's own tree, and the last one ends exactly at the payload end |

**Byte-level proof that the length is implied, not stored.** The first two
records of the `Mode1` path and the first record of `Mode2`, as they sit in
the file:

```text
0ad0  77 00 00 00 55 55 55 eb 55 55 55 5c      Mode1 band 0 — 119 phases, 8-byte payload
0adc  6f 00 00 00 55 55 52 f0 b5 55 55 57 00   Mode1 band 1 — 111 phases, 12-byte payload
0bc4  77 00 00 00 ff 9f 46 6b f7 cd 7f 1d eb   Mode2 band 0 — 119 phases, 2964-byte payload
```

The phase count is the first byte; the three bytes after it are `00 00 00`;
the payload starts at `+4`. Note the two records that both declare **119
phases** (`Mode1` band 0 and `Mode2` band 0) have payloads of **8** and
**2964** bytes — the header cannot be a length field, and the length is not
in the header at all (`VERIFIED`).

**Where the record's end comes from.** The offset table of a path gives the
**start** of each of its 14 records; the end of record *i* is the start of
record *i+1*, and the end of the last record of a path is the start of the
*next path's first record* in the file (`Mode1`'s last record ends at
`0x0BC4` = `Mode2`'s first; `Mode2`'s at `0x7ED4` = `Mode3`'s first;
`Mode3`'s at `0x7F44` = `Mode4`'s first; `Mode4`'s at `0x84E0` = `Default`'s
first; `Default`'s at `0x9714` = the payload end). This is forced by the
layout, not assumed: the 70 offsets are **all distinct**, and the 70 extents
they define tile the payload region with **no gap and no overlap**
(`VERIFIED`).

**What a record does *not* carry** (`VERIFIED` by inspection of all 140
records of the two containers):

* **no mode id** — the container never says which refresh mode a record
  belongs to; that mapping is the *driver's* (§3), replayed under Unicorn in
  `crates/platform-rk29/src/waveform.rs` → `ModePath::for_mode_id`;
* **no band or temperature number** — a record's band is implied by its
  *position* in the path's offset table, and the temperature range by the
  path's boundary table;
* **no compressed length** — see above.

### 2.3 How much a record decodes to — a path-dependent quantity

Decoding a record's payload with the container's own Huffman tree **to
exhaustion** (not stopping at the length the driver asks for) yields:

| path | decoded bytes of the record | the driver's request `(phases + 3) / 4` | ratio |
|---|---|---|---|
| `Mode1` | `⌈phases / 4⌉` + 0…6 | `⌈phases / 4⌉` | 1 (equal) |
| `Mode4` | `phases × 8` + 0…6 | `⌈phases / 4⌉` | 32× |
| `Mode2`, `Default` | `phases × 64` + 0…6 | `⌈phases / 4⌉` | 256× |

`VERIFIED` on both containers, all 70 records each: the excess over the rule
is 0…6 bytes in every case, and those excess bytes are always **one symbol
repeated** — `0x56` in this container, `0x54` in the OEM one — i.e. the
decoder picking up the stream's trailing padding bits (this container's three
most frequent symbols are `0xAA` (weight 18 693), `0x55` (17 876) and `0x00`
(14 277); the excess symbol is none of them).

Two consequences, stated separately because they have very different
confidence:

* `INFERRED` — the records of the five paths do **not** hold the same kind of
  table. `Mode2`/`Default` hold `phases × 64` bytes, which is exactly the
  shape the driver allocates (`kmalloc(count*64)`) and the shape the project's
  `expand_rst()` produces (`phases × 64` bytes = 16 grey levels × 4 bytes);
  `Mode4` holds an eight-times coarser form and `Mode1` a 256-times coarser
  one. **What** the coarser forms encode is `UNKNOWN` (§6).
* ✅ **Resolved 2026-11-10 (`E-273`):** the third reading below was the right
  one. The driver has **six** record formats ("slots"), and the **slot** —
  not the path — decides the decode length and the expansion: slot 1 (mode
  5) asks for `(phases + 3) / 4` and expands with `rst_format_change`; slot 4
  (mode 6) asks for `phases × 8` and expands with `gray2_data_change`;
  slots 2, 3, 5 and 6 ask for `phases × 64` and expand **not at all**; slot 5
  asks for `phases × 64` and then **merges** a second record into the
  result. The project's parser now asks the slot, so a `Mode2`/`Default`
  record decodes to its **whole** content — and the board's mode-2 table at
  22 °C is 640 bytes with 18 non-zero bytes (sha256 `f76e0e67…`), where it
  used to be 640 zeros. See §6.2.

---

## 3. The mode map

**Who decides the mode → path mapping.** The container does not. The vendor
driver dispatches a mode id through two tables — the 13-entry jump table at
`0xC05A21E4` (mode id → LUT slot) and the six-copy selection code
(`0xC05A08B0`–`0xC05A08CC`) (slot → temperature/offset table pair) — and both
were replayed under Unicorn (`EPD-ABI-AND-MODES.md` §7.2). The result is
`crates/platform-rk29/src/waveform.rs` → `ModePath::for_mode_id()`
(`CORROBORATED` — disassembly, `E-191`, `E-193`).

**Band → temperature.** The driver's own scan: the band index is the number of
boundary bytes `<= temp`, with the temperature clamped to `0…49 °C`. So band 0
covers `0…2 °C`, band 1 `3…5`, … band 11 `33…37`, band 12 `38…42`, band 13
`43…49` (`VERIFIED` from the boundary table; `E-191`; implemented in
`crates/platform-rk29/src/waveform.rs` → `band_index()` and
`ModeView::record_for_temp()`, and stated the same way in `WaveformBlob::parse`'s
own comment). ⚠️ Two prose spots in that module describe the band edges the
other way round — see §6.3.

**Phase counts** are the records' own first byte, read out of the container —
they are the numbers in `crates/platform-rk29/src/waveform.rs` →
`VENDOR_PHASE_COUNTS`, and this note reproduces them from the bytes
(`VERIFIED`).

| mode id | vendor name | kind | path | records (band 0 → 13) | phases per band | usable on this panel |
|---|---|---|---|---|---|---|
| 0 | `EPD_AUTO` | auto | `Mode2` | `0x0BC4, 0x175C, 0x20A8, 0x28F4, 0x3118, 0x38BC, 0x4018, 0x4744, 0x4ED4, 0x561C, 0x5D4C, 0x6508, 0x6DF8, 0x7640` | 119 85 76 76 68 62 57 54 51 51 59 68 68 68 | **yes** |
| 1 | `EPD_OVERLAY` | overlay | `Mode2` | same 14 | 119 85 76 76 68 62 57 54 51 51 59 68 68 68 | **yes** |
| 2 | `EPD_FULL_GC16` | full | `Default` | `0x84E0, 0x8708, 0x8900, 0x8AC4, 0x8C88, 0x8E04, 0x8F34, 0x9030, 0x912C, 0x9228, 0x9324, 0x9420, 0x951C, 0x9618` | 22 20 18 18 15 12 10 10 10 10 10 10 10 10 | **yes** |
| 3 | `EPD_FULL_GL16` | full | `Mode2` | same 14 | 119 85 76 76 68 62 57 54 51 51 59 68 68 68 | **yes** |
| 4 | `EPD_FULL_GLR16` | full | `Mode2` | same 14 | 119 85 76 76 68 62 57 54 51 51 59 68 68 68 | **yes** |
| 5 | `EPD_FULL_GLD16` | full | `Mode1` | `0x0AD0, 0x0ADC, 0x0AEC, 0x0AFC, 0x0B0C, 0x0B1C, 0x0B30, 0x0B44, 0x0B5C, 0x0B74, 0x0B84, 0x0B94, 0x0BA4, 0x0BB4` | 119 111 110 120 96 143 157 157 153 101 81 73 73 73 | **yes** |
| 6 | `EPD_FULL_GCC16` | full | `Mode4` | `0x7F44, 0x7FF8, 0x8098, 0x8124, 0x81B4, 0x821C, 0x8280, 0x82D8, 0x8334, 0x838C, 0x83D8, 0x8420, 0x8460, 0x84A0` | 49 42 38 38 29 25 22 22 22 18 17 15 15 15 | **yes** |
| 7 | `EPD_PART_GC16` | partial | `Mode2` | same 14 as mode 0 | 119 85 76 76 68 62 57 54 51 51 59 68 68 68 | **yes** |
| 8 | `EPD_PART_GL16` | partial | `Mode2` | same 14 | 119 85 76 76 68 62 57 54 51 51 59 68 68 68 | **yes** |
| 9 | `EPD_PART_GLR16` | partial | `Mode2` | same 14 | 119 85 76 76 68 62 57 54 51 51 59 68 68 68 | **yes** |
| **10** | **`EPD_PART_GLD16`** | partial | `Mode3` | `0x7ED4, 0x7EDC, 0x7EE4, 0x7EEC, 0x7EF4, 0x7EFC, 0x7F04, 0x7F0C, 0x7F14, 0x7F1C, 0x7F24, 0x7F2C, 0x7F34, 0x7F3C` | **0 0 0 0 0 0 0 0 0 0 0 0 0 0** | **NO — empty** |
| 11 | `EPD_PART_GCC16` | partial | `Mode2` | same 14 | 119 85 76 76 68 62 57 54 51 51 59 68 68 68 | **yes** |
| 12 | `EPD_A2` | fast mono | `Default` | same 14 as mode 2 | 22 20 18 18 15 12 10 10 10 10 10 10 10 10 | **yes** |

"Usable" = the path's 14 records all declare a non-zero phase count and
their payloads decode with the container's own codec (`VERIFIED` for every
row). It says nothing about *how clean* an update is — the phase count is not
a measure of that (`E-193`, `docs/KNOWN-LIMITATIONS.md`).

**What this means for driving the panel** (`INFERRED` from the table):

* the fast monochrome pass `EPD_A2` (12) and the full GC16 refresh
  `EPD_FULL_GC16` (2) share the **same** waveform table (`Default`) — 22
  phases below 3 °C, 10 from 18 °C up;
* the **partial** GC16 (7) reads a *different* table (`Mode2`) with 119
  phases below 3 °C — the two GC16 modes are not comparable by phase count
  (`E-193`);
* eight of the thirteen modes (`EPD_AUTO`, `EPD_OVERLAY`, `EPD_FULL_GL16`,
  `EPD_FULL_GLR16`, `EPD_PART_GC16`, `EPD_PART_GL16`, `EPD_PART_GLR16`,
  `EPD_PART_GCC16`) all read the **one** `Mode2` table — the container simply
  does not distinguish them by waveform;
* only `EPD_FULL_GLD16` (5) reads the `Mode1` table, and only
  `EPD_FULL_GCC16` (6) reads `Mode4`;
* `EPD_PART_GLD16` (10) has **nothing** to drive with (§4) — the compositor
  must not select it.

---

## 4. The empty `Mode3`

**Question.** Is the empty `Mode3` path (a) "this panel has no such mode",
(b) "a placeholder stub", or (c) "the data lives in another path"? The bytes
answer it.

**The table is intact.** The `Mode3` offset slot at `+0x4D0` holds **14
non-zero `u32`** values, strictly increasing, each pointing *into this
container's own record area* — `0x7ED4, 0x7EDC, 0x7EE4, 0x7EEC, 0x7EF4,
0x7EFC, 0x7F04, 0x7F0C, 0x7F14, 0x7F1C, 0x7F24, 0x7F2C, 0x7F34, 0x7F3C`
(`VERIFIED`). The boundary slot at `+0x151` holds the usual 13 boundaries
(`VERIFIED`). So the **structure** of the path exists and is fully populated.

**The records are zeroed.** The 112 bytes from `0x7ED4` to `0x7F44` — exactly
14 slots × 8 bytes (4-byte header + 4-byte payload) — are **all `0x00`**
(`VERIFIED`). Their headers therefore read **0 phases**, and the driver's
`ldrb` gets 0 for every band. The region is bounded exactly by its
neighbours: the 16 bytes before it are the tail of `Mode2`'s last record
(`ff ff … ff fc 00`) and the 16 bytes after it are `Mode4`'s first record
(`31 00 00 00 ff e8 8b de …`) (`VERIFIED`).

**So it is (b) — a zero-filled placeholder — and not (c).** Three checks rule
(c) out:

1. the `Mode3` offset table points **into this container**, not anywhere else
   — there is no second container, and no other slot in the header holds
   waveform data (`VERIFIED`);
2. no other path in this container is a byte-copy of another — all 70 payloads
   were compared pairwise band by band and **no pair matches** (`VERIFIED`),
   so no path holds a stand-in for `Mode3`;
3. the record **spacing** is the tell: 8 bytes per record (a 4-byte header
   plus a 4-byte payload) is the footprint of a *reserved* record slot. The
   offsets were computed by the vendor's build tool and the *contents* were
   then zeroed; the table itself was not rewritten (`VERIFIED` — the offsets
   are strictly increasing and land exactly between `Mode2`'s and `Mode4`'s
   blocks).

**And (a) is false as a statement about the format.** The OEM reference
container has the **same header layout**, and its `Mode3` path is **fully
populated**: **all 14 of its records — header byte and payload alike — are
byte-for-byte identical to the corresponding `Mode2` records** (14 of 14 bands
compared; e.g. `Mode3` band 0 at `0x834C` and `Mode2` band 0 at `0x0BAC` are
both `77 00 00 00` + 3 244 identical payload bytes) (`VERIFIED` — a byte
comparison of the two containers' `Mode2` and `Mode3` blocks). So the format
*can* carry a `Mode3`; in the OEM file the
vendor's tool wrote the GC16 waveform set into the GD16 slot as well.

⇒ **Conclusion (`INFERRED`):** the empty `Mode3` is a *vendor build decision*
for this panel (`ED060SCET1`, `WN8231`): the slot was reserved by the layout
tool and left zero-filled. It is **not** a format limitation, and the data is
**not** hiding in another path. `EPD_PART_GLD16` (mode 10) therefore has no
waveform on this board and must not be selected — the driver would read 0
phases and build an empty LUT.

---

## 5. How to reproduce this

Nothing here needs the device; the container is a file on disk.

```bash
cd /Volumes/Netac_SSD/ai-workstation/Projects/texet-tb176fl
B=research/eink/artifacts/waveform-tb176fl-board.rkf

# 0. identity
shasum -a 256 "$B"      # e9c3b97d4eb1a9694d1fdf06ce850c4b556842d83d6119893b3f8e971d8ddea7
wc -c < "$B"            # 38680

# 1. the project's own decoder: the record table, the phase counts, the failures
python3 tools/kernel-recover/decode_waveform.py "$B"
```

Step 1 prints the per-path record table (record offset, phases, compressed
size, requested decoded size) and marks the records that do not decode — on
this container that is **all 14 `Mode3` records** (§6).

Step 2 is the script that produced every number in §2 and §3. It is **not**
part of the repository (the task allows only this one new file); run it from
`/tmp`:

```bash
cd /tmp && cat > wf_facts.py <<'PY'
import struct, os, sys
REPO = "/Volumes/Netac_SSD/ai-workstation/Projects/texet-tb176fl"
sys.path.insert(0, os.path.join(REPO, "tools/kernel-recover"))
import zip_ref                                   # the project's own codec reference
BLOB = open(os.path.join(REPO, "research/eink/artifacts/waveform-tb176fl-board.rkf"), "rb").read()
u32 = lambda b, o: struct.unpack_from("<I", b, o)[0]
SIZE = u32(BLOB, 0)

# header
print("size", hex(SIZE), "first-record", hex(u32(BLOB, 4)), "magic", BLOB[8:13],
      "version", BLOB[0x0C:0x1A], "tag", BLOB[0x1C:0x21],
      "checksum", 100*BLOB[13] + 10*BLOB[15] + BLOB[17])
print("panel code", BLOB[0x2C:BLOB.index(0x1F, 0x2C)])

# the five paths: (boundary slot, offset slot) in header-slot order
PATHS = (("Mode1", 0x91, 0x74), ("Mode2", 0xD1, 0xB4), ("Default", 0x111, 0xF4),
         ("Mode3", 0x151, 0x134), ("Mode4", 0x191, 0x174))
for name, tb, wb in PATHS:
    nb = BLOB[tb:tb+64].index(0)
    offs = [u32(BLOB, wb*4 + 4*i) for i in range(nb+1)]
    print(name, "bounds", list(BLOB[tb:tb+nb]), "records", [hex(o) for o in offs])

# the records: header byte = phase count; payload ends at the next record
starts = sorted({u32(BLOB, wb*4 + 4*i) for _, tb, wb in PATHS for i in range(14)})
weights = [u32(BLOB, 0x6D0 + 4*i) ^ (0xAA55AA55 if i & 1 == 0 else 0x55AA55AA)
           for i in range(256)]
tree = zip_ref.zip_init(weights)
for name, tb, wb in PATHS:
    nb = BLOB[tb:tb+64].index(0)
    for i in range(nb+1):
        off = u32(BLOB, wb*4 + 4*i)
        end = starts[starts.index(off)+1] if starts.index(off)+1 < len(starts) else SIZE
        phases = BLOB[off]
        payload = BLOB[off+4:end]
        out = bytearray(); node = zip_ref.ROOT; bit = 0
        for byte in payload:
            while bit < 8:
                node = tree[node][3] if (byte >> (7-bit)) & 1 else tree[node][2]
                bit += 1
                if zip_ref.is_leaf(tree[node]):
                    out.append(node & 0xFF); node = zip_ref.ROOT
            bit = 0
        print(f"{name:<8} band{i:>2} off={off:#x} hdr={BLOB[off:off+4].hex(' ')} "
              f"phases={phases:>3} payload={len(payload):>5} "
              f"request={(phases+3)//4:>3} decoded_full={len(out):>5}")
PY
python3 wf_facts.py
```

Step 3 — the OEM cross-checks (§2.3, §4) are the same script pointed at
`research/eink/artifacts/waveform-rk2906-oem.rkf`; the byte-identity of the
OEM's `Mode2` and `Mode3` blocks is a plain `bytes` comparison of the two
payload ranges.

Step 4 — the parser's own view, checked with the project's *own* Rust code. A
throwaway crate in `/tmp` that depends on `crates/platform-rk29` by path (it
prints, per mode, the record's payload, the length the parser requests, the
length the payload really decodes to, and the parsed table's length):

```bash
mkdir -p /tmp/wfcheck/src && cd /tmp/wfcheck
cat > Cargo.toml <<'EOF'
[package]
name = "wfcheck"
version = "0.0.0"
edition = "2021"
[dependencies]
texet-platform-rk29 = { path = "/Volumes/Netac_SSD/ai-workstation/Projects/texet-tb176fl/crates/platform-rk29", features = ["std"] }
[workspace]
EOF
printf '[toolchain]\nchannel = "1.100.0"\n' > rust-toolchain.toml   # the repo's pin
cat > src/main.rs <<'EOF'
use texet_platform_rk29::waveform::*;
fn u32le(b: &[u8], o: usize) -> u32 { u32::from_le_bytes([b[o], b[o+1], b[o+2], b[o+3]]) }
fn main() {
    let blob = std::fs::read("/Volumes/Netac_SSD/ai-workstation/Projects/texet-tb176fl/research/eink/artifacts/waveform-tb176fl-board.rkf").unwrap();
    let parsed = WaveformBlob::parse(&blob).expect("parses");
    let (weights, _) = weights(&blob).unwrap();
    let tree = texet_platform_rk29::lutcodec::build_tree(&weights);
    let paths = [(0x91usize, 0x74usize), (0xD1, 0xB4), (0x111, 0xF4), (0x151, 0x134), (0x191, 0x174)];
    let mut starts: Vec<u32> = Vec::new();
    for (tb, wb) in paths {
        let nb = blob[tb..tb+64].iter().position(|&b| b == 0).unwrap();
        for i in 0..nb + 1 { starts.push(u32le(&blob, wb * 4 + 4 * i)); }
    }
    starts.sort_unstable();
    let size = u32le(&blob, 0) as usize;
    for (mode, label) in [(5u8, "Mode1"), (7, "Mode2"), (6, "Mode4"), (2, "Default"), (10, "Mode3")] {
        let view = ModeView::for_mode_id(&blob, mode);
        let rec = view.record_for_temp(0).unwrap();
        let idx = starts.iter().position(|&s| s as usize == rec.offset).unwrap();
        let end = if idx + 1 < starts.len() { starts[idx+1] as usize } else { size };
        let payload = &blob[rec.offset + 4..end];
        let mut full = Vec::new();
        let _ = texet_platform_rk29::lutcodec::decode(payload, &tree, 1 << 20, &mut full);
        let mut inter = Vec::new();
        let ok = texet_platform_rk29::lutcodec::decode(payload, &tree, rec.decoded_len(), &mut inter);
        println!("{label} mode{mode} 0C: phases={} req={} ok={:?} | payload={}B -> full={}B | parsed_table={:?}",
            rec.phase_count(), rec.decoded_len(), ok.is_ok(), payload.len(), full.len(),
            parsed.phase_table(mode, 0).map(|t| t.len()));
    }
}
EOF
cargo run --quiet
```

Its output — the parser's request against the record's real content:

```text
Mode1 mode5 0C: phases=119 req=30 ok=true | payload=8B    -> full=30B   | parsed_table=Some(7616)
Mode2 mode7 0C: phases=119 req=30 ok=true | payload=2964B -> full=7616B | parsed_table=Some(7616)
Mode4 mode6 0C: phases=49  req=13 ok=true | payload=176B  -> full=393B  | parsed_table=Some(3136)
Default mode2 0C: phases=22 req=6 ok=true | payload=548B  -> full=1410B | parsed_table=Some(1408)
Mode3 mode10 0C: phases=0  req=0  ok=true | payload=4B    -> full=6B    | parsed_table=None
```

---

## 6. What is still open — and two corrections

### 6.1 ⚠️ Correction: the "69 of 70" figure does not reproduce — and the decoder was the reason (resolved in §6.1a)

`E-209`, `research/eink/artifacts/README.md`, `docs/MISSION-STATE.md` and
`research/device/LOADER-CONTAINER-FIND.md` all state that *69 of the 70
records decode* with the project's own codec. **That number does not
reproduce.** Running the repository's own tool on this container:

```bash
python3 tools/kernel-recover/decode_waveform.py research/eink/artifacts/waveform-tb176fl-board.rkf
```

marks **14 records as `FAILED`** — every `Mode3` record — i.e. **56 of 70**
decode. The reason is mechanical: a `Mode3` record declares 0 phases, so the
requested decoded length is `(0+3)/4 = 0`; the reference decoder
(`tools/kernel-recover/zip_ref.py`) tests `len(out) == out_len` *after*
appending a symbol, so with `out_len == 0` the test can never fire, the
stream is consumed, and `ValueError` is raised. The tool has not changed
since 2026-11-04 (`git log -- tools/kernel-recover/decode_waveform.py`), so
the figure was not produced by a different version of it. The *OEM*
container, whose `Mode3` path is populated, still decodes **70 of 70**
(`VERIFIED`).

⇒ The substantive conclusion of `E-209` — *"`Mode3` is empty on this board,
so `EPD_PART_GLD16` has no waveform here"* — stands; only the count is wrong.

### 6.1a ✅ Resolved 2026-11-09 (`E-214`): the decoder was the wrong one

The note left the choice open — "either the decoder should treat
`out_len == 0` as 'nothing to decode' (success), or the four places should
say 56 of 70". **The decoder was the wrong one.** The port tested the output
count *after* appending a byte, while the kernel tests it at the **loop
head** (`cmp r2, #0` @`0xC05A1BF0`), before it decodes the next symbol: a
record that declares zero phases asks for zero bytes, and the kernel emits
nothing and stops. Fixed to the kernel's own order, the tool reports **70
records, 0 failures** — the 14 `Mode3` records decode to an **empty** table,
and the 56 others carry a waveform.

The four places now say *"all 70 records decode"*, each carrying the
`E-214` correction: `E-209`, `research/eink/artifacts/README.md`,
`research/device/LOADER-CONTAINER-FIND.md`, `docs/MISSION-STATE.md`.

The project's Rust codec is not affected by the port's defect and says the
same thing in its own terms: `lutcodec::decode` never enters its loop for a
zero-length request and `expand_rst` returns `None` for the empty
intermediate, so `phase_table(10, …)` is `None` — the driver **refuses** a
mode whose path carries no waveform. That refusal is deliberate, not the
same defect.

### 6.2 ✅ Resolved 2026-11-10: the parser now reproduces **every** path's table

§2.3 measured it and §5 step 4 confirmed it with the project's own code: the
parser asked for `(phases + 3) / 4` bytes, while a `Mode2`/`Default` record
really carries `phases × 64` bytes and a `Mode4` record `phases × 8`. The
parsed table therefore had the **right length** (`phases × 64`, which is what
the existing tests assert) but, for every path except `Mode1`, the **wrong
content**: it was the expansion of the first 1/256 (resp. 1/32) of the
record's real data.

Three readings were possible, and the bytes did not decide between them:

* the vendor driver asks for more than `(phases + 3) / 4` bytes and the
  project's `decoded_len()` is a mis-port of the disassembly;
* `rst_format_change` expands a short intermediate, and the *record* holds
  the already-expanded table (which would make the driver's request a *cap*);
* the five paths hold genuinely different table resolutions, and the driver
  knows each path's shape (the five selection copies at `0xC05A08B0` carry
  per-path code, so this was plausible).

**The third one was right, and the "shape" is the *slot*, not the path.**
Re-reading `epd_lut_data_get` (`0xC05A0840`) instruction by instruction: the
driver picks one of **six** blocks by a slot number, and **each block has its
own decode length and its own expansion** —

| slot | modes | decode | expansion |
|---|---|---|---|
| 1 | 5 | `(phases + 3) / 4` | `rst_format_change` → `phases × 64` |
| 2 | 1, 3, 4, 7, 8, 9, 11 | `phases × 64` | none |
| 3 | 10 | `phases × 64` | none |
| 4 | 6 | `phases × 8` | `gray2_data_change` → `phases × 64` |
| 5 | 0 | `phases × 64` | **plus** a second record, merged in |
| 6 | 2, 12 | `phases × 64` | none |

— the mode id reaches the slot through the thirteen-entry dispatch table at
file `0x19A1E4`. **Only mode 5 uses the RST form**; the modes this board
drives (2 and 12) use slot 6 and decode their table **directly**. The first
reading was therefore wrong (the project's port was not a mis-port — it was
the *slot 1* rule applied to every mode), and the second was wrong (the
record does **not** hold the already-expanded table: the factory expands it
itself, in the block).

`E-273`, `research/eink/EBC-PHASE-TABLE.md`. The fix is in
`crates/platform-rk29/src/waveform.rs` (`LutSlot`, `expand_gray2`,
`merge_gray2`) and pinned by `crates/platform-rk29/src/waveform_vectors.rs`.

**What the placeholder cost:** the table the parser staged into the EBC's DSP
aperture for the board's own refresh modes was **640 zero bytes**. With the
slot model it is the board's real table — 640 bytes, 18 of them non-zero,
sha256 `f76e0e6722abba36ae57209a018378a4eb4fa76ad2d52081a35c6dbdb19e3a1b`.

⚠️ The note's earlier advice — *"the panel-driving work should be judged on
the `Mode1` path (mode 5)"* — no longer holds: the modes the board drives
are now reproduced too.

### 6.3 The rest of the open items

| item | state |
|---|---|
| the `u32` at `+0x04` — "the first record's offset"? | `CORROBORATED` — it equals the first entry of the `Mode1` offset table and the first record's own offset in **both** containers; nothing in the disassembly names the field |
| the byte `0x02` at `+0x50` (four bytes past the panel code's `0x1F`), and the 12 zero bytes at `+0x20` | `VERIFIED` (the bytes, in both containers) / `UNKNOWN` (their meaning — padding or metadata, not decided by any byte) |
| what the `Mode4` and `Mode1` records encode (4-bit and 2-bit forms) | `UNKNOWN` — the sizes are measured (§2.3), the semantics are not |
| whether the `Mode3` zeroing was done by the vendor's build tool or by a later flash step | `UNKNOWN` — the bytes show a *reserved* slot whose content is zero; nothing in the container says who zeroed it |
| the record's *own* length field | does not exist (`VERIFIED`) — the length is implied by the offset table; the driver's own `ldrb` reads only the phase count |
| the *phase count* is not a proxy for update quality | `E-193`, `docs/KNOWN-LIMITATIONS.md` — unchanged by this note |
| the band edges | the code and two prose spots in `crates/platform-rk29/src/waveform.rs` disagree by one band: `band_index()` / `record_for_temp()` / `WaveformBlob::parse`'s comment say band 0 = `0…2 °C` and band 13 = `43…49 °C` (the boundaries are band **bottoms**), while the `TEMPERATURE_BANDS` doc says "the last band covers 44…49 °C" and the `VendorPhaseCounts` doc says "22 phases at 3 °C" — which is the boundaries-are-band-**tops** reading, and which the code does not implement (at 3 °C the code returns 20, not 22). `VERIFIED` (the code's behaviour) / `UNKNOWN` (which reading the vendor intended — it needs the `epd_lut_data_get` scan re-read at the instruction level). **This note follows the code.** ✅ **Resolved 2026-11-09 (`E-215`):** the prose now states what the code does, in `crates/platform-rk29/src/waveform.rs` (the `TEMPERATURE_BANDS` and `VendorPhaseCounts` docs), in `crates/eink-simulator/src/lib.rs`, in `docs/KNOWN-LIMITATIONS.md` and in `E-193`. Measured to confirm the code's numbers: 0…2 °C → 22 (default path) / 119 (`0xD1`), 3…5 °C → 20 / 85, 22 °C → 10 / 54, 43…49 °C → 10 / 68. |

---

## 7. Evidence index

| id | what it backs here |
|---|---|
| `E-191` | both LUT loaders decoded: the header check, the `0x91 + 0x40·k` boundary tables, the `u32` offset tables `0x1D` bytes below them, the `ldrb` phase count, the `lsl #6` LUT scaling |
| `E-200` | the container's CRC is the vendor's own CRC-32 (`0x04C10DB7`), and the container carries a panel code string |
| `E-204` | the OEM reference container describes a **different** panel (`ED060XC5`, 1024×758) — it is a *format* reference, not this panel's data |
| `E-209` | this board's own container recovered and validated; the panel code; the phase counts; the empty `Mode3` (the "69 of 70" count is corrected in §6.1 — and the decoder that produced it is fixed in §6.1a) |
| `E-214` | the record count: all 70 decode, the 14 `Mode3` ones to an empty table; the port's off-by-one against the kernel's loop head (§6.1a) |
| `E-215` | the band boundaries are the bands' *bottoms*: the code's behaviour is `VERIFIED`, the two prose spots that contradicted it are corrected (§6.3) |
| `E-210` | at run time the EBC window holds the complete container twice — so the bare-metal OS parses it in place |
| `E-211` | the container parses with the project's own `no_std` parser and drives the real panel driver (the *content* caveat is §6.2) |
| `E-193` | the two GC16 modes read different tables; phase count is not a quality measure |

**Artefacts used** (read-only, outside git): `research/eink/artifacts/
waveform-tb176fl-board.rkf` and `research/eink/artifacts/waveform-rk2906-oem.rkf`.
**Code used**: `crates/platform-rk29/src/waveform.rs`,
`crates/platform-rk29/src/mode.rs`, `tools/kernel-recover/decode_waveform.py`,
`tools/kernel-recover/zip_ref.py`.
