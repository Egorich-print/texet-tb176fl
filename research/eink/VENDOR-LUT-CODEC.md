# The vendor LUT codec ("zip_init"/"zip_decode") — full algorithm recovery

**Status:** 2026-11-02 (R1 pass) · recovered from the factory kernel and
**validated by emulating the actual kernel code under Unicorn** — the tree
built by emulated `zip_init` is bit-identical to the reference on every test
case, and emulated `zip_decode` decodes the reference encoder's bitstreams
back to the originals. Every claim below carries the VA of the decisive
instruction; the reference implementations live in
`tools/kernel-recover/zip_ref.py`.

**Functions** (kallsyms-recovered `System.map`):

| symbol | VA | role |
|---|---|---|
| `zip_init` | `0xC05A19F8` | builds a 511-entry Huffman tree from 256 u32 weights |
| `zip_decode` | `0xC05A1B8C` | walks the tree over an MSB-first bitstream, one byte out per code |
| `epd_lut_analying` | `0xC05A0E30` | validates the waveform blob, de-obfuscates weights, calls `zip_init` |
| `epd_lut_data_get` | `0xC05A0840` | locates per-mode records; five `zip_decode` call sites |
| `crc_32` | `0xC05A0648` | blob integrity check |

# The teXet TB-176FL factory-kernel "zip" codec — full algorithm recovery

**Status:** recovered and validated. The reference implementation in this
draft was cross-checked against the *actual kernel code* emulated under
Unicorn (`zip_emu_check.py`): the tree table built by emulated `zip_init` is
bit-identical to the reference on every test (including adversarial
tie-breaking cases), and the emulated `zip_decode` decodes the reference
encoder's bitstreams back to the original data. Date: 2026-11-02.

**Functions** (kernel VAs, kallsyms-recovered System.map):

| symbol | VA | size | role |
|---|---|---|---|
| `zip_init` | `0xC05A19F8` | 0x194 B | builds a 511-entry Huffman tree from 256 u32 weights into a static table |
| `zip_decode` | `0xC05A1B8C` | 0x98 B | walks that tree over an MSB-first bitstream, emitting one byte per code |
| `epd_lut_analying` | `0xC05A0E30` | 0x1A0 B | validates waveform blob, de-obfuscates the weight table, calls `zip_init` |
| `epd_lut_data_get` | `0xC05A0840` | ~0xEC4 B | locates per-mode records, calls `zip_decode` (5 call sites) |
| `crc_32` | `0xC05A0648` | — | blob integrity check (peripheral) |

## 0. Corrections to the working assumptions

* **`spi_flash_write` does not use the codec.** A BL-xref scan of the whole
  image (`xref.py`) shows `spi_flash_write` @`0xC05A1704` calls only flash
  primitives (`__kmalloc`, `__copy_from_user`, `__memzero`,
  `kmem_cache_alloc`, `SPIFlashRead`, `Sector_Erase`, `SPIFlashWrite`,
  `kfree`). The real callers are:
  * `zip_init` ← exactly one caller: `epd_lut_analying+0x154` (`0xC05A0F84`).
  * `zip_decode` ← five callers, all inside `epd_lut_data_get`
    (`0xC05A0990`, `0xC05A0B6C`, `0xC05A0C44`, `0xC05A0CE4`, `0xC05A0E00`).
* **The "64× expansion" is buffer geometry, not the codec ratio.**
  `epd_lut_data_get` allocates `count*64` bytes as the *final LUT buffer*
  (`count` = record byte 0). `zip_decode`'s output is `count*64`,
  `count*8` or `(count+3)/4` bytes depending on the table (§4); a
  post-processing step expands the packed intermediates. The codec itself is
  **byte-oriented Huffman**, not run-length coding: every output byte costs
  ≥ 1 bit, so `zip_decode` alone expands at most 8×.

## 1. What the codec is

Byte-level **static Huffman** over an alphabet of 256 symbols:

* Symbol `i` (0–255) has weight `weights[i]` — a u32 array of 256 entries
  that is *transmitted separately* (in the waveform blob, §4).
* `zip_init(weights, 256)` builds the Huffman tree with an O(n²) two-minimum
  scan and stores it in a static 511-entry table at **`0xC095D458`**
  (anonymous BSS, past `_etext` @`0xC08BE000`; the recovered System.map has
  no symbols there). The literal pool word `0xC095D458` is shared by all
  three of `zip_init`'s PC-relative loads (`pool[0xC05A1B88]`, read by
  `ldr r2,[pc,#0x178]` @`0xC05A1A08`, `ldr r2,[pc,#0x140]` @`0xC05A1A40`,
  `ldr r4,[pc,#0x128]` @`0xC05A1A58`) and by both of `zip_decode`'s
  (`pool[0xC05A1C1C]`, read @`0xC05A1B9C` and @`0xC05A1BFC`).
* `zip_decode(dst, src, out_len)` walks the tree from the hardcoded root
  **entry 510** (`movw ip, #0x1fe` @`0xC05A1B90`; 510 = 2·256−2, the last
  internal node `zip_init` creates), consuming `src` **MSB-first** and
  emitting **the leaf's index** as the output byte. The symbol value is the
  leaf index; the weight slot only shapes the tree.

## 2. Table entry layout (16 bytes, 511 entries = 2n−1 for n=256)

| offset | field | leaf (entries 0–255) | internal node (entries 256–510) | written by |
|---|---|---|---|---|
| `+0x00` | `weight` (u32) | `weights[i]` (input word i) | `weight[child0] + weight[child1]` | init `0xC05A1A4C`; node `str r1,[r4]` @`0xC05A1B30` |
| `+0x04` | `parent` (u32) | parent index, `-1` until attached | parent index, `-1` for root | init @`0xC05A1A20`; `str r1,[r2,#4]`/`str r1,[r3,#4]` @`0xC05A1B40/B44` |
| `+0x08` | `child0` (u32) | `-1` | index of 1st (smaller-or-equal-weight) child | init @`0xC05A1A24`; `str r3,[r4,#8]` @`0xC05A1B24` |
| `+0x0C` | `child1` (u32) | `-1` | index of 2nd child | init @`0xC05A1A28`; `str ip,[r4,#0xc]` @`0xC05A1B28` |

`zip_decode`'s leaf test reads exactly the `+0x08` word:
`ldr r7,[r7,#8]; cmn r7,#1` @`0xC05A1BD4/B8`. For internal nodes `child0` is
always a real index (the scan always finds a minimum), so "`child0 == −1`"
is an exact leaf predicate.

## 3. `zip_init` @ `0xC05A19F8` — exact algorithm

Args: `r0` = pointer to n u32 weights, `r1` = n (always `0x100` in this
kernel: `mov r1, #0x100` @`0xC05A0F80`). Returns nothing; output is the
global table.

```python
def zip_init(weights):                      # faithful port
    n = len(weights)
    # loop 1 (0xC05A1A2C..38, body 0xC05A1A1C..28): entry[i] = {0,-1,-1,-1}
    #   for i in 0..2n-2   (r4 = 2n-1 via lsl r4,r1,#1 @0xC05A1A00, sub #1 @0xC05A1A10)
    table = [[0, -1, -1, -1] for _ in range(2*n - 1)]
    # loop 2 (0xC05A1A48..5C): table[i].weight = src_u32[i]
    for i in range(n):
        table[i][0] = weights[i]

    # outer loop (head 0xC05A1B48..50; k = r8 counts 0..n-2)
    for k in range(n - 1):
        limit = n + k                       # sp[8] = r8+n (add sl,r8,sb @0xC05A1B5C, str @0xC05A1B70)
        w1, i1 = 0x7FFFFFFF, 0              # min  (r1,r3); init mov r1,r6 @0xC05A1B60 etc.
        w2, i2 = 0x7FFFFFFF, 0              # 2nd  (r6,ip); mvn r6,#0x80000000 @0xC05A1B58
        for i in range(limit):              # inner scan 0xC05A1A80..0xC05A1B08
            w = signed32(table[i][0])       # cmp/bge are SIGNED; r6 init is INT_MAX
            free = table[i][1] == -1        # parent test: cmn r8,#1 @0xC05A1A98 / 0xC05A1AB4
            if w < w1 and free:             # 0xC05A1A8C bge skip; 0xC05A1A94 parent
                w2, i2 = w1, i1             # 0xC05A1AE0/E4: old min shifts to 2nd
                w1, i1 = w, i               # 0xC05A1AF0/F4: new min
            elif w < w2 and free:           # 0xC05A1AA4 bge skip; 0xC05A1AB0..B8 parent
                w2, i2 = w, i               # shuffle 0xC05A1ABC..D0, committed 0xC05A1AE0..F4
        node = n + k
        table[node][0] = u32(w1 + w2)       # add r1,r0,r1 @0xC05A1B20; str @0xC05A1B30 (wraps)
        table[node][2] = i1                 # str r3,[r4,#8]   @0xC05A1B24
        table[node][3] = i2                 # str ip,[r4,#0xc] @0xC05A1B28
        table[i1][1] = node                 # str r1,[r2,#4]   @0xC05A1B40
        table[i2][1] = node                 # str r1,[r3,#4]   @0xC05A1B44
    # root = entry 2n-2 = 510 (first node ptr = base + n*16 @0xC05A1A68)
```

Semantics notes, each pinned to a branch:

* **Tie-breaking is deterministic.** Both minima use *strict* `<`
  (`bge` skips on equality @`0xC05A1A90` and @`0xC05A1AA8`), so on equal
  weights the **lowest index wins** and stays; a later equal-weight entry can
  still take the second slot (`w2` starts at INT_MAX). The initial sentinel
  `(INT_MAX, index 0)` means a degenerate all-INT_MAX weight set pairs entry
  0 with itself — reproduced faithfully by the reference.
* **The scan grows by one node per pass** (`limit = n + k`): pass k scans
  leaves 0..255 plus the k previously created internal nodes, and never sees
  the node being built (`n+k`). Evidence: `ldr r0,[sp,#8]` @`0xC05A1AF8`
  loads `k+n`, `cmp r5, r0; blt` @`0xC05A1B04/08`.
* **Both minima must be parent-free** at selection time; parents are only
  assigned after the scan completes (@`0xC05A1B40/B44`).
* Comparisons are signed ARM (`bge`); weight sums wrap at 32 bits
  (`add r1, r0, r1` @`0xC05A1B20`). With sane frequencies (< 2^31 total)
  neither matters; the reference models both anyway.
* Total work: n−1 passes × O(n) scan = O(n²) — 255 × ≤510 comparisons for
  n=256. No heap, no canonical-code reconstruction; the tree *is* the table.

## 4. `zip_decode` @ `0xC05A1B8C` — exact algorithm

Args: `r0` = dst, `r1` = src bitstream, `r2` = **output length in bytes**
(counted down per emitted byte: `subeq r2, r2, #1` @`0xC05A1BE4`, loop head
`cmp r2, #0` @`0xC05A1BEC`). Returns nothing (see epilogue quirk below).

```python
def zip_decode(stream, out_len, table, root=0x1FE):   # faithful port
    out, node, bit = bytearray(), root, 0
    for byte in stream:                     # ldrb r4,[r1] @0xC05A1B98; [r1,#1]! @0xC05A1BCC
        while bit < 8:
            b = (byte >> (7 - bit)) & 1     # tst r4,#0x80 @0xC05A1BA4; lsl r4,#1 @0xC05A1BB0
            bit += 1
            node = table[node][3] if b else table[node][2]
            #   bit=0 -> *(table + (2c+1)*8) = entry[c].word2  (ldreq ip,[r6,r7,lsl #3] @0xC05A1BB4)
            #   bit=1 -> *(table +  2c  *8+12)= entry[c].word3  (addne ip,r6,ip,lsl #3 @0xC05A1BAC,
            #                                                    ldrne ip,[ip,#0xc]    @0xC05A1BBC)
            # (loop head: lsl ip,ip,#1 @0xC05A1BF0; add r7,ip,#1 @0xC05A1BF4 — 16-byte entries
            #  addressed as *8 with a doubled index)
            if table[node][2] == -1:        # leaf: ldr r7,[r7,#8]; cmn r7,#1 @0xC05A1BD4/B8
                out.append(node & 0xFF)     # strb ip,[r0],#1 @0xC05A1BDC — leaf INDEX is the byte
                node = root                 # movweq ip,#0x1fe @0xC05A1BE8 (mid-byte reset)
                if len(out) == out_len:
                    return bytes(out)
        bit = 0
    raise ValueError("bitstream exhausted") # kernel would instead read past src
```

Key facts:

* **Bit order:** MSB-first within each byte (`tst #0x80`, then `lsl #1`;
  byte reload every 8 bits: `cmp r5,#8` @`0xC05A1BC0`,
  `ldrbeq r4,[r1,#1]!` @`0xC05A1BCC`).
* **Bit → child:** `0` → `child0` (the *smaller*-weight child chosen by
  `zip_init`), `1` → `child1`. The loop head's `ip <<= 1` plus `+1` is pure
  address arithmetic: with current node `c`, `(2c+1)*8 = 16c+8` = `&entry[c].word2`
  and `2c*8+12 = 16c+12` = `&entry[c].word3`.
* **Output byte = leaf index** (`strb ip` stores the node index, not the
  weight slot), so symbol i's code = the root→leaf path of entry i, `0` at
  `child0` edges, `1` at `child1` edges.
* **Codes are not byte-aligned**; the walk resets to root 510 after every
  emitted byte, mid-byte if necessary.
* **Epilogue quirk** @`0xC05A1BFC`–`0xC05A1C18`: on exit it re-checks
  `entry[last_emitted].word2 == -1` and otherwise tail-calls
  `printk("error!\n")` (string @`0xC087AC0C`). For any real decode this is
  trivially true; it only matters when `out_len == 0`, where `r3` still holds
  caller garbage and the `printk` can fire spuriously.

## 5. Where the weights come from — `epd_lut_analying` @ `0xC05A0E30`

The weight array lives **in the waveform blob itself**, XOR-obfuscated:

1. `blob[0]` (u32) = size, checked ≤ `0x40000` @`0xC05A0E3C`.
2. `crc_32(blob, size)` @`0xC05A0E4C` must equal the u32 stored at
   `blob + size` @`0xC05A0E48` (`cmp r5, r0` @`0xC05A0E50`; mismatch →
   flag-gated `printk("waveform crc err readcrc = %x crccheck = %x.\n")`,
   format @`0xC087956E`) → return −1.
3. Magic at `blob+0x1C` @`0xC05A0EA0`–`0xC05A0F04`:
   `"Einks"` → seed path at `0xC05A0F08`; else `"OED"` → path at
   `0xC05A0F98`; else return −1. **Both paths load a 2-word seed pair with
   `ldm r1, {r0, r1}`** from the 55AA-pattern region in `.rodata`:
   * `"Einks"`: `ldr r1,[pc,#0xb8]` @`0xC05A0F08` → pool `0xC05A0FC8` =
     `0xC07DE444` → seeds `(0xAA55AA55, 0x55AA55AA)`.
   * `"OED"`: `ldr r1,[pc,#0x2c]` @`0xC05A0F98` → pool `0xC05A0FCC` =
     `0xC07DE44C` → seeds `(0x55AA55AA, 0xAA55AA55)` — the same 16-byte
     55AA region, phase-shifted by 4 bytes.
4. De-XOR loop @`0xC05A0F20`–`0xC05A0F48`: for `i` in 0..255,
   `blob[0x6D0 + 4*i] ^= seed[i & 1]` (read @`0xC05A0F2C`, xor
   @`0xC05A0F3C`, store @`0xC05A0F40`, stride @`0xC05A0F44`).
5. `zip_init(blob + 0x6D0, 0x100)` @`0xC05A0F7C`–`0xC05A0F84` → tree in the
   global table. Return 0.

(The `0xC0879561 "ebc %s(%d): "` / `0xC087956E "waveform crc err…"` strings
belong to the CRC-failure printk path — pool slots `0xC05A0FC0/0xC05A0FC4` —
*not* to the XOR seeds; an earlier pool-arithmetic misread was disproved by
emulation, which pinned the seeds to `0xC07DE444`/`0xC07DE44C`.)

Both magic paths were validated by emulating `epd_lut_analying` end-to-end on
synthetic blobs (CRC appended via the in-image `crc_32`): return 0 and the
resulting tree matches `zip_ref.zip_init(deXORed_weights)` exactly.

Since `weights[i]` is meant to be byte i's frequency, the vendor's offline
encoder evidently counted byte frequencies of the waveform rows, embedded
them (XOR-obfuscated) at `blob+0x6D0`, and emitted each row byte as its
Huffman code. The blob itself is read from SPI flash or NAND at init:
`epd_lut_analying` is called from `epd_lut_from_nand_init+0xC`
(`0xC05A0FDC`) and `epd_lut_from_spi_init+0x228` (`0xC05A1278`).

### 5a. Which path checks what — and what that means for this board

`tools/kernel-recover/verify_lut_paths.py` (added 2026-11-04) scans the two
initialisers and the shared analyser for the `sub r3, r3, #imm` pair:

| function | VA range | `sub r3, r3, #imm` | what it does |
|---|---|---|---|
| `epd_lut_from_nand_init` | `0xC05A0FD0`–`0xC05A1050` | **none** | calls `epd_lut_analying`, then tests the returned flag bit 3 |
| `epd_lut_from_spi_init` | `0xC05A1050`–`0xC05A1344` | `0xC05A110C` (`#0x14C0`), `0xC05A1114` (`#0x10`) → **K = 0x14D0** | checks the `rkf:v` magic byte by byte (offsets 8..12 = `r`,`k`,`f`,`:`,`v`), reads the checksum byte at `0x11` and the two version digits at `0x0D`/`0x0F`, evaluates `100·A + 10·B + (C − 0x14D0) == 0x65` |
| `epd_lut_analying` (shared) | `0xC05A0E30`–`0xC05A0FD0` | **none** | checks the `Einks`/`OED` magic **byte by byte at `+0x1C`** (`cmp r2,#0x45 'E'`, `#0x69 'i'`, `#0x6E 'n'`, `#0x6B 'k'`, `#0x73 's'`, or the `OED` alternative), the LUT size (`cmp r3,#0x40000` → 256 KiB limit), then inverts the 16-bit words (`eor r1,r1,#1`) while copying |

**Two things follow.**

1. The project's own findings are **confirmed by independent disassembly**: the
   `rkf:v` magic at bytes 8..12, the `Einks`/`OED` magic at `+0x1C`, and the
   checksum rule with `K = 0x14D0` are all exactly what the code does.
2. **The decimal checksum is validated only on the SPI-flash path.** This
   reader stores its flash in NAND (`epd_lut_from_nand_init` is the path it
   takes), and that function contains no checksum constant and never checks the
   decimal checksum — the shared analyser only validates the magic, the size
   limit and the bit inversion.

   ⇒ A checksum mismatch on a NAND-stored waveform is **not** by itself proof
   of corruption: the vendor never checked it on the path this board uses. The
   parser therefore keeps the checksum informational instead of rejecting on it
   (`crates/platform-rk29/src/waveform.rs`).

   The `0x40000` size limit is also new: the LUT region is at most **256 KiB**
   (`blob+0x6D0` holds the frequency table, and the OEM packet loads
   `waveform.rkf` as `0x25800` = 150 KiB).

### 5b. What to look for in the blob when it arrives

The waveform blob is **not** in the factory update image (the whole 162 MB was
scanned: no `rkf:v`, no `Einks`), so it has to come from the device's own NAND
(`scripts/adb-snapshot.py`, phase 3). When it lands, these are the things worth
reading off it:

* **the panel size.** The E Ink industry's own waveform container (WBF, see
  `research/references/WAVETABLE-FORMAT.md`) encodes it at offset `0x14`
  (`fpl_size`: `0x3C` = 6" 800×600, `0x3D` = 6.1" 1024×768) and the maker at
  `0x15` (`0x33`..`0x3C` PVI/EIH, `0xA0`..`0xA8` LGD). Rockchip's `rkf` header
  is its own thing (magic at `0x08`, digits at `0x0D`/`0x0F`, checksum at `0x11`),
  but it is worth checking the same offsets in the blob — the panel identity may
  well be encoded the same way.
* **the per-mode temperature tables** at `0x91 + 0x40·k` and the offset tables
  at base − `0x1D` — they are already specified (§7.2), so the blob can be
  parsed and compared against the spec byte for byte.
* **the XOR-obfuscated weight table** at `+0x6D0` — the `zip_init` emulation in
  `tools/kernel-recover/zip_emu_check.py` can validate it against the real
  kernel code.
* the **per-mode phase counts** — the numbers the ghosting model still lacks.

---

## 6. `epd_lut_data_get` call sites and the record format

Every record is `[u8 count][3 bytes unused][bitstream at record+4]`; the
decompressed length is `count × unit`, unit varying by table:

| site (BL) | count read | decompressed len | post-processing → final buffer |
|---|---|---|---|
| `0xC05A0990` | `record[0]` @`0xC05A0960` | `(count+3)/4` @`0xC05A0964/6C` | `rst_format_change` @`0xC05A09C8` → `count*64` |
| `0xC05A0B6C` | @`0xC05A0B48` | `count*8` @`0xC05A0B4C` | `gray2_data_change` @`0xC05A0B98` → `count*64` |
| `0xC05A0C44` | @`0xC05A0C14` | `count*64` @`0xC05A0C20` | none — decode goes straight into the `count*64` buffer |
| `0xC05A0CE4` | @`0xC05A0CBC` | `count*8` @`0xC05A0CC0` | inline 2-bit repack @`0xC05A0CF8`–`0xC05A0D44` → `count*64` |
| `0xC05A0E00` | @`0xC05A0DC0` | `count*64` @`0xC05A0DD8` | none |

In all sites the source is `record+4` (`add r1, r8, #4` @`0xC05A0988`,
`@0xC05A0B60`, `@0xC05A0CD8`; `add r7, r7, #4` @`0xC05A0C18`,
`@0xC05A0DD4`) and the destination is a fresh `kmalloc` of exactly the
decompressed length. The final LUT buffer (`kmalloc(count*64)`; e.g.
`lsl r6, r6, #6` @`0xC05A0998`, `kmalloc` @`0xC05A09B0`) is stored in the
caller's struct at `[r4] = count`, `[r4,#4] = buffer`.

Post-processing steps (peripheral, for completeness):

* `rst_format_change` @`0xC05A06E0`: for each u32 of the intermediate
  (16 2-bit fields), broadcast each field into a 64-byte segment of a word
  with the same 2-bit value in all 16 lanes (@`0xC05A0708`–`0xC05A0744`);
  4 intermediate bytes → 1 KiB (256×).
* `gray2_data_change` @`0xC05A0768`: consumes the intermediate 8 bytes per
  iteration (`add r2, r2, #8` @`0xC05A078C`), writes 0x40 bytes (@`0xC05A0780`).
* Site-4 inline repack @`0xC05A0CF8`–`0xC05A0D44`: per 8 intermediate bytes,
  emits 16 output words whose bits `[1:0]` and `[31:30]` are replaced by
  2-bit fields stepped from the two source words
  (`bic r8, r8, #0xc0000003` … @`0xC05A0D18`–`0xC05A0D28`).

## 7. Reference implementation

Full file: `/tmp/texet-work/zip_ref.py` (self-testing;
`python zip_ref.py` runs the suite). Validation harness:
`/tmp/texet-work/zip_emu_check.py` (Unicorn; loads `kernel_0.Image` at
`0xC0408000`, maps BSS over the tree table, calls the real `zip_init` /
`zip_decode` / `crc_32` / `epd_lut_analying`).

```python
INT_MAX = 0x7FFFFFFF
N_SYMBOLS = 256
ROOT = 0x1FE                      # zip_decode's hardcoded root (2*256-2)
TABLE_VA = 0xC095D458             # static tree table shared init/decode

def _s32(x):
    x &= 0xFFFFFFFF
    return x - 0x100000000 if x & 0x80000000 else x

def zip_init(weights):
    """Faithful port of zip_init @ 0xC05A19F8. Returns 2n-1 entries
    [weight, parent, child0, child1]."""
    n = len(weights)
    table = [[0, -1, -1, -1] for _ in range(2*n - 1)]     # init loop @0xC05A1A1C..38
    for i in range(n):                                    # weight copy @0xC05A1A48..5C
        table[i][0] = weights[i] & 0xFFFFFFFF
    for k in range(n - 1):                                # outer loop @0xC05A1B48
        limit = n + k                                     # scan bound sp[8] @0xC05A1B5C/70
        w1, i1 = INT_MAX, 0                               # (r1,r3)  init @0xC05A1B54..6C
        w2, i2 = INT_MAX, 0                               # (r6,ip)
        for i in range(limit):                            # scan @0xC05A1A80..B08
            w = _s32(table[i][0])
            free = table[i][1] == -1                      # cmn r8,#1 @0xC05A1A98/0xC05A1AB4
            if w < w1 and free:                           # bge @0xC05A1A90; parent @0xC05A1A94
                w2, i2 = w1, i1                           # shift @0xC05A1AE0/E4
                w1, i1 = w, i                             # commit @0xC05A1AF0/F4
            elif w < w2 and free:                         # bge @0xC05A1AA8; parent @0xC05A1AB0..B8
                w2, i2 = w, i                             # shuffle @0xC05A1ABC..D0
        node = n + k
        table[node][0] = (w1 + w2) & 0xFFFFFFFF           # @0xC05A1B20/B30 (u32 wrap)
        table[node][2], table[node][3] = i1, i2           # @0xC05A1B24/B28
        table[i1][1] = table[i2][1] = node                # @0xC05A1B40/B44
    return table                                          # root = entry 2n-2 = 510

def zip_decode(stream, out_len, table, root=ROOT):
    """Faithful port of zip_decode @ 0xC05A1B8C."""
    out, node, bitpos = bytearray(), root, 0
    for byte in stream:
        while bitpos < 8:
            bit = (byte >> (7 - bitpos)) & 1              # tst #0x80 / lsl @0xC05A1BA4/B0
            bitpos += 1
            node = table[node][3] if bit else table[node][2]
            if table[node][2] == -1:                      # leaf: cmn r7,#1 @0xC05A1BD8
                out.append(node & 0xFF)                   # strb ip,[r0],#1 @0xC05A1BDC
                node = root                               # movweq ip,#0x1fe @0xC05A1BE8
                if len(out) == out_len:
                    return bytes(out)
        bitpos = 0
    raise ValueError("bitstream exhausted after %d of %d bytes" % (len(out), out_len))

def _codes(table, n=N_SYMBOLS):
    """Encoder side: root->leaf paths by walking parent links."""
    out = []
    for sym in range(n):
        bits, node = [], sym
        while table[node][1] != -1:
            p = table[node][1]
            bits.append(1 if table[p][3] == node else 0)
            node = p
        bits.reverse()                                    # collected leaf->root
        out.append(bits)
    return out

def zip_encode(data, weights, table=None):
    """Reference encoder: same tree (zip_init), each byte's code packed
    MSB-first, final byte zero-padded (decoder never inspects pad bits)."""
    table = table or zip_init(weights)
    codes = _codes(table, len(weights))
    acc = nbits = 0
    out = bytearray()
    for b in data:
        for bit in codes[b]:
            acc = (acc << 1) | bit
            nbits += 1
            if nbits == 8:
                out.append(acc); acc = nbits = 0
    if nbits:
        out.append(acc << (8 - nbits))
    return bytes(out)

def encode_bytes(data):
    """Vendor-style convenience: weights = byte frequencies (what the blob
    carries, de-XORed, at +0x6D0)."""
    w = [0] * N_SYMBOLS
    for b in data:
        w[b] += 1
    return zip_encode(data, w), w

def decode_bytes(stream, out_len, weights):
    return zip_decode(stream, out_len, zip_init(weights))
```

Encoder notes:

* The encoder must reproduce the *same* tree as `zip_init` — the stream
  carries no tree data. Code for symbol i = path from entry 510 to leaf i,
  edge `0` on `child0`, `1` on `child1` (mirrors §4).
* Frequency weights are what make the compression effective, but the codec
  is indifferent: any (data, weights) pair round-trips as long as both sides
  use the same weight array. Kraft sum of the derived codes is ≤ 1 in all
  tests (prefix-free).
* Maximum expansion of a well-formed stream is 8× (every byte ≥ 1 bit);
  maximum compression depends on the weight skew (single dominant symbol →
  1 bit/byte → 8×, as in the all-zeros test below).

## 8. Validation results

### 8.1 Reference round-trip (`zip_ref.py`, all PASS)

| corpus | in | out (compressed) | ratio | note |
|---|---|---|---|---|
| all-zeros 4 KiB | 4096 | 512 | 8.00× | 1 bit/byte, the codec's ceiling |
| random 1 KiB | 1024 | 1003 | 1.02× | near-uniform weights |
| incrementing u32 | 1024 | 383 | 2.67× | byte 0 has 3/4 of the mass |
| text-like words | 1056 | 585 | 1.81× | skewed letter frequencies |
| skewed runs (0x00×6000 + 0xFF×100) | 6100 | 775 | 7.87× | |
| record wrapper (`count*64` site-3 form) | 128 | — | — | `make_record`/`parse_record` mirror `[count][pad3][bits]` |

Adversarial weight sets (tie-breaking, degenerate cases) also round-trip:
all-equal weights (perfectly balanced tree, 8-bit codes), single-symbol,
two-symbol, powers-of-two ties, all-zero weights, ties-everywhere,
`[0x7FFFFFFF, 1×255]`. Kraft inequality verified ≤ 1 for each.

### 8.2 Unicorn cross-check against the actual kernel (`zip_emu_check.py`, all PASS)

For every corpus *and* every adversarial weight set:

1. Emulated `zip_init` (real kernel bytes at `0xC05A19F8`) writes a table at
   `0xC095D458` that is **bit-identical in all 511×4 words** to
   `zip_ref.zip_init` — this is what pins down the exact scan semantics
   (strict `<`, lowest-index tie-break, scan limit `n+k`, parent-free
   requirement, signed compares).
2. Emulated `zip_decode` (real bytes at `0xC05A1B8C`) fed with the reference
   encoder's bitstreams reproduces the original data byte-for-byte.
3. Emulated `epd_lut_analying` on synthetic CRC'd blobs returns 0 and builds
   the expected tree for **both** magic variants ("Einks" and "OED"),
   confirming the `+0x6D0` weight location, the parity-XOR seed application
   and `zip_init(blob+0x6D0, 0x100)`.

```
all-zeros-4k             tree OK, kernel-decode OK, ref-decode OK
random-1k                tree OK, kernel-decode OK, ref-decode OK
incrementing-u32         tree OK, kernel-decode OK, ref-decode OK
text-words               tree OK, kernel-decode OK, ref-decode OK
adv:all-equal            tree OK, kernel-decode(adv payload) OK
adv:single-symbol        tree OK, kernel-decode(adv payload) OK
adv:two-symbol           tree OK, kernel-decode(adv payload) OK
adv:power-ties           tree OK, kernel-decode(adv payload) OK
adv:all-zero-weights     tree OK, kernel-decode(adv payload) OK
adv:ties-everywhere      tree OK, kernel-decode(adv payload) OK
adv:big-and-small        tree OK, kernel-decode(adv payload) OK
blob(Einks,de-xor@0x6d0) ret=0, tree OK
blob(OED,de-xor@0x6d0)   ret=0, tree OK
EMU CROSS-CHECK: ALL PASSED
```

## 9. What remains uncertain

1. **`crc_32` exact standard** @`0xC05A0648`: table-driven, MSB-first,
   init 0, polynomial read from `pool[0xC05A06DC]` = `0x04C10DB7` — note
   this is *not* the standard CRC-32 poly `0x04C11DB7` (third nibble `0` vs
   `1`); likely a vendor typo baked into the driver, but the surrounding
   code was only skimmed, not fully audited. Peripheral (integrity check,
   not compression).
   **Measured 2026-11-04 (§11):** the Python re-implementation
   (`tools/kernel-recover/validate_lut_blob.py`) is **bit-exact against the
   emulated kernel code** over 16 lengths from 0 to 64 KiB, and the real
   vendor blob's trailing CRC-32 matches it. The polynomial is what it is.
2. **`record[1..3]`** are never read by any call site; presumed padding.
3. **The vendor encoder itself is not in the kernel** (decoder-only, as
   typical). The reconstruction in §7 is *behaviourally* proven — the real
   kernel decodes its output and the reference decodes streams the kernel
   accepts — but byte-level choices of the original tool (e.g. zero-pad vs
   one-pad of the final byte, exact count-vs-length convention for
   `(count+3)/4` tables) cannot be recovered from the kernel alone.
   **Partly settled 2026-11-04 (§11):** a real vendor blob now exists and
   decodes with the reference implementation — all 70 records — which fixes
   the `(count+3)/4` convention and the padding behaviour *for that blob*.
   The original encoder's own byte-level choices remain unrecoverable.
4. **"OED" blob variant**: only 3 magic bytes are checked
   (@`0xC05A0EE4`–`0xC05A0F00`); its semantic difference from "Einks" blobs
   (besides the phase-swapped seeds) is unknown. Both paths were validated
   by emulation.
5. **`epd_lut_data_get` plumbing details** (peripheral): which ioctl/mode
   selects which record-offset table (jump table @`0xC05A0D0`, offset
   arrays at struct `+0x74/+0xB4/+0xF4/+0x134/+0x174`), and the
   temperature-boundary byte arrays (`+0x91/+0xD1/+0x111/+0x151/+0x191`,
   clamped temp ∈ [0, 0x31]) were traced only far enough to establish the
   argument conventions of `zip_decode`.
6. **Symbol absence for `0xC095D458`**: the recovered kallsyms stops at
   `_etext` (`0xC08BE000`), so the 0x1FF0-byte tree table (511×16) and the
   neighbouring globals are anonymous BSS. The address itself is
   beyond doubt (shared literal-pool constant of both functions).

## 10. File inventory

* `/tmp/texet-work/zip_ref.py` — reference codec + round-trip self-tests.
* `/tmp/texet-work/zip_emu_check.py` — Unicorn cross-validation harness
  (needs `pip install unicorn` in `/tmp/texet-venv`; installed).
* `/tmp/texet-work/xref.py`, `xref2.py` — BL xref scans used in §0/§5. These were
  **session-local** scripts and are not in the repository; the BL cross-reference
  they produced is quoted in §0 and §5, and the parts that are kept are
  `tools/kernel-recover/{recover_kernel,disasm,derive_lut_checksum,verify_lut_paths}.py`.
* Run: `/tmp/texet-venv/bin/python zip_ref.py` and
  `/tmp/texet-venv/bin/python zip_emu_check.py`.

## 11. The container, checked against a real vendor blob (2026-11-04)

Everything above was recovered from the disassembly. A **real blob** — the
RK2906 OEM data packet's `waveform.rkf` — now checks it end to end.

| | |
|---|---|
| File | `research/eink/artifacts/waveform-rk2906-oem.rkf` (git-ignored; see its README for provenance and SHA-256) |
| Size | 70 452 bytes (`0x11334`) |
| Header | size `0x11330` @`+0`, `0xAD0` @`+4`, `"rkf:v1.0.108/21/12"` @`+8`, **`"Einks"` @`+0x1C`**, panel code `"V220_C105_60_WN5E21_ED060XC5_CTC"` @`+0x2C` |
| Weights | 256 XOR-obfuscated u32 at `+0x6D0`; de-XORed with the `Einks` seed pair `(0xAA55AA55, 0x55AA55AA)` they become frequencies summing to **138 096** |
| Temperature bands | five identical 0x40-byte tables at `0x90`, `0xD0`, `0x110`, `0x150`, `0x190`, each `03 06 09 0C 0F 12 15 18 1B 1E 21 26 2B 00` — 13 boundaries, i.e. **14 bands** over 0…49 °C |
| Offset tables | at `0x1D0`, `0x2D0`, `0x3D0`, `0x4D0`, `0x5D0` — **byte** offsets; the driver's word index is `temp_base − 0x1D` and the byte offset is **4×** that (`ldr r2, [blob, (band + base) << 2]` @`0xC05A0958`) |
| Records | 5 paths × 14 bands = **70**, each `{u8 count; 3 bytes; bitstream at +4}`; the count is the **phase count** (`count*64` bytes of final LUT, `lsl r6, r6, #6` @`0xC05A0998`) |

The **per-mode phase counts** — the ghosting model's missing input — fall out
of that last row:

| path (temp table) | band 0 (≤3 °C) | band 5 (≤18 °C) | band 9 (≤30 °C) | band 13 (>43 °C) | modes that read it |
|---|---|---|---|---|---|
| Mode1 (`0x91`) | 101 | 145 | 85 | 75 | 5 |
| Mode2 (`0xD1`) | 119 | 62 | 51 | 68 | 0, 1, 3, 4, 7, 8, 9, 11 |
| Mode3 (`0x151`) | 119 | 62 | 51 | 68 | 10 |
| Mode4 (`0x191`) | 49 | 25 | 20 | 18 | 6 |
| Default (`0x111`) | 22 | 12 | 10 | 10 | 2, 12 |

(full table: `python3 tools/kernel-recover/decode_waveform.py <blob>`)

**Which mode reads which table is the driver's business; what is *in* a table
is the waveform file's.** The mode→table mapping above is code (replayed under
Unicorn, see `EPD-ABI-AND-MODES.md` §7.2), but the *counts* are a property of
the RK2906 reference file — the very same table in this reader's own waveform
may hold a different waveform. That is why the table is shipped as
`VENDOR_PHASE_COUNTS` (per table) rather than as per-mode numbers.

**These numbers now ship as hardware facts.** `texet_platform_rk29::waveform`
carries them in `VENDOR_PHASE_COUNTS` (one row per waveform path, one column
per temperature band) with `vendor_phase_count(mode_id, temp_c)` as the
lookup, and the compositor's panel state takes them through
`PhaseCounts` / `PanelState::set_phase_counts` — so the ghosting model stops
guessing "16 phases for a full refresh" and starts using what the panel
actually does. Every cell is pinned by
`the_vendor_phase_table_matches_the_real_blob`, which compares the table with
the blob for all 13 mode ids at all 50 temperatures.

### Two corrections this blob forced

1. **`"Einks"` is at `+0x1C`, not `+0x18`.** The kernel compares the tag byte
   by byte at `blob + 0x1C` (`ldrb r2, [r6, #0x1c]` @`0xC05A0EA0`), and the
   real blob agrees — the earlier reading of `0x18` in
   `research/device/RK2906-SOFTWARE-RECON.md` §4.3 was four bytes low.
2. **The record-offset table's base is a word index, not a byte offset.**
   Our Rust parser used `temp_base − 0x1D` as a byte offset and therefore read
   the wrong words; on the real blob it produced nonsense offsets
   (`151388928`, …). The driver scales it: `ldr r2, [r3, r2, lsl #2]`. Fixed in
   `crates/platform-rk29/src/waveform.rs` and pinned by a test against the
   real blob.

### Tools

```bash
# does a candidate blob satisfy the kernel's own rules?
python3 tools/kernel-recover/validate_lut_blob.py <blob>

# the CRC implementation against the emulated kernel code
python3 tools/kernel-recover/verify_crc_emulation.py /tmp/texet-work/kernel_0.Image

# full decode: bands, records, phase counts, decoded bytes
python3 tools/kernel-recover/decode_waveform.py <blob>
```

### 3d. The container, parsed in Rust

The container now has a production parser in the HAL crate:
`texet_platform_rk29::waveform::WaveformBlob`.

* `parse` performs **the kernel's own checks** — the size field (`u32` at +0,
  ≤ `0x40000`), the magic `rkf:v` at +8, the vendor tag at +0x1C, and the
  trailing CRC-32 at +size, computed with `crc32_vendor` (polynomial
  `0x04C10DB7`, init 0, no final inversion — the algorithm measured against
  the kernel's own code);
* it then builds the Huffman tree from the de-obfuscated weights, decodes
  **every** record of **every** mode and temperature band, and expands each
  into its phase table;
* `phase_table(mode_id, temp_c)` hands the driver the table for one refresh.

The driver's `WaveformSource` trait is implemented for it, so the chain is
closed: **container → phase table → driver → EBC registers → panel.**

One detail worth writing down: the kernel decodes `(count + 3) / 4` bytes but
reads the expansion input as u32 — for counts that are not a multiple of four
it reads one word past the end of the decoded buffer. `expand_rst` therefore
zero-pads the missing bytes rather than refusing; the vendor's encoder made
sure the high bytes of that last group are unused.

### What this does *not* settle — **closed 2026-11-09**

The blob is the **RK2906 reference packet's** waveform, not this device's own
NAND copy. Its panel code (`V220_C105_60_WN5E21_ED060XC5_CTC`) is not tied
to this board's panel (600×800, portrait; VERIFIED from `set_epd_info`).

**⚠️ Answered 2026-11-09 (`E-209`):** the device's own copy **was** read —
read-only, through the Rockchip loader's ID-block door (`rkflashtool i
8380416 96`) — and it is a **different container**: 38 680 bytes, CRC
`0x054AB46B` verified, panel code **`V220_C200_60_WN8231_ED060SCET1_B`**, i.e.
the 800×600 `ED060SCET1`. Its own phase counts now sit in
`crates/platform-rk29/src/waveform.rs`; the reference file's numbers were the
wrong panel's and have been replaced.

### 11a. The final expansion, verified against the kernel (2026-11-04)

§6 describes what `rst_format_change` @`0xC05A06E0` does with the decoded
intermediate: for every group of 16 phases it takes one u32, splits it into
sixteen 2-bit fields (one per grey level) and **broadcasts each field into all
sixteen 2-bit lanes of a word**, writing 16 words (one per phase) per level into
a `[group][level][phase]` buffer of `phases × 64` bytes.

That is now implemented in Rust (`crates/platform-rk29/src/waveform.rs` →
`expand_rst`) and **checked against the kernel's own code** rather than
against the disassembly reading:

```
$ python3 tools/kernel-recover/verify_rst_emulation.py /tmp/texet-work/kernel_0.Image waveform.rkf
record @0xb24: 125 phases, intermediate 32 bytes
  kernel  sha256 847e72adb36a41486e21a42bfb4cb5d627a22974a8e61c3ca5284e9de82f7be9
  ours    sha256 847e72adb36a41486e21a42bfb4cb5d627a22974a8e61c3ca5284e9de82f7be9
PASS: the expansion matches the kernel's own code byte for byte
```

The Rust test `the_real_blob_expands_into_a_phase_table` pins the kernel's own
words for two groups, so the Rust port cannot drift from the driver.

**What the firmware can do with this now:** for a refresh mode and a panel
temperature, the driver-side answer is fully computable —

```rust
let view = ModeView::for_mode_id(blob, mode_id);
let rec = view.record_for_temp(temp_c).unwrap();
rec.phase_count();   // how many phases this mode runs at this temperature
```

— and the phase table itself is the `phases × 64` byte buffer the driver hands
to the EBC. What is still missing is the *other* end: how that buffer is fed
to the panel (the EBC's register sequence for a refresh), which is the
hardware-only remainder.
